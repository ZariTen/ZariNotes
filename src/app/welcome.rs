//! Welcome screen shown on first launch or when no workspace folder is open.

use std::path::Path;

use gpui::{AnyElement, Context, FontWeight, IntoElement, div, prelude::*, px};

use super::ZariNotes;
use super::sidebar::folder_name;
use super::style::{divider, guide_card, keycap, primary_button, segment, switch, writing_surface};
use crate::icons;
use crate::theme::{AppTheme, Appearance, Tokens};

const WELCOME_MAX_WIDTH: f32 = 640.0;
const TOP_BAR_BALANCE: f32 = 58.0;

#[cfg(target_os = "macos")]
const MOD_KEY: &str = "Cmd";
#[cfg(not(target_os = "macos"))]
const MOD_KEY: &str = "Ctrl";

impl ZariNotes {
    /// Full-window welcome view when no workspace folder is open.
    pub(super) fn welcome_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<AppTheme>().clone();
        let look = theme.look;

        let mut surface = writing_surface(&look)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .flex()
            .flex_col()
            .child(self.welcome_top_bar(&look, cx));

        if let Some(notice) = &self.notice {
            surface = surface
                .child(divider(&look))
                .child(self.notice_bar(notice, &look));
        }

        let body = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .w_full()
            .max_w(px(WELCOME_MAX_WIDTH))
            .gap(px(22.0))
            .child(self.welcome_hero(&look, cx))
            .child(divider(&look))
            .child(self.welcome_guide(&look))
            .child(self.welcome_shortcuts(&theme));

        // Balance the top bar height so the content sits at the true vertical center.
        let content = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(32.0))
            .pb(px(TOP_BAR_BALANCE))
            .flex()
            .items_center()
            .justify_center()
            .child(body);

        surface.child(content).into_any_element()
    }

    pub(super) fn appearance_switch(
        &self,
        id_prefix: &'static str,
        look: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entity_light = cx.entity();
        let entity_dark = cx.entity();
        switch(
            look,
            segment(
                format!("{id_prefix}-light"),
                "Light",
                self.appearance == Appearance::Light,
                "Light theme",
                look,
                move |_, cx| {
                    entity_light.update(cx, |app, cx| app.set_appearance(Appearance::Light, cx));
                },
            ),
            segment(
                format!("{id_prefix}-dark"),
                "Dark",
                self.appearance == Appearance::Dark,
                "Dark theme",
                look,
                move |_, cx| {
                    entity_dark.update(cx, |app, cx| app.set_appearance(Appearance::Dark, cx));
                },
            ),
        )
    }

    fn welcome_top_bar(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .flex_shrink_0()
            .px(px(18.0))
            .py(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .child(self.appearance_switch("welcome", look, cx))
            .child(self.settings_button(look, cx))
            .into_any_element()
    }

    fn welcome_hero(&self, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let mark = guide_card(look)
            .size(px(60.0))
            .flex()
            .items_center()
            .justify_center()
            .child(icons::brand_mark(look));

        let mut hero = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.0))
            .child(mark)
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child("Welcome to ZariNotes"),
            );

        if let Some(missing) = &self.missing_workspace {
            hero = hero.child(missing_workspace_callout(missing, look));
        }

        let entity = cx.entity();
        let open_button = primary_button(
            "welcome-open-folder",
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(icons::open_folder_on_accent(look))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Open folder"),
                ),
            11.0,
            22.0,
            look,
            true,
            move |_, cx| {
                entity.update(cx, |app, cx| app.pick_workspace(cx));
            },
        );

        hero.child(div().pt(px(4.0)).child(open_button))
            .into_any_element()
    }

    fn welcome_guide(&self, look: &Tokens) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .w_full()
            .gap(px(12.0))
            .child(guide_tile(
                icons::folder(true, look),
                "Sidebar",
                "Right-click to add folders or delete.",
                look,
            ))
            .child(guide_tile(
                icons::pen_line(look),
                "Editing",
                "Click a line to edit, or paste images.",
                look,
            ))
            .child(guide_tile(
                icons::link(look),
                "Links",
                "Use [[Note]] to link to another note.",
                look,
            ))
            .into_any_element()
    }

    fn welcome_shortcuts(&self, theme: &AppTheme) -> AnyElement {
        let look = &theme.look;
        let items = shortcut_hints().into_iter().map(|(keys, label)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    keycap(look)
                        .px(px(7.0))
                        .py(px(3.0))
                        .text_size(px(12.0))
                        .font_family(theme.mono_font.clone())
                        .child(keys),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(look.muted)
                        .child(label),
                )
        });

        div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_center()
            .gap_x(px(18.0))
            .gap_y(px(10.0))
            .children(items)
            .into_any_element()
    }
}

fn guide_tile(
    icon: impl IntoElement,
    title: &'static str,
    body: &'static str,
    look: &Tokens,
) -> AnyElement {
    guide_card(look)
        .flex_1()
        .min_w_0()
        .p(px(14.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(icon)
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(look.ink)
                        .child(title),
                ),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(12.5 * 1.4))
                .text_color(look.muted)
                .child(body),
        )
        .into_any_element()
}

fn missing_workspace_callout(path: &Path, look: &Tokens) -> AnyElement {
    guide_card(look)
        .px(px(12.0))
        .py(px(7.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(look.warning)
        .child(missing_workspace_heading(path))
        .into_any_element()
}

fn missing_workspace_heading(path: &Path) -> String {
    format!("Couldn't find “{}”.", folder_name(path))
}

fn shortcut_hints() -> [(String, &'static str); 4] {
    [
        (format!("{MOD_KEY}+S"), "Save"),
        (format!("{MOD_KEY}+E"), "Live / Source"),
        (format!("{MOD_KEY}+F"), "Find"),
        (format!("{MOD_KEY}+V"), "Paste image"),
    ]
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::app::StartupWorkspace;
    use crate::theme::{self, Appearance, Colors};

    #[test]
    fn startup_workspace_distinguishes_first_run_missing_and_existing_folders() {
        assert_eq!(StartupWorkspace::from_saved(None), StartupWorkspace::None);
        assert_eq!(
            StartupWorkspace::from_saved(Some(PathBuf::new())),
            StartupWorkspace::None
        );

        let existing = std::env::temp_dir();
        assert_eq!(
            StartupWorkspace::from_saved(Some(existing.clone())),
            StartupWorkspace::Open(existing)
        );

        let missing = std::env::temp_dir().join(format!(
            "zarinotes-missing-workspace-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&missing);
        assert_eq!(
            StartupWorkspace::from_saved(Some(missing.clone())),
            StartupWorkspace::Missing(missing)
        );
    }

    #[test]
    fn missing_workspace_heading_uses_the_folder_name() {
        assert_eq!(
            missing_workspace_heading(Path::new("/home/user/Notes")),
            "Couldn't find “Notes”."
        );
    }

    #[test]
    fn welcome_cards_and_keycaps_keep_flat_aa_contrast_across_themes() {
        let extreme = Colors {
            accent: theme::WHITE,
            page: theme::WHITE,
            sidebar: theme::BLACK,
            text: theme::WHITE,
        };
        for appearance in [Appearance::Light, Appearance::Dark] {
            for custom in [None, Some(extreme)] {
                let look = theme::tokens_with(appearance, custom);
                assert!(theme::relative_contrast(look.ink, look.raised) >= theme::AA_CONTRAST);
                assert!(theme::relative_contrast(look.ink, look.track) >= theme::AA_CONTRAST);
                assert!(theme::relative_contrast(look.muted, look.raised) >= theme::AA_CONTRAST);
                assert!(theme::relative_contrast(look.link, look.raised) >= theme::AA_CONTRAST);
                assert!(theme::relative_contrast(look.warning, look.raised) >= theme::AA_CONTRAST);
            }
        }
    }
}
