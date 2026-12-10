//! Rendered Markdown, with the cursor's segment shown as source.

use std::ops::Range;
use std::path::{Path, PathBuf};

use iced::advanced::widget::Id;
use iced::font::Weight;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::text_editor::{Binding, KeyPress, Position};
use iced::widget::{
    checkbox, column, container, image, markdown, mouse_area, rich_text, row, scrollable, space,
    stack, text, text_editor,
};
use iced::{Border, Color, ContentFit, Element, Fill, Font, Padding, Theme, mouse};

use super::split::continue_list;
use super::{EDITOR_ID, Kind, LINE_HEIGHT, Live, Msg, Nav, SCROLL_ID, Segment, TEXT_SIZE};
use crate::highlight;
use crate::icons;
use crate::images;
use crate::theme;

impl Live {
    pub fn view<'a>(
        &'a self,
        theme: &Theme,
        note_dir: Option<&Path>,
        find_match: Option<(Position, Range<usize>)>,
    ) -> Element<'a, Msg> {
        let settings = markdown_settings(theme);
        let note_dir = note_dir.map(Path::to_path_buf);
        let find_match = find_match.and_then(|(position, range)| {
            self.editor_lines
                .contains(&position.line)
                .then(|| (position.line - self.editor_lines.start, range))
        });
        scrollable(
            container(
                column(self.blocks(settings, note_dir.as_ref(), find_match))
                    .max_width(780)
                    .padding([40, 40]),
            )
            .center_x(Fill)
            .padding(Padding::ZERO.bottom(200)),
        )
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .margin(3),
        ))
        .style(theme::scrollbar)
        .id(Id::new(SCROLL_ID))
        .height(Fill)
        .into()
    }

    fn blocks<'a>(
        &'a self,
        settings: markdown::Settings,
        note_dir: Option<&PathBuf>,
        find_match: Option<(usize, Range<usize>)>,
    ) -> Vec<Element<'a, Msg>> {
        let mut blocks = Vec::with_capacity(self.segments.len());
        for (i, seg) in self.segments.iter().enumerate() {
            let start = seg.lines.start;
            // The editor is one widget for the whole span. Later lines in that
            // span are already inside it, so they must not render again.
            if !self.editor_lines.contains(&start) {
                blocks.push(self.rendered(i, seg, settings, note_dir));
            } else if start == self.editor_lines.start {
                blocks.push(self.editor_view(find_match.clone()));
            }
        }
        blocks
    }

    fn editor_view(&self, find_match: Option<(usize, Range<usize>)>) -> Element<'_, Msg> {
        let caret = self.caret_edges();
        let line_text = self.editor_line_text();
        let editor = text_editor(&self.editor)
            .id(Id::new(EDITOR_ID))
            .on_action(Msg::Edit)
            .size(TEXT_SIZE)
            .padding(0)
            .highlight_with::<highlight::Highlighter>(
                highlight::Settings {
                    mono: false,
                    find_match,
                },
                highlight::to_format,
            )
            .key_binding(move |key_press: KeyPress| editor_key(&caret, &line_text, key_press))
            .style(|theme, status| iced::widget::text_editor::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                ..iced::widget::text_editor::default(theme, status)
            });
        // Always the same wrapper. Swapping it on and off when a drag starts
        // rebuilds the editor widget, which drops focus — the caret and the
        // selection highlight are only drawn while it is focused, and keys
        // stop landing.
        mouse_area(editor)
            .on_move(Msg::EditorDrag)
            .on_release(Msg::DragEnd)
            .into()
    }

    fn caret_edges(&self) -> CaretEdges {
        let caret = self.editor.cursor();
        let last = self.editor.line_count().saturating_sub(1);
        let line_len = self
            .editor
            .line(caret.position.line)
            .map(|line| line.text.len())
            .unwrap_or(0);
        let no_selection = caret.selection.is_none();
        let at_top = caret.position.line == 0;
        let at_bottom = caret.position.line == last;
        CaretEdges {
            at_top,
            at_bottom,
            at_start: no_selection && at_top && caret.position.column == 0,
            at_end: no_selection && at_bottom && caret.position.column >= line_len,
            at_line_end: caret.position.column >= line_len,
            no_selection,
        }
    }

    fn editor_line_text(&self) -> String {
        let line = self.editor.cursor().position.line;
        self.editor
            .line(line)
            .map(|line| line.text.into_owned())
            .unwrap_or_default()
    }

    fn rendered<'a>(
        &'a self,
        index: usize,
        seg: &'a Segment,
        settings: markdown::Settings,
        note_dir: Option<&PathBuf>,
    ) -> Element<'a, Msg> {
        let body = self.segment_body(seg, settings, note_dir);
        let indent = seg.indent as f32 * TEXT_SIZE * 0.5;
        mouse_area(
            container(body)
                .width(Fill)
                .padding(Padding::ZERO.left(indent)),
        )
        .on_press(Msg::Activate(index))
        .on_release(Msg::DragEnd)
        .on_move(move |point| Msg::Hover(index, point))
        .interaction(if self.resize.is_some() {
            mouse::Interaction::ResizingDiagonallyDown
        } else {
            mouse::Interaction::Text
        })
        .into()
    }

    fn segment_body<'a>(
        &'a self,
        seg: &'a Segment,
        settings: markdown::Settings,
        note_dir: Option<&PathBuf>,
    ) -> Element<'a, Msg> {
        if let Some(body) = blank_body(seg) {
            return body;
        }
        if let Some(body) = self.front_matter_body(seg) {
            return body;
        }
        if seg.items.is_empty() {
            return text(seg.source.as_str())
                .size(TEXT_SIZE)
                .style(dim_ink)
                .into();
        }
        markdown::view_with(
            &seg.items,
            settings,
            &Viewer {
                line: seg.lines.start,
                note_dir: note_dir.cloned(),
                drag: self.resize.clone(),
            },
        )
    }

    fn front_matter_body<'a>(&'a self, seg: &'a Segment) -> Option<Element<'a, Msg>> {
        if seg.kind != Kind::FrontMatter {
            return None;
        }
        let lines = self.lines[seg.lines.clone()].iter().map(|line| {
            text(line.as_str())
                .font(Font::MONOSPACE)
                .size(TEXT_SIZE * 0.8)
                .style(dim_ink)
                .into()
        });
        Some(
            container(column(lines))
                .padding(8)
                .width(Fill)
                .style(container::rounded_box)
                .into(),
        )
    }
}

#[derive(Clone, Copy)]
struct CaretEdges {
    at_top: bool,
    at_bottom: bool,
    at_start: bool,
    at_end: bool,
    at_line_end: bool,
    no_selection: bool,
}

fn editor_key(caret: &CaretEdges, line: &str, key_press: KeyPress) -> Option<Binding<Msg>> {
    if let Some(msg) = command(key_press.key.as_ref(), key_press.modifiers) {
        return Some(Binding::Custom(msg));
    }
    if let Some(binding) = edge_binding(caret, &key_press) {
        return Some(binding);
    }
    if let Some(binding) = tab_binding(&key_press) {
        return Some(binding);
    }
    if should_continue_list(caret, &key_press)
        && let Some(binding) = continue_list(line)
    {
        return Some(binding);
    }
    Binding::from_key_press(key_press)
}

/// Ctrl+S saves, Ctrl+E toggles live preview, Ctrl+Z undoes, Ctrl+Shift+Z and
/// Ctrl+Y redo, Ctrl+V pastes, Ctrl+F opens find. Both editors and the
/// window share one table.
pub fn command(key: Key<&str>, modifiers: Modifiers) -> Option<Msg> {
    if !modifiers.command() {
        return None;
    }
    // Shift+Z is redo. It has to be tried before plain Z, or undo would steal it.
    match key {
        Key::Character("s") => Some(Msg::Save),
        Key::Character("e") => Some(Msg::ToggleMode),
        Key::Character("z" | "Z") if modifiers.shift() => Some(Msg::Redo),
        Key::Character("y" | "Y") if !modifiers.shift() => Some(Msg::Redo),
        Key::Character("z" | "Z") => Some(Msg::Undo),
        Key::Character("v") if !modifiers.alt() => Some(Msg::Paste),
        Key::Character("f" | "F") if !modifiers.alt() && !modifiers.shift() => Some(Msg::Find),
        _ => None,
    }
}

fn edge_binding(caret: &CaretEdges, key_press: &KeyPress) -> Option<Binding<Msg>> {
    let plain = modifiers_are_plain(key_press.modifiers);
    let msg = match key_press.key.as_ref() {
        Key::Named(Named::ArrowUp) if plain && caret.at_top => Msg::Nav(Nav::Up),
        Key::Named(Named::ArrowDown) if plain && caret.at_bottom => Msg::Nav(Nav::Down),
        Key::Named(Named::ArrowLeft) if plain && caret.at_start => Msg::Nav(Nav::Left),
        Key::Named(Named::ArrowRight) if plain && caret.at_end => Msg::Nav(Nav::Right),
        Key::Named(Named::Backspace) if caret.at_start => Msg::MergeUp,
        Key::Named(Named::Delete) if caret.at_end => Msg::MergeDown,
        _ => return None,
    };
    Some(Binding::Custom(msg))
}

fn modifiers_are_plain(modifiers: Modifiers) -> bool {
    !modifiers.shift() && !modifiers.command() && !modifiers.alt()
}

fn tab_binding(key_press: &KeyPress) -> Option<Binding<Msg>> {
    if !matches!(key_press.key, Key::Named(Named::Tab)) || !key_press.modifiers.is_empty() {
        return None;
    }
    Some(Binding::Sequence(vec![Binding::Insert(' '); 4]))
}

fn should_continue_list(caret: &CaretEdges, key_press: &KeyPress) -> bool {
    modifiers_are_plain(key_press.modifiers)
        && caret.no_selection
        && caret.at_line_end
        && matches!(key_press.key, Key::Named(Named::Enter))
}

fn markdown_settings(theme: &Theme) -> markdown::Settings {
    let mut settings = markdown::Settings::with_text_size(TEXT_SIZE, theme);
    settings.code_size = (TEXT_SIZE * 0.875).into();
    settings.spacing = (TEXT_SIZE * 0.5).into();
    let look = crate::theme::tokens_of(theme);
    settings.style.font = crate::NOTE_FONT;
    settings.style.link_color = look.link;
    // Stock markdown paints inline code white on black. Keep it on the theme.
    settings.style.inline_code_color = look.accent_text;
    settings.style.inline_code_highlight.background = look.accent.into();
    settings.style.inline_code_highlight.border.radius = 4.0.into();
    settings
}

fn blank_body(seg: &Segment) -> Option<Element<'static, Msg>> {
    if seg.kind != Kind::Blank {
        return None;
    }
    Some(space().height(LINE_HEIGHT).into())
}

fn dim_ink(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(
            theme
                .extended_palette()
                .background
                .base
                .text
                .scale_alpha(0.5),
        ),
    }
}

/// Renders Markdown with bold headings and clickable task checkboxes.
struct Viewer {
    /// Document line this segment starts at (for toggling tasks).
    line: usize,
    /// Folder the open note lives in. Image paths are relative to it.
    note_dir: Option<PathBuf>,
    /// Corner drag, if one is in progress. The picture uses this width until release.
    drag: Option<super::Resize>,
}

impl<'a> markdown::Viewer<'a, Msg> for Viewer {
    fn on_link_click(url: markdown::Uri) -> Msg {
        Msg::Link(url)
    }

    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a markdown::Uri,
        _title: &'a str,
        alt: &markdown::Text,
    ) -> Element<'a, Msg> {
        let Some(path) = self
            .note_dir
            .as_deref()
            .and_then(|dir| images::image_path(dir, url))
        else {
            return missing_image(settings, alt);
        };
        let width = self.display_width(url);
        let picture = image(image::Handle::from_path(path))
            .width(width)
            .content_fit(ContentFit::Contain);
        stack![
            picture,
            container(corner_handle(self.line, url, width))
                .width(width)
                .height(Fill)
                .align_x(iced::Right)
                .align_y(iced::Bottom)
                .padding(2),
        ]
        .into()
    }

    fn heading(
        &self,
        mut settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        text: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, Msg> {
        settings.style.font = Font {
            weight: Weight::Bold,
            ..settings.style.font
        };
        markdown::heading(settings, level, text, index, Self::on_link_click)
    }

    fn unordered_list(
        &self,
        settings: markdown::Settings,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, Msg> {
        let line = self.line;
        column(bullets.iter().map(|bullet| {
            let (marker, items): (Element<'a, Msg>, _) = match bullet {
                markdown::Bullet::Point { items } => (point_marker(settings), items),
                markdown::Bullet::Task { items, done } => {
                    (task_marker(line, settings, *done), items)
                }
            };
            row![marker, markdown::view_with(items, settings, self)]
                .spacing(settings.spacing)
                .into()
        }))
        .spacing(settings.spacing * 0.75)
        .padding([0.0, settings.spacing.0])
        .into()
    }
}

fn missing_image(settings: markdown::Settings, alt: &markdown::Text) -> Element<'static, Msg> {
    let spans = alt.spans(settings.style);
    container(rich_text(spans).on_link_click(Msg::Link))
        .padding(settings.spacing.0)
        .style(container::rounded_box)
        .into()
}

impl Viewer {
    fn display_width(&self, url: &str) -> f32 {
        if let Some(drag) = self.drag_for(url) {
            return drag.width;
        }
        images::display_width(images::image_width(url))
    }

    fn drag_for(&self, url: &str) -> Option<&super::Resize> {
        self.drag
            .as_ref()
            .filter(|drag| drag.line == self.line && images::same_image(&drag.url, url))
    }
}

fn corner_handle(line: usize, url: &str, width: f32) -> Element<'static, Msg> {
    let url = url.to_owned();
    crate::spot::press_at(grip_chip(), move |at| Msg::ResizeStart {
        line,
        url: url.clone(),
        width,
        x: at.x,
    })
}

fn grip_chip() -> Element<'static, Msg> {
    container(icons::resize_corner())
        .width(20)
        .height(20)
        .align_x(iced::Center)
        .align_y(iced::Center)
        .style(grip_style)
        .into()
}

fn grip_style(theme: &Theme) -> container::Style {
    let look = theme::tokens_of(theme);
    container::Style {
        background: Some(look.raised.scale_alpha(0.94).into()),
        border: Border {
            color: look.border_strong,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..container::Style::default()
    }
}

fn point_marker(settings: markdown::Settings) -> Element<'static, Msg> {
    text("•").size(settings.text_size).into()
}

fn task_marker(line: usize, settings: markdown::Settings, done: bool) -> Element<'static, Msg> {
    container(
        checkbox(done)
            .size(settings.text_size)
            .on_toggle(move |_| Msg::ToggleTask(line)),
    )
    .center_y(iced::widget::text::LineHeight::default().to_absolute(settings.text_size))
    .into()
}
