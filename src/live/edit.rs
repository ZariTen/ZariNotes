//! Cursor, selection, segmentation cache, and click-to-position mapping.

use std::collections::HashMap;
use std::ops::Range;

use super::split::{estimate_column, estimate_raw_column, split};
use super::{Kind, LINE_HEIGHT, LiveState, Nav, Segment, TEXT_SIZE};
use crate::editor::buffer::{Motion, Position, TextBuffer, floor_char_boundary};
use crate::markdown;

impl LiveState {
    /// Re-split `lines` into segments, reusing parsed Markdown where the source is unchanged.
    pub(super) fn rebuild(&mut self) {
        let mut cache = take_parsed(&mut self.segments);
        self.segments = split(&self.lines)
            .into_iter()
            .map(|(range, kind)| make_segment(&self.lines, range, kind, &mut cache))
            .collect();
        if !self.segments.is_empty() {
            self.active = self.active.min(self.segments.len() - 1);
        }
    }

    pub(super) fn segment_at(&self, line: usize) -> usize {
        self.segments
            .partition_point(|seg| seg.lines.end <= line)
            .min(self.segments.len().saturating_sub(1))
    }

    pub(super) fn move_cursor_to(&mut self, pos: Position) {
        let line = pos.line.min(self.lines.len() - 1);
        self.active = self.segment_at(line);
        let range = self.segments[self.active].lines.clone();
        self.editor_lines = range.clone();
        self.editor = TextBuffer::from_text(&self.lines[range].join("\n"));
        self.editor.set_cursor(Position {
            line: line - self.editor_lines.start,
            column: floor_char_boundary(&self.lines[line], pos.column),
        });
    }

    pub(super) fn nav_target(&self, nav: Nav) -> Option<Position> {
        let Range { start, end } = self.segments[self.active].lines;
        let column = self.editor.cursor().column;
        match nav {
            Nav::Up if start > 0 => Some(Position {
                line: start - 1,
                column,
            }),
            Nav::Down if end < self.lines.len() => Some(Position { line: end, column }),
            Nav::Left if start > 0 => Some(Position {
                line: start - 1,
                column: self.lines[start - 1].len(),
            }),
            Nav::Right if end < self.lines.len() => Some(Position {
                line: end,
                column: 0,
            }),
            _ => None,
        }
    }

    pub(super) fn extend_to(&mut self, head: Position) {
        let anchor = self.selection_anchor();
        self.show_selection(anchor, head);
    }

    /// Where `motion` lands, in document coordinates, stepping out of the editor if needed.
    pub(super) fn motion_target(&self, motion: Motion) -> Position {
        let cur = self.cursor();
        let last = self.lines.len() - 1;
        match motion {
            Motion::Up => self.place(cur.line.saturating_sub(1), cur.column),
            Motion::Down => self.place((cur.line + 1).min(last), cur.column),
            Motion::Left | Motion::WordLeft | Motion::Home => {
                if cur.line == 0 {
                    self.place(0, 0)
                } else {
                    self.place(cur.line - 1, self.lines[cur.line - 1].len())
                }
            }
            Motion::Right | Motion::WordRight | Motion::End => {
                if cur.line >= last {
                    self.place(last, self.lines[last].len())
                } else {
                    self.place(cur.line + 1, 0)
                }
            }
            Motion::PageUp | Motion::DocumentStart => self.place(0, 0),
            Motion::PageDown | Motion::DocumentEnd => self.place(last, self.lines[last].len()),
        }
    }

    fn place(&self, line: usize, column: usize) -> Position {
        Position {
            line,
            column: floor_char_boundary(&self.lines[line], column),
        }
    }

    pub(super) fn selection_anchor(&self) -> Position {
        let sel = self.editor.selection();
        let local = sel.anchor;
        Position {
            line: self.editor_lines.start + local.line,
            column: local.column,
        }
    }

    /// Show `anchor..=head` as one raw editor selection, covering whole segments.
    pub(super) fn show_selection(&mut self, anchor: Position, head: Position) {
        let anchor = self.clamp_pos(anchor);
        let head = self.clamp_pos(head);
        if anchor == head {
            self.move_cursor_to(head);
            return;
        }
        let range = self.covered_lines(anchor, head);
        if self.editor_lines != range {
            self.editor = TextBuffer::from_text(&self.lines[range.clone()].join("\n"));
            self.editor_lines = range.clone();
        }
        self.editor.set_selection(
            self.to_local(range.start, anchor),
            self.to_local(range.start, head),
        );
        let head_line = self.editor_lines.start + self.editor.cursor().line;
        self.active = self.segment_at(head_line.min(self.lines.len() - 1));
    }

    fn covered_lines(&self, anchor: Position, head: Position) -> Range<usize> {
        let lo = anchor.line.min(head.line);
        let hi = anchor.line.max(head.line);
        let start = self.segments[self.segment_at(lo)].lines.start;
        let end = self.segments[self.segment_at(hi)].lines.end;
        start..end
    }

    fn to_local(&self, start: usize, pos: Position) -> Position {
        let pos = self.place(pos.line, pos.column);
        Position {
            line: pos.line - start,
            column: pos.column,
        }
    }

    pub(super) fn spans_extra(&self) -> bool {
        self.editor_lines != self.segments[self.active].lines
    }

    fn clamp_pos(&self, pos: Position) -> Position {
        self.place(pos.line.min(self.lines.len() - 1), pos.column)
    }

    /// Drop back to the caret's segment once a cross-segment selection is gone.
    pub(super) fn after_cursor_change(&mut self) -> bool {
        if self.dragging || self.editor.has_selection() {
            return false;
        }
        let line = self.cursor().line.min(self.lines.len() - 1);
        let seg = self.segments[self.segment_at(line)].lines.clone();
        if seg == self.editor_lines {
            return false;
        }
        self.move_cursor_to(self.cursor());
        true
    }

    /// Best-effort mapping from a click on rendered Markdown to a source position.
    pub(super) fn click_position(&self, index: usize) -> Position {
        let seg = &self.segments[index];
        let start = seg.lines.start;
        let Some((x, y)) = self.hover_on(index) else {
            return end_of_line(&self.lines, start);
        };
        if let Some(pos) = blank_click(seg) {
            return pos;
        }
        if let Some(pos) = markdown_click(seg, &self.lines[start], x) {
            return pos;
        }
        let line = block_line(seg, y);
        end_of_line(&self.lines, line)
    }

    fn hover_on(&self, index: usize) -> Option<(f32, f32)> {
        self.hover
            .filter(|(hit, _)| *hit == index)
            .map(|(_, point)| point)
    }

    pub(super) fn point_in_editor(&self, (x, y): (f32, f32)) -> Position {
        let last_local = self.editor_lines.len().saturating_sub(1);
        let local = ((y / LINE_HEIGHT).max(0.0) as usize).min(last_local);
        let line = (self.editor_lines.start + local).min(self.lines.len() - 1);
        let column = estimate_raw_column(&self.lines[line], x);
        Position { line, column }
    }
}

fn take_parsed(segments: &mut Vec<Segment>) -> HashMap<String, Vec<markdown::Block>> {
    segments
        .drain(..)
        .map(|seg| (seg.source, seg.blocks))
        .collect()
}

fn make_segment(
    lines: &[String],
    range: Range<usize>,
    kind: Kind,
    cache: &mut HashMap<String, Vec<markdown::Block>>,
) -> Segment {
    let first = &lines[range.start];
    let indent = indent_columns(first);
    let source = segment_source(lines, &range, kind);
    let blocks = cached_blocks(kind, &source, cache);
    Segment {
        lines: range,
        kind,
        indent: if kind == Kind::Markdown { indent } else { 0 },
        source,
        blocks,
    }
}

fn indent_columns(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn segment_source(lines: &[String], range: &Range<usize>, kind: Kind) -> String {
    if kind == Kind::Markdown {
        return lines[range.start].trim_start().to_owned();
    }
    lines[range.clone()].join("\n")
}

/// Source handed to the Markdown parser. Wikilinks become real links so the
/// rendered line can be clicked; the editor still shows the raw `[[note]]`.
fn parsed_source(kind: Kind, source: &str) -> String {
    if kind == Kind::Fence || kind == Kind::FrontMatter {
        return source.to_owned();
    }
    crate::links::rewrite_wikilinks(source)
}

fn cached_blocks(
    kind: Kind,
    source: &str,
    cache: &mut HashMap<String, Vec<markdown::Block>>,
) -> Vec<markdown::Block> {
    if kind == Kind::Blank || kind == Kind::FrontMatter {
        return Vec::new();
    }
    if let Some(blocks) = cache.remove(source) {
        return blocks;
    }
    markdown::parse(&parsed_source(kind, source))
}

fn end_of_line(lines: &[String], line: usize) -> Position {
    Position {
        line,
        column: lines[line].len(),
    }
}

fn blank_click(seg: &Segment) -> Option<Position> {
    if seg.kind != Kind::Blank {
        return None;
    }
    Some(Position {
        line: seg.lines.start,
        column: 0,
    })
}

fn markdown_click(seg: &Segment, line: &str, x: f32) -> Option<Position> {
    if seg.kind != Kind::Markdown {
        return None;
    }
    let adjusted_x = x - seg.indent as f32 * TEXT_SIZE * 0.5;
    Some(Position {
        line: seg.lines.start,
        column: estimate_column(line, adjusted_x),
    })
}

fn block_line(seg: &Segment, y: f32) -> usize {
    let start = seg.lines.start;
    let end = seg.lines.end;
    let line = match seg.kind {
        Kind::Fence => fence_line(start, end, y),
        Kind::Table => table_line(start, y),
        Kind::FrontMatter => front_matter_line(start, y),
        _ => start,
    };
    line.min(end - 1)
}

fn fence_line(start: usize, end: usize, y: f32) -> usize {
    let row_h = TEXT_SIZE * 0.875 * 1.45;
    let row = ((y - 14.0).max(0.0) / row_h) as usize;
    (start + 1 + row).min(end.saturating_sub(2).max(start))
}

fn table_line(start: usize, y: f32) -> usize {
    let row = (y.max(0.0) / (LINE_HEIGHT + 12.0)) as usize;
    if row == 0 { start } else { start + 1 + row }
}

fn front_matter_line(start: usize, y: f32) -> usize {
    start + (y.max(0.0) / (TEXT_SIZE * 0.8 * 1.4)) as usize
}
