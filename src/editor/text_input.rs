//! Single-line native GPUI text input with IME support, selection, horizontal
//! scrolling, clipboard, and theme-aware styling.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font, FontStyle, FontWeight,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, LineLayout, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ShapedLine,
    SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, div, fill,
    point, prelude::*, px, relative, size,
};

use super::buffer::{Motion, Position, TextBuffer};
use super::{
    Backspace, BackspaceWord, Copy, Cut, Delete, DeleteWord, End, Enter, Home, Left, Paste, Right,
    SelectAll, SelectEnd, SelectHome, SelectLeft, SelectRight, SelectWordLeft, SelectWordRight,
    ShiftEnter, WordLeft, WordRight,
};
use crate::system_font;
use crate::theme::{AppTheme, hsla, with_alpha};

#[derive(Debug, Clone)]
pub enum TextInputEvent {
    Changed(String),
    Submit { shift: bool },
}

pub struct TextInput {
    focus_handle: FocusHandle,
    buffer: TextBuffer,
    placeholder: SharedString,
    text_size: f32,
    pad_x: f32,
    pad_y: f32,
    invalid: bool,
    scroll_x: Pixels,
    last_layout: Option<ShapedInputLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
}

struct ShapedInputLine {
    shaped: ShapedLine,
    font: Font,
    text: SharedString,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            buffer: TextBuffer::new(),
            placeholder: placeholder.into(),
            text_size: 14.0,
            pad_x: 10.0,
            pad_y: 8.0,
            invalid: false,
            scroll_x: px(0.0),
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
        }
    }

    pub fn with_text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    pub fn with_padding(mut self, pad_y: f32, pad_x: f32) -> Self {
        self.pad_y = pad_y;
        self.pad_x = pad_x;
        self
    }

    pub fn with_value(mut self, value: &str) -> Self {
        self.buffer = TextBuffer::from_text(&sanitize_single_line(value));
        let len = self.content().len();
        self.buffer.set_cursor(Position::new(0, len));
        self
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            cx.notify();
        }
    }

    /// Programmatically update the text without emitting [`TextInputEvent::Changed`].
    pub fn set_value(&mut self, value: &str, cx: &mut Context<Self>) {
        let clean = sanitize_single_line(value);
        if self.content() == clean {
            return;
        }
        self.buffer = TextBuffer::from_text(&clean);
        self.buffer.set_cursor(Position::new(0, clean.len()));
        self.scroll_x = px(0.0);
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn select_all_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.select_all();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn content(&self) -> &str {
        self.buffer.line(0).unwrap_or("")
    }

    fn cursor_offset(&self) -> usize {
        self.buffer.cursor().column
    }

    fn selected_range(&self) -> Range<usize> {
        let (start, end) = self.buffer.selection().ordered();
        start.column..end.column
    }

    fn emit_change(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(TextInputEvent::Changed(self.content().to_owned()));
        cx.notify();
    }

    fn notify_selection(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn move_cursor(
        &mut self,
        motion: Motion,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.move_cursor(motion, select);
        self.notify_selection(window, cx);
    }

    fn on_left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::Left, false, window, cx);
    }

    fn on_right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::Right, false, window, cx);
    }

    fn on_word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::WordLeft, false, window, cx);
    }

    fn on_word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::WordRight, false, window, cx);
    }

    fn on_home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::Home, false, window, cx);
    }

    fn on_end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::End, false, window, cx);
    }

    fn on_select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::Left, true, window, cx);
    }

    fn on_select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::Right, true, window, cx);
    }

    fn on_select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_cursor(Motion::WordLeft, true, window, cx);
    }

    fn on_select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_cursor(Motion::WordRight, true, window, cx);
    }

    fn on_select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::Home, true, window, cx);
    }

    fn on_select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_cursor(Motion::End, true, window, cx);
    }

    fn on_select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(window, cx);
    }

    fn on_backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        if self.buffer.backspace() {
            self.emit_change(window, cx);
        }
    }

    fn on_delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        if self.buffer.delete() {
            self.emit_change(window, cx);
        }
    }

    fn on_backspace_word(
        &mut self,
        _: &BackspaceWord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.marked_range = None;
        if self.buffer.backspace_word() {
            self.emit_change(window, cx);
        }
    }

    fn on_delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked_range = None;
        if self.buffer.delete_word() {
            self.emit_change(window, cx);
        }
    }

    fn on_enter(&mut self, _: &Enter, _window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(TextInputEvent::Submit { shift: false });
    }

    fn on_shift_enter(&mut self, _: &ShiftEnter, _window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(TextInputEvent::Submit { shift: true });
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
                self.emit_change(window, cx);
            }
        }
    }

    fn on_paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let clean = sanitize_single_line(&text);
            self.buffer.marked_range = None;
            if self.buffer.insert_text(&clean) {
                self.emit_change(window, cx);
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
        let idx = self.index_for_mouse_position(event.position);
        let pos = Position::new(0, idx);
        match event.click_count {
            3 => self.buffer.select_all(),
            2 => self.buffer.select_word_at(pos),
            _ if event.modifiers.shift => {
                let anchor = self.buffer.selection().anchor;
                self.buffer.set_selection(anchor, pos);
            }
            _ => self.buffer.set_cursor(pos),
        }
        self.notify_selection(window, cx);
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let idx = self.index_for_mouse_position(event.position);
            let anchor = self.buffer.selection().anchor;
            self.buffer.set_selection(anchor, Position::new(0, idx));
            self.notify_selection(window, cx);
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content().is_empty() {
            return 0;
        }
        let (Some(bounds), Some(layout)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.x <= bounds.left() && self.scroll_x <= px(0.0) {
            return 0;
        }
        let x = position.x - bounds.left() + self.scroll_x;
        layout.shaped.closest_index_for_x(x)
    }

    fn text_runs(&self, len: usize, font: Font, color: Hsla) -> Vec<TextRun> {
        let run = TextRun {
            len,
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let Some(marked) = self.buffer.marked_range.clone() else {
            return vec![run];
        };
        let start = marked.start.min(len);
        let end = marked.end.clamp(start, len);
        [
            TextRun {
                len: start,
                ..run.clone()
            },
            TextRun {
                len: end - start,
                underline: Some(UnderlineStyle {
                    color: Some(color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..run.clone()
            },
            TextRun {
                len: len - end,
                ..run
            },
        ]
        .into_iter()
        .filter(|r| r.len > 0)
        .collect()
    }
}

impl EntityInputHandler for TextInput {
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
        Some(self.content()[start..end].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.selected_range();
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
        self.buffer
            .set_selection(Position::new(0, start), Position::new(0, end));
        self.notify_selection(window, cx);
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
        let clean = sanitize_single_line(new_text);
        let range = range_utf16
            .as_ref()
            .map(|r| self.buffer.offset_from_utf16(r.start)..self.buffer.offset_from_utf16(r.end))
            .or_else(|| self.buffer.marked_range.clone())
            .unwrap_or_else(|| self.selected_range());

        self.buffer.replace_byte_range(range, &clean);
        self.buffer.marked_range = None;
        self.emit_change(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clean = sanitize_single_line(new_text);
        let range = range_utf16
            .as_ref()
            .map(|r| self.buffer.offset_from_utf16(r.start)..self.buffer.offset_from_utf16(r.end))
            .or_else(|| self.buffer.marked_range.clone())
            .unwrap_or_else(|| self.selected_range());

        let start = range.start;
        self.buffer.replace_byte_range(range, &clean);
        self.buffer.marked_range = (!clean.is_empty()).then_some(start..start + clean.len());
        if let Some(sel) = new_selected_range_utf16 {
            let base = self.buffer.offset_to_utf16(start);
            let inserted = clean.encode_utf16().count();
            let s = self
                .buffer
                .offset_from_utf16(base + sel.start.min(inserted));
            let e = self.buffer.offset_from_utf16(base + sel.end.min(inserted));
            self.buffer
                .set_selection(Position::new(0, s), Position::new(0, e));
        }
        self.emit_change(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.content().is_empty() {
            return Some(Bounds::new(
                bounds.origin,
                size(px(0.0), bounds.size.height),
            ));
        }
        let ShapedInputLine { shaped, font, text } = self.last_layout.as_ref()?;
        let refreshed;
        let layout: &LineLayout = if text.as_ref() == self.content() {
            shaped
        } else {
            let content: SharedString = self.content().to_owned().into();
            let runs = self.text_runs(content.len(), font.clone(), gpui::black());
            refreshed = window
                .text_system()
                .layout_line(content, shaped.font_size, &runs, None);
            &refreshed
        };
        let start = self.buffer.offset_from_utf16(range_utf16.start);
        let end = self.buffer.offset_from_utf16(range_utf16.end);
        Some(Bounds::from_corners(
            point(
                bounds.left() + layout.x_for_index(start) - self.scroll_x,
                bounds.top(),
            ),
            point(
                bounds.left() + layout.x_for_index(end) - self.scroll_x,
                bounds.bottom(),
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
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&point)?;
        let layout = self.last_layout.as_ref()?;
        if layout.text.as_ref() != self.content() {
            return None;
        }
        let utf8 = layout.shaped.closest_index_for_x(local.x + self.scroll_x);
        Some(self.buffer.offset_to_utf16(utf8))
    }
}

struct TextInputElement {
    input: Entity<TextInput>,
}

struct InputPrepaint {
    line: ShapedInputLine,
    scroll_x: Pixels,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextInputElement {
    type RequestLayoutState = ();
    type PrepaintState = InputPrepaint;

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
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_size = self.input.read(cx).text_size;
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = px((text_size * 1.3).ceil()).into();
        (window.request_layout(style, [], cx), ())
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
        let input = self.input.read(cx);
        let content = input.content().to_owned();
        let is_empty = content.is_empty();
        let selected_range = input.selected_range();
        let cursor = input.cursor_offset();
        let font_size = px(input.text_size);
        let font =
            system_font::make_font(theme.ui_font.clone(), FontWeight::NORMAL, FontStyle::Normal);

        let (display_text, color): (SharedString, Hsla) = if is_empty {
            (input.placeholder.clone(), hsla(theme.look.muted))
        } else {
            (content.into(), hsla(theme.look.ink))
        };

        let runs = if is_empty {
            vec![TextRun {
                len: display_text.len(),
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }]
        } else {
            input.text_runs(display_text.len(), font.clone(), color)
        };

        let shaped = window
            .text_system()
            .shape_line(display_text.clone(), font_size, &runs, None);

        let cursor_x = if is_empty {
            px(0.0)
        } else {
            shaped.x_for_index(cursor)
        };

        let mut scroll_x = input.scroll_x;
        let view_w = bounds.size.width;
        if view_w > px(4.0) {
            let max_scroll = (shaped.width - view_w + px(4.0)).max(px(0.0));
            if cursor_x < scroll_x {
                scroll_x = cursor_x;
            } else if cursor_x > scroll_x + view_w - px(2.0) {
                scroll_x = cursor_x - view_w + px(2.0);
            }
            scroll_x = scroll_x.clamp(px(0.0), max_scroll);
        } else {
            scroll_x = px(0.0);
        }

        let (selection, cursor_quad) = if selected_range.is_empty() || is_empty {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_x - scroll_x, bounds.top()),
                        size(px(1.5), bounds.size.height),
                    ),
                    theme.look.accent,
                )),
            )
        } else {
            let start_x = shaped.x_for_index(selected_range.start);
            let end_x = shaped.x_for_index(selected_range.end);
            (
                Some(fill(
                    Bounds::from_corners(
                        point(bounds.left() + start_x - scroll_x, bounds.top()),
                        point(bounds.left() + end_x - scroll_x, bounds.bottom()),
                    ),
                    theme.look.selection,
                )),
                None,
            )
        };

        InputPrepaint {
            line: ShapedInputLine {
                shaped,
                font,
                text: display_text,
            },
            scroll_x,
            cursor: cursor_quad,
            selection,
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
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );

        let line_height = bounds.size.height;
        let origin = point(bounds.left() - prepaint.scroll_x, bounds.top());

        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if let Some(selection) = prepaint.selection.take() {
                window.paint_quad(selection);
            }
            let _ =
                prepaint
                    .line
                    .shaped
                    .paint(origin, line_height, TextAlign::Left, None, window, cx);
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });

        let scroll_x = prepaint.scroll_x;
        let layout = ShapedInputLine {
            shaped: prepaint.line.shaped.clone(),
            font: prepaint.line.font.clone(),
            text: prepaint.line.text.clone(),
        };
        self.input.update(cx, |input, _cx| {
            input.scroll_x = scroll_x;
            input.last_layout = Some(layout);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let look = theme.look;
        let focused = self.focus_handle.is_focused(window);
        let border = if self.invalid {
            look.danger
        } else if focused {
            look.focus
        } else {
            look.border
        };
        let hover_border = if self.invalid {
            look.danger
        } else if focused {
            look.focus
        } else {
            look.border_strong
        };

        div()
            .flex()
            .items_center()
            .key_context("TextInput")
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .px(px(self.pad_x))
            .py(px(self.pad_y))
            .rounded(px(8.0))
            .bg(look.surface)
            .border_1()
            .border_color(border)
            .hover(move |style| style.border_color(hover_border))
            .overflow_hidden()
            .on_action(cx.listener(Self::on_backspace))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_backspace_word))
            .on_action(cx.listener(Self::on_delete_word))
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_word_left))
            .on_action(cx.listener(Self::on_word_right))
            .on_action(cx.listener(Self::on_home))
            .on_action(cx.listener(Self::on_end))
            .on_action(cx.listener(Self::on_select_left))
            .on_action(cx.listener(Self::on_select_right))
            .on_action(cx.listener(Self::on_select_word_left))
            .on_action(cx.listener(Self::on_select_word_right))
            .on_action(cx.listener(Self::on_select_home))
            .on_action(cx.listener(Self::on_select_end))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_enter))
            .on_action(cx.listener(Self::on_shift_enter))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_paste))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(TextInputElement { input: cx.entity() })
            .when(focused && self.invalid, |el| {
                el.border_color(with_alpha(look.danger, 0.95))
            })
    }
}

fn sanitize_single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}
