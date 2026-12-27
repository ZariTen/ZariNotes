//! Small inline SVG icons (from Lucide, ISC license), tinted to the theme.

use std::sync::LazyLock;

use iced::widget::svg::{self, Svg};
use iced::{Color, Theme};

const FOLDER: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"#;

const FOLDER_OPEN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/></svg>"#;

const FILE_TEXT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/></svg>"#;

const CHEVRON_RIGHT: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>"#;

const CHEVRON_DOWN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"#;

const REFRESH: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/></svg>"#;

/// Corner pull. Sits on the bottom-right edge of a picture.
const RESIZE_CORNER: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M14 20h6v-6"/><path d="m20 20-6-6"/></svg>"#;

const PEN_LINE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.376 3.622a1 1 0 0 1 3.002 3.002L7.368 18.635a2 2 0 0 1-.855.506l-2.872.838a.5.5 0 0 1-.62-.62l.838-2.872a2 2 0 0 1 .506-.854z"/></svg>"#;

const LINK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 17H7A5 5 0 0 1 7 7h2"/><path d="M15 7h2a5 5 0 1 1 0 10h-2"/><line x1="8" x2="16" y1="12" y2="12"/></svg>"#;

/// Monochrome version of `assets/icon.svg`, tinted to the active theme.
const BRAND_MARK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><path d="M 134 86 L 94 92 A 34 34 0 0 0 65 130 L 106 426 A 34 34 0 0 0 144 455 L 222 444" fill="none" stroke="white" stroke-width="24" stroke-linecap="round" stroke-linejoin="round"/><path d="M 174 62 H 340 L 444 166 V 408 A 34 34 0 0 1 410 442 H 174 A 34 34 0 0 1 140 408 V 96 A 34 34 0 0 1 174 62 Z" fill="none" stroke="white" stroke-width="24" stroke-linejoin="round"/><path d="M 340 62 V 142 A 24 24 0 0 0 364 166 H 444 Z" fill="white" stroke="white" stroke-width="12" stroke-linejoin="round"/><path d="M 184 54 H 224 V 130 L 204 114 L 184 130 Z" fill="white"/><path d="M 218 212 H 362 L 218 358 H 362" fill="none" stroke="white" stroke-width="34" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

static FOLDER_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(FOLDER.as_bytes()));
static FOLDER_OPEN_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(FOLDER_OPEN.as_bytes()));
static FILE_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(FILE_TEXT.as_bytes()));
static CHEVRON_RIGHT_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(CHEVRON_RIGHT.as_bytes()));
static CHEVRON_DOWN_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(CHEVRON_DOWN.as_bytes()));
static REFRESH_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(REFRESH.as_bytes()));
static RESIZE_CORNER_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(RESIZE_CORNER.as_bytes()));
static PEN_LINE_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(PEN_LINE.as_bytes()));
static LINK_H: LazyLock<svg::Handle> = LazyLock::new(|| svg::Handle::from_memory(LINK.as_bytes()));
static BRAND_MARK_H: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(BRAND_MARK.as_bytes()));

fn icon<'a>(handle: &svg::Handle, size: f32, color: impl Fn(&Theme) -> Color + 'a) -> Svg<'a> {
    Svg::new(handle.clone())
        .width(size)
        .height(size)
        .style(move |theme, _status| svg::Style {
            color: Some(color(theme)),
        })
}

fn ink(alpha: f32) -> impl Fn(&Theme) -> Color {
    move |theme| {
        theme
            .extended_palette()
            .background
            .base
            .text
            .scale_alpha(alpha)
    }
}

/// Folder icon in the theme's accent color.
pub fn folder<'a>(open: bool) -> Svg<'a> {
    icon(folder_handle(open), 16.0, accent)
}

/// Note icon; accent-tinted when the row is the open note.
pub fn file<'a>(selected: bool) -> Svg<'a> {
    icon(&FILE_H, 16.0, move |theme| file_color(selected, theme))
}

/// Disclosure chevron. Brighter when the folder is expanded.
pub fn chevron<'a>(open: bool) -> Svg<'a> {
    icon(chevron_handle(open), 14.0, ink(chevron_alpha(open)))
}

fn folder_handle(open: bool) -> &'static svg::Handle {
    if open { &FOLDER_OPEN_H } else { &FOLDER_H }
}

fn chevron_handle(open: bool) -> &'static svg::Handle {
    if open {
        &CHEVRON_DOWN_H
    } else {
        &CHEVRON_RIGHT_H
    }
}

fn chevron_alpha(open: bool) -> f32 {
    if open { 0.85 } else { 0.5 }
}

fn accent(theme: &Theme) -> Color {
    crate::theme::tokens_of(theme).link
}

fn file_color(selected: bool, theme: &Theme) -> Color {
    if selected {
        accent(theme)
    } else {
        theme
            .extended_palette()
            .background
            .base
            .text
            .scale_alpha(0.8)
    }
}

/// Header action: pick a different workspace folder.
pub fn open_folder<'a>() -> Svg<'a> {
    icon(&FOLDER_OPEN_H, 16.0, ink(0.9))
}

/// Primary button icon: open a workspace folder on an accent fill.
pub fn open_folder_on_accent<'a>() -> Svg<'a> {
    icon(&FOLDER_OPEN_H, 16.0, |theme| {
        crate::theme::tokens_of(theme).accent_text
    })
}

/// Welcome guide icon: Live and Source Markdown editing.
pub fn pen_line<'a>() -> Svg<'a> {
    icon(&PEN_LINE_H, 16.0, accent)
}

/// Welcome guide icon: wikilinks and backlinks.
pub fn link<'a>() -> Svg<'a> {
    icon(&LINK_H, 16.0, accent)
}

/// Theme-tinted ZariNotes emblem for the welcome screen.
pub fn brand_mark<'a>() -> Svg<'a> {
    icon(&BRAND_MARK_H, 38.0, accent)
}

/// Header action: rescan the workspace.
pub fn refresh<'a>() -> Svg<'a> {
    icon(&REFRESH_H, 15.0, ink(0.9))
}

/// The sidebar's primary writing action.
pub fn plus<'a>() -> Svg<'a> {
    static PLUS: LazyLock<svg::Handle> = LazyLock::new(|| {
        svg::Handle::from_memory(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>"#)
    });
    icon(&PLUS, 16.0, |theme| {
        crate::theme::tokens_of(theme).accent_text
    })
}

/// Appearance preferences.
pub fn settings<'a>() -> Svg<'a> {
    static SETTINGS: LazyLock<svg::Handle> = LazyLock::new(|| {
        svg::Handle::from_memory(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="m9 3-.6 2.4-2 .9-2.2-.7-2 3.4 1.7 1.7v2.6L2.2 15l2 3.4 2.2-.7 2 .9L9 21h4l.6-2.4 2-.9 2.2.7 2-3.4-1.7-1.7v-2.6L19.8 9l-2-3.4-2.2.7-2-.9L13 3Z"/><circle cx="11" cy="12" r="3"/></svg>"#)
    });
    icon(&SETTINGS, 16.0, ink(0.85))
}

pub fn close<'a>() -> Svg<'a> {
    static CLOSE: LazyLock<svg::Handle> = LazyLock::new(|| {
        svg::Handle::from_memory(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round"><path d="m6 6 12 12M18 6 6 18"/></svg>"#)
    });
    icon(&CLOSE, 16.0, ink(0.85))
}

/// Pull tab for the bottom-right corner of an image.
pub fn resize_corner<'a>() -> Svg<'a> {
    icon(&RESIZE_CORNER_H, 12.0, ink(0.9))
}
