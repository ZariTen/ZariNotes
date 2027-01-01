use crate::editor::buffer::{Motion, Position, Selection};

use super::split::{estimate_column, split};
use super::*;

fn lines(s: &str) -> Vec<String> {
    s.split('\n').map(str::to_owned).collect()
}

#[test]
fn split_groups_multiline_constructs() {
    let doc = lines(
        "---\ntitle: x\n---\n# H\n\n```rs\nfn a() {}\n```\n| a | b |\n|---|---|\n| 1 | 2 |\ntext",
    );
    let kinds = split(&doc);
    assert_eq!(
        kinds,
        [
            (0..3, Kind::FrontMatter),
            (3..4, Kind::Markdown),
            (4..5, Kind::Blank),
            (5..8, Kind::Fence),
            (8..11, Kind::Table),
            (11..12, Kind::Markdown),
        ]
    );
}

#[test]
fn typing_enter_moves_active_segment() {
    let mut live = LiveState::new("hello", Position::new(0, 5));
    live.editor.insert_newline();
    let changed = live.sync_from_editor(live.editor.lines().to_vec(), live.editor.selection());
    assert!(changed);
    live.editor.insert_char('x');
    live.sync_from_editor(live.editor.lines().to_vec(), live.editor.selection());
    assert_eq!(live.text(), "hello\nx");
    assert_eq!(live.cursor(), Position::new(1, 1));
    assert_eq!(live.active, 1);
}

#[test]
fn merge_up_joins_lines() {
    let mut live = LiveState::new("ab\ncd", Position::new(1, 0));
    assert!(live.merge_up());
    assert_eq!(live.text(), "abcd");
    assert_eq!(live.cursor(), Position::new(0, 2));
}

#[test]
fn toggle_task() {
    let mut live = LiveState::new("- [ ] a\nb", Position::new(1, 0));
    assert!(live.toggle_task(0));
    assert_eq!(live.text(), "- [x] a\nb");
}

#[test]
fn shift_down_can_cross_more_than_one_line() {
    let mut live = LiveState::new("a\nb\nc", Position::new(0, 0));
    live.extend_by(Motion::Down);
    live.extend_by(Motion::Down);
    assert_eq!(live.cursor(), Position::new(2, 0));
    assert_eq!(live.selected_text().as_deref(), Some("a\nb\n"));
}

#[test]
fn shift_up_selects_the_previous_line() {
    let mut live = LiveState::new("one\ntwo", Position::new(1, 0));
    live.extend_by(Motion::Up);
    assert_eq!(live.cursor(), Position::new(0, 0));
    assert_eq!(live.selected_text().as_deref(), Some("one\n"));
}

#[test]
fn shift_down_from_end_of_line_includes_the_next_line() {
    let mut live = LiveState::new("one\ntwo", Position::new(0, 3));
    live.extend_by(Motion::Down);
    assert_eq!(live.selected_text().as_deref(), Some("\ntwo"));
}

#[test]
fn select_all_covers_every_line() {
    let mut live = LiveState::new("one\ntwo\nthree", Position::new(1, 1));
    live.select_all();
    assert_eq!(live.selected_text().as_deref(), Some("one\ntwo\nthree"));
}

#[test]
fn deleting_a_cross_line_selection_removes_those_lines() {
    let mut live = LiveState::new("one\ntwo\nthree", Position::new(0, 0));
    live.extend_by(Motion::Down);
    live.editor.delete();
    live.sync_from_editor(live.editor.lines().to_vec(), live.editor.selection());
    assert_eq!(live.text(), "two\nthree");
    assert_eq!(live.cursor(), Position::new(0, 0));
}

#[test]
fn dragging_onto_the_next_line_selects_it() {
    let mut live = LiveState::new("one\ntwo", Position::new(0, 3));
    live.dragging = true;
    live.editor.set_cursor(Position::ZERO);
    live.hover_segment(1, (10_000.0, 0.0));
    let sel = live.selected_text().expect("selection");
    assert!(sel.contains('\n'), "{sel:?}");
    assert!(sel.contains("two"), "{sel:?}");
}

#[test]
fn shift_click_selects_from_the_cursor() {
    let mut live = LiveState::new("one\ntwo", Position::new(0, 0));
    live.activate(1, Some((10_000.0, 0.0)), true);
    assert_eq!(live.selected_text().as_deref(), Some("one\ntwo"));
}

#[test]
fn shift_down_selects_across_lines_until_the_cursor_moves() {
    let mut live = LiveState::new("one\ntwo", Position::new(0, 0));
    live.extend_by(Motion::Down);
    assert_eq!(live.cursor(), Position::new(1, 0));
    assert_eq!(live.selected_text().as_deref(), Some("one\n"));
    assert!(live.editor.line_count() > 1);

    let shrank = live.sync_selection_from_editor(Selection::caret(Position::ZERO));
    assert!(shrank);
    assert_eq!(live.editor.line_count(), 1);
    assert!(!live.has_selection());
    assert_eq!(live.text(), "one\ntwo");
}

#[test]
fn selecting_words_on_one_line_keeps_the_selection() {
    let mut live = LiveState::new("alpha beta gamma", Position::new(0, 0));
    live.editor.move_cursor(Motion::WordRight, true);
    assert_eq!(live.editor.line_count(), 1);
    assert_eq!(live.selected_text().as_deref(), Some("alpha"));
    live.dragging = true;
    live.editor.set_cursor(Position::ZERO);
    let _ = live.drag_end();
    live.editor.insert_char('Z');
    live.sync_from_editor(live.editor.lines().to_vec(), live.editor.selection());
    assert!(live.text().contains('Z'), "{}", live.text());
    assert_eq!(live.editor.line_count(), 1);
}

#[test]
fn click_column_skips_markup() {
    // "a **bold** word": visible "a bold word"; 3rd visible char ('o' of bold)
    let raw = "a **bold** word";
    let col = estimate_column(raw, TEXT_SIZE * 0.5 * 3.0);
    assert_eq!(&raw[col..col + 1], "o");
}

/// A note with one image on line 0 and the cursor on line 1, mid corner drag.
fn resizing(width: f32, x: f32) -> LiveState {
    let mut live = LiveState::new("![](.images/a.png)\nnext", Position::new(1, 0));
    live.start_resize(0, ".images/a.png".into(), width, x);
    live
}

#[test]
fn resize_writes_the_width_on_release_and_leaves_the_cursor() {
    let mut live = resizing(480.0, 10.0);
    assert!(live.resize_to(40.0));
    assert_eq!(live.text(), "![](.images/a.png)\nnext");
    assert!(live.is_resizing());
    let outcome = live.drag_end();
    assert_eq!(live.text(), "![](.images/a.png?w=510)\nnext");
    assert_eq!(outcome, DragEndOutcome::Resize { changed: true });
    assert_eq!(live.cursor(), Position::new(1, 0));
    assert!(!live.is_resizing());
}

#[test]
fn a_click_on_the_handle_does_not_rewrite_the_line() {
    let mut live = resizing(480.0, 10.0);
    let outcome = live.drag_end();
    assert_eq!(live.text(), "![](.images/a.png)\nnext");
    assert_eq!(outcome, DragEndOutcome::Resize { changed: false });
}

#[test]
fn resize_stops_at_the_minimum_width() {
    let mut live = resizing(200.0, 0.0);
    assert!(live.resize_to(-1000.0));
    let _ = live.drag_end();
    assert_eq!(live.text(), "![](.images/a.png?w=64)\nnext");
}
