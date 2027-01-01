//! Appearance, font, and live color customization modal.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, Bounds, Context, CursorStyle, Entity, FontWeight, MouseButton, Pixels,
    ScrollHandle, Subscription, anchored, canvas, div, point, prelude::*, px,
};

use super::ZariNotes;
use super::style::{divider, icon_button, menu_card, subtle_button, vertical_scrollbar};
use crate::config::Fonts;
use crate::editor::{TextInput, TextInputEvent};
use crate::icons;
use crate::system_font;
use crate::theme::{self, AppTheme, Appearance, Color, ColorSlot, Colors, Tokens, with_alpha};

const SYSTEM_DEFAULT: &str = "System default";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FontTarget {
    Interface,
    Note,
}

impl FontTarget {
    fn index(self) -> usize {
        match self {
            FontTarget::Interface => 0,
            FontTarget::Note => 1,
        }
    }

    fn label(self) -> &'static str {
        match self {
            FontTarget::Interface => "Interface font",
            FontTarget::Note => "Note font",
        }
    }

    fn choice(self, fonts: &Fonts) -> Option<&String> {
        match self {
            FontTarget::Interface => fonts.interface.as_ref(),
            FontTarget::Note => fonts.note.as_ref(),
        }
    }

    fn set(self, fonts: &mut Fonts, family: Option<String>) {
        match self {
            FontTarget::Interface => fonts.interface = family,
            FontTarget::Note => fonts.note = family,
        }
    }
}

pub(super) struct SettingsState {
    pub open: bool,
    /// The slot whose preset swatches are currently expanded.
    open_picker: Option<ColorSlot>,
    /// The font picker dropdown currently expanded, if any.
    open_font_menu: Option<FontTarget>,
    /// Raw hex text drafts, indexed by [`ColorSlot::index`].
    hex_drafts: [String; 4],
    hex_inputs: [Entity<TextInput>; 4],
    _hex_subs: [Subscription; 4],
    save_error: Option<String>,
    /// [`SYSTEM_DEFAULT`], then installed families. Populated on open.
    font_options: Vec<String>,
    body_scroll: ScrollHandle,
    font_menu_scroll: ScrollHandle,
    /// Last painted window-space bounds of each font trigger button, indexed by [`FontTarget::index`].
    font_trigger_bounds: [Rc<Cell<Option<Bounds<Pixels>>>>; 2],
}

impl SettingsState {
    pub(super) fn new(colors: Colors, cx: &mut Context<ZariNotes>) -> Self {
        let drafts = hex_drafts(colors);
        let hex_inputs: [Entity<TextInput>; 4] = std::array::from_fn(|i| {
            let initial = drafts[i].clone();
            cx.new(|cx| {
                TextInput::new("#RRGGBB", cx)
                    .with_text_size(13.0)
                    .with_padding(8.0, 10.0)
                    .with_value(&initial)
            })
        });
        let hex_subs: [Subscription; 4] = std::array::from_fn(|i| {
            let slot = ColorSlot::ALL[i];
            cx.subscribe(
                &hex_inputs[i],
                move |this: &mut ZariNotes, _, event: &TextInputEvent, cx| {
                    if let TextInputEvent::Changed(value) = event {
                        this.on_color_input(slot, value.clone(), cx);
                    }
                },
            )
        });

        Self {
            open: false,
            open_picker: None,
            open_font_menu: None,
            hex_drafts: drafts,
            hex_inputs,
            _hex_subs: hex_subs,
            save_error: None,
            font_options: Vec::new(),
            body_scroll: ScrollHandle::new(),
            font_menu_scroll: ScrollHandle::new(),
            font_trigger_bounds: std::array::from_fn(|_| Rc::new(Cell::new(None))),
        }
    }

    pub(super) fn sync(&mut self, colors: Colors, cx: &mut Context<ZariNotes>) {
        self.hex_drafts = hex_drafts(colors);
        self.open_picker = None;
        for (i, draft) in self.hex_drafts.iter().enumerate() {
            let value = draft.clone();
            self.hex_inputs[i].update(cx, |input, cx| {
                input.set_value(&value, cx);
                input.set_invalid(false, cx);
            });
        }
    }

    pub(super) fn has_invalid_draft(&self) -> bool {
        self.hex_drafts
            .iter()
            .any(|value| theme::parse_hex(value).is_none())
    }
}

fn hex_drafts(colors: Colors) -> [String; 4] {
    std::array::from_fn(|i| theme::hex(ColorSlot::ALL[i].get(colors)))
}

impl ZariNotes {
    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.create = None;
        let colors = self.customization.colors(self.appearance);
        self.settings.sync(colors, cx);
        self.settings.open_font_menu = None;
        self.settings.font_options = std::iter::once(SYSTEM_DEFAULT.to_owned())
            .chain(system_font::families(cx))
            .collect();
        self.settings.open = true;
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.settings.open_font_menu = None;
        self.settings.open_picker = None;
        cx.notify();
    }

    pub(super) fn close_settings_layer(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.settings.open {
            return false;
        }
        if self.settings.open_font_menu.take().is_some() {
            cx.notify();
            return true;
        }
        self.close_settings(cx);
        true
    }

    pub(super) fn sync_settings_colors(&mut self, cx: &mut Context<Self>) {
        let colors = self.customization.colors(self.appearance);
        self.settings.sync(colors, cx);
    }

    fn toggle_color_picker(&mut self, slot: ColorSlot, cx: &mut Context<Self>) {
        self.settings.open_font_menu = None;
        self.settings.open_picker = (self.settings.open_picker != Some(slot)).then_some(slot);
        cx.notify();
    }

    fn toggle_font_menu(&mut self, target: FontTarget, cx: &mut Context<Self>) {
        self.settings.open_picker = None;
        let next = (self.settings.open_font_menu != Some(target)).then_some(target);
        if next.is_some() {
            self.settings
                .font_menu_scroll
                .set_offset(point(px(0.0), px(0.0)));
        }
        self.settings.open_font_menu = next;
        cx.notify();
    }

    fn on_color_input(&mut self, slot: ColorSlot, value: String, cx: &mut Context<Self>) {
        let parsed = theme::parse_hex(&value);
        self.settings.hex_drafts[slot.index()] = value;
        self.settings.hex_inputs[slot.index()]
            .update(cx, |input, cx| input.set_invalid(parsed.is_none(), cx));
        if let Some(color) = parsed {
            self.apply_color(slot, color, cx);
        } else {
            cx.notify();
        }
    }

    fn pick_color(&mut self, slot: ColorSlot, color: Color, cx: &mut Context<Self>) {
        let formatted = theme::hex(color);
        self.settings.hex_drafts[slot.index()] = formatted.clone();
        self.settings.hex_inputs[slot.index()].update(cx, |input, cx| {
            input.set_value(&formatted, cx);
            input.set_invalid(false, cx);
        });
        self.apply_color(slot, color, cx);
    }

    fn apply_color(&mut self, slot: ColorSlot, color: Color, cx: &mut Context<Self>) {
        let mut colors = self.customization.colors(self.appearance);
        *slot.get_mut(&mut colors) = color;
        self.customization.set(self.appearance, colors);
        self.persist_colors();
        self.sync_global_theme(cx);
        cx.notify();
    }

    fn reset_colors(&mut self, cx: &mut Context<Self>) {
        self.customization.reset(self.appearance);
        let colors = self.customization.colors(self.appearance);
        self.settings.sync(colors, cx);
        self.persist_colors();
        self.sync_global_theme(cx);
        cx.notify();
    }

    fn pick_font(&mut self, target: FontTarget, choice: String, cx: &mut Context<Self>) {
        let family = (choice != SYSTEM_DEFAULT).then_some(choice);
        target.set(&mut self.fonts, family);
        self.settings.open_font_menu = None;
        let saved = crate::config::save_fonts(&self.fonts);
        self.record_settings_save(saved);
        self.sync_global_theme(cx);
        cx.notify();
    }

    fn persist_colors(&mut self) {
        let saved = crate::config::save_customization(&self.customization);
        self.record_settings_save(saved);
    }

    fn record_settings_save(&mut self, saved: std::io::Result<()>) {
        self.settings.save_error = saved
            .err()
            .map(|error| format!("Could not save settings: {error}"));
    }

    /// Centered Settings modal layered over a dimmed backdrop.
    pub(super) fn settings_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings.open {
            return None;
        }
        let theme = cx.global::<AppTheme>().clone();
        let look = theme.look;
        let entity_backdrop = cx.entity();
        let entity_close = cx.entity();
        let entity_done = cx.entity();

        let header = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child("Settings"),
            )
            .child(icon_button(
                "settings-close-btn",
                icons::close(&look),
                "Close settings",
                &look,
                move |_, cx| {
                    entity_close.update(cx, |app, cx| app.close_settings(cx));
                },
            ));

        let footer = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.0))
                    .text_color(if self.settings.save_error.is_some() {
                        look.danger
                    } else {
                        look.muted
                    })
                    .child(if self.settings.save_error.is_some() {
                        "Changes could not be saved."
                    } else {
                        "Changes are saved automatically."
                    }),
            )
            .child(subtle_button(
                "settings-done-btn",
                div().text_size(px(14.0)).child("Done"),
                8.0,
                16.0,
                &look,
                true,
                move |_, cx| {
                    entity_done.update(cx, |app, cx| app.close_settings(cx));
                },
            ));

        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("settings-body-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings.body_scroll)
                    .flex()
                    .flex_col()
                    .pr(px(16.0))
                    .child(self.settings_panel(&theme, cx)),
            )
            .child(vertical_scrollbar(&self.settings.body_scroll, &look, 5.0));

        let card = menu_card(&look)
            .w(px(560.0))
            .max_w_full()
            .h_full()
            .max_h(px(640.0))
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(footer);

        let mut overlay = div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(with_alpha(theme::BLACK, 0.4))
            .p(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                entity_backdrop.update(cx, |app, cx| app.close_settings(cx));
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(card);

        if let Some(target) = self.settings.open_font_menu
            && let Some(trigger_bounds) = self.settings.font_trigger_bounds[target.index()].get()
        {
            overlay = overlay.child(self.font_menu_overlay(target, trigger_bounds, &theme, cx));
        }

        Some(overlay.into_any_element())
    }

    fn settings_panel(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let look = &theme.look;

        let theme_section = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child("Theme"),
            )
            .child(self.appearance_switch("settings", look, cx));

        let fonts_section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child("Fonts"),
            )
            .child(self.font_control(FontTarget::Interface, theme, cx))
            .child(self.font_control(FontTarget::Note, theme, cx));

        let mut colors_section = div().w_full().flex().flex_col().gap(px(12.0)).child(
            div()
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(look.ink)
                .child("Colors"),
        );

        for slot in ColorSlot::ALL {
            colors_section = colors_section.child(self.color_control(slot, look, cx));
        }

        if self.settings.has_invalid_draft() {
            colors_section = colors_section.child(
                div()
                    .text_size(px(13.0))
                    .text_color(look.danger)
                    .child("Enter six hex digits after #, for example #5686C4."),
            );
        }

        let chosen = self.customization.colors(self.appearance);
        if chosen.text != look.ink || chosen.page != look.surface || chosen.sidebar != look.panel {
            colors_section = colors_section.child(
                div()
                    .text_size(px(12.0))
                    .text_color(look.muted)
                    .child("Colors adjusted for contrast."),
            );
        }

        let entity_reset = cx.entity();
        colors_section = colors_section.child(div().flex().flex_row().child(subtle_button(
            "settings-reset-colors",
            div().text_size(px(13.0)).child("Reset colors"),
            8.0,
            12.0,
            look,
            true,
            move |_, cx| {
                entity_reset.update(cx, |app, cx| app.reset_colors(cx));
            },
        )));

        let mut body = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(theme_section)
            .child(divider(look))
            .child(fonts_section)
            .child(divider(look))
            .child(colors_section);

        if let Some(error) = &self.settings.save_error {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .text_color(look.danger)
                    .child(error.clone()),
            );
        }

        body.into_any_element()
    }

    fn font_control(
        &self,
        target: FontTarget,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &theme.look;
        let options = &self.settings.font_options;
        let chosen = target
            .choice(&self.fonts)
            .filter(|family| options.contains(family))
            .map_or(SYSTEM_DEFAULT, String::as_str);
        let open = self.settings.open_font_menu == Some(target);
        let entity_toggle = cx.entity();
        let border = if open { look.focus } else { look.border };
        let hover_border = if open { look.focus } else { look.border_strong };
        let id = match target {
            FontTarget::Interface => "font-picker-interface",
            FontTarget::Note => "font-picker-note",
        };

        let trigger_bounds = self.settings.font_trigger_bounds[target.index()].clone();
        let bounds_probe = canvas(
            move |bounds, _window, _cx| {
                trigger_bounds.set(Some(bounds));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let trigger = div()
            .id(id)
            .relative()
            .w(px(180.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(look.surface)
            .border_1()
            .border_color(border)
            .hover(move |s| s.border_color(hover_border))
            .cursor(CursorStyle::PointingHand)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            // Keep picker readable even when a decorative font is selected.
            .font_family(theme.default_font.clone())
            .text_size(px(13.0))
            .text_color(look.ink)
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                entity_toggle.update(cx, |app, cx| app.toggle_font_menu(target, cx));
            })
            .child(bounds_probe)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(chosen.to_owned()),
            )
            .child(icons::chevron(open, look));

        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child(target.label()),
            )
            .child(trigger)
            .into_any_element()
    }

    /// Floating font selector anchored to its trigger button so opening it never
    /// shifts settings layout and scrolling stays strictly inside the list.
    fn font_menu_overlay(
        &self,
        target: FontTarget,
        trigger_bounds: Bounds<Pixels>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = &theme.look;
        let options = &self.settings.font_options;
        let chosen = target
            .choice(&self.fonts)
            .filter(|family| options.contains(family))
            .map_or(SYSTEM_DEFAULT, String::as_str);

        let menu_items: Vec<AnyElement> = options
            .iter()
            .enumerate()
            .map(|(idx, option)| {
                let is_selected = option == chosen;
                let choice = option.clone();
                let entity = cx.entity();
                let hover_bg = look.surface;
                div()
                    .id(("font-opt", idx))
                    .w_full()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .font_family(theme.default_font.clone())
                    .text_size(px(13.0))
                    .text_color(look.ink)
                    .when(is_selected, |el| el.bg(look.selection))
                    .when(!is_selected, |el| el.hover(move |s| s.bg(hover_bg)))
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        entity.update(cx, |app, cx| app.pick_font(target, choice.clone(), cx));
                    })
                    .child(option.clone())
                    .into_any_element()
            })
            .collect();

        let dropdown = menu_card(look)
            .relative()
            .occlude()
            .w(px(280.0))
            .max_h(px(240.0))
            .p(px(4.0))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("settings-font-menu-scroll")
                    .w_full()
                    .max_h(px(230.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.settings.font_menu_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pr(px(10.0))
                    .children(menu_items),
            )
            .child(vertical_scrollbar(
                &self.settings.font_menu_scroll,
                look,
                5.0,
            ));

        let entity_close_left = cx.entity();
        let entity_close_right = cx.entity();
        div()
            .id("settings-font-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                entity_close_left.update(cx, |app, cx| {
                    app.settings.open_font_menu = None;
                    cx.notify();
                });
            })
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                cx.stop_propagation();
                entity_close_right.update(cx, |app, cx| {
                    app.settings.open_font_menu = None;
                    cx.notify();
                });
            })
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                anchored()
                    .anchor(Anchor::TopRight)
                    .attach(trigger_bounds, Anchor::BottomRight)
                    .offset(point(px(0.0), px(6.0)))
                    .snap_to_window_with_margin(px(12.0))
                    .child(dropdown),
            )
            .into_any_element()
    }

    fn color_control(&self, slot: ColorSlot, look: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.customization.colors(self.appearance);
        let picker_open = self.settings.open_picker == Some(slot);
        let current = slot.get(colors);
        let entity_toggle = cx.entity();

        let row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(swatch(
                format!("swatch-slot-{}", slot.index()),
                current,
                picker_open,
                look,
                move |cx| {
                    entity_toggle.update(cx, |app, cx| app.toggle_color_picker(slot, cx));
                },
            ))
            .child(
                div()
                    .flex_1()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.ink)
                    .child(slot.label()),
            )
            .child(
                div()
                    .w(px(110.0))
                    .child(self.settings.hex_inputs[slot.index()].clone()),
            );

        if !picker_open {
            return row.into_any_element();
        }

        let presets = preset_colors(slot, self.appearance)
            .into_iter()
            .enumerate()
            .map(|(i, color)| {
                let entity = cx.entity();
                swatch(
                    format!("swatch-preset-{}-{i}", slot.index()),
                    color,
                    color == current,
                    look,
                    move |cx| {
                        entity.update(cx, |app, cx| app.pick_color(slot, color, cx));
                    },
                )
            });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(row)
            .child(div().flex().flex_row().gap(px(8.0)).children(presets))
            .into_any_element()
    }
}

fn swatch(
    id: String,
    color: Color,
    selected: bool,
    look: &Tokens,
    on_click: impl Fn(&mut gpui::App) + 'static,
) -> AnyElement {
    let ink = look.ink;
    let border = if selected { ink } else { look.border_strong };
    div()
        .id(id)
        .size(px(30.0))
        .flex_shrink_0()
        .rounded(px(7.0))
        .bg(color)
        .when(selected, |el| el.border_2().border_color(border))
        .when(!selected, |el| {
            el.border_1()
                .border_color(border)
                .hover(move |s| s.border_2().border_color(ink))
        })
        .cursor(CursorStyle::PointingHand)
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            on_click(cx);
        })
        .into_any_element()
}

/// The swatches offered under a slot's picker.
fn preset_colors(slot: ColorSlot, appearance: Appearance) -> [Color; 8] {
    let presets = match slot {
        ColorSlot::Accent => [
            0x245B53, 0x93B9A6, 0x5686C4, 0x9C7CC2, 0xC47587, 0xC38C50, 0x667786, 0x343A38,
        ],
        ColorSlot::Page | ColorSlot::Sidebar if appearance == Appearance::Light => [
            0xFFFFFF, 0xFAF8F2, 0xF2EBDE, 0xE7EBE5, 0xE5EDF3, 0xEEE8F0, 0xF1E5E4, 0xE7E9E8,
        ],
        ColorSlot::Page | ColorSlot::Sidebar => [
            0x151515, 0x202624, 0x1C2220, 0x242832, 0x29252E, 0x30272A, 0x302C25, 0x303534,
        ],
        ColorSlot::Text => [
            0x151515, 0x242D2A, 0x3B414B, 0x564A47, 0xE9EDE5, 0xFAF8F2, 0xD7DFED, 0xFFFFFF,
        ],
    };
    presets.map(theme::rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_colors_round_trip_as_valid_hex() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for slot in ColorSlot::ALL {
                for color in preset_colors(slot, appearance) {
                    let formatted = theme::hex(color);
                    assert_eq!(theme::parse_hex(&formatted), Some(color));
                }
            }
        }
    }

    #[test]
    fn invalid_hex_drafts_are_rejected() {
        for bad in ["#12", "#xx", "not-a-color", ""] {
            assert!(theme::parse_hex(bad).is_none());
        }
    }
}
