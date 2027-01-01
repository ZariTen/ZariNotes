//! Application state, GPUI actions/keybindings, and root view orchestration.

mod create;
mod document;
mod find;
mod paste;
mod settings;
mod sidebar;
mod style;
mod view;
mod welcome;

use std::collections::HashSet;
use std::path::PathBuf;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Point, ScrollHandle, Size,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions, actions, point, prelude::*,
    px, size,
};

use crate::config::{
    Fonts, load_appearance, load_backlinks_open, load_customization, load_fonts,
    load_last_workspace, save_appearance, save_backlinks_open, save_last_workspace,
};
use crate::editor::{self, MarkdownEditor, TextInput, TextInputEvent};
use crate::history::{History, Snapshot};
use crate::icons;
use crate::links::Index;
use crate::live::LiveView;
use crate::theme::{self, AppTheme, Appearance};
use crate::tree::Dir;

actions!(
    zarinotes,
    [
        Save,
        ToggleMode,
        Undo,
        Redo,
        OpenFind,
        Paste,
        CloseOverlay,
        Quit
    ]
);

pub(super) const SIDEBAR_WIDTH: f32 = 272.0;
/// Where the prompt opened by "New note" appears.
pub(super) const NEW_NOTE_PROMPT_AT: (f32, f32) = (26.0, 192.0);

pub(crate) fn run() {
    gpui_platform::application()
        .with_assets(icons::ZariAssets)
        .run(|cx: &mut App| {
            let appearance = load_appearance();
            let customization = load_customization();
            let fonts = load_fonts();
            cx.set_text_rendering_mode(crate::system_font::text_rendering_mode());
            cx.set_global(AppTheme::from_config(appearance, customization, &fonts));

            editor::bind_keys(cx);
            bind_app_keys(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());

            let bounds = Bounds::centered(None, size(px(1180.0), px(780.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(820.0), px(540.0))),
                app_id: Some("zarinotes".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("ZariNotes".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            let open = cx.open_window(options, move |_window, cx| {
                cx.new(|cx| ZariNotes::new(appearance, customization, fonts, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(err) = open.await {
                    eprintln!("zarinotes: failed to open window: {err:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}

fn bind_app_keys(cx: &mut App) {
    let mut bindings = vec![
        editor::bind("secondary-s", Save, None, cx),
        editor::bind("secondary-e", ToggleMode, None, cx),
        editor::bind("secondary-shift-z", Redo, None, cx),
        editor::bind("secondary-y", Redo, None, cx),
        editor::bind("secondary-z", Undo, None, cx),
        editor::bind("secondary-f", OpenFind, None, cx),
        editor::bind("secondary-v", Paste, Some("MarkdownEditor"), cx),
        editor::bind("escape", CloseOverlay, None, cx),
    ];
    if cfg!(target_os = "macos") {
        bindings.push(editor::bind("cmd-q", Quit, None, cx));
    }
    cx.bind_keys(bindings);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Live,
    Source,
}

pub(super) enum Doc {
    Live(Entity<LiveView>),
    Source(Entity<MarkdownEditor>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CreateKind {
    Note,
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CreateStep {
    Choose,
    Name(CreateKind),
    ConfirmDelete,
}

/// The note or folder under the cursor. Empty space has none, so it cannot be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Clicked {
    Folder(PathBuf),
    Note(PathBuf),
}

impl Clicked {
    pub(super) fn path(&self) -> &std::path::Path {
        match self {
            Clicked::Folder(path) | Clicked::Note(path) => path,
        }
    }

    /// Whether deleting this item also removes the open note at `current`.
    pub(super) fn deletes(&self, current: &std::path::Path) -> bool {
        match self {
            Clicked::Note(path) => current == path,
            Clicked::Folder(path) => current.starts_with(path),
        }
    }
}

/// Where a right-click opened the menu, and which step it is on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CreatePrompt {
    /// Workspace-relative folder. Empty means the workspace root.
    pub parent: PathBuf,
    /// Window position of the right-click. The popup opens here.
    pub at: Point<Pixels>,
    pub step: CreateStep,
    pub name: String,
    /// Note or folder that was clicked, if the click was on one.
    pub clicked: Option<Clicked>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PendingFocus {
    Editor,
    CreateName,
    FindInput,
    FindInputKeepSelection,
}

/// Result of checking the last saved workspace on launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum StartupWorkspace {
    Open(PathBuf),
    Missing(PathBuf),
    None,
}

impl StartupWorkspace {
    pub(super) fn from_saved(saved: Option<PathBuf>) -> Self {
        match saved {
            Some(dir) if dir.is_dir() => Self::Open(dir),
            Some(dir) if !dir.as_os_str().is_empty() => Self::Missing(dir),
            _ => Self::None,
        }
    }
}

struct ZariNotes {
    pub(super) focus_handle: FocusHandle,
    pub(super) workspace: Option<PathBuf>,
    /// Previous workspace from config when it could not be reopened on launch.
    pub(super) missing_workspace: Option<PathBuf>,
    /// Folder/file tree of the workspace.
    pub(super) tree: Dir,
    /// Wikilinks and Markdown note links in the workspace, and their reverse map.
    pub(super) links: Index,
    /// Workspace-relative folders currently expanded in the sidebar.
    pub(super) expanded: HashSet<PathBuf>,
    /// Currently open file, relative to the workspace root.
    pub(super) current: Option<PathBuf>,
    /// The open note's editor, if any.
    pub(super) doc: Option<Doc>,
    pub(super) doc_sub: Option<Subscription>,
    /// Preferred editing mode, kept across notes.
    pub(super) mode: Mode,
    pub(super) dirty: bool,
    /// Text last loaded or saved. Undo compares against it, so reverting a
    /// change clears the unsaved mark instead of leaving it stuck on.
    pub(super) saved: Option<String>,
    /// Snapshot before the most recent edit, used to populate undo cleanly.
    pub(super) last_snapshot: Option<Snapshot>,
    pub(super) history: History,
    /// Right-click menu. `None` when it is closed.
    pub(super) create: Option<CreatePrompt>,
    pub(super) create_input: Entity<TextInput>,
    _create_sub: Subscription,
    /// Sidebar filter. Empty shows the full tree.
    pub(super) filter: String,
    pub(super) search_input: Entity<TextInput>,
    _search_sub: Subscription,
    pub(super) find: Option<find::Find>,
    pub(super) find_input: Entity<TextInput>,
    _find_sub: Subscription,
    pub(super) sidebar_scroll: ScrollHandle,
    pub(super) backlinks_scroll: ScrollHandle,
    /// Problem worth showing above the editor. Routine success is not stored.
    pub(super) notice: Option<String>,
    pub(super) appearance: Appearance,
    pub(super) customization: theme::Customization,
    pub(super) fonts: Fonts,
    pub(super) settings: settings::SettingsState,
    /// Whether the backlink list under the editor is expanded. Kept across notes.
    pub(super) backlinks_open: bool,
    pub(super) last_title: String,
    pub(super) last_window_size: Size<Pixels>,
    pub(super) pending_focus: Option<PendingFocus>,
}

impl Focusable for ZariNotes {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ZariNotes {
    pub(super) fn new(
        appearance: Appearance,
        customization: theme::Customization,
        fonts: Fonts,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| TextInput::new("Search notes…", cx));
        let search_sub = cx.subscribe(&search_input, |this, _, event: &TextInputEvent, cx| {
            if let TextInputEvent::Changed(query) = event {
                this.filter = query.clone();
                this.create = None;
                cx.notify();
            }
        });

        let create_input = cx.new(|cx| TextInput::new("Note name", cx));
        let create_sub =
            cx.subscribe(
                &create_input,
                |this, _, event: &TextInputEvent, cx| match event {
                    TextInputEvent::Changed(name) => {
                        if let Some(prompt) = &mut this.create {
                            prompt.name = name.clone();
                            cx.notify();
                        }
                    }
                    TextInputEvent::Submit { .. } => {
                        this.submit_create(cx);
                    }
                },
            );

        let find_input = cx.new(|cx| {
            TextInput::new("Find in note…", cx)
                .with_text_size(14.0)
                .with_padding(6.0, 10.0)
        });
        let find_sub = cx.subscribe(
            &find_input,
            |this, _, event: &TextInputEvent, cx| match event {
                TextInputEvent::Changed(query) => this.change_find(query.clone(), cx),
                TextInputEvent::Submit { shift } => this.step_find(*shift, cx),
            },
        );

        let startup = StartupWorkspace::from_saved(load_last_workspace());
        let (missing_workspace, open_on_start) = match startup {
            StartupWorkspace::Open(dir) => (None, Some(dir)),
            StartupWorkspace::Missing(dir) => (Some(dir), None),
            StartupWorkspace::None => (None, None),
        };

        let settings = settings::SettingsState::new(customization.colors(appearance), cx);

        let mut app = Self {
            focus_handle: cx.focus_handle(),
            workspace: None,
            missing_workspace,
            tree: Dir::default(),
            links: Index::default(),
            expanded: HashSet::new(),
            current: None,
            doc: None,
            doc_sub: None,
            mode: Mode::Live,
            dirty: false,
            saved: None,
            last_snapshot: None,
            history: History::default(),
            create: None,
            create_input,
            _create_sub: create_sub,
            filter: String::new(),
            search_input,
            _search_sub: search_sub,
            find: None,
            find_input,
            _find_sub: find_sub,
            sidebar_scroll: ScrollHandle::new(),
            backlinks_scroll: ScrollHandle::new(),
            notice: None,
            appearance,
            customization,
            fonts,
            settings,
            backlinks_open: load_backlinks_open(),
            last_title: String::new(),
            last_window_size: size(px(1180.0), px(780.0)),
            pending_focus: None,
        };

        if let Some(dir) = open_on_start {
            app.open_workspace(dir, cx);
        }
        app
    }

    pub(super) fn look(&self) -> theme::Tokens {
        theme::tokens_with(
            self.appearance,
            self.customization.override_for(self.appearance),
        )
    }

    pub(super) fn sync_global_theme(&self, cx: &mut Context<Self>) {
        cx.set_global(AppTheme::from_config(
            self.appearance,
            self.customization,
            &self.fonts,
        ));
    }

    pub(super) fn window_title(&self) -> String {
        match &self.current {
            Some(file) => format!(
                "{}{} - ZariNotes",
                if self.dirty { "• " } else { "" },
                file.display()
            ),
            None => "ZariNotes".into(),
        }
    }

    pub(super) fn sync_window_title(&mut self, window: &mut Window) {
        let title = self.window_title();
        if title != self.last_title {
            window.set_window_title(&title);
            self.last_title = title;
        }
    }

    pub(super) fn apply_pending_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.pending_focus.take() else {
            return;
        };
        match target {
            PendingFocus::CreateName => {
                self.create_input
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            PendingFocus::FindInput => {
                self.find_input.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.select_all_text(window, cx);
                });
            }
            PendingFocus::FindInputKeepSelection => {
                self.find_input
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            PendingFocus::Editor => match &self.doc {
                Some(Doc::Live(live)) => live.update(cx, |v, cx| v.focus(window, cx)),
                Some(Doc::Source(ed)) => ed.update(cx, |v, cx| v.focus(window, cx)),
                None => {}
            },
        }
    }

    pub(super) fn toggle_backlinks(&mut self, cx: &mut Context<Self>) {
        self.backlinks_open = !self.backlinks_open;
        save_backlinks_open(self.backlinks_open);
        cx.notify();
    }

    pub(super) fn pick_workspace(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select workspace folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = receiver.await else {
                return;
            };
            let Some(dir) = paths.pop() else {
                return;
            };
            let _ = this.update(cx, |app, cx| {
                app.open_workspace(dir, cx);
            });
        })
        .detach();
    }

    pub(super) fn open_workspace(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.save_if_dirty(cx);
        save_last_workspace(&dir);
        self.activate_workspace(dir, cx);
    }

    pub(super) fn activate_workspace(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.close_note();
        self.tree = Dir::default();
        self.links = Index::default();
        self.expanded.clear();
        self.filter.clear();
        self.search_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.create = None;
        self.notice = None;
        self.missing_workspace = None;
        self.workspace = Some(dir);
        self.scan(cx);
        cx.notify();
    }

    pub(super) fn toggle_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if !self.expanded.remove(&dir) {
            self.expanded.insert(dir);
        }
        cx.notify();
    }

    pub(super) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode || self.doc.is_none() {
            return;
        }
        self.toggle_mode(cx);
    }

    pub(super) fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        if self.appearance == appearance {
            return;
        }
        self.appearance = appearance;
        self.sync_settings_colors(cx);
        save_appearance(appearance);
        self.sync_global_theme(cx);
        cx.notify();
    }

    pub(super) fn start_new_note(&mut self, cx: &mut Context<Self>) {
        self.ask_create(
            PathBuf::new(),
            point(px(NEW_NOTE_PROMPT_AT.0), px(NEW_NOTE_PROMPT_AT.1)),
            None,
            cx,
        );
        self.pick_create(CreateKind::Note, cx);
    }

    pub(super) fn on_action_save(
        &mut self,
        _: &Save,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save(cx);
    }

    pub(super) fn on_action_toggle_mode(
        &mut self,
        _: &ToggleMode,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_mode(cx);
    }

    fn input_blocks_note_history(&self, window: &Window, cx: &App) -> bool {
        self.settings.open
            || self.create.is_some()
            || self.search_input.read(cx).is_focused(window)
            || (self.find.is_some() && self.find_input.read(cx).is_focused(window))
    }

    pub(super) fn on_action_undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.input_blocks_note_history(window, cx) {
            return;
        }
        self.undo(cx);
    }

    pub(super) fn on_action_redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.input_blocks_note_history(window, cx) {
            return;
        }
        self.redo(cx);
    }

    pub(super) fn on_action_open_find(
        &mut self,
        _: &OpenFind,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_find(cx);
    }

    pub(super) fn on_action_paste(
        &mut self,
        _: &Paste,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.paste(cx);
    }

    pub(super) fn on_action_close_overlay(
        &mut self,
        _: &CloseOverlay,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.close_settings_layer(cx) {
            return;
        }
        if self.create.take().is_some() {
            cx.notify();
            return;
        }
        self.close_find(cx);
    }

    pub(super) fn clear_filter(&mut self, cx: &mut Context<Self>) {
        self.filter.clear();
        self.search_input
            .update(cx, |input, cx| input.set_value("", cx));
        cx.notify();
    }
}
