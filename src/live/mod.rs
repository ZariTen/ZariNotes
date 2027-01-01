//! Live preview.
//!
//! The document is split into *segments*: usually one line each, except for
//! multi-line constructs (fenced code blocks, tables, front matter). Every
//! segment is rendered natively in GPUI as Markdown, except the one holding
//! the cursor, which is shown as raw, syntax-highlighted Markdown inside a
//! [`crate::editor::MarkdownEditor`].
//!
//! The full document lives in `lines`; the editor only holds the active
//! segment and is written back into `lines` after every edit. Keys that would
//! leave the segment (arrows at its edges, Backspace at its start, …) are
//! intercepted and move the cursor into the neighbouring segment.
//!
//! A selection is different: shift-arrows, drag, shift-click and select-all
//! expand the editor across every spanned segment (shown as raw source) so
//! the selection can be copied. It shrinks back to one segment when the
//! selection collapses.

mod edit;
mod split;
pub mod view;

#[cfg(test)]
mod tests;

use std::ops::Range;

use crate::editor::buffer::{Motion, Position, Selection, TextBuffer, split_lines};
use crate::markdown;

pub use view::{LiveEvent, LiveView};

pub const TEXT_SIZE: f32 = markdown::TEXT_SIZE;
pub const LINE_HEIGHT: f32 = TEXT_SIZE * 1.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Blank,
    Markdown,
    Fence,
    Table,
    FrontMatter,
}

pub(super) struct Segment {
    pub lines: Range<usize>,
    pub kind: Kind,
    /// Leading whitespace of the (first) line, in columns.
    pub indent: usize,
    /// Source handed to the Markdown parser (also the parse-cache key).
    pub source: String,
    pub blocks: Vec<markdown::Block>,
}

/// A corner drag that has not been written into the note yet.
#[derive(Debug, Clone)]
pub(super) struct Resize {
    pub line: usize,
    pub url: String,
    pub start_x: f32,
    pub start_width: f32,
    pub width: f32,
}

/// Pure-Rust live preview document and cursor/selection model, cleanly testable
/// without requiring a windowing system.
pub struct LiveState {
    pub(super) lines: Vec<String>,
    pub(super) segments: Vec<Segment>,
    pub(super) active: usize,
    /// Document lines currently loaded in `editor`. One segment, unless a
    /// selection spans several.
    pub(super) editor_lines: Range<usize>,
    pub(super) editor: TextBuffer,
    pub(super) hover: Option<(usize, (f32, f32))>,
    pub(super) dragging: bool,
    pub(super) resize: Option<Resize>,
}

impl LiveState {
    pub fn new(text: &str, cursor: Position) -> Self {
        let mut lines = split_lines(text);
        if lines.is_empty() {
            lines.push(String::new());
        }
        let mut state = Self {
            lines,
            segments: Vec::new(),
            active: 0,
            editor_lines: 0..0,
            editor: TextBuffer::new(),
            hover: None,
            dragging: false,
            resize: None,
        };
        state.rebuild();
        state.move_cursor_to(cursor);
        state
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Cursor position in document coordinates.
    pub fn cursor(&self) -> Position {
        let caret = self.editor.cursor();
        Position {
            line: self.editor_lines.start + caret.line,
            column: caret.column,
        }
    }

    pub fn has_selection(&self) -> bool {
        self.editor.has_selection()
    }

    pub fn selected_text(&self) -> Option<String> {
        self.editor.selected_text()
    }

    pub fn is_resizing(&self) -> bool {
        self.resize.is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn editor_lines(&self) -> Range<usize> {
        self.editor_lines.clone()
    }

    pub fn editor_text(&self) -> String {
        self.editor.text()
    }

    pub fn editor_selection(&self) -> Selection {
        self.editor.selection()
    }

    /// Whether line `editor_lines.start` starts inside a fenced code block.
    pub fn editor_initial_fenced(&self) -> bool {
        let mut in_fence = false;
        for line in self.lines.iter().take(self.editor_lines.start) {
            if crate::highlight::is_fence(line) {
                in_fence = !in_fence;
            }
        }
        in_fence
    }

    /// Replace the editor buffer with updated lines/selection from GPUI's
    /// [`crate::editor::MarkdownEditor`] and re-segment the document.
    ///
    /// Returns `true` if `editor_lines` changed and the GPUI editor needs its
    /// buffer reloaded.
    pub fn sync_from_editor(&mut self, edited_lines: Vec<String>, local_sel: Selection) -> bool {
        let old = self.editor_lines.clone();
        let doc_cursor = Position {
            line: old.start + local_sel.head.line,
            column: local_sel.head.column,
        };
        let new_len = edited_lines.len();
        self.lines.splice(old.clone(), edited_lines);
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.rebuild();

        let clamped_line = doc_cursor.line.min(self.lines.len() - 1);
        let idx = self.segment_at(clamped_line);
        let range = self.segments[idx].lines.clone();

        if range.start == old.start && range.len() == new_len {
            self.active = idx;
            self.editor_lines = range.clone();
            self.editor = TextBuffer::from_text(&self.lines[range].join("\n"));
            self.editor.set_selection(local_sel.anchor, local_sel.head);
            false
        } else {
            self.move_cursor_to(doc_cursor);
            true
        }
    }

    /// Sync selection/caret from GPUI's editor without changing document text.
    ///
    /// Returns `true` if a cross-segment selection collapsed and the editor
    /// shrank back to one segment.
    pub fn sync_selection_from_editor(&mut self, local_sel: Selection) -> bool {
        self.editor.set_selection(local_sel.anchor, local_sel.head);
        self.after_cursor_change()
    }

    pub fn merge_up(&mut self) -> bool {
        let line = self.segments[self.active].lines.start;
        self.join_with_previous(line)
    }

    pub fn merge_down(&mut self) -> bool {
        let line = self.segments[self.active].lines.end;
        self.join_with_previous(line)
    }

    fn join_with_previous(&mut self, line: usize) -> bool {
        if line == 0 || line >= self.lines.len() {
            return false;
        }
        let column = self.lines[line - 1].len();
        let removed = self.lines.remove(line);
        self.lines[line - 1].push_str(&removed);
        self.rebuild();
        self.move_cursor_to(Position {
            line: line - 1,
            column,
        });
        true
    }

    pub fn activate(&mut self, index: usize, local_pos: Option<(f32, f32)>, shift: bool) {
        if let Some(pt) = local_pos {
            self.hover = Some((index, pt));
        }
        let pos = self.click_position(index);
        self.dragging = true;
        if shift {
            self.extend_to(pos);
        } else {
            self.move_cursor_to(pos);
        }
    }

    pub fn hover_segment(&mut self, index: usize, local_pos: (f32, f32)) -> bool {
        self.hover = Some((index, local_pos));
        if !self.dragging {
            return false;
        }
        let pos = self.click_position(index);
        self.extend_to(pos);
        true
    }

    pub fn toggle_task(&mut self, line: usize) -> bool {
        let Some(text) = self.lines.get_mut(line) else {
            return false;
        };
        let before = text.clone();
        flip_task_box(text);
        if *text == before {
            return false;
        }
        let cursor = self.cursor();
        self.rebuild();
        self.active = self.segment_at(cursor.line.min(self.lines.len() - 1));
        if self.editor_lines.contains(&line) {
            self.move_cursor_to(cursor);
        }
        true
    }

    pub fn start_resize(&mut self, line: usize, url: String, width: f32, x: f32) {
        self.resize = Some(Resize {
            line,
            url,
            start_x: x,
            start_width: width,
            width,
        });
    }

    pub fn resize_to(&mut self, x: f32) -> bool {
        let Some(resize) = &mut self.resize else {
            return false;
        };
        let next = (resize.start_width + (x - resize.start_x)).clamp(
            crate::images::MIN_IMAGE_WIDTH,
            crate::images::MAX_IMAGE_WIDTH,
        );
        if (next - resize.width).abs() < 0.25 {
            return false;
        }
        resize.width = next;
        true
    }

    /// Finish either an image resize drag (returning `Ok(changed)`) or a
    /// cross-segment text selection drag (returning `Err(shrank)`).
    pub fn drag_end(&mut self) -> DragEndOutcome {
        if let Some(resize) = self.resize.take() {
            let changed = self.commit_resize(&resize);
            return DragEndOutcome::Resize { changed };
        }
        let was_dragging = self.dragging;
        self.dragging = false;
        if !was_dragging {
            return DragEndOutcome::None;
        }
        let shrank = self.after_cursor_change();
        DragEndOutcome::Selection { shrank }
    }

    pub fn on_editor_drag(&mut self, rel: (f32, f32)) -> bool {
        if !self.dragging || !self.spans_extra() {
            return false;
        }
        let pos = self.point_in_editor(rel);
        self.extend_to(pos);
        true
    }

    pub fn extend_shift_click_local(&mut self, local_pos: Position) {
        let anchor = self.selection_anchor();
        let head = Position {
            line: self.editor_lines.start + local_pos.line,
            column: local_pos.column,
        };
        self.show_selection(anchor, head);
    }

    /// Write the dragged width into the image link. Does not move the cursor.
    fn commit_resize(&mut self, resize: &Resize) -> bool {
        let width = resize.width.round() as u32;
        if (width as f32 - resize.start_width.round()).abs() < 0.5 {
            return false;
        }
        let Some(index) = self
            .segments
            .iter()
            .position(|seg| seg.lines.start == resize.line)
        else {
            return false;
        };
        let range = self.segments[index].lines.clone();
        let mut changed = false;
        for i in range {
            let Some(line) = self.lines.get(i) else {
                continue;
            };
            let Some(next) = crate::images::set_image_width(line, &resize.url, width) else {
                continue;
            };
            if next != *line {
                self.lines[i] = next;
                changed = true;
            }
        }
        if changed {
            self.rebuild();
        }
        changed
    }

    pub fn select_all(&mut self) {
        let last = self.lines.len() - 1;
        self.show_selection(
            Position::ZERO,
            Position::new(last, self.lines[last].len()),
        );
    }

    pub fn extend_by(&mut self, motion: Motion) {
        let anchor = self.selection_anchor();
        let head = self.motion_target(motion);
        self.show_selection(anchor, head);
    }

    pub fn navigate(&mut self, nav: Nav) -> bool {
        let Some(target) = self.nav_target(nav) else {
            return false;
        };
        self.move_cursor_to(target);
        true
    }

    pub fn reveal_match(&mut self, pos: Position) {
        self.move_cursor_to(pos);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragEndOutcome {
    None,
    Resize { changed: bool },
    Selection { shrank: bool },
}

fn flip_task_box(line: &mut String) {
    if let Some(at) = line.find("[ ]") {
        line.replace_range(at..at + 3, "[x]");
    } else if let Some(at) = line.find("[x]").or_else(|| line.find("[X]")) {
        line.replace_range(at..at + 3, "[ ]");
    }
}
