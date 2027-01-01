//! Font resolution and enumeration backed by GPUI's native text system.

use std::sync::OnceLock;

use gpui::{App, Font, FontFeatures, FontStyle, FontWeight, SharedString, TextRenderingMode};

use crate::config::Fonts;

static DEFAULT_UI: OnceLock<SharedString> = OnceLock::new();
static DEFAULT_MONO: OnceLock<SharedString> = OnceLock::new();

/// Preferred GPUI text rendering mode for this platform.
///
/// GPUI's Linux `CosmicTextSystem` defaults to `Subpixel`, using swash's
/// unfiltered 3-channel mask regardless of fontconfig's `rgba` setting; on 1x
/// displays that introduces cyan/orange color fringing and softer stems.
/// Grayscale antialiasing keeps text crisp and matches system/Iced rendering.
pub(crate) fn text_rendering_mode() -> TextRenderingMode {
    if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        TextRenderingMode::Grayscale
    } else {
        TextRenderingMode::PlatformDefault
    }
}

/// Configure GPUI's WGPU text gamma/contrast defaults on Linux before any
/// background threads start, unless the user has explicitly overridden them.
///
/// GPUI defaults to DirectWrite-style `gamma = 1.8` / `contrast = 1.0`, which
/// inflates faint edge alphas on dark backgrounds and softens 1x text. Using
/// `1.0` / `0.0` preserves crisp sRGB glyph coverage on both dark and light themes.
pub(crate) fn configure_linux_text_rendering() {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        // SAFETY: Called once at the very start of `main()` before GPUI spawns
        // any threads, and only sets variables not already provided by the user.
        unsafe {
            if std::env::var_os("GPUI_FONTS_GAMMA").is_none() {
                std::env::set_var("GPUI_FONTS_GAMMA", "1.0");
            }
            if std::env::var_os("GPUI_FONTS_GRAYSCALE_ENHANCED_CONTRAST").is_none() {
                std::env::set_var("GPUI_FONTS_GRAYSCALE_ENHANCED_CONTRAST", "0.0");
            }
        }
    }
}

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
