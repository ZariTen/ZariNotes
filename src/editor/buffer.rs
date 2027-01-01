//! Pure-Rust multi-line UTF-8 text buffer with grapheme-aware cursor motion,
//! selections, list continuation, and UTF-16 IME coordinate mapping.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::highlight;

/// Cursor location in line / UTF-8 byte-column coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub const ZERO: Self = Self { line: 0, column: 0 };

    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

/// Active cursor and optional selection range.
///
/// When `anchor == head`, the selection is empty (caret only).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Position,
    pub head: Position,
}

impl Selection {
    pub const fn caret(pos: Position) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn ordered(&self) -> (Position, Position) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    Home,
    End,
    DocumentStart,
    DocumentEnd,
    PageUp,
    PageDown,
}

/// Split text into lines, normalizing `\r\n`, `\n`, and standalone `\r` line endings.
pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            lines.push(text[start..i].to_owned());
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
            start = i;
        } else if bytes[i] == b'\n' {
            lines.push(text[start..i].to_owned());
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }
    lines.push(text[start..].to_owned());
    lines
}

/// Snap `index` down to a valid UTF-8 character boundary within `s`.
pub fn floor_char_boundary(s: &str, index: usize) -> usize {
    let mut i = index.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Multi-line text buffer backing both single-line inputs and Markdown editors.
#[derive(Debug, Clone)]
pub struct TextBuffer {
    lines: Vec<String>,
    selection: Selection,
    /// Remembered byte column across consecutive vertical Up/Down motions.
    preferred_col: Option<usize>,
    /// Active IME composition range in document-global UTF-8 byte offsets.
    pub marked_range: Option<Range<usize>>,
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextBuffer {
    pub fn new() -> Self {
        Self {
            lines: vec![String::new()],
            selection: Selection::caret(Position::ZERO),
            preferred_col: None,
            marked_range: None,
        }
    }

    pub fn from_text(text: &str) -> Self {
        let mut lines = split_lines(text);
        if lines.is_empty() {
            lines.push(String::new());
        }
        Self {
            lines,
            selection: Selection::caret(Position::ZERO),
            preferred_col: None,
            marked_range: None,
        }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn line(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(String::as_str)
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].is_empty()
    }

    pub fn byte_len(&self) -> usize {
        self.lines.iter().map(String::len).sum::<usize>() + self.lines.len().saturating_sub(1)
    }

    pub fn cursor(&self) -> Position {
        self.selection.head
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn has_selection(&self) -> bool {
        !self.selection.is_empty()
    }

    pub fn selected_text(&self) -> Option<String> {
        if self.selection.is_empty() {
            return None;
        }
        let (start, end) = self.selection.ordered();
        Some(self.slice(start, end))
    }

    pub fn slice(&self, start: Position, end: Position) -> String {
        let start = self.clamp_position(start);
        let end = self.clamp_position(end);
        if start >= end {
            return String::new();
        }
        if start.line == end.line {
            return self.lines[start.line][start.column..end.column].to_owned();
        }
        let mut out = String::new();
        out.push_str(&self.lines[start.line][start.column..]);
        for line in (start.line + 1)..end.line {
            out.push('\n');
            out.push_str(&self.lines[line]);
        }
        out.push('\n');
        out.push_str(&self.lines[end.line][..end.column]);
        out
    }

    pub fn clamp_position(&self, pos: Position) -> Position {
        let line = pos.line.min(self.lines.len() - 1);
        let column = floor_char_boundary(&self.lines[line], pos.column);
        Position { line, column }
    }

    pub fn set_cursor(&mut self, pos: Position) {
        let pos = self.clamp_position(pos);
        self.selection = Selection::caret(pos);
        self.preferred_col = None;
    }

    pub fn set_selection(&mut self, anchor: Position, head: Position) {
        self.selection = Selection {
            anchor: self.clamp_position(anchor),
            head: self.clamp_position(head),
        };
        self.preferred_col = None;
    }

    pub fn select_all(&mut self) {
        let last = self.lines.len() - 1;
        self.selection = Selection {
            anchor: Position::ZERO,
            head: Position::new(last, self.lines[last].len()),
        };
        self.preferred_col = None;
    }

    pub fn select_word_at(&mut self, pos: Position) {
        let pos = self.clamp_position(pos);
        let line = &self.lines[pos.line];
        if line.is_empty() {
            self.set_cursor(pos);
            return;
        }
        let mut start = 0;
        let mut end = line.len();
        for (idx, word) in line.split_word_bound_indices() {
            let w_end = idx + word.len();
            if pos.column >= idx && pos.column <= w_end {
                start = idx;
                end = w_end;
                if pos.column < w_end {
                    break;
                }
            }
        }
        self.set_selection(
            Position::new(pos.line, start),
            Position::new(pos.line, end),
        );
    }

    pub fn select_line(&mut self, line: usize) {
        let line = line.min(self.lines.len() - 1);
        let end = if line + 1 < self.lines.len() {
            Position::new(line + 1, 0)
        } else {
            Position::new(line, self.lines[line].len())
        };
        self.set_selection(Position::new(line, 0), end);
    }

    /// Document-global UTF-8 byte offset for `pos`.
    pub fn offset_for_position(&self, pos: Position) -> usize {
        let pos = self.clamp_position(pos);
        let mut offset = 0;
        for i in 0..pos.line {
            offset += self.lines[i].len() + 1;
        }
        offset + pos.column
    }

    /// Line/column for a document-global UTF-8 byte offset.
    pub fn position_for_offset(&self, offset: usize) -> Position {
        let mut rem = offset;
        for (i, line) in self.lines.iter().enumerate() {
            if rem <= line.len() {
                return Position::new(i, floor_char_boundary(line, rem));
            }
            rem = rem.saturating_sub(line.len() + 1);
        }
        let last = self.lines.len() - 1;
        Position::new(last, self.lines[last].len())
    }

    pub fn selected_byte_range(&self) -> Range<usize> {
        let (start, end) = self.selection.ordered();
        self.offset_for_position(start)..self.offset_for_position(end)
    }

    pub fn selection_reversed(&self) -> bool {
        self.selection.head < self.selection.anchor
    }

    pub fn utf16_len(&self) -> usize {
        let line_units: usize = self
            .lines
            .iter()
            .map(|l| l.encode_utf16().count())
            .sum();
        line_units + self.lines.len().saturating_sub(1)
    }

    pub fn offset_to_utf16(&self, byte_offset: usize) -> usize {
        let mut utf16 = 0;
        let mut rem = byte_offset;
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                if rem == 0 {
                    break;
                }
                rem -= 1;
                utf16 += 1;
            }
            if rem <= line.len() {
                let clamped = floor_char_boundary(line, rem);
                utf16 += line[..clamped].encode_utf16().count();
                return utf16;
            }
            utf16 += line.encode_utf16().count();
            rem -= line.len();
        }
        utf16
    }

    pub fn offset_from_utf16(&self, utf16_offset: usize) -> usize {
        let mut bytes = 0;
        let mut rem = utf16_offset;
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                if rem == 0 {
                    return bytes;
                }
                rem -= 1;
                bytes += 1;
            }
            for ch in line.chars() {
                let u16_len = ch.len_utf16();
                if rem < u16_len {
                    return bytes;
                }
                rem -= u16_len;
                bytes += ch.len_utf8();
            }
        }
        bytes
    }

    pub fn move_cursor(&mut self, motion: Motion, select: bool) -> bool {
        let before = self.selection;

        // Non-selecting Left/Right with an active selection collapses to its edge.
        if !select && !self.selection.is_empty() {
            let (start, end) = self.selection.ordered();
            match motion {
                Motion::Left => {
                    self.set_cursor(start);
                    return self.selection != before;
                }
                Motion::Right => {
                    self.set_cursor(end);
                    return self.selection != before;
                }
                _ => {}
            }
        }

        let vertical = matches!(
            motion,
            Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown
        );
        let preferred = if vertical {
            *self.preferred_col.get_or_insert(self.selection.head.column)
        } else {
            self.preferred_col = None;
            self.selection.head.column
        };

        let target = self.motion_target(motion, preferred);
        if select {
            self.selection.head = target;
        } else {
            self.selection = Selection::caret(target);
        }
        self.selection != before
    }

    fn motion_target(&self, motion: Motion, preferred_col: usize) -> Position {
        let cur = self.selection.head;
        let last = self.lines.len() - 1;
        match motion {
            Motion::Left => self.prev_grapheme(cur),
            Motion::Right => self.next_grapheme(cur),
            Motion::WordLeft => self.prev_word(cur),
            Motion::WordRight => self.next_word(cur),
            Motion::Up => {
                if cur.line == 0 {
                    Position::ZERO
                } else {
                    self.clamp_position(Position::new(cur.line - 1, preferred_col))
                }
            }
            Motion::Down => {
                if cur.line >= last {
                    Position::new(last, self.lines[last].len())
                } else {
                    self.clamp_position(Position::new(cur.line + 1, preferred_col))
                }
            }
            Motion::Home => Position::new(cur.line, 0),
            Motion::End => Position::new(cur.line, self.lines[cur.line].len()),
            Motion::DocumentStart => Position::ZERO,
            Motion::DocumentEnd => Position::new(last, self.lines[last].len()),
            Motion::PageUp => {
                let target_line = cur.line.saturating_sub(20);
                self.clamp_position(Position::new(target_line, preferred_col))
            }
            Motion::PageDown => {
                let target_line = (cur.line + 20).min(last);
                self.clamp_position(Position::new(target_line, preferred_col))
            }
        }
    }

    fn prev_grapheme(&self, pos: Position) -> Position {
        let line = &self.lines[pos.line];
        if pos.column == 0 {
            if pos.line == 0 {
                return Position::ZERO;
            }
            let prev = pos.line - 1;
            return Position::new(prev, self.lines[prev].len());
        }
        let col = line
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < pos.column).then_some(idx))
            .unwrap_or(0);
        Position::new(pos.line, col)
    }

    fn next_grapheme(&self, pos: Position) -> Position {
        let line = &self.lines[pos.line];
        if pos.column >= line.len() {
            if pos.line + 1 >= self.lines.len() {
                return Position::new(pos.line, line.len());
            }
            return Position::new(pos.line + 1, 0);
        }
        let col = line
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > pos.column).then_some(idx))
            .unwrap_or(line.len());
        Position::new(pos.line, col)
    }

    fn prev_word(&self, pos: Position) -> Position {
        if pos.column == 0 {
            if pos.line == 0 {
                return Position::ZERO;
            }
            let prev = pos.line - 1;
            return Position::new(prev, self.lines[prev].len());
        }
        let before = &self.lines[pos.line][..pos.column];
        // Skip trailing whitespace, then walk back through the word or punctuation run.
        let mut chars: Vec<(usize, char)> = before.char_indices().collect();
        while let Some(&(_, ch)) = chars.last() {
            if ch.is_whitespace() {
                chars.pop();
            } else {
                break;
            }
        }
        if let Some(&(_, last_ch)) = chars.last() {
            let word_char = is_word_char(last_ch);
            while let Some(&(_, ch)) = chars.last() {
                if !ch.is_whitespace() && is_word_char(ch) == word_char {
                    chars.pop();
                } else {
                    break;
                }
            }
        }
        let col = chars
            .last()
            .map(|&(idx, ch)| idx + ch.len_utf8())
            .unwrap_or(0);
        Position::new(pos.line, col)
    }

    fn next_word(&self, pos: Position) -> Position {
        let line = &self.lines[pos.line];
        if pos.column >= line.len() {
            if pos.line + 1 >= self.lines.len() {
                return Position::new(pos.line, line.len());
            }
            return Position::new(pos.line + 1, 0);
        }
        let after = &line[pos.column..];
        let mut iter = after.char_indices().peekable();
        if let Some(&(_, first)) = iter.peek() {
            if first.is_whitespace() {
                while let Some(&(_, ch)) = iter.peek() {
                    if ch.is_whitespace() {
                        iter.next();
                    } else {
                        break;
                    }
                }
            } else {
                let word_char = is_word_char(first);
                while let Some(&(_, ch)) = iter.peek() {
                    if !ch.is_whitespace() && is_word_char(ch) == word_char {
                        iter.next();
                    } else {
                        break;
                    }
                }
            }
        }
        let rel = iter.peek().map(|&(idx, _)| idx).unwrap_or(after.len());
        Position::new(pos.line, pos.column + rel)
    }

    /// Replace the active selection (or insert at caret) with `text`.
    pub fn insert_text(&mut self, text: &str) -> bool {
        let (start, end) = self.selection.ordered();
        if start == end && text.is_empty() {
            return false;
        }
        self.replace_positions(start, end, text);
        true
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        let mut buf = [0u8; 4];
        self.insert_text(ch.encode_utf8(&mut buf))
    }

    pub fn insert_newline(&mut self) -> bool {
        self.insert_text("\n")
    }

    /// Enter in Markdown: continue a list item (or clear an empty list marker)
    /// when the caret is at the end of a line with no selection.
    pub fn insert_newline_smart(&mut self) -> bool {
        if self.selection.is_empty() {
            let pos = self.selection.head;
            let line = &self.lines[pos.line];
            if pos.column == line.len()
                && let Some(action) = list_continuation(line)
            {
                match action {
                    ListAction::ClearMarker => {
                        self.lines[pos.line].clear();
                        self.set_cursor(Position::new(pos.line, 0));
                        return true;
                    }
                    ListAction::Continue(prefix) => {
                        let snippet = format!("\n{prefix}");
                        return self.insert_text(&snippet);
                    }
                }
            }
        }
        self.insert_newline()
    }

    pub fn insert_tab(&mut self) -> bool {
        self.insert_text("    ")
    }

    pub fn backspace(&mut self) -> bool {
        if !self.selection.is_empty() {
            let (start, end) = self.selection.ordered();
            self.replace_positions(start, end, "");
            return true;
        }
        let head = self.selection.head;
        let prev = self.prev_grapheme(head);
        if prev == head {
            return false;
        }
        self.replace_positions(prev, head, "");
        true
    }

    pub fn delete(&mut self) -> bool {
        if !self.selection.is_empty() {
            let (start, end) = self.selection.ordered();
            self.replace_positions(start, end, "");
            return true;
        }
        let head = self.selection.head;
        let next = self.next_grapheme(head);
        if next == head {
            return false;
        }
        self.replace_positions(head, next, "");
        true
    }

    pub fn backspace_word(&mut self) -> bool {
        if !self.selection.is_empty() {
            return self.backspace();
        }
        let head = self.selection.head;
        let prev = self.prev_word(head);
        if prev == head {
            return false;
        }
        self.replace_positions(prev, head, "");
        true
    }

    pub fn delete_word(&mut self) -> bool {
        if !self.selection.is_empty() {
            return self.delete();
        }
        let head = self.selection.head;
        let next = self.next_word(head);
        if next == head {
            return false;
        }
        self.replace_positions(head, next, "");
        true
    }

    /// Replace a document-global UTF-8 byte range, moving the caret to the end
    /// of `new_text`. Used by GPUI's `EntityInputHandler`.
    pub fn replace_byte_range(&mut self, range: Range<usize>, new_text: &str) {
        let start = self.position_for_offset(range.start);
        let end = self.position_for_offset(range.end);
        self.replace_positions(start, end, new_text);
    }

    fn replace_positions(&mut self, start: Position, end: Position, text: &str) {
        let start = self.clamp_position(start);
        let end = self.clamp_position(end);
        let prefix = self.lines[start.line][..start.column].to_owned();
        let suffix = self.lines[end.line][end.column..].to_owned();

        let inserted = split_lines(text);
        let new_head = if inserted.len() == 1 {
            let mut merged = prefix;
            merged.push_str(&inserted[0]);
            let col = merged.len();
            merged.push_str(&suffix);
            self.lines.splice(start.line..=end.line, [merged]);
            Position::new(start.line, col)
        } else {
            let mut replacement = Vec::with_capacity(inserted.len());
            let mut first = prefix;
            first.push_str(&inserted[0]);
            replacement.push(first);
            for mid in &inserted[1..inserted.len() - 1] {
                replacement.push(mid.clone());
            }
            let last_inserted = inserted.last().unwrap();
            let col = last_inserted.len();
            let mut last = last_inserted.clone();
            last.push_str(&suffix);
            replacement.push(last);
            let new_line = start.line + replacement.len() - 1;
            self.lines.splice(start.line..=end.line, replacement);
            Position::new(new_line, col)
        };

        self.selection = Selection::caret(new_head);
        self.preferred_col = None;
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListAction {
    ClearMarker,
    Continue(String),
}

/// Compute smart Enter behavior on a Markdown list line.
pub fn list_continuation(line: &str) -> Option<ListAction> {
    let indent_len = line.len() - line.trim_start().len();
    let rest = &line[indent_len..];
    let marker_len = highlight::list_marker(rest)?;
    let mut marker = rest[..marker_len].to_owned();
    let mut body = &rest[marker_len..];
    if let Some(task) = highlight::task_box(body) {
        body = &body[task..];
        marker.push_str("[ ] ");
    }
    if body.trim().is_empty() {
        return Some(ListAction::ClearMarker);
    }
    let next_marker = next_ordered_marker(&marker);
    Some(ListAction::Continue(format!(
        "{}{}",
        &line[..indent_len],
        next_marker
    )))
}

fn next_ordered_marker(marker: &str) -> String {
    let digits = marker.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return marker.to_owned();
    }
    let Ok(n) = marker[..digits].parse::<u64>() else {
        return marker.to_owned();
    };
    format!("{}{}", n + 1, &marker[digits..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_lines_normalizes_crlf_lf_and_cr() {
        assert_eq!(
            split_lines("prefix\r🍵 target\r\nlast target"),
            ["prefix", "🍵 target", "last target"]
        );
        assert_eq!(split_lines(""), [""]);
        assert_eq!(split_lines("a\n"), ["a", ""]);
    }

    #[test]
    fn editing_inserts_merges_and_deletes_across_lines() {
        let mut buf = TextBuffer::from_text("hello");
        buf.set_cursor(Position::new(0, 5));
        buf.insert_newline();
        buf.insert_char('x');
        assert_eq!(buf.text(), "hello\nx");
        assert_eq!(buf.cursor(), Position::new(1, 1));

        buf.move_cursor(Motion::Left, false);
        buf.backspace();
        assert_eq!(buf.text(), "hellox");
        assert_eq!(buf.cursor(), Position::new(0, 5));
    }

    #[test]
    fn utf16_round_trips_emoji_and_multiline() {
        let buf = TextBuffer::from_text("e🙂\n漢Z");
        assert_eq!(buf.utf16_len(), 6);
        let pos_han = Position::new(1, 0);
        let byte_han = buf.offset_for_position(pos_han);
        let u16_han = buf.offset_to_utf16(byte_han);
        assert_eq!(u16_han, 4);
        assert_eq!(buf.offset_from_utf16(u16_han), byte_han);
        assert_eq!(buf.position_for_offset(byte_han), pos_han);
    }

    #[test]
    fn smart_enter_continues_and_terminates_lists() {
        let mut buf = TextBuffer::from_text("  1. first");
        buf.set_cursor(Position::new(0, 10));
        buf.insert_newline_smart();
        assert_eq!(buf.text(), "  1. first\n  2. ");
        assert_eq!(buf.cursor(), Position::new(1, 5));

        buf.insert_newline_smart();
        assert_eq!(buf.text(), "  1. first\n");
        assert_eq!(buf.cursor(), Position::new(1, 0));

        let mut task = TextBuffer::from_text("- [x] done");
        task.set_cursor(Position::new(0, 10));
        task.insert_newline_smart();
        assert_eq!(task.text(), "- [x] done\n- [ ] ");
    }

    #[test]
    fn word_motion_and_selection_work() {
        let mut buf = TextBuffer::from_text("alpha beta gamma");
        buf.move_cursor(Motion::WordRight, true);
        assert_eq!(buf.selected_text().as_deref(), Some("alpha"));
        buf.delete();
        assert_eq!(buf.text(), " beta gamma");
    }
}
