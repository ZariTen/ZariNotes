//! Welcome screen shown on first launch or when no workspace folder is open.

use std::path::Path;

use iced::widget::{button, column, container, row, rule, space, text, tooltip};
use iced::{Element, Fill, Font, Padding};

use super::sidebar::folder_name;
use super::style::{guide_card, keycap, rounded_primary, writing_surface};
use super::{App, LABEL, MEDIUM, Message};
use crate::{icons, theme};

const WELCOME_MAX_WIDTH: f32 = 640.0;
const TOP_BAR_BALANCE: f32 = 58.0;

#[cfg(target_os = "macos")]
const MOD_KEY: &str = "Cmd";
#[cfg(not(target_os = "macos"))]
const MOD_KEY: &str = "Ctrl";

impl App {
    /// Full-window welcome view when no workspace folder is open.
    pub(super) fn welcome_screen(&self) -> Element<'_, Message> {
        let mut surface = column![self.welcome_top_bar()];
        if let Some(notice) = &self.notice {
            surface = surface
                .push(rule::horizontal(1))
                .push(self.notice_bar(notice));
        }

        let body = column![
            self.welcome_hero(),
            rule::horizontal(1),
            self.welcome_guide(),
            self.welcome_shortcuts(),
        ]
        .spacing(22)
        .max_width(WELCOME_MAX_WIDTH)
        .align_x(iced::Center);

        // Balance the top bar height so the content sits at the true vertical center.
        let content = container(body)
            .padding(Padding::new(0.0).left(32).right(32).bottom(TOP_BAR_BALANCE))
            .center(Fill);

        container(surface.push(content).height(Fill))
            .style(writing_surface)
            .clip(true)
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn welcome_top_bar(&self) -> Element<'_, Message> {
        container(
            row![
                space::horizontal(),
                self.appearance_switch(tooltip::Position::Bottom),
                self.settings_button(),
            ]
            .spacing(8)
            .align_y(iced::Center),
        )
        .padding([14, 18])
        .width(Fill)
        .into()
    }

    fn welcome_hero(&self) -> Element<'_, Message> {
        let look = self.look();
        let mark = container(icons::brand_mark())
            .width(60)
            .height(60)
            .center(60)
            .style(guide_card);

        let mut hero = column![
            mark,
            text("Welcome to ZariNotes")
                .size(24)
                .font(LABEL)
                .color(look.ink),
        ]
        .spacing(14)
        .align_x(iced::Center);

        if let Some(missing) = &self.missing_workspace {
            hero = hero.push(missing_workspace_callout(missing, look));
        }

        let open_button = button(
            row![
                icons::open_folder_on_accent(),
                text("Open folder").size(14).font(LABEL),
            ]
            .spacing(8)
            .align_y(iced::Center),
        )
        .padding([11, 22])
        .style(rounded_primary)
        .on_press(Message::PickWorkspace);

        hero.push(container(open_button).padding(Padding::ZERO.top(4)))
            .into()
    }

    fn welcome_guide(&self) -> Element<'_, Message> {
        let look = self.look();
        row![
            guide_tile(
                icons::folder(true),
                "Sidebar",
                "Right-click to add folders or delete.",
                look,
            ),
            guide_tile(
                icons::pen_line(),
                "Editing",
                "Click a line to edit, or paste images.",
                look,
            ),
            guide_tile(
                icons::link(),
                "Links",
                "Use [[Note]] to link to another note.",
                look,
            ),
        ]
        .spacing(12)
        .width(Fill)
        .into()
    }

    fn welcome_shortcuts(&self) -> Element<'_, Message> {
        let look = self.look();
        let items = shortcut_hints().into_iter().map(|(keys, label)| {
            row![
                container(text(keys).size(12).font(Font::MONOSPACE).color(look.ink))
                    .padding([3, 7])
                    .style(keycap),
                text(label).size(12).color(look.muted),
            ]
            .spacing(6)
            .align_y(iced::Center)
            .into()
        });

        container(row(items).spacing(18).wrap().vertical_spacing(10))
            .center_x(Fill)
            .into()
    }
}

fn guide_tile<'a>(
    icon: impl Into<Element<'a, Message>>,
    title: &'static str,
    body: &'static str,
    look: theme::Tokens,
) -> Element<'a, Message> {
    container(
        column![
            row![
                icon.into(),
                text(title).size(13).font(LABEL).color(look.ink)
            ]
            .spacing(8)
            .align_y(iced::Center),
            text(body)
                .size(12.5)
                .line_height(1.4)
                .color(look.muted)
                .width(Fill),
        ]
        .spacing(6)
        .width(Fill),
    )
    .padding(14)
    .width(Fill)
    .style(guide_card)
    .into()
}

fn missing_workspace_callout(path: &Path, look: theme::Tokens) -> Element<'static, Message> {
    container(
        text(missing_workspace_heading(path))
            .size(13)
            .font(MEDIUM)
            .color(look.warning),
    )
    .padding([7, 12])
    .style(guide_card)
    .into()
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
    use crate::app::{Message, StartupWorkspace, settings};
    use crate::theme::{Appearance, Colors};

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
    fn activating_a_workspace_clears_missing_notice_and_canceling_picker_keeps_welcome() {
        let (mut app, _) = App::new();
        app.workspace = None;
        let missing = PathBuf::from("/tmp/deleted-notes");
        app.missing_workspace = Some(missing.clone());

        let _ = app.update(Message::WorkspacePicked(None));
        assert!(app.workspace.is_none());
        assert_eq!(app.missing_workspace, Some(missing));

        let temp = std::env::temp_dir();
        let _ = app.activate_workspace(temp.clone());
        assert_eq!(app.workspace, Some(temp));
        assert!(app.missing_workspace.is_none());
    }

    #[test]
    fn settings_overlay_opens_and_closes_on_the_welcome_screen() {
        let (mut app, _) = App::new();
        app.workspace = None;

        let _ = app.update(Message::Settings(settings::Msg::Open));
        assert!(app.settings.open);
        assert!(app.workspace.is_none());

        let _ = app.update(Message::CloseOverlay);
        assert!(!app.settings.open);
        assert!(app.workspace.is_none());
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
            accent: iced::Color::WHITE,
            page: iced::Color::WHITE,
            sidebar: iced::Color::BLACK,
            text: iced::Color::WHITE,
        };
        for appearance in [Appearance::Light, Appearance::Dark] {
            for custom in [None, Some(extreme)] {
                let theme = crate::theme::custom(appearance, custom);
                let look = crate::theme::tokens_of(&theme);
                for style in [guide_card(&theme), keycap(&theme)] {
                    assert_eq!(style.shadow, iced::Shadow::default());
                    let Some(iced::Background::Color(bg)) = style.background else {
                        panic!("solid background expected");
                    };
                    let fg = style.text_color.expect("text color expected");
                    assert!(fg.relative_contrast(bg) >= 4.5);
                }
                let Some(iced::Background::Color(card_bg)) = guide_card(&theme).background else {
                    panic!("solid background expected");
                };
                assert!(look.muted.relative_contrast(card_bg) >= 4.5);
                assert!(look.link.relative_contrast(card_bg) >= 4.5);
                assert!(look.warning.relative_contrast(card_bg) >= 4.5);
            }
        }
    }
}
