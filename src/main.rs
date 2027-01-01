//! ZariNotes: a minimal Markdown notes app powered by GPUI.
//!
//! Pick a workspace folder, browse its `.md` files, and edit them with live
//! preview or as plain source.

mod app;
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

fn main() {
    system_font::configure_linux_text_rendering();
    app::run();
}
