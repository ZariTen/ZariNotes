//! Embedded inline SVG icons (from Lucide, ISC license), served via a GPUI
//! [`AssetSource`] and tinted with theme colors on the GPU.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString, Styled, Svg, px, svg};

use crate::theme::{Color, Tokens, with_alpha};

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

const PLUS: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>"#;

const SETTINGS: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="m9 3-.6 2.4-2 .9-2.2-.7-2 3.4 1.7 1.7v2.6L2.2 15l2 3.4 2.2-.7 2 .9L9 21h4l.6-2.4 2-.9 2.2.7 2-3.4-1.7-1.7v-2.6L19.8 9l-2-3.4-2.2.7-2-.9L13 3Z"/><circle cx="11" cy="12" r="3"/></svg>"#;

const CLOSE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round"><path d="m6 6 12 12M18 6 6 18"/></svg>"#;

const CHECK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#;

/// Monochrome version of `assets/icon.svg`, tinted to the active theme.
const BRAND_MARK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><path d="M 134 86 L 94 92 A 34 34 0 0 0 65 130 L 106 426 A 34 34 0 0 0 144 455 L 222 444" fill="none" stroke="white" stroke-width="24" stroke-linecap="round" stroke-linejoin="round"/><path d="M 174 62 H 340 L 444 166 V 408 A 34 34 0 0 1 410 442 H 174 A 34 34 0 0 1 140 408 V 96 A 34 34 0 0 1 174 62 Z" fill="none" stroke="white" stroke-width="24" stroke-linejoin="round"/><path d="M 340 62 V 142 A 24 24 0 0 0 364 166 H 444 Z" fill="white" stroke="white" stroke-width="12" stroke-linejoin="round"/><path d="M 184 54 H 224 V 130 L 204 114 L 184 130 Z" fill="white"/><path d="M 218 212 H 362 L 218 358 H 362" fill="none" stroke="white" stroke-width="34" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

const ALL_ICONS: &[(&str, &str)] = &[
    ("icons/folder.svg", FOLDER),
    ("icons/folder-open.svg", FOLDER_OPEN),
    ("icons/file-text.svg", FILE_TEXT),
    ("icons/chevron-right.svg", CHEVRON_RIGHT),
    ("icons/chevron-down.svg", CHEVRON_DOWN),
    ("icons/refresh.svg", REFRESH),
    ("icons/resize-corner.svg", RESIZE_CORNER),
    ("icons/pen-line.svg", PEN_LINE),
    ("icons/link.svg", LINK),
    ("icons/plus.svg", PLUS),
    ("icons/settings.svg", SETTINGS),
    ("icons/close.svg", CLOSE),
    ("icons/check.svg", CHECK),
    ("icons/brand-mark.svg", BRAND_MARK),
];

/// In-memory GPUI asset source serving all embedded SVG icons with zero disk I/O.
pub struct ZariAssets;

impl AssetSource for ZariAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ALL_ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, data)| Cow::Borrowed(data.as_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ALL_ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::new_static(name))
            .collect())
    }
}

fn icon(path: &'static str, size: f32, color: Color) -> Svg {
    svg()
        .path(path)
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

/// Folder icon in the theme's accent/link color.
pub fn folder(open: bool, look: &Tokens) -> Svg {
    let path = if open {
        "icons/folder-open.svg"
    } else {
        "icons/folder.svg"
    };
    icon(path, 16.0, look.link)
}

/// Note icon; accent-tinted when the row is the open note.
pub fn file(selected: bool, look: &Tokens) -> Svg {
    let color = if selected {
        look.link
    } else {
        with_alpha(look.ink, 0.8)
    };
    icon("icons/file-text.svg", 16.0, color)
}

/// Disclosure chevron. Brighter when the folder is expanded.
pub fn chevron(open: bool, look: &Tokens) -> Svg {
    let path = if open {
        "icons/chevron-down.svg"
    } else {
        "icons/chevron-right.svg"
    };
    let alpha = if open { 0.85 } else { 0.5 };
    icon(path, 14.0, with_alpha(look.ink, alpha))
}

/// Header action: pick a different workspace folder.
pub fn open_folder(look: &Tokens) -> Svg {
    icon("icons/folder-open.svg", 16.0, with_alpha(look.ink, 0.9))
}

/// Primary button icon: open a workspace folder on an accent fill.
pub fn open_folder_on_accent(look: &Tokens) -> Svg {
    icon("icons/folder-open.svg", 16.0, look.accent_text)
}

/// Welcome guide icon: Live and Source Markdown editing.
pub fn pen_line(look: &Tokens) -> Svg {
    icon("icons/pen-line.svg", 16.0, look.link)
}

/// Welcome guide icon: wikilinks and backlinks.
pub fn link(look: &Tokens) -> Svg {
    icon("icons/link.svg", 16.0, look.link)
}

/// Theme-tinted ZariNotes emblem for the welcome screen.
pub fn brand_mark(look: &Tokens) -> Svg {
    icon("icons/brand-mark.svg", 38.0, look.link)
}

/// Header action: rescan the workspace.
pub fn refresh(look: &Tokens) -> Svg {
    icon("icons/refresh.svg", 15.0, with_alpha(look.ink, 0.9))
}

/// The sidebar's primary writing action.
pub fn plus(look: &Tokens) -> Svg {
    icon("icons/plus.svg", 16.0, look.accent_text)
}

/// Appearance preferences.
pub fn settings(look: &Tokens) -> Svg {
    icon("icons/settings.svg", 16.0, with_alpha(look.ink, 0.85))
}

pub fn close(look: &Tokens) -> Svg {
    icon("icons/close.svg", 16.0, with_alpha(look.ink, 0.85))
}

/// Pull tab for the bottom-right corner of an image.
pub fn resize_corner(look: &Tokens) -> Svg {
    icon("icons/resize-corner.svg", 12.0, with_alpha(look.ink, 0.9))
}

/// Checkmark inside a checked Markdown task checkbox.
pub fn check(color: Color, size: f32) -> Svg {
    icon("icons/check.svg", size, color)
}
