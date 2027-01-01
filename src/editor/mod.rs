//! Native GPUI text editing primitives: multi-line UTF-8 text buffer,
//! single-line [`TextInput`], and syntax-highlighted [`MarkdownEditor`].

pub mod buffer;
pub mod code_editor;
pub mod text_input;

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, actions};

pub use buffer::{Motion, Position, Selection, TextBuffer};
pub use code_editor::{EdgeEvent, EditorEvent, EditorMode, MarkdownEditor};
pub use text_input::{TextInput, TextInputEvent};

actions!(
    editor,
    [
        Backspace,
        Delete,
        BackspaceWord,
        DeleteWord,
        Enter,
        ShiftEnter,
        Tab,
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
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Copy,
        Cut,
        Paste,
    ]
);

/// Build a [`KeyBinding`] resolving `secondary-` (`cmd-` on macOS, `ctrl-` on
/// Linux/Windows) using the host platform.
pub fn bind(pattern: &str, action: impl Action, context: Option<&str>, cx: &App) -> KeyBinding {
    let predicate: Option<Rc<KeyBindingContextPredicate>> =
        context.map(|ctx| KeyBindingContextPredicate::parse(ctx).unwrap().into());
    KeyBinding::load(pattern, Box::new(action), predicate, false, None, cx)
        .unwrap_or_else(|err| panic!("invalid keybinding {pattern:?}: {err}"))
}

/// Register keybindings shared by single-line inputs and multi-line editors.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some("TextInput || MarkdownEditor");
    let multi = Some("MarkdownEditor");
    let single = Some("TextInput");

    let mut bindings = vec![
        bind("backspace", Backspace, ctx, cx),
        bind("delete", Delete, ctx, cx),
        bind("secondary-backspace", BackspaceWord, ctx, cx),
        bind("secondary-delete", DeleteWord, ctx, cx),
        bind("left", Left, ctx, cx),
        bind("right", Right, ctx, cx),
        bind("shift-left", SelectLeft, ctx, cx),
        bind("shift-right", SelectRight, ctx, cx),
        bind("home", Home, ctx, cx),
        bind("end", End, ctx, cx),
        bind("shift-home", SelectHome, ctx, cx),
        bind("shift-end", SelectEnd, ctx, cx),
        bind("secondary-a", SelectAll, ctx, cx),
        bind("secondary-c", Copy, ctx, cx),
        bind("secondary-x", Cut, ctx, cx),
        // Single-line inputs handle plain text paste directly. Multi-line
        // Markdown editors let the root app intercept `secondary-v` for images.
        bind("secondary-v", Paste, single, cx),
        bind("enter", Enter, ctx, cx),
        bind("shift-enter", ShiftEnter, single, cx),
        // Multi-line navigation & editing.
        bind("tab", Tab, multi, cx),
        bind("up", Up, multi, cx),
        bind("down", Down, multi, cx),
        bind("shift-up", SelectUp, multi, cx),
        bind("shift-down", SelectDown, multi, cx),
        bind("pageup", PageUp, multi, cx),
        bind("pagedown", PageDown, multi, cx),
        bind("shift-pageup", SelectPageUp, multi, cx),
        bind("shift-pagedown", SelectPageDown, multi, cx),
        bind("secondary-home", DocumentStart, multi, cx),
        bind("secondary-end", DocumentEnd, multi, cx),
        bind("secondary-shift-home", SelectDocumentStart, multi, cx),
        bind("secondary-shift-end", SelectDocumentEnd, multi, cx),
    ];

    // Word motion: Alt+Arrow on macOS, Ctrl+Arrow on Linux/Windows.
    if cfg!(target_os = "macos") {
        bindings.extend([
            bind("alt-left", WordLeft, ctx, cx),
            bind("alt-right", WordRight, ctx, cx),
            bind("alt-shift-left", SelectWordLeft, ctx, cx),
            bind("alt-shift-right", SelectWordRight, ctx, cx),
            bind("alt-backspace", BackspaceWord, ctx, cx),
            bind("alt-delete", DeleteWord, ctx, cx),
            bind("cmd-left", Home, ctx, cx),
            bind("cmd-right", End, ctx, cx),
            bind("cmd-shift-left", SelectHome, ctx, cx),
            bind("cmd-shift-right", SelectEnd, ctx, cx),
            bind("cmd-up", DocumentStart, multi, cx),
            bind("cmd-down", DocumentEnd, multi, cx),
            bind("cmd-shift-up", SelectDocumentStart, multi, cx),
            bind("cmd-shift-down", SelectDocumentEnd, multi, cx),
        ]);
    } else {
        bindings.extend([
            bind("ctrl-left", WordLeft, ctx, cx),
            bind("ctrl-right", WordRight, ctx, cx),
            bind("ctrl-shift-left", SelectWordLeft, ctx, cx),
            bind("ctrl-shift-right", SelectWordRight, ctx, cx),
        ]);
    }

    cx.bind_keys(bindings);
}
