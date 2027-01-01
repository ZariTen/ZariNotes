//! Paper (warm ivory and sage) and Ink (charcoal and blue).
//!
//! Quiet, layered surfaces keep the writing in focus. Teal and blue provide
//! restrained emphasis, while text and semantic tones retain WCAG AA contrast
//! across the writing surface, sidebar, canvas, and raised controls.

use gpui::{Global, Hsla, Rgba, SharedString};

/// Application-wide active theme tokens and resolved font families, stored as a
/// GPUI [`Global`] so every component reads them directly without prop drilling.
#[derive(Debug, Clone, PartialEq)]
pub struct AppTheme {
    pub look: Tokens,
    pub ui_font: SharedString,
    pub note_font: SharedString,
    pub mono_font: SharedString,
    pub default_font: SharedString,
}

impl Global for AppTheme {}

impl AppTheme {
    pub fn from_config(
        appearance: Appearance,
        customization: Customization,
        fonts: &crate::config::Fonts,
    ) -> Self {
        Self {
            look: tokens_with(appearance, customization.override_for(appearance)),
            ui_font: crate::system_font::ui_family(fonts),
            note_font: crate::system_font::note_family(fonts),
            mono_font: crate::system_font::mono_family(),
            default_font: crate::system_font::default_family(),
        }
    }
}

/// sRGB color backed directly by GPUI's native [`Rgba`].
pub type Color = Rgba;

pub const WHITE: Color = rgb(0xFFFFFF);
pub const BLACK: Color = rgb(0x000000);
pub const TRANSPARENT: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};

/// WCAG AA minimum contrast for body text.
pub const AA_CONTRAST: f32 = 4.5;

/// [`AA_CONTRAST`] plus a margin, so f32 roundoff cannot leave a corrected
/// color just below AA.
const AA_CONTRAST_WITH_MARGIN: f32 = 4.5001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    #[cfg(test)]
    pub fn title(self) -> &'static str {
        match self {
            Self::Light => "Paper",
            Self::Dark => "Ink",
        }
    }
}

/// The four user-editable colors. Other theme colors are derived from these.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub accent: Color,
    pub page: Color,
    pub sidebar: Color,
    pub text: Color,
}

impl Colors {
    /// Accept only opaque RGB values. Clashing surfaces and unreadable text are
    /// adjusted later by [`tokens_with`], not rejected here.
    pub fn validate(self) -> Result<(), &'static str> {
        let opaque_rgb =
            |c: Color| c.a == 1.0 && [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v));
        if ColorSlot::ALL
            .into_iter()
            .all(|slot| opaque_rgb(slot.get(self)))
        {
            Ok(())
        } else {
            Err("Colors must be opaque RGB values.")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSlot {
    Accent,
    Page,
    Sidebar,
    Text,
}

impl ColorSlot {
    pub const ALL: [Self; 4] = [Self::Accent, Self::Page, Self::Sidebar, Self::Text];

    pub fn label(self) -> &'static str {
        match self {
            Self::Accent => "Accent",
            Self::Page => "Page",
            Self::Sidebar => "Sidebar",
            Self::Text => "Text",
        }
    }

    /// Position in [`Self::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn get(self, mut colors: Colors) -> Color {
        *self.get_mut(&mut colors)
    }

    pub fn get_mut(self, colors: &mut Colors) -> &mut Color {
        match self {
            Self::Accent => &mut colors.accent,
            Self::Page => &mut colors.page,
            Self::Sidebar => &mut colors.sidebar,
            Self::Text => &mut colors.text,
        }
    }
}

/// The user's color overrides, one optional set per appearance.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Customization {
    pub light: Option<Colors>,
    pub dark: Option<Colors>,
}

impl Customization {
    /// The override for `appearance`, or the built-in theme's colors.
    pub fn colors(self, appearance: Appearance) -> Colors {
        self.override_for(appearance).unwrap_or_else(|| {
            let defaults = tokens(appearance);
            Colors {
                accent: defaults.accent,
                page: defaults.surface,
                sidebar: defaults.panel,
                text: defaults.ink,
            }
        })
    }

    pub fn override_for(mut self, appearance: Appearance) -> Option<Colors> {
        *self.override_mut(appearance)
    }

    pub fn set(&mut self, appearance: Appearance, colors: Colors) {
        *self.override_mut(appearance) = Some(colors);
    }

    pub fn reset(&mut self, appearance: Appearance) {
        *self.override_mut(appearance) = None;
    }

    fn override_mut(&mut self, appearance: Appearance) -> &mut Option<Colors> {
        match appearance {
            Appearance::Light => &mut self.light,
            Appearance::Dark => &mut self.dark,
        }
    }
}

/// Shared surface, typography, interaction, and semantic color tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// Window background around the sidebar and page.
    pub canvas: Color,
    /// The writing page.
    pub surface: Color,
    /// The sidebar.
    pub panel: Color,
    /// Menus, tooltips, and hovered rows.
    pub raised: Color,
    /// Background of a segmented switch.
    pub track: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_text: Color,
    /// Body text.
    pub ink: Color,
    /// Secondary text.
    pub muted: Color,
    pub border: Color,
    pub border_strong: Color,
    pub link: Color,
    pub selection: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub focus: Color,
    pub dark: bool,
}

const PAPER: Tokens = Tokens {
    canvas: rgb(0xF3F1EA),
    surface: rgb(0xFAF8F2),
    panel: rgb(0xE7EBE5),
    raised: rgb(0xFFFFFB),
    track: rgb(0xE1E5DE),
    accent: rgb(0x245B53),
    accent_hover: rgb(0x1B4943),
    accent_text: rgb(0xFCFBF6),
    ink: rgb(0x242D2A),
    muted: rgb(0x59645E),
    border: rgb(0xDCE1D8),
    border_strong: rgb(0xB7C3B8),
    link: rgb(0x285F56),
    selection: rgb(0xC9DCCF),
    success: rgb(0x356342),
    warning: rgb(0x805B24),
    danger: rgb(0x9E4640),
    focus: rgb(0x245B53),
    dark: false,
};

const INK: Tokens = Tokens {
    canvas: rgb(0x121212),
    surface: rgb(0x151515),
    panel: rgb(0x151515),
    raised: rgb(0x1F1F1F),
    track: rgb(0x262626),
    accent: rgb(0x5686C4),
    accent_hover: rgb(0x6A95CB),
    accent_text: BLACK,
    ink: rgb(0xE9EDE5),
    muted: rgb(0xA9ACA7),
    border: rgb(0x373836),
    border_strong: rgb(0x5D5E5C),
    link: rgb(0x608DC8),
    selection: rgb(0x324050),
    success: rgb(0xAAC696),
    warning: rgb(0xD9BB80),
    danger: rgb(0xE5A39A),
    focus: rgb(0x5686C4),
    dark: true,
};

pub fn tokens(appearance: Appearance) -> Tokens {
    match appearance {
        Appearance::Light => PAPER,
        Appearance::Dark => INK,
    }
}

/// The built-in tokens for `appearance` until valid overrides are supplied.
pub fn tokens_with(appearance: Appearance, colors: Option<Colors>) -> Tokens {
    match colors.filter(|c| c.validate().is_ok()) {
        Some(colors) => custom_tokens(appearance, colors),
        None => tokens(appearance),
    }
}

fn custom_tokens(appearance: Appearance, colors: Colors) -> Tokens {
    let base = tokens(appearance);
    let page = colors.page;
    let shares_foreground = |panel: Color| !luminance_ranges(&[page, panel]).is_empty();
    // Some mixed-lightness surfaces cannot share any AA foreground. Preserve
    // the page and accent exactly, moving only the sidebar toward the page in
    // 1% increments until compatible. Stored choices remain untouched.
    let mut panel = colors.sidebar;
    if !shares_foreground(panel) {
        for step in 1..=100 {
            panel = mix(colors.sidebar, page, step as f32 / 100.0);
            if shares_foreground(panel) {
                break;
            }
        }
    }
    let mut canvas = mix(page, BLACK, if base.dark { 0.16 } else { 0.035 });
    let mut raised = mix(page, WHITE, if base.dark { 0.045 } else { 0.35 });
    // Very narrow feasible ranges (e.g. black beside white) leave no room for
    // surface layering. Readability takes precedence over decorative elevation.
    if luminance_ranges(&[page, panel, canvas, raised]).is_empty() {
        canvas = page;
        raised = page;
    }
    let surfaces = [page, panel, canvas, raised];
    let ink = foreground(colors.text, &surfaces);
    let accent_text = black_or_white(colors.accent);
    // Hovering moves the accent away from its text color.
    let hover_toward = if accent_text == BLACK { WHITE } else { BLACK };
    let mut selection = mix(page, colors.accent, 0.18);
    if !readable(ink, &[selection]) {
        selection = page;
    }
    let mut track = mix(panel, ink, 0.08);
    if !readable(ink, &[track]) {
        track = panel;
    }
    Tokens {
        canvas,
        surface: page,
        panel,
        raised,
        track,
        accent: colors.accent,
        accent_hover: mix(colors.accent, hover_toward, 0.12),
        accent_text,
        ink,
        muted: foreground(mix(ink, page, 0.30), &surfaces),
        border: mix(page, ink, 0.16),
        border_strong: mix(page, ink, 0.34),
        link: foreground(colors.accent, &surfaces),
        selection,
        success: foreground(base.success, &surfaces),
        warning: foreground(base.warning, &surfaces),
        danger: foreground(base.danger, &surfaces),
        focus: foreground(colors.accent, &surfaces),
        dark: base.dark,
    }
}

pub fn relative_luminance(color: Color) -> f32 {
    fn linearize(channel: f32) -> f32 {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linearize(color.r) + 0.7152 * linearize(color.g) + 0.0722 * linearize(color.b)
}

pub fn relative_contrast(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn readable(color: Color, surfaces: &[Color]) -> bool {
    surfaces
        .iter()
        .all(|s| relative_contrast(color, *s) >= AA_CONTRAST)
}

/// `color` moved only as far toward black or white as AA contrast on every
/// surface needs, keeping its hue.
fn foreground(color: Color, surfaces: &[Color]) -> Color {
    const BISECTION_STEPS: usize = 30;
    if readable(color, surfaces) {
        return color;
    }
    let luminance = relative_luminance(color);
    let target = luminance_ranges(surfaces)
        .into_iter()
        .map(|(lower, upper)| luminance.clamp(lower, upper))
        .min_by(|a, b| (a - luminance).abs().total_cmp(&(b - luminance).abs()))
        .expect("custom surfaces always have a shared foreground");
    let darken = target < luminance;
    let extreme = if darken { BLACK } else { WHITE };
    // Bisect for the mix toward `extreme` whose luminance reaches `target`.
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..BISECTION_STEPS {
        let mid = (low + high) / 2.0;
        if (relative_luminance(mix(color, extreme, mid)) < target) == darken {
            high = mid;
        } else {
            low = mid;
        }
    }
    mix(color, extreme, (low + high) / 2.0)
}

/// The text luminance intervals that reach AA contrast on every surface;
/// empty when no single text color is readable on all of them.
fn luminance_ranges(surfaces: &[Color]) -> Vec<(f32, f32)> {
    let mut ranges = vec![(0.0_f32, 1.0_f32)];
    for surface in surfaces {
        let luminance = relative_luminance(*surface);
        // Text must be darker or lighter than the surface by the AA ratio.
        let allowed = [
            (0.0, (luminance + 0.05) / AA_CONTRAST_WITH_MARGIN - 0.05),
            (AA_CONTRAST_WITH_MARGIN * (luminance + 0.05) - 0.05, 1.0),
        ];
        ranges = ranges
            .into_iter()
            .flat_map(|(lower, upper)| {
                allowed.into_iter().filter_map(move |(min, max)| {
                    let lower = lower.max(min);
                    let upper = upper.min(max);
                    (lower <= upper).then_some((lower, upper))
                })
            })
            .collect();
    }
    ranges
}

/// Whichever of black or white reads better on `fill`.
pub fn black_or_white(fill: Color) -> Color {
    if relative_contrast(BLACK, fill) >= relative_contrast(WHITE, fill) {
        BLACK
    } else {
        WHITE
    }
}

/// `a` blended toward `b` by `amount` (0 keeps `a`, 1 gives `b`).
pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * amount,
        g: a.g + (b.g - a.g) * amount,
        b: a.b + (b.b - a.b) * amount,
        a: 1.0,
    }
}

pub const fn with_alpha(color: Color, alpha: f32) -> Color {
    Color {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a * alpha,
    }
}

pub fn hsla(color: Color) -> Hsla {
    Hsla::from(color)
}

pub(crate) const fn rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

/// Exactly six ASCII hexadecimal digits, with an optional leading `#`.
pub fn parse_hex(value: &str) -> Option<Color> {
    let digits = value.strip_prefix('#').unwrap_or(value);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(rgb)
}

pub fn hex(color: Color) -> String {
    let r = (color.r * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = (color.g * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (color.b * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_strict_and_round_trips() {
        for s in [
            "",
            "#",
            "fff",
            "#12345",
            "#1234567",
            "#12345678",
            "##123456",
            "#invalid",
            "12345g",
            " 123456",
            "123456\n",
            "+12345",
            "🦀ff",
        ] {
            assert_eq!(parse_hex(s), None, "{s:?}");
        }
        assert_eq!(parse_hex("aBcD01"), Some(rgb(0xABCD01)));
        assert_eq!(parse_hex("#abcdef"), Some(rgb(0xABCDEF)));
        for c in [WHITE, BLACK, rgb(0x1A2B3C)] {
            assert_eq!(parse_hex(&hex(c)), Some(c));
        }
        assert_eq!(hex(rgb(0x12AB03)), "#12AB03");
    }

    fn assert_custom_contrast(appearance: Appearance, colors: Colors) {
        let t = tokens_with(appearance, Some(colors));
        assert_eq!(t.surface, colors.page);
        assert_eq!(t.accent, colors.accent);
        for surface in [t.surface, t.panel, t.canvas, t.raised] {
            for text in [
                t.ink, t.muted, t.link, t.success, t.warning, t.danger, t.focus,
            ] {
                assert!(
                    relative_contrast(text, surface) >= AA_CONTRAST,
                    "{appearance:?} {colors:?}: {text:?} on {surface:?} = {}",
                    relative_contrast(text, surface)
                );
            }
        }
        assert!(relative_contrast(t.ink, t.selection) >= AA_CONTRAST);
        assert!(relative_contrast(t.accent_text, t.accent) >= AA_CONTRAST);
        assert!(relative_contrast(t.accent_text, t.accent_hover) >= AA_CONTRAST);
    }

    #[test]
    fn extremes_and_mixed_surfaces_are_adjusted_without_losing_page_or_accent() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for (page, sidebar, text, accent) in [
                (0xFFFFFF, 0xFFFFFF, 0xFFFFFF, 0xFFFFFF),
                (0x000000, 0x000000, 0x000000, 0x000000),
                (0x000000, 0xFFFFFF, 0xFFFFFF, 0xFF00FF),
                (0xFFFFFF, 0x000000, 0x000000, 0xFFFF00),
                (0x595959, 0xCCCCCC, 0xAAAAAA, 0x00FFFF),
                (0xCCCCCC, 0x595959, 0x777777, 0xFF0000),
                (0x757575, 0x757575, 0x757575, 0x00FF00),
            ] {
                assert_custom_contrast(
                    appearance,
                    Colors {
                        page: rgb(page),
                        sidebar: rgb(sidebar),
                        text: rgb(text),
                        accent: rgb(accent),
                    },
                );
            }
            let c = Colors {
                page: WHITE,
                sidebar: WHITE,
                text: BLACK,
                accent: rgb(0x123456),
            };
            assert_eq!(tokens_with(appearance, Some(c)).ink, c.text);
        }
        let mixed = Colors {
            page: rgb(0x595959),
            sidebar: rgb(0xCCCCCC),
            text: WHITE,
            accent: BLACK,
        };
        assert_ne!(
            tokens_with(Appearance::Light, Some(mixed)).panel,
            mixed.sidebar
        );
    }

    #[test]
    fn appearance_round_trips() {
        assert_eq!(Appearance::parse("light"), Some(Appearance::Light));
        assert_eq!(Appearance::parse("dark"), Some(Appearance::Dark));
        assert_eq!(Appearance::parse("tokyo"), None);

        assert_eq!(Appearance::Light.as_str(), "light");
        assert_eq!(Appearance::Dark.as_str(), "dark");
        assert_eq!(Appearance::Light.title(), "Paper");
        assert_eq!(Appearance::Dark.title(), "Ink");
    }

    #[test]
    fn themes_keep_editorial_colors_and_readable_text() {
        assert_eq!(
            Customization::default().colors(Appearance::Dark),
            Colors {
                accent: rgb(0x5686C4),
                page: rgb(0x151515),
                sidebar: rgb(0x151515),
                text: rgb(0xE9EDE5),
            }
        );
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = tokens(appearance);
            for (surface_name, surface) in [
                ("surface", t.surface),
                ("panel", t.panel),
                ("canvas", t.canvas),
                ("raised", t.raised),
            ] {
                for (text_name, text) in [
                    ("ink", t.ink),
                    ("muted", t.muted),
                    ("link", t.link),
                    ("success", t.success),
                    ("warning", t.warning),
                    ("danger", t.danger),
                ] {
                    assert!(
                        relative_contrast(text, surface) >= AA_CONTRAST,
                        "{appearance:?} {text_name}/{surface_name} must meet WCAG AA"
                    );
                }
            }
            for (name, fill) in [("accent", t.accent), ("accent_hover", t.accent_hover)] {
                assert!(
                    relative_contrast(t.accent_text, fill) >= AA_CONTRAST,
                    "{appearance:?} accent_text/{name} must meet WCAG AA"
                );
            }
            for (name, surface) in [
                ("surface", t.surface),
                ("panel", t.panel),
                ("canvas", t.canvas),
                ("raised", t.raised),
            ] {
                assert!(
                    relative_contrast(t.selection, surface) >= 1.15,
                    "{appearance:?} selection/{name} must remain visible"
                );
            }
        }
    }
}
