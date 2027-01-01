//! Undo and redo for the open note.
//!
//! Snapshots capture the whole note so live preview segment rebuilds and
//! Live <-> Source mode switches preserve full editing history.
//!
//! Consecutive inserts coalesce into a word (a trailing space stays with the
//! word). Consecutive backspaces coalesce, and so do consecutive deletes.
//! Enter, paste, and any edit that replaces a selection are their own step.

use crate::editor::Position;

const LIMIT: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Insert,
    /// Whitespace that closed an insert, or a run of spaces on its own (a tab).
    Space,
    Backspace,
    Delete,
}

/// What an edit does, for grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Insert(char),
    Backspace,
    Delete,
    /// Paste, enter, a selection replacement, a task toggle. Never coalesced.
    Other,
}

/// How an editor event should affect the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Edit(EditKind),
    /// The caret moved. The next edit starts a new step.
    Moved,
    /// Scroll, modifiers, and the like.
    Ignore,
}

/// A new undo step isn't committed until the note actually changes.
pub struct NewStep(Option<Group>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub text: String,
    pub cursor: Position,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    grouping: Option<Group>,
}

impl History {
    /// Continuing an open group needs no snapshot. A trailing space belongs
    /// to the previous word, but typing after it starts the next word.
    pub fn begin(&mut self, kind: EditKind) -> Option<NewStep> {
        let group = match kind {
            EditKind::Insert(c) if c.is_whitespace() => Group::Space,
            EditKind::Insert(_) => Group::Insert,
            EditKind::Backspace => Group::Backspace,
            EditKind::Delete => Group::Delete,
            EditKind::Other => return Some(NewStep(None)),
        };
        if self.grouping == Some(group)
            || matches!((self.grouping, group), (Some(Group::Insert), Group::Space))
        {
            self.grouping = Some(group);
            return None;
        }
        Some(NewStep(Some(group)))
    }

    pub fn commit(&mut self, step: NewStep, before: Snapshot) {
        self.grouping = step.0;
        self.redo.clear();
        self.undo.push(before);
        if self.undo.len() > LIMIT {
            self.undo.drain(0..self.undo.len() - LIMIT);
        }
    }

    pub fn close(&mut self) {
        self.grouping = None;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        self.grouping = None;
        let prev = self.undo.pop()?;
        self.redo.push(current);
        Some(prev)
    }

    pub fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        self.grouping = None;
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(column: usize) -> Position {
        Position { line: 0, column }
    }

    fn snap(text: &str, column: usize) -> Snapshot {
        Snapshot {
            text: text.into(),
            cursor: at(column),
        }
    }

    fn apply(history: &mut History, kind: EditKind, text: &mut String, next: &str) {
        if let Some(step) = history.begin(kind)
            && text != next
        {
            history.commit(step, snap(text, text.len()));
        }
        *text = next.into();
    }

    #[test]
    fn a_word_and_its_trailing_space_is_one_step() {
        let mut history = History::default();
        let mut text = String::new();
        for c in "hi there".chars() {
            let mut next = text.clone();
            next.push(c);
            apply(&mut history, EditKind::Insert(c), &mut text, &next);
        }

        let prev = history.undo(snap(&text, text.len())).unwrap();
        assert_eq!(prev.text, "hi ");
        let prev = history.undo(snap(&prev.text, prev.text.len())).unwrap();
        assert_eq!(prev.text, "");
        assert!(history.undo(snap("", 0)).is_none());
    }

    #[test]
    fn tab_is_one_step() {
        let mut history = History::default();
        let mut text = String::new();
        for _ in 0..4 {
            let mut next = text.clone();
            next.push(' ');
            apply(&mut history, EditKind::Insert(' '), &mut text, &next);
        }
        let prev = history.undo(snap(&text, 4)).unwrap();
        assert_eq!(prev.text, "");
        assert!(history.undo(snap("", 0)).is_none());
    }

    #[test]
    fn moving_the_caret_splits_the_group() {
        let mut history = History::default();
        let mut text = String::new();
        apply(&mut history, EditKind::Insert('a'), &mut text, "a");
        history.close();
        apply(&mut history, EditKind::Insert('b'), &mut text, "ab");
        let prev = history.undo(snap("ab", 2)).unwrap();
        assert_eq!(prev.text, "a");
    }

    #[test]
    fn backspace_does_not_join_an_insert() {
        let mut history = History::default();
        let mut text = String::new();
        apply(&mut history, EditKind::Insert('a'), &mut text, "a");
        apply(&mut history, EditKind::Insert('b'), &mut text, "ab");
        apply(&mut history, EditKind::Backspace, &mut text, "a");
        let prev = history.undo(snap("a", 1)).unwrap();
        assert_eq!(prev.text, "ab");
    }

    #[test]
    fn an_edit_after_undo_drops_redo() {
        let mut history = History::default();
        let mut text = String::new();
        apply(&mut history, EditKind::Insert('a'), &mut text, "a");
        text = history.undo(snap("a", 1)).unwrap().text;
        apply(&mut history, EditKind::Insert('b'), &mut text, "b");
        assert!(history.redo(snap("b", 1)).is_none());
    }

    #[test]
    fn redo_restores_what_undo_removed() {
        let mut history = History::default();
        let mut text = String::from("one");
        apply(&mut history, EditKind::Other, &mut text, "two");
        let prev = history.undo(snap("two", 3)).unwrap();
        assert_eq!(prev.text, "one");
        let next = history.redo(snap(&prev.text, 3)).unwrap();
        assert_eq!(next.text, "two");
    }
}
