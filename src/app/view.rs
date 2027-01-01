//! Main GPUI window layout: sidebar, writing surface, header, editor pane,
//! backlinks strip, and overlays.

use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, MouseButton, Window, div, prelude::*, px,
    relative,
};

use super::style::{
    backlinks_label, divider, panel_card, primary_button, segment, switch, tooltip_view,
    vertical_scrollbar, word_count, words_label, writing_surface,
};
use super::{Doc, Mode, SIDEBAR_WIDTH, ZariNotes};
use crate::icons;
use crate::links::Backlink;
use crate::theme::{AppTheme, Tokens, with_alpha};

impl Render for ZariNotes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.last_window_size = window.viewport_size();
        self.sync_window_title(window);
        if self.pending_focus.is_some() {
            self.apply_pending_focus(window, cx);
        } else if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }

        let theme = cx.global::<AppTheme>().clone();
        let look = theme.look;

        let body = if self.workspace.is_some() {
            self.workspace_view(&look, cx)
        } else {
            self.welcome_screen(cx)
        };

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .key_context("ZariNotes")
            .track_focus(&self.focus_handle)
            .font_family(theme.ui_font.clone())
            .line_height(relative(1.3))
            .bg(look.canvas)
            .text_color(look.ink)
            .p(px(12.0))
            .on_action(cx.listener(Self::on_action_save))
            .on_action(cx.listener(Self::on_action_toggle_mode))
            .on_action(cx.listener(Self::on_action_undo))
            .on_action(cx.listener(Self::on_action_redo))
            .on_action(cx.listener(Self::on_action_open_find))
            .on_action(cx.listener(Self::on_action_paste))
            .on_action(cx.listener(Self::on_action_close_overlay))
            .child(body);

        if let Some(popup) = self.popup_overlay(cx) {
            root = root.child(popup);
        }
        if let Some(settings) = self.settings_overlay(cx) {
            root = root.child(settings);
        }

        root
    }
}

impl ZariNotes {
    fn workspace_view(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let mut page = writing_surface(look)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .flex()
            .flex_col();

        if self.doc.is_some() {
            page = page
                .child(self.editor_header(look, cx))
                .child(divider(look));
        }
        if let Some(notice) = &self.notice {
            page = page
                .child(self.notice_bar(notice, look))
                .child(divider(look));
        }
        if self.doc.is_some()
            && let Some(find_bar) = self.find_bar(look, cx)
        {
            page = page.child(find_bar).child(divider(look));
        }
        page = page.child(self.editor_pane(look, cx));

        let mut main = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(page);

        if let Some(backlinks) = self.backlinks_strip(look, cx) {
            main = main.child(backlinks);
        }

        let sidebar = panel_card(look)
            .w(px(SIDEBAR_WIDTH))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.sidebar(cx));

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .gap(px(12.0))
            .child(sidebar)
            .child(main)
            .into_any_element()
    }

    /// Title, unsaved dot, word count, cursor, and editing mode.
    fn editor_header(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let title = self
            .current
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut title_row = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(look.ink)
                    .child(title),
            );

        if self.dirty {
            title_row = title_row.child(self.unsaved_dot(look, cx));
        }

        let mut stats = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap(px(16.0));
        if self.doc.is_some() {
            let words = self.text(cx).as_deref().map(word_count).unwrap_or(0);
            stats = stats.child(
                div()
                    .text_size(px(12.0))
                    .text_color(look.muted)
                    .child(words_label(words)),
            );
            if let Some(cursor) = self.cursor(cx) {
                stats = stats.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(look.muted)
                        .child(format!("Ln {}, Col {}", cursor.line + 1, cursor.column + 1)),
                );
            }
        }

        div()
            .w_full()
            .flex_shrink_0()
            .px(px(20.0))
            .py(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(icons::file(true, look))
            .child(title_row)
            .child(stats)
            .child(self.mode_switch(look, cx))
            .into_any_element()
    }

    fn unsaved_dot(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        let warning = look.warning;
        let hover_bg = with_alpha(warning, 0.16);
        div()
            .id("unsaved-dot")
            .flex_shrink_0()
            .px(px(4.0))
            .py(px(2.0))
            .rounded(px(6.0))
            .text_size(px(8.0))
            .text_color(warning)
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg))
            .tooltip(|_, cx| tooltip_view("Unsaved. Click to save (Ctrl+S)", cx))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                entity.update(cx, |app, cx| app.save(cx));
            })
            .child("●")
            .into_any_element()
    }

    fn mode_switch(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let entity_live = cx.entity();
        let entity_source = cx.entity();
        switch(
            look,
            segment(
                "mode-live",
                "Live",
                self.mode == Mode::Live,
                "Rendered notes. A selection shows source so you can copy it (Ctrl+E)",
                look,
                move |_, cx| {
                    entity_live.update(cx, |app, cx| app.set_mode(Mode::Live, cx));
                },
            ),
            segment(
                "mode-source",
                "Source",
                self.mode == Mode::Source,
                "Raw Markdown for the whole note (Ctrl+E)",
                look,
                move |_, cx| {
                    entity_source.update(cx, |app, cx| app.set_mode(Mode::Source, cx));
                },
            ),
        )
    }

    pub(super) fn notice_bar(&self, notice: &str, look: &Tokens) -> AnyElement {
        div()
            .w_full()
            .flex_shrink_0()
            .px(px(20.0))
            .py(px(8.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(12.0))
            .text_color(look.danger)
            .child(notice.to_owned())
            .into_any_element()
    }

    fn editor_pane(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let inner: AnyElement = match &self.doc {
            Some(Doc::Live(live)) => {
                let handle = live.read(cx).scroll_handle().clone();
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(live.clone())
                    .child(vertical_scrollbar(&handle, look, 6.0))
                    .into_any_element()
            }
            Some(Doc::Source(editor)) => {
                let handle = editor.read(cx).scroll_handle().clone();
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(editor.clone())
                    .child(vertical_scrollbar(&handle, look, 6.0))
                    .into_any_element()
            }
            None => self.empty_editor(look, cx),
        };

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(inner)
            .into_any_element()
    }

    fn empty_editor(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(primary_button(
                "empty-new-note",
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(icons::plus(look))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("New note"),
                    ),
                11.0,
                20.0,
                look,
                true,
                move |_, cx| {
                    entity.update(cx, |app, cx| app.start_new_note(cx));
                },
            ))
            .into_any_element()
    }

    fn backlinks_strip(&self, look: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let current = self.current.as_ref()?;
        let links = self.links.backlinks(current);
        if links.is_empty() {
            return None;
        }
        let header = self.backlinks_header(links.len(), look, cx);
        if !self.backlinks_open {
            return Some(header);
        }
        let rows: Vec<AnyElement> = links
            .into_iter()
            .enumerate()
            .map(|(i, link)| self.backlink_row(i, link, look, cx))
            .collect();

        Some(
            div()
                .flex()
                .flex_col()
                .w_full()
                .flex_shrink_0()
                .gap(px(4.0))
                .child(header)
                .child(
                    div()
                        .relative()
                        .w_full()
                        .max_h(px(112.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id("backlinks-scroll")
                                .w_full()
                                .max_h(px(112.0))
                                .overflow_y_scroll()
                                .track_scroll(&self.backlinks_scroll)
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .children(rows),
                        )
                        .child(vertical_scrollbar(&self.backlinks_scroll, look, 5.0)),
                )
                .into_any_element(),
        )
    }

    fn backlinks_header(&self, count: usize, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        let raised = look.raised;
        div()
            .id("backlinks-toggle")
            .w_full()
            .flex_shrink_0()
            .px(px(4.0))
            .py(px(2.0))
            .rounded(px(6.0))
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(raised))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(icons::chevron(self.backlinks_open, look))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child(backlinks_label(count)),
            )
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                entity.update(cx, |app, cx| app.toggle_backlinks(cx));
            })
            .into_any_element()
    }

    fn backlink_row(
        &self,
        index: usize,
        link: Backlink,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = link
            .from
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| link.from.display().to_string());
        let title = match &link.alias {
            Some(alias) => format!("{name} · {alias}"),
            None => name,
        };
        let title = if link.embed {
            format!("{title} · embed")
        } else {
            title
        };
        let entity = cx.entity();
        let target = link.from;
        let raised = look.raised;

        let mut col = div()
            .id(("backlink", index))
            .w_full()
            .flex_shrink_0()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(raised))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                entity.update(cx, |app, cx| app.open_file(target.clone(), cx));
            })
            .child(div().text_size(px(13.0)).text_color(look.ink).child(title));

        if !link.excerpt.is_empty() {
            col = col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(look.muted)
                    .child(link.excerpt),
            );
        }
        col.into_any_element()
    }
}
