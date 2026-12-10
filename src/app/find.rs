//! Find literal text in the open note, without modifying its contents.

use std::ops::Range;

use iced::widget::text_editor::{Action, Cursor, Motion, Position};
use iced::widget::{button, container, operation, row, text, text_input};
use iced::{Element, Fill, Task};
use regex::{Regex, RegexBuilder};

use super::style::{field_style, rounded_subtle};
use super::{App, Doc, Message, SOURCE_EDITOR_ID};

pub(super) const FIND_INPUT_ID: &str = "note-find-input";

#[derive(Default)]
pub(super) struct Find {
    query: String,
    pattern: Option<Regex>,
    matches: Vec<(usize, Range<usize>)>,
    active: Option<usize>,
}

impl Find {
    fn set_query(&mut self, query: String, doc: &Doc) {
        self.pattern = if query.is_empty() {
            None
        } else {
            RegexBuilder::new(&regex::escape(&query))
                .case_insensitive(true)
                .build()
                .ok()
        };
        self.query = query;
        self.refresh(doc);
        self.active = (!self.matches.is_empty()).then_some(0);
    }

    pub(super) fn refresh(&mut self, doc: &Doc) {
        let Some(pattern) = &self.pattern else {
            self.matches.clear();
            self.active = None;
            return;
        };
        let mut matches = Vec::new();
        let mut add_line = |line, text: &str| {
            matches.extend(pattern.find_iter(text).map(|m| (line, m.range())));
        };
        match doc {
            Doc::Live(live) => {
                for (line, text) in live.lines().enumerate() {
                    add_line(line, text);
                }
            }
            Doc::Source(content) => {
                for (line, source) in content.lines().enumerate() {
                    add_line(line, &source.text);
                }
            }
        }
        if self.matches != matches {
            self.matches = matches;
            // An edit may have moved or removed the result. Leave the writer's
            // caret alone; navigation will select a fresh result on demand.
            self.active = None;
        }
    }

    fn step(&mut self, backwards: bool) {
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

    fn status(&self) -> String {
        match (self.query.is_empty(), self.active, self.matches.len()) {
            (true, _, _) => String::new(),
            (_, _, 0) => "No matches".into(),
            (_, Some(index), count) => format!("{} of {count}", index + 1),
            (_, None, 1) => "1 match".into(),
            (_, None, count) => format!("{count} matches"),
        }
    }
}

impl App {
    pub(super) fn request_history(&mut self, undo: bool) -> Task<Message> {
        if self.find.is_none() {
            return if undo { self.undo() } else { self.redo() };
        }
        // TextInput does not consume undo/redo. A shortcut pressed in Find
        // must not modify the note, regardless of which binding received it.
        operation::is_focused(FIND_INPUT_ID).then(move |focused| {
            if focused {
                Task::none()
            } else {
                Task::done(Message::ApplyHistory { undo })
            }
        })
    }

    pub(super) fn open_find(&mut self) -> Task<Message> {
        if self.doc.is_none() || self.create.is_some() || self.settings.open {
            return Task::none();
        }
        self.find.get_or_insert_with(Find::default);
        operation::focus(FIND_INPUT_ID).chain(operation::select_all(FIND_INPUT_ID))
    }

    pub(super) fn change_find(&mut self, query: String) -> Task<Message> {
        let (Some(doc), Some(find)) = (&self.doc, &mut self.find) else {
            return Task::none();
        };
        find.set_query(query, doc);
        self.reveal_find_match()
    }

    pub(super) fn step_find(&mut self, backwards: bool) -> Task<Message> {
        let Some(find) = &mut self.find else {
            return Task::none();
        };
        find.step(backwards);
        Task::batch([self.reveal_find_match(), operation::focus(FIND_INPUT_ID)])
    }

    pub(super) fn close_find(&mut self) -> Task<Message> {
        if self.find.take().is_none() {
            return Task::none();
        }
        match &self.doc {
            Some(Doc::Live(live)) => live.focus().map(Message::Live),
            Some(Doc::Source(_)) => operation::focus(SOURCE_EDITOR_ID),
            None => Task::none(),
        }
    }

    pub(super) fn find_match(&self) -> Option<(Position, Range<usize>)> {
        let find = self.find.as_ref()?;
        let (line, range) = find.matches.get(find.active?)?;
        Some((
            Position {
                line: *line,
                column: range.start,
            },
            range.clone(),
        ))
    }

    pub(super) fn reveal_find_match(&mut self) -> Task<Message> {
        let Some((position, _)) = self.find_match() else {
            return Task::none();
        };
        self.history.close();
        match &mut self.doc {
            Some(Doc::Live(live)) => live.reveal_match(position).map(Message::Live),
            Some(Doc::Source(content)) => {
                if content.cursor().selection.is_some() {
                    content.perform(Action::Move(Motion::Home));
                }
                content.move_to(Cursor {
                    position,
                    selection: None,
                });
                Task::none()
            }
            None => Task::none(),
        }
    }

    pub(super) fn find_bar(&self) -> Option<Element<'_, Message>> {
        let find = self.find.as_ref()?;
        let has_matches = !find.matches.is_empty();
        let step = |label, backwards| {
            button(text(label).size(13))
                .padding([6, 9])
                .style(rounded_subtle)
                .on_press_maybe(has_matches.then_some(Message::FindStep { backwards }))
        };
        Some(
            container(
                row![
                    text_input("Find in note…", &find.query)
                        .id(FIND_INPUT_ID)
                        .on_input(Message::FindChanged)
                        .on_submit(Message::FindStep { backwards: false })
                        .size(14)
                        .padding([6, 10])
                        .width(Fill)
                        .style(field_style),
                    text(find.status()).size(12).color(self.look().muted),
                    step("Previous", true),
                    step("Next", false),
                    button(text("Close").size(13))
                        .padding([6, 9])
                        .style(rounded_subtle)
                        .on_press(Message::CloseFind),
                ]
                .spacing(8)
                .align_y(iced::Center),
            )
            .padding([8, 20])
            .width(Fill)
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Mode;

    #[test]
    fn find_is_literal_and_case_insensitive_with_utf8_byte_offsets() {
        let mut find = Find::default();
        let doc = Doc::Source(iced::widget::text_editor::Content::with_text(
            "🍵 CAFÉ. Caféx\r\ncafé.",
        ));
        find.set_query("Café.".into(), &doc);
        assert_eq!(find.matches, [(0, 5..11), (1, 0..6)]);
        assert_eq!(find.status(), "1 of 2");
    }

    #[test]
    fn navigation_wraps_and_does_not_edit_in_either_mode() {
        for mode in [Mode::Live, Mode::Source] {
            let (mut app, _) = App::new();
            app.mode = mode;
            let note = "first CAT\nsecond cat";
            let _ = app.load(note, Position { line: 0, column: 0 });
            app.saved = app.text();
            let _ = app.update(Message::OpenFind);
            let _ = app.update(Message::FindChanged("cat".into()));
            assert_eq!(app.cursor(), Some(Position { line: 0, column: 6 }));
            let _ = app.update(Message::FindStep { backwards: true });
            assert_eq!(app.cursor(), Some(Position { line: 1, column: 7 }));
            let _ = app.update(Message::FindStep { backwards: false });
            assert_eq!(app.cursor(), Some(Position { line: 0, column: 6 }));
            assert_eq!(app.text(), app.saved);
            assert!(!app.dirty);
            let _ = app.update(Message::CloseOverlay);
            assert!(app.find.is_none());
        }
    }

    #[test]
    fn source_search_uses_editor_line_endings() {
        let (mut app, _) = App::new();
        app.mode = Mode::Source;
        let _ = app.load(
            "prefix\r🍵 target\r\nlast target",
            Position { line: 0, column: 0 },
        );
        let _ = app.update(Message::OpenFind);
        let _ = app.update(Message::FindChanged("target".into()));
        assert_eq!(
            app.find_match(),
            Some((Position { line: 1, column: 5 }, 5..11))
        );
        assert_eq!(app.cursor(), Some(Position { line: 1, column: 5 }));
        let _ = app.update(Message::FindStep { backwards: false });
        assert_eq!(app.cursor(), Some(Position { line: 2, column: 5 }));
    }

    #[test]
    fn editing_updates_results_without_moving_the_caret() {
        let (mut app, _) = App::new();
        app.mode = Mode::Source;
        let _ = app.load("cat", Position { line: 0, column: 0 });
        let _ = app.update(Message::OpenFind);
        let _ = app.update(Message::FindChanged("cat".into()));
        let _ = app.update(Message::Edit(Action::Edit(
            iced::widget::text_editor::Edit::Delete,
        )));
        assert_eq!(app.find.as_ref().unwrap().status(), "No matches");
        assert!(app.find_match().is_none());
        assert_eq!(app.cursor(), Some(Position { line: 0, column: 0 }));
    }

    #[test]
    fn find_requires_an_open_note_and_closing_the_note_clears_it() {
        let (mut app, _) = App::new();
        let _ = app.update(Message::OpenFind);
        assert!(app.find.is_none());
        let _ = app.load("a note", Position { line: 0, column: 0 });
        let _ = app.update(Message::OpenFind);
        assert!(app.find.is_some());
        app.close_note();
        assert!(app.find.is_none());
    }
}
