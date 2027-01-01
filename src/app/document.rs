//! Open, save, undo/redo, mode switching, and link navigation for the open note.

use std::path::{Path, PathBuf};

use gpui::{App, Context, prelude::*};

use super::{Doc, Mode, PendingFocus, ZariNotes};
use crate::editor::buffer::Position;
use crate::editor::code_editor::{EditorEvent, EditorMode, MarkdownEditor};
use crate::history::{EditKind, Snapshot};
use crate::links::{self, Resolved};
use crate::live::{LiveEvent, LiveView};

impl ZariNotes {
    /// Scan the workspace directory and index links on GPUI's background thread pool.
    pub(super) fn scan(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let scanned = cx
                .background_executor()
                .spawn(async move { links::scan(&workspace) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.tree = scanned.tree;
                app.links = scanned.index;
                app.notice = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn expand_ancestors(&mut self, rel: &Path) {
        let mut dir = rel.parent();
        while let Some(folder) = dir.filter(|folder| !folder.as_os_str().is_empty()) {
            self.expanded.insert(folder.to_path_buf());
            dir = folder.parent();
        }
    }

    pub(super) fn open_file(&mut self, rel: PathBuf, cx: &mut Context<Self>) {
        if self.current.as_ref() == Some(&rel) {
            return;
        }
        self.save_if_dirty(cx);
        let Some(workspace) = &self.workspace else {
            return;
        };
        match std::fs::read_to_string(workspace.join(&rel)) {
            Ok(body) => self.show_opened(rel, &body, cx),
            Err(error) => {
                self.notice = Some(format!("Failed to open {}: {error}", rel.display()));
                cx.notify();
            }
        }
    }

    fn show_opened(&mut self, rel: PathBuf, body: &str, cx: &mut Context<Self>) {
        self.notice = None;
        self.find = None;
        self.expand_ancestors(&rel);
        self.current = Some(rel);
        self.history.clear();
        self.dirty = false;
        self.load(body, Position::ZERO, cx);
        self.saved = self.text(cx);
        self.last_snapshot = self.capture(cx);
        cx.notify();
    }

    /// Load `text` into an editor for the current mode.
    pub(super) fn load(&mut self, text: &str, cursor: Position, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Live => self.load_live(text, cursor, cx),
            Mode::Source => self.load_source(text, cursor, cx),
        }
        self.pending_focus = Some(PendingFocus::Editor);
    }

    fn load_live(&mut self, text: &str, cursor: Position, cx: &mut Context<Self>) {
        let note_dir = self.note_dir();
        let live = cx.new(|cx| LiveView::new(text, cursor, note_dir, cx));
        let sub = cx.subscribe(&live, |this, _, event: &LiveEvent, cx| match event {
            LiveEvent::Edited(kind) => this.record_post_edit(*kind, cx),
            LiveEvent::SelectionChanged => {
                this.history.close();
                this.last_snapshot = this.capture(cx);
                cx.notify();
            }
            LiveEvent::Link(url) => this.open_link(url, cx),
        });
        self.doc = Some(Doc::Live(live));
        self.doc_sub = Some(sub);
    }

    fn load_source(&mut self, text: &str, cursor: Position, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| {
            let mut ed = MarkdownEditor::new(EditorMode::Source, cx);
            ed.set_text_and_cursor(text, cursor, cx);
            ed
        });
        let sub = cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| match event {
            EditorEvent::Edited(kind) => this.record_post_edit(*kind, cx),
            EditorEvent::SelectionChanged => {
                this.history.close();
                this.last_snapshot = this.capture(cx);
                cx.notify();
            }
            EditorEvent::Edge(_) => {}
        });
        self.doc = Some(Doc::Source(editor));
        self.doc_sub = Some(sub);
    }

    pub(super) fn text(&self, cx: &App) -> Option<String> {
        match self.doc.as_ref()? {
            Doc::Live(live) => Some(live.read(cx).text()),
            Doc::Source(editor) => Some(editor.read(cx).text()),
        }
    }

    pub(super) fn cursor(&self, cx: &App) -> Option<Position> {
        match self.doc.as_ref()? {
            Doc::Live(live) => Some(live.read(cx).cursor()),
            Doc::Source(editor) => Some(editor.read(cx).cursor()),
        }
    }

    pub(super) fn capture(&self, cx: &App) -> Option<Snapshot> {
        Some(Snapshot {
            text: self.text(cx)?,
            cursor: self.cursor(cx)?,
        })
    }

    pub(super) fn sync_dirty(&mut self, text: Option<&str>) {
        self.dirty = text != self.saved.as_deref();
    }

    pub(super) fn record_post_edit(&mut self, kind: EditKind, cx: &mut Context<Self>) {
        let after = self.capture(cx);
        let after_text = after.as_ref().map(|s| s.text.as_str());
        if let Some(before) = self.last_snapshot.clone()
            && after_text != Some(before.text.as_str())
            && let Some(step) = self.history.begin(kind)
        {
            self.history.commit(step, before);
        }
        self.last_snapshot = after;
        let current_text = self.text(cx);
        self.sync_dirty(current_text.as_deref());
        self.refresh_find(cx);
        cx.notify();
    }

    pub(super) fn paste_plain_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        match &self.doc {
            Some(Doc::Live(live)) => {
                live.update(cx, |v, cx| v.paste_text(text, cx));
            }
            Some(Doc::Source(editor)) => {
                editor.update(cx, |ed, cx| {
                    ed.paste_text(text, cx);
                });
            }
            None => {}
        }
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        self.step_history(true, cx);
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        self.step_history(false, cx);
    }

    fn step_history(&mut self, undo: bool, cx: &mut Context<Self>) {
        let Some(current) = self.capture(cx) else {
            return;
        };
        let snap = if undo {
            self.history.undo(current)
        } else {
            self.history.redo(current)
        };
        let Some(snap) = snap else {
            return;
        };
        self.load(&snap.text, snap.cursor, cx);
        let text = self.text(cx);
        self.sync_dirty(text.as_deref());
        self.refresh_find(cx);
        self.last_snapshot = self.capture(cx);
        cx.notify();
    }

    pub(super) fn toggle_mode(&mut self, cx: &mut Context<Self>) {
        self.mode = match self.mode {
            Mode::Live => Mode::Source,
            Mode::Source => Mode::Live,
        };
        let (Some(text), Some(cursor)) = (self.text(cx), self.cursor(cx)) else {
            cx.notify();
            return;
        };
        self.load(&text, cursor, cx);
        self.last_snapshot = self.capture(cx);
        if self.find.is_some() {
            self.refresh_find(cx);
            if self.find_match().is_some() {
                self.reveal_find_match(cx);
            }
            self.pending_focus = Some(PendingFocus::FindInputKeepSelection);
        }
        cx.notify();
    }

    /// Follow a link clicked in the preview: other notes open in the app,
    /// everything else goes to the platform URL handler.
    pub(super) fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        if links::Index::is_wiki_url(url) {
            self.open_wiki(url, cx);
            return;
        }
        if links::is_external_url(url) {
            cx.open_url(url);
            self.notice = None;
            cx.notify();
            return;
        }
        if let Some(rel) = note_path(self.current.as_deref(), url) {
            self.open_workspace_note(rel, cx);
        }
    }

    fn open_wiki(&mut self, url: &str, cx: &mut Context<Self>) {
        let Some(resolved) = self.links.resolve_wiki_url(url) else {
            return;
        };
        match resolved {
            Resolved::Note { path, .. } => self.open_workspace_note(path, cx),
            Resolved::Heading(_) => {}
            Resolved::Ambiguous { target, matches } => {
                let names = matches
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.notice = Some(format!("“{target}” matches more than one note: {names}"));
                cx.notify();
            }
            Resolved::Missing { target } => {
                self.notice = Some(format!("Note not found: {target}"));
                cx.notify();
            }
        }
    }

    fn open_workspace_note(&mut self, rel: PathBuf, cx: &mut Context<Self>) {
        let found = self
            .workspace
            .as_ref()
            .is_some_and(|workspace| workspace.join(&rel).is_file());
        if found {
            self.open_file(rel, cx);
        } else {
            self.notice = Some(format!("Note not found: {}", rel.display()));
            cx.notify();
        }
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        let (Some(workspace), Some(rel), Some(text)) =
            (&self.workspace, &self.current, self.text(cx))
        else {
            return;
        };
        match std::fs::write(workspace.join(rel), &text) {
            Ok(()) => {
                self.links.set_note(rel, &text);
                self.saved = Some(text);
                self.dirty = false;
                self.notice = None;
            }
            Err(error) => self.notice = Some(format!("Save failed: {error}")),
        }
        cx.notify();
    }

    pub(super) fn save_if_dirty(&mut self, cx: &mut Context<Self>) {
        if self.dirty {
            self.save(cx);
        }
    }

    /// Forget the open note without saving it.
    pub(super) fn close_note(&mut self) {
        self.find = None;
        self.current = None;
        self.doc = None;
        self.doc_sub = None;
        self.dirty = false;
        self.saved = None;
        self.last_snapshot = None;
        self.history.clear();
    }

    pub(super) fn note_dir(&self) -> Option<PathBuf> {
        let workspace = self.workspace.as_ref()?;
        let note = self.current.as_ref()?;
        Some(workspace.join(note.parent().unwrap_or(Path::new(""))))
    }
}

fn note_path(current: Option<&Path>, url: &str) -> Option<PathBuf> {
    let target = link_target(url)?;
    let mut rel = links::normalize(&note_folder(current).join(target));
    if rel.extension().is_none() {
        rel.set_extension("md");
    }
    Some(rel)
}

fn link_target(url: &str) -> Option<String> {
    let target = url
        .split('#')
        .next()
        .unwrap_or_default()
        .replace("%20", " ");
    (!target.is_empty()).then_some(target)
}

fn note_folder(current: Option<&Path>) -> PathBuf {
    current
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}
