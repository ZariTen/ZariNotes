//! Workspace sidebar: search, folder tree, and right-click context popup.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, Pixels, Point, Size,
    div, prelude::*, px,
};

use super::style::{
    danger_button, divider, icon_button, menu_card, primary_button, primary_button_left,
    subtle_button, vertical_scrollbar,
};
use super::{Clicked, CreateKind, CreatePrompt, CreateStep, ZariNotes};
use crate::icons;
use crate::theme::{self, Tokens, with_alpha};
use crate::tree::Dir;

impl ZariNotes {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.look();
        let entity = cx.entity();

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    entity.update(cx, |app, cx| {
                        app.ask_create(PathBuf::new(), event.position, None, cx);
                    });
                },
            )
            .child(self.workspace_header(&look, cx))
            .child(self.search_bar(&look, cx))
            .child({
                let entity = cx.entity();
                primary_button_left(
                    "sidebar-new-note",
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icons::plus(&look))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("New note"),
                        ),
                    10.0,
                    12.0,
                    &look,
                    true,
                    move |_, cx| {
                        entity.update(cx, |app, cx| app.start_new_note(cx));
                    },
                )
            })
            .child(self.notes_header(&look))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("sidebar-tree-scroll")
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.sidebar_scroll)
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(self.note_rows(&look, cx)),
                    )
                    .child(vertical_scrollbar(&self.sidebar_scroll, &look, 5.0)),
            )
            .into_any_element()
    }

    pub(super) fn settings_button(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        icon_button(
            "settings-btn",
            icons::settings(look),
            "Settings",
            look,
            move |_, cx| {
                entity.update(cx, |app, cx| app.open_settings(cx));
            },
        )
    }

    fn workspace_header(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = &self.workspace else {
            return div().into_any_element();
        };
        let entity_open = cx.entity();
        let entity_refresh = cx.entity();
        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .w_full()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(look.ink)
                    .child(folder_name(workspace)),
            )
            .child(icon_button(
                "open-folder-btn",
                icons::open_folder(look),
                "Open folder",
                look,
                move |_, cx| {
                    entity_open.update(cx, |app, cx| app.pick_workspace(cx));
                },
            ))
            .child(icon_button(
                "refresh-btn",
                icons::refresh(look),
                "Refresh",
                look,
                move |_, cx| {
                    entity_refresh.update(cx, |app, cx| app.scan(cx));
                },
            ))
            .child(self.settings_button(look, cx))
            .into_any_element()
    }

    fn search_bar(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        if self.filter.trim().is_empty() {
            return div()
                .w_full()
                .flex_shrink_0()
                .child(self.search_input.clone())
                .into_any_element();
        }
        let entity = cx.entity();
        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .w_full()
            .gap(px(6.0))
            .child(div().flex_1().min_w_0().child(self.search_input.clone()))
            .child(subtle_button(
                "clear-filter-btn",
                div().text_size(px(13.0)).child("Clear"),
                8.0,
                10.0,
                look,
                true,
                move |_, cx| {
                    entity.update(cx, |app, cx| app.clear_filter(cx));
                },
            ))
            .into_any_element()
    }

    fn notes_header(&self, look: &Tokens) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .w_full()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.muted)
                    .child("Notes"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(look.muted)
                    .child(note_count(&self.filter, &self.tree)),
            )
            .into_any_element()
    }

    fn note_rows(&self, look: &Tokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        self.tree_rows(
            &self.tree,
            Path::new(""),
            0,
            self.filter.trim(),
            false,
            look,
            cx,
            &mut rows,
        );
        if rows.is_empty() {
            let message = if self.filter.trim().is_empty() {
                "No notes".into()
            } else {
                format!("No notes match \"{}\".", self.filter.trim())
            };
            rows.push(
                div()
                    .flex_shrink_0()
                    .px(px(4.0))
                    .py(px(8.0))
                    .text_size(px(13.0))
                    .text_color(look.muted)
                    .child(message)
                    .into_any_element(),
            );
        }
        rows
    }

    #[allow(clippy::too_many_arguments)]
    fn tree_rows(
        &self,
        dir: &Dir,
        prefix: &Path,
        depth: u16,
        query: &str,
        reveal_all: bool,
        look: &Tokens,
        cx: &mut Context<Self>,
        rows: &mut Vec<AnyElement>,
    ) {
        let searching = !query.is_empty();
        for (name, sub) in &dir.dirs {
            let reveal_subtree = reveal_all || Dir::name_hit(name, query);
            if searching && !reveal_subtree && !sub.contains_match(query) {
                continue;
            }
            let path = prefix.join(name);
            let open = if searching {
                !sub.is_empty()
            } else {
                self.expanded.contains(&path)
            };
            rows.push(self.folder_row(name, sub, &path, depth, open, look, cx));
            if open {
                self.tree_rows(sub, &path, depth + 1, query, reveal_subtree, look, cx, rows);
            }
        }

        for name in &dir.files {
            if !searching || reveal_all || Dir::file_hit(name, query) {
                rows.push(self.file_row(name, prefix, depth, look, cx));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn folder_row(
        &self,
        name: &str,
        folder: &Dir,
        path: &Path,
        depth: u16,
        open: bool,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chevron: AnyElement = if folder.is_empty() {
            div().w(px(14.0)).flex_shrink_0().into_any_element()
        } else {
            icons::chevron(open, look).into_any_element()
        };
        let path_click = path.to_path_buf();
        let path_right = path.to_path_buf();
        let entity_click = cx.entity();
        let entity_right = cx.entity();
        let raised = look.raised;
        let surface = look.surface;
        let id = format!("dir-{}", path.display());

        div()
            .id(id)
            .w_full()
            .flex_shrink_0()
            .pl(px(8.0 + f32::from(depth) * 16.0))
            .pr(px(8.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(theme::TRANSPARENT)
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(raised))
            .active(move |s| s.bg(surface))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(chevron)
            .child(icons::folder(open, look))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(look.ink)
                    .child(name.to_owned()),
            )
            .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                cx.stop_propagation();
                entity_click.update(cx, |app, cx| app.toggle_dir(path_click.clone(), cx));
            })
            .on_mouse_down(MouseButton::Right, move |event, _window, cx| {
                cx.stop_propagation();
                entity_right.update(cx, |app, cx| {
                    app.ask_create(
                        path_right.clone(),
                        event.position,
                        Some(Clicked::Folder(path_right.clone())),
                        cx,
                    );
                });
            })
            .into_any_element()
    }

    fn file_row(
        &self,
        name: &str,
        prefix: &Path,
        depth: u16,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = prefix.join(name);
        let selected = self.current.as_ref() == Some(&path);
        let label = name.strip_suffix(".md").unwrap_or(name).to_owned();
        let parent = prefix.to_path_buf();
        let path_click = path.clone();
        let path_right = path.clone();
        let entity_click = cx.entity();
        let entity_right = cx.entity();
        let raised = look.raised;
        let surface = look.surface;
        let id = format!("file-{}", path.display());

        div()
            .id(id)
            .w_full()
            .flex_shrink_0()
            .pl(px(8.0 + f32::from(depth) * 16.0))
            .pr(px(8.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if selected {
                with_alpha(look.accent, 0.18)
            } else {
                theme::TRANSPARENT
            })
            .when(selected, |el| el.bg(look.selection))
            .when(!selected, |el| {
                el.hover(move |s| s.bg(raised))
                    .active(move |s| s.bg(surface))
            })
            .cursor(CursorStyle::PointingHand)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(14.0)).flex_shrink_0())
            .child(icons::file(selected, look))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(14.0))
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(look.ink)
                    .child(label),
            )
            .when(selected && self.dirty, |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(8.0))
                        .text_color(look.warning)
                        .child("●"),
                )
            })
            .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                cx.stop_propagation();
                entity_click.update(cx, |app, cx| app.open_file(path_click.clone(), cx));
            })
            .on_mouse_down(MouseButton::Right, move |event, _window, cx| {
                cx.stop_propagation();
                entity_right.update(cx, |app, cx| {
                    app.ask_create(
                        parent.clone(),
                        event.position,
                        Some(Clicked::Note(path_right.clone())),
                        cx,
                    );
                });
            })
            .into_any_element()
    }

    /// Floating context menu / prompt overlay anchored at the right-click point.
    pub(super) fn popup_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.create.as_ref()?;
        let look = self.look();
        let width = popup_width(prompt.step);
        let approx_height = popup_height_estimate(prompt.step);
        let pos = clamp_popup(prompt.at, width, approx_height, self.last_window_size);
        let entity_dismiss = cx.entity();
        let entity_dismiss_r = cx.entity();

        let card = menu_card(&look)
            .absolute()
            .left(pos.x)
            .top(pos.y)
            .w(px(width))
            .p(px(popup_pad(prompt.step)))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(self.popup_body(prompt, &look, cx));

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    entity_dismiss.update(cx, |app, cx| {
                        app.create = None;
                        cx.notify();
                    });
                })
                .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    entity_dismiss_r.update(cx, |app, cx| {
                        app.create = None;
                        cx.notify();
                    });
                })
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(card)
                .into_any_element(),
        )
    }

    fn popup_body(
        &self,
        prompt: &CreatePrompt,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match prompt.step {
            CreateStep::Choose => self.choose_menu(prompt.clicked.is_some(), look, cx),
            CreateStep::Name(_) => self.create_name_view(prompt, look, cx),
            CreateStep::ConfirmDelete => self.delete_confirm_view(prompt, look, cx),
        }
    }

    fn choose_menu(&self, can_delete: bool, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let entity_note = cx.entity();
        let entity_folder = cx.entity();
        let entity_delete = cx.entity();

        let mut col = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(2.0))
            .child(popup_item(
                "ctx-new-note",
                "New Note",
                look.ink,
                look,
                move |cx| {
                    entity_note.update(cx, |app, cx| app.pick_create(CreateKind::Note, cx));
                },
            ))
            .child(popup_item(
                "ctx-new-folder",
                "New Folder",
                look.ink,
                look,
                move |cx| {
                    entity_folder.update(cx, |app, cx| app.pick_create(CreateKind::Folder, cx));
                },
            ));

        if can_delete {
            col = col
                .child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .py(px(2.0))
                        .child(divider(look)),
                )
                .child(popup_item(
                    "ctx-delete",
                    "Delete",
                    look.danger,
                    look,
                    move |cx| {
                        entity_delete.update(cx, |app, cx| app.ask_delete(cx));
                    },
                ));
        }
        col.into_any_element()
    }

    fn create_name_view(
        &self,
        prompt: &CreatePrompt,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_add = !prompt.name.trim().is_empty();
        let entity = cx.entity();
        div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .gap(px(6.0))
            .child(div().flex_1().min_w_0().child(self.create_input.clone()))
            .child(primary_button(
                "ctx-create-submit",
                div().text_size(px(13.0)).child("Create"),
                8.0,
                12.0,
                look,
                can_add,
                move |_, cx| {
                    entity.update(cx, |app, cx| app.submit_create(cx));
                },
            ))
            .into_any_element()
    }

    fn delete_confirm_view(
        &self,
        prompt: &CreatePrompt,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(clicked) = &prompt.clicked else {
            return self.choose_menu(false, look, cx);
        };
        let warning = delete_warning(clicked, self.lost_unsaved(clicked));
        let entity_cancel = cx.entity();
        let entity_confirm = cx.entity();

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(look.ink)
                    .child("Are you sure?"),
            )
            .child(
                div()
                    .w_full()
                    .text_size(px(13.0))
                    .text_color(look.danger)
                    .child(warning),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(subtle_button(
                        "ctx-del-cancel",
                        div().text_size(px(13.0)).child("Cancel"),
                        8.0,
                        12.0,
                        look,
                        true,
                        move |_, cx| {
                            entity_cancel.update(cx, |app, cx| {
                                app.create = None;
                                cx.notify();
                            });
                        },
                    ))
                    .child(danger_button(
                        "ctx-del-confirm",
                        div().text_size(px(13.0)).child("Delete forever"),
                        8.0,
                        12.0,
                        look,
                        move |_, cx| {
                            entity_confirm.update(cx, |app, cx| app.confirm_delete(cx));
                        },
                    )),
            )
            .into_any_element()
    }

    fn lost_unsaved(&self, clicked: &Clicked) -> bool {
        if !self.dirty {
            return false;
        }
        let Some(current) = &self.current else {
            return false;
        };
        clicked.deletes(current)
    }
}

fn popup_item(
    id: &'static str,
    label: &'static str,
    text_color: theme::Color,
    look: &Tokens,
    on_click: impl Fn(&mut gpui::App) + 'static,
) -> AnyElement {
    let hover_bg = look.surface;
    div()
        .id(id)
        .w_full()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .text_size(px(14.0))
        .text_color(text_color)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hover_bg))
        .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
            cx.stop_propagation();
            on_click(cx);
        })
        .child(label)
        .into_any_element()
}

fn popup_width(step: CreateStep) -> f32 {
    match step {
        CreateStep::ConfirmDelete => 260.0,
        CreateStep::Name(_) => 320.0,
        CreateStep::Choose => 180.0,
    }
}

fn popup_height_estimate(step: CreateStep) -> f32 {
    match step {
        CreateStep::ConfirmDelete => 150.0,
        CreateStep::Name(_) => 56.0,
        CreateStep::Choose => 124.0,
    }
}

fn popup_pad(step: CreateStep) -> f32 {
    match step {
        CreateStep::ConfirmDelete => 12.0,
        _ => 4.0,
    }
}

fn clamp_popup(at: Point<Pixels>, w: f32, h: f32, viewport: Size<Pixels>) -> Point<Pixels> {
    let max_x = (f32::from(viewport.width) - w - 8.0).max(8.0);
    let max_y = (f32::from(viewport.height) - h - 8.0).max(8.0);
    gpui::point(
        px(f32::from(at.x).clamp(8.0, max_x)),
        px(f32::from(at.y).clamp(8.0, max_y)),
    )
}

fn delete_warning(clicked: &Clicked, unsaved: bool) -> String {
    let forever = match clicked {
        Clicked::Note(_) => format!("\"{}\" will be deleted forever", clicked_name(clicked)),
        Clicked::Folder(_) => format!(
            "The folder \"{}\" and everything inside it will be deleted forever",
            clicked_name(clicked)
        ),
    };
    if unsaved {
        return format!("{forever}. Unsaved changes will be lost. This cannot be undone.");
    }
    format!("{forever}. This cannot be undone.")
}

fn clicked_name(clicked: &Clicked) -> String {
    let name = folder_name(clicked.path());
    match clicked {
        Clicked::Note(_) => name.strip_suffix(".md").unwrap_or(&name).to_string(),
        Clicked::Folder(_) => name,
    }
}

pub(super) fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn note_count(filter: &str, tree: &Dir) -> String {
    let total = tree.file_count();
    if !filter.trim().is_empty() {
        let shown = tree.visible_file_count(filter);
        return format!("{shown} of {total}");
    }
    match total {
        0 => "None yet".into(),
        1 => "1 note".into(),
        n => format!("{n} notes"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::Clicked;
    use super::delete_warning;

    #[test]
    fn delete_warning_says_the_item_is_gone_forever() {
        let note = Clicked::Note(PathBuf::from("journal/ideas.md"));
        let folder = Clicked::Folder(PathBuf::from("journal"));

        let note_warning = delete_warning(&note, false);
        assert!(note_warning.contains("deleted forever"));
        assert!(note_warning.contains("ideas"));
        assert!(note_warning.contains("cannot be undone"));
        assert!(!note_warning.contains("Unsaved"));

        let folder_warning = delete_warning(&folder, false);
        assert!(folder_warning.contains("folder \"journal\""));
        assert!(folder_warning.contains("everything inside"));
        assert!(folder_warning.contains("deleted forever"));

        let unsaved = delete_warning(&note, true);
        assert!(unsaved.contains("Unsaved changes will be lost"));
    }
}
