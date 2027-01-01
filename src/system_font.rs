//! Font resolution and enumeration backed by GPUI's native text system.

use std::sync::OnceLock;

use gpui::{App, Font, FontFeatures, FontStyle, FontWeight, SharedString};

use crate::config::Fonts;

static DEFAULT_UI: OnceLock<SharedString> = OnceLock::new();
static DEFAULT_MONO: OnceLock<SharedString> = OnceLock::new();

/// Platform default sans-serif typeface, always readable regardless of user choice.
pub(crate) fn default_family() -> SharedString {
    DEFAULT_UI.get_or_init(resolve_default_sans).clone()
}

/// Platform default monospace typeface for code blocks and Source mode.
pub(crate) fn mono_family() -> SharedString {
    DEFAULT_MONO.get_or_init(resolve_default_mono).clone()
}

/// Active interface typeface, falling back to the platform default.
pub(crate) fn ui_family(fonts: &Fonts) -> SharedString {
    fonts
        .interface
        .as_deref()
        .filter(|name| !name.is_empty())
        .map(|name| SharedString::from(name.to_owned()))
        .unwrap_or_else(default_family)
}

/// Active note prose typeface, falling back to the platform default.
pub(crate) fn note_family(fonts: &Fonts) -> SharedString {
    fonts
        .note
        .as_deref()
        .filter(|name| !name.is_empty())
        .map(|name| SharedString::from(name.to_owned()))
        .unwrap_or_else(default_family)
}

/// Build a GPUI [`Font`] with the given family, weight, and slant.
pub(crate) fn make_font(family: SharedString, weight: FontWeight, style: FontStyle) -> Font {
    Font {
        family,
        features: FontFeatures::default(),
        fallbacks: None,
        weight,
        style,
    }
}

/// Installed font families from GPUI's text system, sorted case-insensitively.
pub(crate) fn families(cx: &App) -> Vec<String> {
    let mut names: Vec<String> = cx
        .text_system()
        .all_font_names()
        .into_iter()
        .filter(|name| !name.is_empty() && !name.starts_with('.'))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

fn resolve_default_sans() -> SharedString {
    if cfg!(target_os = "macos") {
        return SharedString::new_static(".SystemUIFont");
    }
    if cfg!(windows) {
        return SharedString::new_static("Segoe UI");
    }
    fc_match("sans-serif").unwrap_or_else(|| SharedString::new_static("sans-serif"))
}

fn resolve_default_mono() -> SharedString {
    if cfg!(target_os = "macos") {
        return SharedString::new_static("Menlo");
    }
    if cfg!(windows) {
        return SharedString::new_static("Consolas");
    }
    fc_match("monospace").unwrap_or_else(|| SharedString::new_static("monospace"))
}

fn fc_match(pattern: &str) -> Option<SharedString> {
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", pattern])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let name = String::from_utf8(output.stdout).ok()?;
    let trimmed = name.trim();
    (!trimmed.is_empty()).then(|| SharedString::from(trimmed.to_owned()))
}
