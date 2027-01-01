//! Find literal text in the open note, without modifying its contents.

use std::ops::Range;

use gpui::{AnyElement, Context, div, prelude::*, px};
use regex::{Regex, RegexBuilder};

use super::style::subtle_button;
use super::{Doc, PendingFocus, ZariNotes};
use crate::editor::buffer::Position;
use crate::theme::Tokens;

#[derive(Default)]
pub(super) struct Find {
    query: String,
    pattern: Option<Regex>,
    matches: Vec<(usize, Range<usize>)>,
    active: Option<usize>,
}

impl Find {
    pub(super) fn set_query(&mut self, query: String, lines: &[String]) {
        self.pattern = if query.is_empty() {
            None
        } else {
            RegexBuilder::new(&regex::escape(&query))
                .case_insensitive(true)
                .build()
                .ok()
        };
        self.query = query;
        self.refresh_lines(lines);
        self.active = (!self.matches.is_empty()).then_some(0);
    }

    pub(super) fn refresh_lines(&mut self, lines: &[String]) {
        let Some(pattern) = &self.pattern else {
            self.matches.clear();
            self.active = None;
            return;
        };
        let mut matches = Vec::new();
        for (line, text) in lines.iter().enumerate() {
            matches.extend(pattern.find_iter(text).map(|m| (line, m.range())));
        }
        if self.matches != matches {
            self.matches = matches;
            // An edit may have moved or removed the result. Leave the writer's
            // caret alone; navigation will select a fresh result on demand.
            self.active = None;
        }
    }

    pub(super) fn step(&mut self, backwards: bool) {
        let count = self.matches.len();
        if count == 0 {
            return;
        }
        self.active = Some(match (self.active, backwards) {
            (None | Some(0), true) => count - 1,
            (Some(index), true) => index - 1,
            (None, false) => 0,
            (Some(index), false) => (index + 1) % count,
        });
    }

    pub(super) fn status(&self) -> String {
        match (self.query.is_empty(), self.active, self.matches.len()) {
            (true, _, _) => String::new(),
            (_, _, 0) => "No matches".into(),
            (_, Some(index), count) => format!("{} of {count}", index + 1),
            (_, None, 1) => "1 match".into(),
            (_, None, count) => format!("{count} matches"),
        }
    }

    pub(super) fn active_match(&self) -> Option<(Position, Range<usize>)> {
        let (line, range) = self.matches.get(self.active?)?;
        Some((Position::new(*line, range.start), range.clone()))
    }
}

impl ZariNotes {
    pub(super) fn open_find(&mut self, cx: &mut Context<Self>) {
        if self.doc.is_none() || self.create.is_some() || self.settings.open {
            return;
        }
        self.find.get_or_insert_with(Find::default);
        self.pending_focus = Some(PendingFocus::FindInput);
        cx.notify();
    }

    pub(super) fn change_find(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(lines) = self.doc_lines(cx) else {
            return;
        };
        let Some(find) = &mut self.find else {
            return;
        };
        find.set_query(query, &lines);
        self.reveal_find_match(cx);
        cx.notify();
    }

    pub(super) fn step_find(&mut self, backwards: bool, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        find.step(backwards);
        self.reveal_find_match(cx);
        self.pending_focus = Some(PendingFocus::FindInputKeepSelection);
        cx.notify();
    }

    pub(super) fn close_find(&mut self, cx: &mut Context<Self>) {
        if self.find.take().is_none() {
            return;
        }
        self.sync_find_highlight(cx);
        self.pending_focus = Some(PendingFocus::Editor);
        cx.notify();
    }

    pub(super) fn refresh_find(&mut self, cx: &mut Context<Self>) {
        if self.find.is_none() {
            return;
        }
        if let Some(lines) = self.doc_lines(cx)
            && let Some(find) = &mut self.find
        {
            find.refresh_lines(&lines);
        }
        self.sync_find_highlight(cx);
    }

    pub(super) fn find_match(&self) -> Option<(Position, Range<usize>)> {
        self.find.as_ref()?.active_match()
    }

    pub(super) fn reveal_find_match(&mut self, cx: &mut Context<Self>) {
        let active = self.find_match();
        self.sync_find_highlight(cx);
        let Some((position, _)) = active else {
            return;
        };
        self.history.close();
        match &self.doc {
            Some(Doc::Live(live)) => {
                live.update(cx, |v, cx| v.reveal_match(position, cx));
            }
            Some(Doc::Source(editor)) => {
                editor.update(cx, |ed, cx| ed.set_cursor(position, cx));
            }
            None => {}
        }
        self.last_snapshot = self.capture(cx);
    }

    pub(super) fn sync_find_highlight(&self, cx: &mut Context<Self>) {
        let active = self.find_match();
        match &self.doc {
            Some(Doc::Live(live)) => {
                live.update(cx, |v, cx| v.set_find_match(active, cx));
            }
            Some(Doc::Source(editor)) => {
                let local = active.map(|(pos, range)| (pos.line, range));
                editor.update(cx, |ed, cx| ed.set_find_match(local, cx));
            }
            None => {}
        }
    }

    fn doc_lines(&self, cx: &gpui::App) -> Option<Vec<String>> {
        match self.doc.as_ref()? {
            Doc::Live(live) => Some(live.read(cx).lines().to_vec()),
            Doc::Source(editor) => Some(editor.read(cx).lines().to_vec()),
        }
    }

    pub(super) fn find_bar(&self, look: &Tokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.find.as_ref()?;
        let has_matches = !find.matches.is_empty();
        let entity_prev = cx.entity();
        let entity_next = cx.entity();
        let entity_close = cx.entity();

        Some(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(20.0))
                .py(px(8.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().min_w_0().child(self.find_input.clone()))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.0))
                        .text_color(look.muted)
                        .child(find.status()),
                )
                .child(subtle_button(
                    "find-prev",
                    div().text_size(px(13.0)).child("Previous"),
                    6.0,
                    9.0,
                    look,
                    has_matches,
                    move |_, cx| {
                        entity_prev.update(cx, |app, cx| app.step_find(true, cx));
                    },
                ))
                .child(subtle_button(
                    "find-next",
                    div().text_size(px(13.0)).child("Next"),
                    6.0,
                    9.0,
                    look,
                    has_matches,
                    move |_, cx| {
                        entity_next.update(cx, |app, cx| app.step_find(false, cx));
                    },
                ))
                .child(subtle_button(
                    "find-close",
                    div().text_size(px(13.0)).child("Close"),
                    6.0,
                    9.0,
                    look,
                    true,
                    move |_, cx| {
                        entity_close.update(cx, |app, cx| app.close_find(cx));
                    },
                ))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::split_lines;

    #[test]
    fn find_is_literal_and_case_insensitive_with_utf8_byte_offsets() {
        let mut find = Find::default();
        let lines = split_lines("🍵 CAFÉ. Caféx\r\ncafé.");
        find.set_query("Café.".into(), &lines);
        assert_eq!(find.matches, [(0, 5..11), (1, 0..6)]);
        assert_eq!(find.status(), "1 of 2");
    }

    #[test]
    fn navigation_wraps_and_updates_status() {
        let mut find = Find::default();
        let lines = split_lines("first CAT\nsecond cat");
        find.set_query("cat".into(), &lines);
        assert_eq!(find.active_match(), Some((Position::new(0, 6), 6..9)));

        find.step(true);
        assert_eq!(find.active_match(), Some((Position::new(1, 7), 7..10)));
        assert_eq!(find.status(), "2 of 2");

        find.step(false);
        assert_eq!(find.active_match(), Some((Position::new(0, 6), 6..9)));
        assert_eq!(find.status(), "1 of 2");
    }

    #[test]
    fn source_search_uses_normalized_line_endings() {
        let mut find = Find::default();
        let lines = split_lines("prefix\r🍵 target\r\nlast target");
        find.set_query("target".into(), &lines);
        assert_eq!(find.active_match(), Some((Position::new(1, 5), 5..11)));
        find.step(false);
        assert_eq!(find.active_match(), Some((Position::new(2, 5), 5..11)));
    }

    #[test]
    fn editing_updates_results_without_moving_the_caret() {
        let mut find = Find::default();
        find.set_query("cat".into(), &split_lines("cat"));
        assert_eq!(find.status(), "1 of 1");
        find.refresh_lines(&split_lines("at"));
        assert_eq!(find.status(), "No matches");
        assert!(find.active_match().is_none());
    }
}
