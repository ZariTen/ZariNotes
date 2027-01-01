//! Sidebar and editor chrome: buttons, switches, tooltips, scrollbars, and surfaces.

use gpui::{
    AnyElement, AnyView, App, Bounds, BoxShadow, Context, CursorStyle, Div, ElementId, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, ScrollHandle, SharedString, Window, canvas, div,
    fill, point, prelude::*, px, relative, size,
};

use crate::theme::{self, AppTheme, Color, Tokens, hsla, with_alpha};

/// Minimal theme-matched tooltip view rendered natively by GPUI.
struct TooltipView {
    text: SharedString,
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let look = theme.look;
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(8.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.border)
            .text_size(px(12.0))
            .line_height(relative(1.3))
            .font_family(theme.ui_font.clone())
            .text_color(look.ink)
            .shadow(card_shadow(look.dark))
            .child(self.text.clone())
    }
}

pub(super) fn tooltip_view(text: impl Into<SharedString>, cx: &mut App) -> AnyView {
    let text = text.into();
    cx.new(|_| TooltipView { text }).into()
}

pub(super) fn card_shadow(dark: bool) -> Vec<BoxShadow> {
    if dark {
        vec![BoxShadow {
            color: hsla(with_alpha(theme::BLACK, 0.5)),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(12.0),
            spread_radius: px(0.0),
            inset: false,
        }]
    } else {
        vec![BoxShadow {
            color: hsla(with_alpha(theme::BLACK, 0.06)),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(6.0),
            spread_radius: px(0.0),
            inset: false,
        }]
    }
}

pub(super) fn divider(look: &Tokens) -> Div {
    div().w_full().h(px(1.0)).flex_shrink_0().bg(look.border)
}

pub(super) fn menu_card(look: &Tokens) -> Div {
    div()
        .bg(look.raised)
        .text_color(look.ink)
        .border_1()
        .border_color(look.border_strong)
        .rounded(px(8.0))
        .shadow(card_shadow(look.dark))
}

pub(super) fn panel_card(look: &Tokens) -> Div {
    div()
        .bg(look.panel)
        .text_color(look.ink)
        .rounded(px(12.0))
        .overflow_hidden()
}

pub(super) fn writing_surface(look: &Tokens) -> Div {
    div()
        .bg(look.surface)
        .text_color(look.ink)
        .border_1()
        .border_color(look.border)
        .rounded(px(12.0))
        .overflow_hidden()
}

pub(super) fn guide_card(look: &Tokens) -> Div {
    div()
        .bg(look.raised)
        .text_color(look.ink)
        .border_1()
        .border_color(look.border)
        .rounded(px(10.0))
}

pub(super) fn keycap(look: &Tokens) -> Div {
    div()
        .bg(look.track)
        .text_color(look.ink)
        .border_1()
        .border_color(look.border)
        .rounded(px(6.0))
}

pub(super) fn icon_button(
    id: impl Into<ElementId>,
    icon: impl IntoElement,
    tip: &'static str,
    look: &Tokens,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let raised = look.raised;
    let surface = look.surface;
    div()
        .id(id)
        .size(px(30.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(raised))
        .active(move |s| s.bg(surface))
        .tooltip(move |_window, cx| tooltip_view(tip, cx))
        .on_mouse_down(MouseButton::Left, move |_: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            on_click(window, cx);
        })
        .child(icon)
        .into_any_element()
}

pub(super) fn primary_button(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    pad_y: f32,
    pad_x: f32,
    look: &Tokens,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    primary_button_aligned(id, content, pad_y, pad_x, false, look, enabled, on_click)
}

pub(super) fn primary_button_left(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    pad_y: f32,
    pad_x: f32,
    look: &Tokens,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    primary_button_aligned(id, content, pad_y, pad_x, true, look, enabled, on_click)
}

#[allow(clippy::too_many_arguments)]
fn primary_button_aligned(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    pad_y: f32,
    pad_x: f32,
    align_left: bool,
    look: &Tokens,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let bg = if enabled {
        look.accent
    } else {
        with_alpha(look.accent, 0.5)
    };
    let hover = look.accent_hover;
    let fg = if enabled {
        look.accent_text
    } else {
        with_alpha(look.accent_text, 0.45)
    };
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .when(align_left, |el| el.w_full().justify_start())
        .when(!align_left, |el| el.justify_center())
        .px(px(pad_x))
        .py(px(pad_y))
        .rounded(px(8.0))
        .bg(bg)
        .text_color(fg)
        .when(enabled, |el| {
            el.cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    on_click(window, cx);
                })
        })
        .child(content)
        .into_any_element()
}

pub(super) fn subtle_button(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    pad_y: f32,
    pad_x: f32,
    look: &Tokens,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let bg = if enabled {
        look.surface
    } else {
        with_alpha(look.surface, 0.5)
    };
    let hover = look.raised;
    let fg = if enabled {
        look.ink
    } else {
        with_alpha(look.ink, 0.45)
    };
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .px(px(pad_x))
        .py(px(pad_y))
        .rounded(px(8.0))
        .bg(bg)
        .border_1()
        .border_color(look.border)
        .text_color(fg)
        .when(enabled, |el| {
            el.cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    on_click(window, cx);
                })
        })
        .child(content)
        .into_any_element()
}

pub(super) fn danger_button(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    pad_y: f32,
    pad_x: f32,
    look: &Tokens,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let bg = look.danger;
    let fg = destructive_text_color(look);
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .px(px(pad_x))
        .py(px(pad_y))
        .rounded(px(8.0))
        .bg(bg)
        .text_color(fg)
        .cursor(CursorStyle::PointingHand)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx);
        })
        .child(content)
        .into_any_element()
}

pub(super) fn switch(look: &Tokens, first: AnyElement, second: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded(px(6.0))
        .bg(look.track)
        .child(first)
        .child(second)
        .into_any_element()
}

pub(super) fn segment(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    tip: &'static str,
    look: &Tokens,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let raised = look.raised;
    let surface = look.surface;
    let fg = if active { look.ink } else { look.muted };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .text_size(px(12.0))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(fg)
        .cursor(CursorStyle::PointingHand)
        .when(active, |el| el.bg(raised))
        .when(!active, |el| el.hover(move |s| s.bg(surface)))
        .tooltip(move |_window, cx| tooltip_view(tip, cx))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx);
        })
        .child(label)
        .into_any_element()
}

/// Quiet vertical scrollbar thumb painted directly on the GPU over any
/// GPUI [`ScrollHandle`] container.
pub(super) fn vertical_scrollbar(handle: &ScrollHandle, look: &Tokens, width: f32) -> AnyElement {
    let handle = handle.clone();
    let thumb_color = with_alpha(look.muted, 0.32);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _cx| {
            let max_y = f32::from(handle.max_offset().y);
            let view_h = f32::from(bounds.size.height);
            if max_y <= 1.0 || view_h <= 16.0 {
                return;
            }
            let content_h = view_h + max_y;
            let track_margin = 4.0;
            let track_h = (view_h - track_margin * 2.0).max(12.0);
            let thumb_h = ((view_h / content_h) * track_h).clamp(24.0, track_h);
            let scroll_y = (-f32::from(handle.offset().y)).clamp(0.0, max_y);
            let ratio = scroll_y / max_y;
            let thumb_y = track_margin + ratio * (track_h - thumb_h);
            let thumb_bounds = Bounds::new(
                point(bounds.right() - px(width + 3.0), bounds.top() + px(thumb_y)),
                size(px(width), px(thumb_h)),
            );
            window.paint_quad(fill(thumb_bounds, thumb_color).corner_radii(px(width)));
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// Whitespace-separated words. Markdown marks count as words; this is a writing
/// glance, not a rendered-text count.
pub(super) fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

pub(super) fn words_label(n: usize) -> String {
    match n {
        0 => "Empty".into(),
        1 => "1 word".into(),
        n => format!("{n} words"),
    }
}

pub(super) fn backlinks_label(n: usize) -> String {
    match n {
        1 => "1 backlink".into(),
        n => format!("{n} backlinks"),
    }
}

pub(super) fn destructive_text_color(look: &Tokens) -> Color {
    theme::black_or_white(look.danger)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{self, Appearance, Colors};

    #[test]
    fn custom_selection_and_destructive_actions_keep_readable_legends() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let look = theme::tokens_with(
                appearance,
                Some(Colors {
                    accent: theme::WHITE,
                    page: theme::WHITE,
                    sidebar: theme::BLACK,
                    text: theme::WHITE,
                }),
            );
            assert!(theme::relative_contrast(look.ink, look.selection) >= theme::AA_CONTRAST);
            assert!(
                theme::relative_contrast(destructive_text_color(&look), look.danger)
                    >= theme::AA_CONTRAST
            );
        }
    }

    #[test]
    fn word_count_splits_on_whitespace() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("  hello   world\n"), 2);
        assert_eq!(word_count("one"), 1);
        assert_eq!(words_label(0), "Empty");
        assert_eq!(words_label(1), "1 word");
        assert_eq!(words_label(3), "3 words");
    }
}
