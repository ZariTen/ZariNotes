//! Paste. An image is saved beside the note; anything else is inserted as text.
//!
//! Uses GPUI's native clipboard first (handling direct image entries, copied
//! file paths, and text without spawning subprocesses), falling back to
//! `wl-paste` / `xclip` on Linux when a compositor offers image formats only
//! through external clipboard tools.

use std::path::Path;

use gpui::{ClipboardEntry, Context};

use super::ZariNotes;
use crate::images::{self, ClipboardOffer, ImageBytes};

impl ZariNotes {
    pub(super) fn paste(&mut self, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }

        // 1. Try GPUI's native clipboard entries first (fast, zero-subprocess).
        let native_item = cx.read_from_clipboard();
        if let Some(item) = &native_item {
            for entry in &item.entries {
                match entry {
                    ClipboardEntry::Image(img) => {
                        if !img.bytes.is_empty()
                            && let Some(ext) = images::extension_for_format(img.format)
                        {
                            self.insert_image(
                                ImageBytes {
                                    bytes: img.bytes.clone(),
                                    extension: ext.to_owned(),
                                },
                                cx,
                            );
                            return;
                        }
                    }
                    ClipboardEntry::ExternalPaths(paths) => {
                        if let Some(first) = paths.paths().first()
                            && let Some(path) = images::copied_image_file(&first.to_string_lossy())
                        {
                            self.insert_copied_file(&path, cx);
                            return;
                        }
                    }
                    ClipboardEntry::String(_) => {}
                }
            }
        }

        let native_text = native_item.and_then(|item| item.text());

        // 2. Check external Linux clipboard tools off the UI thread so copied
        //    screenshots / browser images work across every Wayland & X11 setup.
        cx.spawn(async move |this, cx| {
            let offer = cx
                .background_executor()
                .spawn(async { images::read_clipboard() })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.finish_paste(offer, native_text, cx);
            });
        })
        .detach();
    }

    fn finish_paste(
        &mut self,
        offer: ClipboardOffer,
        native_text: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let image_tool_missing = matches!(offer, ClipboardOffer::ToolMissing);
        match offer {
            ClipboardOffer::Image(image) => self.insert_image(image, cx),
            ClipboardOffer::None | ClipboardOffer::ToolMissing => {
                let text = native_text.or_else(|| cx.read_from_clipboard().and_then(|i| i.text()));
                self.paste_text_or_file(text, image_tool_missing, cx);
            }
        }
    }

    fn paste_text_or_file(
        &mut self,
        text: Option<String>,
        image_tool_missing: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = text.filter(|t| !t.is_empty()) else {
            if image_tool_missing {
                self.notice = Some(
                    "Could not read an image from the clipboard. Install wl-clipboard on Wayland, or xclip on X11."
                        .into(),
                );
                cx.notify();
            }
            return;
        };
        if let Some(path) = images::copied_image_file(&text) {
            self.insert_copied_file(&path, cx);
            return;
        }
        self.paste_plain_text(&text, cx);
    }

    fn insert_copied_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
            self.paste_plain_text(&path.display().to_string(), cx);
            return;
        };
        match std::fs::read(path) {
            Ok(bytes) => self.insert_image(
                ImageBytes {
                    bytes,
                    extension: extension.to_owned(),
                },
                cx,
            ),
            Err(error) => {
                self.notice = Some(format!("Could not read {}: {error}", path.display()));
                cx.notify();
            }
        }
    }

    fn insert_image(&mut self, image: ImageBytes, cx: &mut Context<Self>) {
        let Some(dir) = self.note_dir() else {
            self.notice = Some("Open a note before pasting an image.".into());
            cx.notify();
            return;
        };
        match images::save_image(&dir, &image) {
            Ok(filename) => {
                self.notice = None;
                let column = self.cursor(cx).map(|cursor| cursor.column).unwrap_or(0);
                self.paste_plain_text(&images::paste_snippet(column, &filename), cx);
            }
            Err(error) => {
                self.notice = Some(format!("Could not save the image: {error}"));
                cx.notify();
            }
        }
    }
}
