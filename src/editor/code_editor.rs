//! Multi-line, word-wrapping, syntax-highlighted GPUI Markdown editor.
//!
//! Powers both Source mode (full-note scrollable monospace editor with
//! viewport-culled GPU painting) and Live Preview's active segment editor
//! (inline proportional editor that forwards edge navigation and cross-segment
//! selection events to [`crate::live::Live`]).

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    FontStyle, FontWeight, GlobalElementId, InspectorElementId, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollHandle,
    SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine,
    div, fill, point, prelude::*, px, relative, size,
};

use super::buffer::{Motion, Position, Selection, TextBuffer};
use super::{
    Backspace, BackspaceWord, Copy, Cut, Delete, DeleteWord, DocumentEnd, DocumentStart, Down, End,
    Enter, Home, Left, PageDown, PageUp, Right, SelectAll, SelectDocumentEnd, SelectDocumentStart,
    SelectDown, SelectEnd, SelectHome, SelectLeft, SelectPageDown, SelectPageUp, SelectRight,
    SelectUp, SelectWordLeft, SelectWordRight, Tab, Up, WordLeft, WordRight,
};
use crate::highlight;
use crate::history::EditKind;
use crate::system_font;
use crate::theme::{AppTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    /// Full-note monospace editor with vertical scrolling and padding.
    Source,
    /// Inline proportional editor embedded inside Live Preview.
    LiveSegment,
}

/// Edge and cross-segment events raised in [`EditorMode::LiveSegment`].
#[derive(Debug, Clone)]
pub enum EdgeEvent {
    NavUp,
    NavDown,
    NavLeft,
    NavRight,
    MergeUp,
    MergeDown,
    SelectOut(Motion),
    SelectAll,
    ShiftClick(Position),
    DragStart,
    DragMove(Point<Pixels>),
    DragEnd,
}

#[derive(Debug, Clone)]
pub enum EditorEvent {
    /// Document text was edited. Carries the coalescing [`EditKind`].
    Edited(EditKind),
    /// Caret or selection changed without modifying text.
    SelectionChanged,
    /// Live-segment boundary or drag interaction.
    Edge(EdgeEvent),
}

#[derive(Clone)]
struct CachedLine {
    text: String,
    fenced_before: bool,
    find_match: Option<Range<usize>>,
    marked: Option<Range<usize>>,
    wrap_width_bits: u32,
    theme_sig: u64,
    wrapped: Rc<WrappedLine>,
    height: Pixels,
}

pub struct MarkdownEditor {
    focus_handle: FocusHandle,
    mode: EditorMode,
    buffer: TextBuffer,
    placeholder: SharedString,
    /// Active find match in editor-local `(line, byte_range)` coordinates.
    find_match: Option<(usize, Range<usize>)>,
    /// Whether line 0 begins inside a fenced code block (LiveSegment context).
    initial_fenced: bool,
    scroll_handle: ScrollHandle,
    cache: Vec<Option<CachedLine>>,
    line_tops: Vec<Pixels>,
    last_wrap_width: Pixels,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    needs_scroll_to_caret: bool,
}

impl EventEmitter<EditorEvent> for MarkdownEditor {}

impl Focusable for MarkdownEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl MarkdownEditor {
    pub fn new(mode: EditorMode, cx: &mut Context<Self>) -> Self {
        let placeholder = match mode {
            EditorMode::Source => SharedString::new_static("Start writing Markdown…"),
            EditorMode::LiveSegment => SharedString::new_static(""),
        };
        Self {
            focus_handle: cx.focus_handle(),
            mode,
            buffer: TextBuffer::new(),
            placeholder,
            find_match: None,
            initial_fenced: false,
            scroll_handle: ScrollHandle::new(),
            cache: Vec::new(),
            line_tops: Vec::new(),
            last_wrap_width: px(700.0),
            last_bounds: None,
            is_selecting: false,
            needs_scroll_to_caret: false,
        }
    }

    pub fn text(&self) -> String {
        self.buffer.text()
    }

    pub fn lines(&self) -> &[String] {
        self.buffer.lines()
    }

    pub fn cursor(&self) -> Position {
        self.buffer.cursor()
    }

    pub fn selection(&self) -> Selection {
        self.buffer.selection()
    }

    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll_handle
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn set_text_and_cursor(&mut self, text: &str, cursor: Position, cx: &mut Context<Self>) {
        self.buffer = TextBuffer::from_text(text);
        self.buffer.set_cursor(cursor);
        self.cache.clear();
        self.needs_scroll_to_caret = true;
        cx.notify();
    }

    pub fn set_text_and_selection(
        &mut self,
        text: &str,
        anchor: Position,
        head: Position,
        cx: &mut Context<Self>,
    ) {
        self.buffer = TextBuffer::from_text(text);
        self.buffer.set_selection(anchor, head);
        self.cache.clear();
        self.needs_scroll_to_caret = true;
        cx.notify();
    }

    pub fn set_cursor(&mut self, pos: Position, cx: &mut Context<Self>) {
        self.buffer.set_cursor(pos);
        self.needs_scroll_to_caret = true;
        cx.notify();
    }

    pub fn set_find_match(
        &mut self,
        find_match: Option<(usize, Range<usize>)>,
        cx: &mut Context<Self>,
    ) {
        if self.find_match != find_match {
            self.find_match = find_match;
            cx.notify();
        }
    }

    pub fn set_initial_fenced(&mut self, fenced: bool, cx: &mut Context<Self>) {
        if self.initial_fenced != fenced {
            self.initial_fenced = fenced;
            self.cache.clear();
            cx.notify();
        }
    }

    /// Insert arbitrary text (used for paste and image snippets).
    pub fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        self.buffer.marked_range = None;
        if self.buffer.insert_text(text) {
            self.needs_scroll_to_caret = true;
            cx.emit(EditorEvent::Edited(EditKind::Other));
            cx.notify();
            true
        } else {
            false
        }
    }

    /// Caret vertical offset inside the editor element, for Live Preview auto-scroll.
    pub fn caret_y_offset(&self) -> Pixels {
        let pos = self.buffer.cursor();
        let line_h = self.line_height();
        if let Some(Some(cached)) = self.cache.get(pos.line) {
            let top = self.line_tops.get(pos.line).copied().unwrap_or(px(0.0));
            let local_y = cached
                .wrapped
                .position_for_index(pos.column, line_h)
                .map(|p| p.y)
                .unwrap_or(px(0.0));
            return top + local_y;
        }
        line_h * pos.line as f32
    }

    fn font_size(&self) -> Pixels {
        match self.mode {
            EditorMode::Source => px(15.0),
            EditorMode::LiveSegment => px(16.0),
        }
    }

    pub fn line_height(&self) -> Pixels {
        match self.mode {
            EditorMode::Source => px(22.5),
            EditorMode::LiveSegment => px(16.0 * 1.3),
        }
    }

    fn base_font(&self, theme: &AppTheme) -> Font {
        let family = match self.mode {
            EditorMode::Source => theme.mono_font.clone(),
            EditorMode::LiveSegment => theme.note_font.clone(),
        };
        system_font::make_font(family, FontWeight::NORMAL, FontStyle::Normal)
    }

    fn mono_font(&self, theme: &AppTheme) -> Font {
        system_font::make_font(
            theme.mono_font.clone(),
            FontWeight::NORMAL,
            FontStyle::Normal,
        )
    }

    fn at_top(&self) -> bool {
        self.buffer.cursor().line == 0
    }

    fn at_bottom(&self) -> bool {
        self.buffer.cursor().line + 1 >= self.buffer.line_count()
    }

    fn at_start(&self) -> bool {
        !self.buffer.has_selection() && self.at_top() && self.buffer.cursor().column == 0
    }

    fn at_end(&self) -> bool {
        let cur = self.buffer.cursor();
        let line_len = self.buffer.line(cur.line).map_or(0, str::len);
        !self.buffer.has_selection() && self.at_bottom() && cur.column >= line_len
    }

    fn selection_leaves_segment(&self, motion: Motion) -> bool {
        if self.mode != EditorMode::LiveSegment {
            return false;
        }
        let cur = self.buffer.cursor();
        let line_len = self.buffer.line(cur.line).map_or(0, str::len);
        let at_top = cur.line == 0;
        let at_bottom = cur.line + 1 >= self.buffer.line_count();
        match motion {
            Motion::Up => at_top,
            Motion::Down => at_bottom,
            Motion::Left | Motion::WordLeft => at_top && cur.column == 0,
            Motion::Right | Motion::WordRight => at_bottom && cur.column >= line_len,
            Motion::PageUp | Motion::DocumentStart | Motion::PageDown | Motion::DocumentEnd => true,
            Motion::Home | Motion::End => false,
        }
    }

    fn finish_edit(&mut self, kind: EditKind, window: &Window, cx: &mut Context<Self>) {
        self.needs_scroll_to_caret = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(EditorEvent::Edited(kind));
        cx.notify();
    }

    fn finish_move(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.needs_scroll_to_caret = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.emit(EditorEvent::SelectionChanged);
        cx.notify();
    }

    fn handle_motion(
        &mut self,
        motion: Motion,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == EditorMode::LiveSegment {
            if select && self.selection_leaves_segment(motion) {
                cx.emit(EditorEvent::Edge(EdgeEvent::SelectOut(motion)));
                return;
            }
            if !select {
                match motion {
                    Motion::Up if self.at_top() => {
                        cx.emit(EditorEvent::Edge(EdgeEvent::NavUp));
                        return;
                    }
                    Motion::Down if self.at_bottom() => {
                        cx.emit(EditorEvent::Edge(EdgeEvent::NavDown));
                        return;
                    }
                    Motion::Left if self.at_start() => {
                        cx.emit(EditorEvent::Edge(EdgeEvent::NavLeft));
                        return;
                    }
                    Motion::Right if self.at_end() => {
                        cx.emit(EditorEvent::Edge(EdgeEvent::NavRight));
                        return;
                    }
                    _ => {}
                }
            }
        }
        self.buffer.move_cursor(motion, select);
        self.finish_move(window, cx);
    }

    fn on_left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Left, false, window, cx);
    }
    fn on_right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Right, false, window, cx);
    }
    fn on_up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Up, false, window, cx);
    }
    fn on_down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Down, false, window, cx);
    }
    fn on_word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::WordLeft, false, window, cx);
    }
    fn on_word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::WordRight, false, window, cx);
    }
    fn on_home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Home, false, window, cx);
    }
    fn on_end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::End, false, window, cx);
    }
    fn on_doc_start(&mut self, _: &DocumentStart, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::DocumentStart, false, window, cx);
    }
    fn on_doc_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::DocumentEnd, false, window, cx);
    }
    fn on_page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::PageUp, false, window, cx);
    }
    fn on_page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::PageDown, false, window, cx);
    }

    fn on_select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Left, true, window, cx);
    }
    fn on_select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Right, true, window, cx);
    }
    fn on_select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Up, true, window, cx);
    }
    fn on_select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Down, true, window, cx);
    }
    fn on_select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_motion(Motion::WordLeft, true, window, cx);
    }
    fn on_select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_motion(Motion::WordRight, true, window, cx);
    }
    fn on_select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::Home, true, window, cx);
    }
    fn on_select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::End, true, window, cx);
    }
    fn on_select_doc_start(
        &mut self,
        _: &SelectDocumentStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_motion(Motion::DocumentStart, true, window, cx);
    }
    fn on_select_doc_end(
        &mut self,
        _: &SelectDocumentEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_motion(Motion::DocumentEnd, true, window, cx);
    }
    fn on_select_page_up(&mut self, _: &SelectPageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_motion(Motion::PageUp, true, window, cx);
    }
    fn on_select_page_down(
        &mut self,
        _: &SelectPageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_motion(Motion::PageDown, true, window, cx);
    }

    fn on_select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == EditorMode::LiveSegment {
            cx.emit(EditorEvent::Edge(EdgeEvent::SelectAll));
            return;
        }
        self.buffer.select_all();
        self.finish_move(window, cx);
    }

    fn on_backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == EditorMode::LiveSegment && self.at_start() {
            cx.emit(EditorEvent::Edge(EdgeEvent::MergeUp));
            return;
        }
        let kind = if self.buffer.has_selection() {
            EditKind::Other
        } else {
            EditKind::Backspace
        };
        self.buffer.marked_range = None;
        if self.buffer.backspace() {
            self.finish_edit(kind, window, cx);
        }
    }

    fn on_delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == EditorMode::LiveSegment && self.at_end() {
            cx.emit(EditorEvent::Edge(EdgeEvent::MergeDown));
            return;
        }
        let kind = if self.buffer.has_selection() {
            EditKind::Other
        } else {
            EditKind::Delete
        };
        self.buffer.marked_range = None;
        if self.buffer.delete() {
            self.finish_edit(kind, window, cx);
        }
    }

    fn on_backspace_word(
        &mut self,
        _: &BackspaceWord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == EditorMode::LiveSegment && self.at_start() {
            cx.emit(EditorEvent::Edge(EdgeEvent::MergeUp));
            return;
        }
        self.buffer.marked_range = None;
        if self.buffer.backspace_word() {
            self.finish_edit(EditKind::Other, window, cx);
        }
    }

    fn on_delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == EditorMode::LiveSegment && self.at_end() {
            cx.emit(EditorEvent::Edge(EdgeEvent::MergeDown));
            return;
        }
        self.buffer.marked_range = None;
        if self.buffer.delete_word() {
            self.finish_edit(EditKind::Other, window, cx);
        }
    }

    fn on_enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        let changed = match self.mode {
            EditorMode::LiveSegment => self.buffer.insert_newline_smart(),
            EditorMode::Source => self.buffer.insert_newline(),
        };
        if changed {
            self.finish_edit(EditKind::Other, window, cx);
        }
    }

    fn on_tab(&mut self, _: &Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        let kind = if self.buffer.has_selection() {
            EditKind::Other
        } else {
            EditKind::Insert(' ')
        };
        if self.buffer.insert_tab() {
            self.finish_edit(kind, window, cx);
        }
    }

    fn on_copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selected) = self.buffer.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
        }
    }

    fn on_cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selected) = self.buffer.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
            self.buffer.marked_range = None;
            if self.buffer.backspace() {
                self.finish_edit(EditKind::Other, window, cx);
            }
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        self.is_selecting = true;
        let pos = self.position_for_point(event.position);
        if self.mode == EditorMode::LiveSegment {
            cx.emit(EditorEvent::Edge(EdgeEvent::DragStart));
            if event.modifiers.shift {
                cx.emit(EditorEvent::Edge(EdgeEvent::ShiftClick(pos)));
                return;
            }
        }
        match event.click_count {
            3 => self.buffer.select_line(pos.line),
            2 => self.buffer.select_word_at(pos),
            _ if event.modifiers.shift => {
                let anchor = self.buffer.selection().anchor;
                self.buffer.set_selection(anchor, pos);
            }
            _ => self.buffer.set_cursor(pos),
        }
        self.finish_move(window, cx);
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.is_selecting = false;
            if self.mode == EditorMode::LiveSegment {
                cx.emit(EditorEvent::Edge(EdgeEvent::DragEnd));
            }
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let pos = self.position_for_point(event.position);
            let anchor = self.buffer.selection().anchor;
            self.buffer.set_selection(anchor, pos);
            self.finish_move(window, cx);
        } else if self.mode == EditorMode::LiveSegment
            && event.dragging()
            && let Some(bounds) = self.last_bounds
        {
            let rel = point(
                event.position.x - bounds.left(),
                event.position.y - bounds.top(),
            );
            cx.emit(EditorEvent::Edge(EdgeEvent::DragMove(rel)));
        }
    }

    /// Map a window-coordinate point to the nearest buffer [`Position`].
    pub fn position_for_point(&self, pt: Point<Pixels>) -> Position {
        let Some(bounds) = self.last_bounds else {
            return Position::ZERO;
        };
        let line_count = self.buffer.line_count();
        if line_count == 0 {
            return Position::ZERO;
        }
        let local_x = (pt.x - bounds.left()).max(px(0.0));
        let local_y = pt.y - bounds.top();
        if local_y < px(0.0) {
            return Position::ZERO;
        }

        let line_h = self.line_height();
        let line_idx = self.line_for_y(local_y);
        let line_top = self.line_tops.get(line_idx).copied().unwrap_or(px(0.0));
        if let Some(Some(cached)) = self.cache.get(line_idx) {
            let rel = point(local_x, (local_y - line_top).max(px(0.0)));
            let col = cached
                .wrapped
                .closest_index_for_position(rel, line_h)
                .unwrap_or_else(|e| e);
            return self.buffer.clamp_position(Position::new(line_idx, col));
        }
        Position::new(line_idx, 0)
    }

    fn line_for_y(&self, local_y: Pixels) -> usize {
        if self.line_tops.is_empty() {
            return 0;
        }
        let idx = self
            .line_tops
            .partition_point(|&top| top <= local_y)
            .saturating_sub(1);
        idx.min(self.buffer.line_count().saturating_sub(1))
    }

    /// Shape any dirty or resized lines and recompute vertical layout positions.
    fn ensure_layout(&mut self, wrap_width: Pixels, window: &Window, cx: &App) -> Pixels {
        let theme = cx.global::<AppTheme>().clone();
        let base_font = self.base_font(&theme);
        let mono_font = self.mono_font(&theme);
        let font_size = self.font_size();
        let line_h = self.line_height();
        let wrap_w = wrap_width.max(px(40.0));
        let wrap_bits = f32::from(wrap_w).to_bits();
        let theme_sig = theme_signature(&theme, self.mode);

        let lines = self.buffer.lines();
        let count = lines.len();
        if self.cache.len() != count {
            self.cache.resize(count, None);
        }
        self.line_tops.clear();
        self.line_tops.reserve(count);

        let mut in_fence = self.initial_fenced;
        let mut y = px(0.0);
        let mut byte_base = 0usize;

        for (i, line_text) in lines.iter().enumerate() {
            let fenced_before = in_fence;
            if highlight::is_fence(line_text) {
                in_fence = !in_fence;
            }
            let find_on_line = self
                .find_match
                .as_ref()
                .and_then(|(line, range)| (*line == i).then(|| range.clone()));
            let marked_on_line = self.buffer.marked_range.as_ref().and_then(|m| {
                let line_end = byte_base + line_text.len();
                if m.end <= byte_base || m.start >= line_end {
                    None
                } else {
                    Some(
                        m.start.saturating_sub(byte_base)
                            ..(m.end.saturating_sub(byte_base)).min(line_text.len()),
                    )
                }
            });
            byte_base += line_text.len() + 1;

            let hit = self.cache[i].as_ref().is_some_and(|c| {
                c.text == *line_text
                    && c.fenced_before == fenced_before
                    && c.find_match == find_on_line
                    && c.marked == marked_on_line
                    && c.wrap_width_bits == wrap_bits
                    && c.theme_sig == theme_sig
            });

            if !hit {
                let (mut runs, _) = highlight::line_runs(
                    line_text,
                    fenced_before,
                    find_on_line.clone(),
                    &base_font,
                    &mono_font,
                    &theme.look,
                );
                if let Some(marked) = marked_on_line.as_ref() {
                    apply_ime_underline(&mut runs, marked.clone());
                }
                let text_shared: SharedString = line_text.clone().into();
                let wrapped = window
                    .text_system()
                    .shape_text(text_shared, font_size, &runs, Some(wrap_w), None)
                    .ok()
                    .and_then(|mut lines| lines.pop())
                    .unwrap_or_default();
                let visual_rows = wrapped.wrap_boundaries().len() + 1;
                let height = line_h * visual_rows as f32;
                self.cache[i] = Some(CachedLine {
                    text: line_text.clone(),
                    fenced_before,
                    find_match: find_on_line,
                    marked: marked_on_line,
                    wrap_width_bits: wrap_bits,
                    theme_sig,
                    wrapped: Rc::new(wrapped),
                    height,
                });
            }

            self.line_tops.push(y);
            y += self.cache[i].as_ref().map_or(line_h, |c| c.height);
        }

        self.last_wrap_width = wrap_w;
        y.max(line_h)
    }

    fn scroll_caret_into_view_if_needed(&mut self) {
        if !self.needs_scroll_to_caret || self.mode != EditorMode::Source {
            return;
        }
        self.needs_scroll_to_caret = false;
        let viewport_h = self.scroll_handle.bounds().size.height;
        if viewport_h <= px(0.0) {
            return;
        }
        let line_h = self.line_height();
        let pad_top = px(32.0);
        let top = pad_top + self.caret_y_offset();
        let bottom = top + line_h;
        let margin = line_h * 2.0;
        let offset = self.scroll_handle.offset();
        let current_y = -offset.y;

        if top - margin < current_y {
            let target = (top - margin).max(px(0.0));
            self.scroll_handle.set_offset(point(offset.x, -target));
        } else if bottom + margin > current_y + viewport_h {
            let target = bottom + margin - viewport_h;
            self.scroll_handle.set_offset(point(offset.x, -target));
        }
    }
}

impl EntityInputHandler for MarkdownEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let start = self.buffer.offset_from_utf16(range_utf16.start);
        let end = self.buffer.offset_from_utf16(range_utf16.end);
        actual_range.replace(self.buffer.offset_to_utf16(start)..self.buffer.offset_to_utf16(end));
        let p_start = self.buffer.position_for_offset(start);
        let p_end = self.buffer.position_for_offset(end);
        Some(self.buffer.slice(p_start, p_end))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.buffer.selected_byte_range();
        Some(UTF16Selection {
            range: self.buffer.offset_to_utf16(range.start)..self.buffer.offset_to_utf16(range.end),
            reversed: self.buffer.selection_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.buffer.offset_from_utf16(range_utf16.start);
        let end = self.buffer.offset_from_utf16(range_utf16.end);
        let p_start = self.buffer.position_for_offset(start);
        let p_end = self.buffer.position_for_offset(end);
        self.buffer.set_selection(p_start, p_end);
        self.finish_move(window, cx);
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.buffer.utf16_len())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.buffer
            .marked_range
            .as_ref()
            .map(|r| self.buffer.offset_to_utf16(r.start)..self.buffer.offset_to_utf16(r.end))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let had_selection = self.buffer.has_selection();
        let range = range_utf16
            .as_ref()
            .map(|r| self.buffer.offset_from_utf16(r.start)..self.buffer.offset_from_utf16(r.end))
            .or_else(|| self.buffer.marked_range.clone())
            .unwrap_or_else(|| self.buffer.selected_byte_range());

        let kind = if had_selection || self.buffer.marked_range.is_some() {
            EditKind::Other
        } else {
            let mut chars = new_text.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) if ch != '\n' && ch != '\r' => EditKind::Insert(ch),
                _ => EditKind::Other,
            }
        };

        self.buffer.replace_byte_range(range, new_text);
        self.buffer.marked_range = None;
        self.finish_edit(kind, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.buffer.offset_from_utf16(r.start)..self.buffer.offset_from_utf16(r.end))
            .or_else(|| self.buffer.marked_range.clone())
            .unwrap_or_else(|| self.buffer.selected_byte_range());

        let start = range.start;
        self.buffer.replace_byte_range(range, new_text);
        self.buffer.marked_range = (!new_text.is_empty()).then_some(start..start + new_text.len());
        if let Some(sel) = new_selected_range_utf16 {
            let base = self.buffer.offset_to_utf16(start);
            let inserted = new_text.encode_utf16().count();
            let s = self
                .buffer
                .offset_from_utf16(base + sel.start.min(inserted));
            let e = self.buffer.offset_from_utf16(base + sel.end.min(inserted));
            let p_start = self.buffer.position_for_offset(s);
            let p_end = self.buffer.position_for_offset(e);
            self.buffer.set_selection(p_start, p_end);
        }
        self.finish_edit(EditKind::Other, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let start = self
            .buffer
            .position_for_offset(self.buffer.offset_from_utf16(range_utf16.start));
        let end = self
            .buffer
            .position_for_offset(self.buffer.offset_from_utf16(range_utf16.end));
        let line_h = self.line_height();
        let top_y = self.line_tops.get(start.line).copied().unwrap_or(px(0.0));
        let start_pt = self
            .cache
            .get(start.line)
            .and_then(|c| c.as_ref())
            .and_then(|c| c.wrapped.position_for_index(start.column, line_h))
            .unwrap_or_default();
        let end_pt = if end.line == start.line {
            self.cache
                .get(end.line)
                .and_then(|c| c.as_ref())
                .and_then(|c| c.wrapped.position_for_index(end.column, line_h))
                .unwrap_or(start_pt)
        } else {
            point(bounds.size.width, start_pt.y)
        };
        Some(Bounds::from_corners(
            point(
                bounds.left() + start_pt.x,
                bounds.top() + top_y + start_pt.y,
            ),
            point(
                bounds.left() + end_pt.x,
                bounds.top() + top_y + end_pt.y + line_h,
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        pt: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let pos = self.position_for_point(pt);
        let byte = self.buffer.offset_for_position(pos);
        Some(self.buffer.offset_to_utf16(byte))
    }
}

struct CodeEditorElement {
    editor: Entity<MarkdownEditor>,
}

struct CodeEditorPrepaint {
    selection_quads: Vec<PaintQuad>,
    caret_quad: Option<PaintQuad>,
    placeholder: Option<WrappedLine>,
}

impl Element for CodeEditorElement {
    type RequestLayoutState = ();
    type PrepaintState = CodeEditorPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let editor = self.editor.clone();
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        let layout_id = window.request_measured_layout(
            style,
            move |known_dimensions, available_space, window, cx| {
                let width = known_dimensions
                    .width
                    .or(match available_space.width {
                        AvailableSpace::Definite(w) => Some(w),
                        _ => None,
                    })
                    .unwrap_or(px(700.0))
                    .max(px(40.0));
                let height = editor.update(cx, |ed, cx| ed.ensure_layout(width, window, cx));
                size(width, height)
            },
        );
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme = cx.global::<AppTheme>().clone();
        self.editor.update(cx, |ed, cx| {
            if (f32::from(ed.last_wrap_width) - f32::from(bounds.size.width)).abs() > 0.5 {
                ed.ensure_layout(bounds.size.width, window, cx);
            }
            ed.last_bounds = Some(bounds);
            ed.scroll_caret_into_view_if_needed();
        });

        let ed = self.editor.read(cx);
        let line_h = ed.line_height();
        let selection = ed.buffer.selection();
        let mut selection_quads = Vec::new();
        let mut caret_quad = None;

        if selection.is_empty() {
            let cur = selection.head;
            let top = ed.line_tops.get(cur.line).copied().unwrap_or(px(0.0));
            let local = ed
                .cache
                .get(cur.line)
                .and_then(|c| c.as_ref())
                .and_then(|c| c.wrapped.position_for_index(cur.column, line_h))
                .unwrap_or_default();
            caret_quad = Some(fill(
                Bounds::new(
                    point(
                        bounds.left() + local.x,
                        bounds.top() + top + local.y + px(1.0),
                    ),
                    size(px(2.0), (line_h - px(2.0)).max(px(10.0))),
                ),
                theme.look.accent,
            ));
        } else {
            let (start, end) = selection.ordered();
            let clip = window.content_mask().bounds;
            for line_idx in start.line..=end.line {
                let Some(Some(cached)) = ed.cache.get(line_idx) else {
                    continue;
                };
                let line_top =
                    bounds.top() + ed.line_tops.get(line_idx).copied().unwrap_or(px(0.0));
                if line_top + cached.height < clip.top() || line_top > clip.bottom() {
                    continue;
                }
                let line_len = cached.text.len();
                let s_col = if line_idx == start.line {
                    start.column
                } else {
                    0
                };
                let e_col = if line_idx == end.line {
                    end.column
                } else {
                    line_len
                };
                let extend_newline = line_idx < end.line;
                push_wrapped_selection_quads(
                    &cached.wrapped,
                    s_col,
                    e_col,
                    extend_newline,
                    bounds.left(),
                    line_top,
                    bounds.size.width,
                    line_h,
                    theme.look.selection,
                    &mut selection_quads,
                );
            }
        }

        let placeholder = if ed.buffer.is_empty() && !ed.placeholder.is_empty() {
            let run = TextRun {
                len: ed.placeholder.len(),
                font: ed.base_font(&theme),
                color: hsla(theme.look.muted),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_text(
                    ed.placeholder.clone(),
                    ed.font_size(),
                    &[run],
                    Some(bounds.size.width.max(px(40.0))),
                    None,
                )
                .ok()
                .and_then(|mut lines| lines.pop())
        } else {
            None
        };

        CodeEditorPrepaint {
            selection_quads,
            caret_quad,
            placeholder,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );

        let clip = window.content_mask().bounds;
        let line_h = self.editor.read(cx).line_height();

        // 1. Paint line/find-match backgrounds first (under selection).
        let lines_snapshot: Vec<(Pixels, Rc<WrappedLine>)> = {
            let ed = self.editor.read(cx);
            ed.cache
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| {
                    let cached = slot.as_ref()?;
                    let top = bounds.top() + ed.line_tops.get(i).copied().unwrap_or(px(0.0));
                    if top + cached.height < clip.top() || top > clip.bottom() {
                        return None;
                    }
                    Some((top, cached.wrapped.clone()))
                })
                .collect()
        };

        for (top, wrapped) in &lines_snapshot {
            let _ = wrapped.paint_background(
                point(bounds.left(), *top),
                line_h,
                TextAlign::Left,
                Some(bounds),
                window,
                cx,
            );
        }

        // 2. Paint selection rectangles.
        for quad in prepaint.selection_quads.drain(..) {
            window.paint_quad(quad);
        }

        // 3. Paint visible syntax-highlighted text lines (or placeholder).
        if let Some(placeholder) = prepaint.placeholder.take() {
            let _ = placeholder.paint(
                bounds.origin,
                line_h,
                TextAlign::Left,
                Some(bounds),
                window,
                cx,
            );
        } else {
            for (top, wrapped) in &lines_snapshot {
                let _ = wrapped.paint(
                    point(bounds.left(), *top),
                    line_h,
                    TextAlign::Left,
                    Some(bounds),
                    window,
                    cx,
                );
            }
        }

        // 4. Paint caret when focused.
        if focus_handle.is_focused(window)
            && let Some(caret) = prepaint.caret_quad.take()
        {
            window.paint_quad(caret);
        }
    }
}

impl Render for MarkdownEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = div()
            .key_context("MarkdownEditor")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .on_action(cx.listener(Self::on_backspace))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_backspace_word))
            .on_action(cx.listener(Self::on_delete_word))
            .on_action(cx.listener(Self::on_enter))
            .on_action(cx.listener(Self::on_tab))
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_word_left))
            .on_action(cx.listener(Self::on_word_right))
            .on_action(cx.listener(Self::on_home))
            .on_action(cx.listener(Self::on_end))
            .on_action(cx.listener(Self::on_doc_start))
            .on_action(cx.listener(Self::on_doc_end))
            .on_action(cx.listener(Self::on_page_up))
            .on_action(cx.listener(Self::on_page_down))
            .on_action(cx.listener(Self::on_select_left))
            .on_action(cx.listener(Self::on_select_right))
            .on_action(cx.listener(Self::on_select_up))
            .on_action(cx.listener(Self::on_select_down))
            .on_action(cx.listener(Self::on_select_word_left))
            .on_action(cx.listener(Self::on_select_word_right))
            .on_action(cx.listener(Self::on_select_home))
            .on_action(cx.listener(Self::on_select_end))
            .on_action(cx.listener(Self::on_select_doc_start))
            .on_action(cx.listener(Self::on_select_doc_end))
            .on_action(cx.listener(Self::on_select_page_up))
            .on_action(cx.listener(Self::on_select_page_down))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(CodeEditorElement {
                editor: cx.entity(),
            });

        match self.mode {
            EditorMode::LiveSegment => content.into_any_element(),
            EditorMode::Source => div()
                .id("source-editor-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll_handle)
                .flex()
                .flex_col()
                .cursor(CursorStyle::IBeam)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|ed, event: &MouseDownEvent, window, cx| {
                        ed.on_mouse_down(event, window, cx);
                    }),
                )
                .child(
                    div()
                        .w_full()
                        .flex_grow(1.0)
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .p(px(32.0))
                        .pb(px(160.0))
                        .child(content),
                )
                .into_any_element(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_wrapped_selection_quads(
    wrapped: &WrappedLine,
    start_col: usize,
    end_col: usize,
    extend_newline: bool,
    left: Pixels,
    line_top: Pixels,
    max_width: Pixels,
    line_height: Pixels,
    color: crate::theme::Color,
    out: &mut Vec<PaintQuad>,
) {
    let start_pt = wrapped
        .position_for_index(start_col, line_height)
        .unwrap_or_default();
    let end_pt = wrapped
        .position_for_index(end_col, line_height)
        .unwrap_or(start_pt);

    let start_row = (f32::from(start_pt.y) / f32::from(line_height)).round() as usize;
    let end_row = (f32::from(end_pt.y) / f32::from(line_height)).round() as usize;

    if start_row == end_row {
        let mut x2 = end_pt.x;
        if extend_newline {
            x2 = (x2 + px(8.0)).min(max_width);
        }
        if x2 > start_pt.x {
            out.push(fill(
                Bounds::from_corners(
                    point(left + start_pt.x, line_top + start_pt.y),
                    point(left + x2, line_top + start_pt.y + line_height),
                ),
                color,
            ));
        }
        return;
    }

    for row in start_row..=end_row {
        let y = line_height * row as f32;
        let x1 = if row == start_row {
            start_pt.x
        } else {
            px(0.0)
        };
        let x2 = if row == end_row {
            if extend_newline {
                (end_pt.x + px(8.0)).min(max_width)
            } else {
                end_pt.x
            }
        } else {
            max_width
        };
        if x2 > x1 {
            out.push(fill(
                Bounds::from_corners(
                    point(left + x1, line_top + y),
                    point(left + x2, line_top + y + line_height),
                ),
                color,
            ));
        }
    }
}

fn apply_ime_underline(runs: &mut Vec<TextRun>, marked: Range<usize>) {
    if marked.is_empty() || runs.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut pos = 0usize;
    for run in runs.drain(..) {
        let r_start = pos;
        let r_end = pos + run.len;
        pos = r_end;
        if r_end <= marked.start || r_start >= marked.end {
            out.push(run);
            continue;
        }
        if r_start < marked.start {
            out.push(TextRun {
                len: marked.start - r_start,
                ..run.clone()
            });
        }
        let u_start = r_start.max(marked.start);
        let u_end = r_end.min(marked.end);
        if u_end > u_start {
            out.push(TextRun {
                len: u_end - u_start,
                underline: Some(UnderlineStyle {
                    color: Some(run.color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..run.clone()
            });
        }
        if r_end > marked.end {
            out.push(TextRun {
                len: r_end - marked.end,
                ..run
            });
        }
    }
    *runs = out;
}

fn theme_signature(theme: &AppTheme, mode: EditorMode) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (mode as u8).hash(&mut h);
    theme.note_font.hash(&mut h);
    theme.mono_font.hash(&mut h);
    let look = theme.look;
    for c in [
        look.ink,
        look.muted,
        look.link,
        look.success,
        look.warning,
        look.selection,
        look.accent,
    ] {
        c.r.to_bits().hash(&mut h);
        c.g.to_bits().hash(&mut h);
        c.b.to_bits().hash(&mut h);
    }
    h.finish()
}
