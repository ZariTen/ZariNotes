//! Native GPUI Live Preview view hosting rendered Markdown segments alongside
//! the inline [`MarkdownEditor`] for the active cursor segment.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase, Entity, EventEmitter,
    FocusHandle, Focusable, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle,
    Subscription, Window, canvas, div, point, prelude::*, px,
};

use super::{DragEndOutcome, Kind, LINE_HEIGHT, LiveState, Nav, Segment, TEXT_SIZE};
use crate::editor::buffer::Position;
use crate::editor::code_editor::{EdgeEvent, EditorEvent, EditorMode, MarkdownEditor};
use crate::history::EditKind;
use crate::markdown;
use crate::theme::{AppTheme, with_alpha};

#[derive(Debug, Clone)]
pub enum LiveEvent {
    Edited(EditKind),
    SelectionChanged,
    Link(String),
}

/// GPUI view that pairs [`LiveState`] with an embedded [`MarkdownEditor`] and
/// tracks segment bounds for exact click-to-column mapping, cross-segment drag
/// selection, and corner image resizing.
pub struct LiveView {
    state: LiveState,
    editor: Entity<MarkdownEditor>,
    scroll_handle: ScrollHandle,
    note_dir: Option<PathBuf>,
    find_match: Option<(Position, Range<usize>)>,
    segment_bounds: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
    needs_scroll: bool,
    _sub: Subscription,
}

impl EventEmitter<LiveEvent> for LiveView {}

impl Focusable for LiveView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl LiveView {
    pub fn new(
        text: &str,
        cursor: Position,
        note_dir: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = LiveState::new(text, cursor);
        let editor = cx.new(|cx| MarkdownEditor::new(EditorMode::LiveSegment, cx));
        let sub = cx.subscribe(&editor, Self::on_editor_event);

        let mut view = Self {
            state,
            editor,
            scroll_handle: ScrollHandle::new(),
            note_dir,
            find_match: None,
            segment_bounds: Rc::new(RefCell::new(HashMap::new())),
            needs_scroll: true,
            _sub: sub,
        };
        view.push_state_to_editor(cx);
        view
    }

    pub fn text(&self) -> String {
        self.state.text()
    }

    pub fn lines(&self) -> &[String] {
        self.state.lines()
    }

    pub fn cursor(&self) -> Position {
        self.state.cursor()
    }

    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll_handle
    }

    pub fn set_find_match(
        &mut self,
        find_match: Option<(Position, Range<usize>)>,
        cx: &mut Context<Self>,
    ) {
        self.find_match = find_match;
        self.sync_editor_find_match(cx);
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |ed, cx| ed.focus(window, cx));
    }

    /// Reveal a find result without stealing keyboard focus from the Find input.
    pub fn reveal_match(&mut self, pos: Position, cx: &mut Context<Self>) {
        self.state.reveal_match(pos);
        self.push_state_to_editor(cx);
        self.needs_scroll = true;
        cx.notify();
    }

    /// Paste text or an image snippet into the active segment.
    pub fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.editor.update(cx, |ed, cx| {
            ed.paste_text(text, cx);
        });
    }

    fn push_state_to_editor(&mut self, cx: &mut Context<Self>) {
        let text = self.state.editor_text();
        let sel = self.state.editor_selection();
        let fenced = self.state.editor_initial_fenced();
        self.editor.update(cx, |ed, cx| {
            ed.set_initial_fenced(fenced, cx);
            ed.set_text_and_selection(&text, sel.anchor, sel.head, cx);
        });
        self.sync_editor_find_match(cx);
    }

    fn sync_editor_find_match(&self, cx: &mut Context<Self>) {
        let range = self.state.editor_lines();
        let local = self.find_match.as_ref().and_then(|(pos, byte_range)| {
            range
                .contains(&pos.line)
                .then(|| (pos.line - range.start, byte_range.clone()))
        });
        self.editor
            .update(cx, |ed, cx| ed.set_find_match(local, cx));
    }

    fn on_editor_event(
        &mut self,
        editor: Entity<MarkdownEditor>,
        event: &EditorEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            EditorEvent::Edited(kind) => {
                let (edited_lines, local_sel) = {
                    let ed = editor.read(cx);
                    (ed.lines().to_vec(), ed.selection())
                };
                if self.state.sync_from_editor(edited_lines, local_sel) {
                    self.push_state_to_editor(cx);
                } else {
                    self.sync_editor_find_match(cx);
                }
                self.needs_scroll = true;
                cx.emit(LiveEvent::Edited(*kind));
                cx.notify();
            }
            EditorEvent::SelectionChanged => {
                let local_sel = editor.read(cx).selection();
                if self.state.sync_selection_from_editor(local_sel) {
                    self.push_state_to_editor(cx);
                }
                self.needs_scroll = true;
                cx.emit(LiveEvent::SelectionChanged);
                cx.notify();
            }
            EditorEvent::Edge(edge) => self.on_edge_event(edge, cx),
        }
    }

    fn on_edge_event(&mut self, edge: &EdgeEvent, cx: &mut Context<Self>) {
        match edge {
            EdgeEvent::NavUp => {
                if self.state.navigate(Nav::Up) {
                    self.push_state_to_editor(cx);
                    self.needs_scroll = true;
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }
            }
            EdgeEvent::NavDown => {
                if self.state.navigate(Nav::Down) {
                    self.push_state_to_editor(cx);
                    self.needs_scroll = true;
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }
            }
            EdgeEvent::NavLeft => {
                if self.state.navigate(Nav::Left) {
                    self.push_state_to_editor(cx);
                    self.needs_scroll = true;
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }
            }
            EdgeEvent::NavRight => {
                if self.state.navigate(Nav::Right) {
                    self.push_state_to_editor(cx);
                    self.needs_scroll = true;
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }
            }
            EdgeEvent::MergeUp => {
                if self.state.merge_up() {
                    self.push_state_to_editor(cx);
                    self.needs_scroll = true;
                    cx.emit(LiveEvent::Edited(EditKind::Backspace));
                    cx.notify();
                }
            }
            EdgeEvent::MergeDown => {
                if self.state.merge_down() {
                    self.push_state_to_editor(cx);
                    self.needs_scroll = true;
                    cx.emit(LiveEvent::Edited(EditKind::Delete));
                    cx.notify();
                }
            }
            EdgeEvent::SelectOut(motion) => {
                self.state.extend_by(*motion);
                self.push_state_to_editor(cx);
                self.needs_scroll = true;
                cx.emit(LiveEvent::SelectionChanged);
                cx.notify();
            }
            EdgeEvent::SelectAll => {
                self.state.select_all();
                self.push_state_to_editor(cx);
                cx.emit(LiveEvent::SelectionChanged);
                cx.notify();
            }
            EdgeEvent::ShiftClick(local_pos) => {
                self.state.extend_shift_click_local(*local_pos);
                self.push_state_to_editor(cx);
                cx.emit(LiveEvent::SelectionChanged);
                cx.notify();
            }
            EdgeEvent::DragStart => {
                self.state.dragging = true;
            }
            EdgeEvent::DragMove(rel) => {
                if self
                    .state
                    .on_editor_drag((f32::from(rel.x), f32::from(rel.y)))
                {
                    self.push_state_to_editor(cx);
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }
            }
            EdgeEvent::DragEnd => {
                self.finish_drag(cx);
            }
        }
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        match self.state.drag_end() {
            DragEndOutcome::None => {}
            DragEndOutcome::Resize { changed } => {
                if changed {
                    cx.emit(LiveEvent::Edited(EditKind::Other));
                }
                cx.notify();
            }
            DragEndOutcome::Selection { shrank } => {
                if shrank {
                    self.push_state_to_editor(cx);
                }
                cx.emit(LiveEvent::SelectionChanged);
                cx.notify();
            }
        }
    }

    fn render_segment(
        &self,
        index: usize,
        seg: &Segment,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &theme.look;
        let entity = cx.entity();
        let on_link: markdown::LinkHandler = {
            let entity = entity.clone();
            Rc::new(move |url, _window, cx| {
                entity.update(cx, |_view, cx| {
                    cx.emit(LiveEvent::Link(url));
                });
            })
        };
        let on_toggle_task: markdown::TaskToggleHandler = {
            let entity = entity.clone();
            Rc::new(move |line, _window, cx| {
                entity.update(cx, |view, cx| {
                    if view.state.toggle_task(line) {
                        if view.state.editor_lines().contains(&line) {
                            view.push_state_to_editor(cx);
                        }
                        cx.emit(LiveEvent::Edited(EditKind::Other));
                        cx.notify();
                    }
                });
            })
        };
        let on_resize_start: markdown::ResizeStartHandler = {
            let entity = entity.clone();
            Rc::new(move |line, url, width, x, _window, cx| {
                entity.update(cx, |view, cx| {
                    view.state.start_resize(line, url, width, x);
                    cx.notify();
                });
            })
        };

        let body: AnyElement = if seg.kind == Kind::Blank {
            div().w_full().h(px(LINE_HEIGHT)).into_any_element()
        } else if seg.kind == Kind::FrontMatter {
            let mut fm = div()
                .flex()
                .flex_col()
                .w_full()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(look.track)
                .border_1()
                .border_color(look.border);
            for line in &self.state.lines[seg.lines.clone()] {
                fm = fm.child(
                    div()
                        .font_family(theme.mono_font.clone())
                        .text_size(px(TEXT_SIZE * 0.8))
                        .line_height(px(TEXT_SIZE * 0.8 * 1.4))
                        .text_color(with_alpha(look.ink, 0.5))
                        .child(line.clone()),
                );
            }
            fm.into_any_element()
        } else if seg.blocks.is_empty() {
            div()
                .w_full()
                .text_size(px(TEXT_SIZE))
                .line_height(px(LINE_HEIGHT))
                .font_family(theme.note_font.clone())
                .text_color(with_alpha(look.ink, 0.5))
                .child(seg.source.clone())
                .into_any_element()
        } else {
            let drag_resize = self
                .state
                .resize
                .as_ref()
                .map(|r| (r.line, r.url.as_str(), r.width));
            let render_ctx = markdown::RenderContext {
                theme,
                line: seg.lines.start,
                note_dir: self.note_dir.as_deref(),
                drag_resize,
                on_link,
                on_toggle_task,
                on_resize_start,
            };
            markdown::render_blocks(&seg.blocks, &render_ctx, index + 1)
        };

        let indent = seg.indent as f32 * TEXT_SIZE * 0.5;
        let bounds_map = self.segment_bounds.clone();
        let bounds_map_down = self.segment_bounds.clone();
        let bounds_map_move = self.segment_bounds.clone();
        let cursor_style = if self.state.is_resizing() {
            CursorStyle::ResizeUpLeftDownRight
        } else {
            CursorStyle::IBeam
        };

        // Track segment bounds passively during prepaint for exact click-to-column mapping.
        let bounds_tracker = canvas(
            move |bounds, _window, _cx| {
                bounds_map.borrow_mut().insert(index, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .pl(px(indent))
            .cursor(cursor_style)
            .child(bounds_tracker)
            .child(body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let local = bounds_map_down.borrow().get(&index).map(|b| {
                        (
                            f32::from(event.position.x - b.left()),
                            f32::from(event.position.y - b.top()),
                        )
                    });
                    view.state.activate(index, local, event.modifiers.shift);
                    view.push_state_to_editor(cx);
                    view.focus(window, cx);
                    view.needs_scroll = true;
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }),
            )
            .on_mouse_move(
                cx.listener(move |view, event: &MouseMoveEvent, _window, cx| {
                    let local = bounds_map_move
                        .borrow()
                        .get(&index)
                        .map(|b| {
                            (
                                f32::from(event.position.x - b.left()),
                                f32::from(event.position.y - b.top()),
                            )
                        })
                        .unwrap_or((0.0, 0.0));
                    if view.state.hover_segment(index, local) {
                        view.push_state_to_editor(cx);
                        cx.emit(LiveEvent::SelectionChanged);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _: &MouseUpEvent, window, cx| {
                    view.finish_drag(cx);
                    view.focus(window, cx);
                }),
            )
            .into_any_element()
    }
}

impl Render for LiveView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();

        let seg_count = self.state.segments.len();
        self.segment_bounds
            .borrow_mut()
            .retain(|&idx, _| idx < seg_count);

        // Sync scroll after the editor mounts/moves to a new segment, with no
        // 1-frame lag, by reading the active editor's fresh prepaint bounds.
        let scroll_if_needed = self.needs_scroll;
        self.needs_scroll = false;

        let editor_lines = self.state.editor_lines();
        let mut column = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .max_w(px(780.0))
            .px(px(40.0))
            .pt(px(40.0))
            .pb(px(240.0));

        for i in 0..self.state.segments.len() {
            let start = self.state.segments[i].lines.start;
            if !editor_lines.contains(&start) {
                let seg_el = self.render_segment(i, &self.state.segments[i], &theme, cx);
                column = column.child(seg_el);
            } else if start == editor_lines.start {
                let scroll_handle = self.scroll_handle.clone();
                let editor_entity = self.editor.clone();
                let scroll_probe = canvas(
                    move |bounds, _window, cx| {
                        if scroll_if_needed {
                            let viewport = scroll_handle.bounds();
                            if viewport.size.height > px(0.0) {
                                let caret_local = editor_entity.read(cx).caret_y_offset();
                                let caret_win_y = bounds.top() + caret_local;
                                let offset = scroll_handle.offset();
                                let margin = px(LINE_HEIGHT * 2.0);
                                let line_h = px(LINE_HEIGHT);
                                if caret_win_y - margin < viewport.top() {
                                    let delta = viewport.top() - (caret_win_y - margin);
                                    let next_y = (offset.y + delta).min(px(0.0));
                                    scroll_handle.set_offset(point(offset.x, next_y));
                                } else if caret_win_y + line_h + margin > viewport.bottom() {
                                    let delta = (caret_win_y + line_h + margin) - viewport.bottom();
                                    scroll_handle.set_offset(point(offset.x, offset.y - delta));
                                }
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0();
                column = column.child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .w_full()
                        .child(scroll_probe)
                        .child(self.editor.clone()),
                );
            }
        }

        // Register global mouse-move / mouse-up listeners during the paint phase
        // (required by GPUI) while resizing an image or dragging a selection so
        // fast drags outside a segment never drop release events.
        let drag_listener = (self.state.is_resizing() || self.state.is_dragging()).then(|| {
            let entity = cx.entity();
            let resizing = self.state.is_resizing();
            canvas(
                |_, _, _| {},
                move |_, _, window, _cx| {
                    if resizing {
                        let entity_move = entity.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
                            if phase == DispatchPhase::Bubble {
                                entity_move.update(cx, |view, cx| {
                                    if view.state.resize_to(f32::from(event.position.x)) {
                                        cx.notify();
                                    }
                                });
                            }
                        });
                    }
                    let entity_up = entity.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                            entity_up.update(cx, |view, cx| {
                                let was_dragging = view.state.is_dragging();
                                view.finish_drag(cx);
                                if was_dragging {
                                    view.focus(window, cx);
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        div()
            .id("live-preview-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .flex()
            .flex_col()
            .items_center()
            .when(self.state.is_resizing(), |el| {
                el.cursor(CursorStyle::ResizeUpLeftDownRight)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _event, window, cx| {
                    let last = view.state.segments.len().saturating_sub(1);
                    view.state.activate(last, None, false);
                    view.push_state_to_editor(cx);
                    view.focus(window, cx);
                    cx.emit(LiveEvent::SelectionChanged);
                    cx.notify();
                }),
            )
            .children(drag_listener)
            .child(column)
    }
}
