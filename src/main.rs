//! ZariNotes: a minimal Markdown notes app powered by GPUI.
//!
//! Pick a workspace folder, browse its `.md` files, and edit them with live
//! preview or as plain source.

#![allow(dead_code)]

mod config;
mod editor;
mod highlight;
mod history;
mod icons;
mod images;
mod links;
mod live;
mod markdown;
mod system_font;
mod theme;
mod tree;

use gpui::{
    App, Bounds, Context, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, size,
};

struct BootstrapView;

impl Render for BootstrapView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<theme::AppTheme>();
        let look = theme.look;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(look.canvas)
            .text_color(look.ink)
            .font_family(theme.ui_font.clone())
            .child(icons::brand_mark(&look))
    }
}

fn main() {
    gpui_platform::application()
        .with_assets(icons::ZariAssets)
        .run(|cx: &mut App| {
            let appearance = config::load_appearance();
            let customization = config::load_customization();
            let fonts = config::load_fonts();
            cx.set_global(theme::AppTheme::from_config(
                appearance,
                customization,
                &fonts,
            ));
            editor::bind_keys(cx);

            let bounds = Bounds::centered(None, size(px(1180.0), px(780.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(820.0), px(540.0))),
                app_id: Some("zarinotes".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("ZariNotes".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            cx.open_window(options, |_, cx| cx.new(|_| BootstrapView))
                .detach_and_log_err(cx);
            cx.activate(true);
        });
}
