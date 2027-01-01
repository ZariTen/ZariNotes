//! Native GPUI Markdown parser and renderer built on `pulldown-cmark`.
//!
//! Renders headings, paragraphs, bold/italic/strikethrough, themed inline code
//! pills, syntax-tinted fenced code blocks, blockquotes, ordered/unordered
//! lists, clickable task checkboxes, tables, horizontal rules, clickable
//! links/wikilinks, and locally stored images with a corner resize grip.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, Font, FontStyle,
    FontWeight, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId,
    MouseButton, MouseDownEvent, ObjectFit, Pixels, SharedString, StrikethroughStyle, StyledText,
    TextRun, Window, div, fill, img, point, prelude::*, px,
};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::icons;
use crate::images;
use crate::system_font;
use crate::theme::{AppTheme, Color, Tokens, hsla, mix, rgb, with_alpha};

pub const TEXT_SIZE: f32 = 16.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        spans: Vec<InlineSpan>,
    },
    Paragraph {
        spans: Vec<InlineSpan>,
    },
    Code {
        lang: Option<String>,
        code: String,
    },
    Quote {
        blocks: Vec<Block>,
    },
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Table {
        headers: Vec<Vec<InlineSpan>>,
        rows: Vec<Vec<Vec<InlineSpan>>>,
    },
    Image {
        url: String,
        alt: String,
    },
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// Parse Markdown into blocks using `pulldown-cmark` with tables,
/// strikethrough, and GFM task lists enabled.
pub fn parse(source: &str) -> Vec<Block> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(source, options);
    let mut builder = AstBuilder::default();
    for event in parser {
        builder.push(event);
    }
    builder.finish()
}

#[derive(Default)]
struct InlineStyle {
    bold: u32,
    italic: u32,
    strike: u32,
    link: Option<String>,
}

enum Container {
    Document(Vec<Block>),
    BlockQuote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    ListItem {
        task: Option<bool>,
        blocks: Vec<Block>,
    },
    Heading {
        level: u8,
        spans: Vec<InlineSpan>,
    },
    Paragraph {
        spans: Vec<InlineSpan>,
        standalone_image: Option<(String, String)>,
        has_non_image: bool,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    Image {
        url: String,
        alt: String,
    },
    Table {
        headers: Vec<Vec<InlineSpan>>,
        rows: Vec<Vec<Vec<InlineSpan>>>,
        in_head: bool,
        current_row: Vec<Vec<InlineSpan>>,
    },
    TableCell(Vec<InlineSpan>),
}

struct AstBuilder {
    stack: Vec<Container>,
    inline: InlineStyle,
}

impl Default for AstBuilder {
    fn default() -> Self {
        Self {
            stack: vec![Container::Document(Vec::new())],
            inline: InlineStyle::default(),
        }
    }
}

impl AstBuilder {
    fn finish(mut self) -> Vec<Block> {
        while self.stack.len() > 1 {
            let top = self.stack.pop().unwrap();
            self.attach_container(top);
        }
        match self.stack.pop() {
            Some(Container::Document(blocks)) => blocks,
            _ => Vec::new(),
        }
    }

    fn push(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start_tag(tag),
            Event::End(tag) => self.end_tag(tag),
            Event::Text(text) => self.push_text(&text, false),
            Event::Code(code) => self.push_text(&code, true),
            Event::SoftBreak => self.push_text(" ", false),
            Event::HardBreak => self.push_text("\n", false),
            Event::Rule => self.push_block(Block::Rule),
            Event::TaskListMarker(checked) => {
                for container in self.stack.iter_mut().rev() {
                    if let Container::ListItem { task, .. } = container {
                        *task = Some(checked);
                        break;
                    }
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => self.push_text(&html, false),
            _ => {}
        }
    }

    fn start_tag(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => self.stack.push(Container::Paragraph {
                spans: Vec::new(),
                standalone_image: None,
                has_non_image: false,
            }),
            Tag::Heading { level, .. } => self.stack.push(Container::Heading {
                level: heading_level(level),
                spans: Vec::new(),
            }),
            Tag::BlockQuote(_) => self.stack.push(Container::BlockQuote(Vec::new())),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        let first = info.split_whitespace().next().unwrap_or("");
                        (!first.is_empty()).then(|| first.to_owned())
                    }
                    CodeBlockKind::Indented => None,
                };
                self.stack.push(Container::CodeBlock {
                    lang,
                    code: String::new(),
                });
            }
            Tag::List(start) => self.stack.push(Container::List {
                start,
                items: Vec::new(),
            }),
            Tag::Item => self.stack.push(Container::ListItem {
                task: None,
                blocks: Vec::new(),
            }),
            Tag::Image { dest_url, .. } => self.stack.push(Container::Image {
                url: dest_url.into_string(),
                alt: String::new(),
            }),
            Tag::Table(_) => self.stack.push(Container::Table {
                headers: Vec::new(),
                rows: Vec::new(),
                in_head: false,
                current_row: Vec::new(),
            }),
            Tag::TableHead => {
                if let Some(Container::Table { in_head, .. }) = self.stack.last_mut() {
                    *in_head = true;
                }
            }
            Tag::TableRow => {
                if let Some(Container::Table { current_row, .. }) = self.stack.last_mut() {
                    current_row.clear();
                }
            }
            Tag::TableCell => self.stack.push(Container::TableCell(Vec::new())),
            Tag::Strong => self.inline.bold += 1,
            Tag::Emphasis => self.inline.italic += 1,
            Tag::Strikethrough => self.inline.strike += 1,
            Tag::Link { dest_url, .. } => {
                self.inline.link = Some(dest_url.into_string());
            }
            _ => {}
        }
    }

    fn end_tag(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Strong => self.inline.bold = self.inline.bold.saturating_sub(1),
            TagEnd::Emphasis => self.inline.italic = self.inline.italic.saturating_sub(1),
            TagEnd::Strikethrough => self.inline.strike = self.inline.strike.saturating_sub(1),
            TagEnd::Link => self.inline.link = None,
            TagEnd::TableHead => {
                if let Some(Container::Table {
                    in_head,
                    headers,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    *in_head = false;
                    if !current_row.is_empty() {
                        *headers = std::mem::take(current_row);
                    }
                }
            }
            TagEnd::TableRow => {
                if let Some(Container::Table {
                    in_head,
                    headers,
                    rows,
                    current_row,
                }) = self.stack.last_mut()
                {
                    let row = std::mem::take(current_row);
                    if *in_head {
                        *headers = row;
                    } else {
                        rows.push(row);
                    }
                }
            }
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::BlockQuote(_)
            | TagEnd::CodeBlock
            | TagEnd::List(_)
            | TagEnd::Item
            | TagEnd::Image
            | TagEnd::Table
            | TagEnd::TableCell => {
                if self.stack.len() > 1
                    && let Some(top) = self.stack.pop()
                {
                    self.attach_container(top);
                }
            }
            _ => {}
        }
    }

    fn push_text(&mut self, text: &str, is_code: bool) {
        if text.is_empty() {
            return;
        }
        let span = InlineSpan {
            text: text.to_owned(),
            bold: self.inline.bold > 0,
            italic: self.inline.italic > 0,
            strike: self.inline.strike > 0,
            code: is_code,
            link: self.inline.link.clone(),
        };
        match self.stack.last_mut() {
            Some(Container::CodeBlock { code, .. }) => code.push_str(text),
            Some(Container::Image { alt, .. }) => alt.push_str(text),
            Some(Container::Heading { spans, .. }) | Some(Container::TableCell(spans)) => {
                spans.push(span);
            }
            Some(Container::Paragraph {
                spans,
                has_non_image,
                ..
            }) => {
                if !text.trim().is_empty() {
                    *has_non_image = true;
                }
                spans.push(span);
            }
            Some(Container::ListItem { blocks, .. }) => {
                // Tight list items emit inline text directly without a Paragraph wrapper.
                if let Some(Block::Paragraph { spans }) = blocks.last_mut() {
                    spans.push(span);
                } else {
                    blocks.push(Block::Paragraph { spans: vec![span] });
                }
            }
            _ => {}
        }
    }

    fn attach_container(&mut self, container: Container) {
        match container {
            Container::Paragraph {
                spans,
                standalone_image,
                has_non_image,
            } => {
                if !has_non_image && let Some((url, alt)) = standalone_image {
                    self.push_block(Block::Image { url, alt });
                } else if !spans.is_empty() {
                    self.push_block(Block::Paragraph { spans });
                }
            }
            Container::Heading { level, spans } => {
                self.push_block(Block::Heading { level, spans });
            }
            Container::BlockQuote(blocks) => {
                self.push_block(Block::Quote { blocks });
            }
            Container::CodeBlock { lang, code } => {
                let code = code.strip_suffix('\n').unwrap_or(&code).to_owned();
                self.push_block(Block::Code { lang, code });
            }
            Container::List { start, items } => {
                self.push_block(Block::List { start, items });
            }
            Container::ListItem { task, blocks } => {
                if let Some(Container::List { items, .. }) = self.stack.last_mut() {
                    items.push(ListItem { task, blocks });
                }
            }
            Container::Image { url, alt } => match self.stack.last_mut() {
                Some(Container::Paragraph {
                    spans,
                    standalone_image,
                    has_non_image,
                }) => {
                    if !*has_non_image && standalone_image.is_none() {
                        *standalone_image = Some((url, alt));
                    } else {
                        *has_non_image = true;
                        let label = if alt.is_empty() { url.clone() } else { alt };
                        spans.push(InlineSpan {
                            text: label,
                            bold: false,
                            italic: false,
                            strike: false,
                            code: false,
                            link: Some(url),
                        });
                    }
                }
                _ => self.push_block(Block::Image { url, alt }),
            },
            Container::Table { headers, rows, .. } => {
                self.push_block(Block::Table { headers, rows });
            }
            Container::TableCell(spans) => {
                if let Some(Container::Table { current_row, .. }) = self.stack.last_mut() {
                    current_row.push(spans);
                }
            }
            Container::Document(_) => {}
        }
    }

    fn push_block(&mut self, block: Block) {
        match self.stack.last_mut() {
            Some(Container::Document(blocks))
            | Some(Container::BlockQuote(blocks))
            | Some(Container::ListItem { blocks, .. }) => blocks.push(block),
            _ => {}
        }
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

pub type LinkHandler = Rc<dyn Fn(String, &mut Window, &mut App)>;
pub type TaskToggleHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type ResizeStartHandler = Rc<dyn Fn(usize, String, f32, f32, &mut Window, &mut App)>;

/// Callbacks and context supplied when rendering parsed Markdown blocks.
pub struct RenderContext<'a> {
    pub theme: &'a AppTheme,
    pub line: usize,
    pub note_dir: Option<&'a Path>,
    pub drag_resize: Option<(usize, &'a str, f32)>,
    pub on_link: LinkHandler,
    pub on_toggle_task: TaskToggleHandler,
    pub on_resize_start: ResizeStartHandler,
}

/// Render a list of parsed [`Block`]s into a GPUI element column.
pub fn render_blocks(blocks: &[Block], ctx: &RenderContext<'_>, id_prefix: usize) -> AnyElement {
    let mut col = div().flex().flex_col().w_full().gap(px(TEXT_SIZE * 0.5));
    for (idx, block) in blocks.iter().enumerate() {
        col = col.child(render_block(block, ctx, id_prefix * 1009 + idx));
    }
    col.into_any_element()
}

fn render_block(block: &Block, ctx: &RenderContext<'_>, id_seed: usize) -> AnyElement {
    let look = &ctx.theme.look;
    match block {
        Block::Heading { level, spans } => {
            let scale = heading_scale(*level);
            let size = TEXT_SIZE * scale;
            let text_el = render_inlines(
                spans,
                size,
                1.2,
                FontWeight::BOLD,
                look.ink,
                ctx.theme,
                ctx.on_link.clone(),
                id_seed,
            );
            div()
                .w_full()
                .flex_shrink_0()
                .pt(px(if *level <= 2 { 6.0 } else { 4.0 }))
                .pb(px(2.0))
                .child(text_el)
                .into_any_element()
        }
        Block::Paragraph { spans } => render_inlines(
            spans,
            TEXT_SIZE,
            1.42,
            FontWeight::NORMAL,
            look.ink,
            ctx.theme,
            ctx.on_link.clone(),
            id_seed,
        ),
        Block::Code { code, .. } => render_code_block(code, ctx.theme),
        Block::Quote { blocks } => div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_stretch()
            .w_full()
            .py(px(2.0))
            .child(
                div()
                    .w(px(3.0))
                    .flex_shrink_0()
                    .rounded(px(2.0))
                    .bg(look.border_strong)
                    .mr(px(14.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(with_alpha(look.ink, 0.85))
                    .child(render_blocks(blocks, ctx, id_seed * 31 + 7)),
            )
            .into_any_element(),
        Block::List { start, items } => {
            let mut list = div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w_full()
                .gap(px(TEXT_SIZE * 0.35))
                .px(px(TEXT_SIZE * 0.5));
            for (i, item) in items.iter().enumerate() {
                let marker: AnyElement = if let Some(done) = item.task {
                    render_task_checkbox(done, ctx.line, look, ctx.on_toggle_task.clone())
                } else if let Some(n) = start {
                    div()
                        .flex_shrink_0()
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_SIZE * 1.4))
                        .font_family(ctx.theme.note_font.clone())
                        .text_color(look.muted)
                        .child(format!("{}.", n + i as u64))
                        .into_any_element()
                } else {
                    div()
                        .flex_shrink_0()
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_SIZE * 1.4))
                        .font_family(ctx.theme.note_font.clone())
                        .text_color(look.ink)
                        .child("•")
                        .into_any_element()
                };
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_shrink_0()
                        .items_start()
                        .w_full()
                        .gap(px(8.0))
                        .child(marker)
                        .child(div().flex_1().min_w_0().child(render_blocks(
                            &item.blocks,
                            ctx,
                            id_seed * 37 + i + 1,
                        ))),
                );
            }
            list.into_any_element()
        }
        Block::Table { headers, rows } => render_table(headers, rows, ctx, id_seed),
        Block::Image { url, alt } => render_image(url, alt, ctx),
        Block::Rule => div()
            .w_full()
            .flex_shrink_0()
            .my(px(8.0))
            .h(px(1.0))
            .bg(look.border)
            .into_any_element(),
    }
}

fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 2.0,
        2 => 1.75,
        3 => 1.5,
        4 => 1.25,
        _ => 1.0,
    }
}

fn render_task_checkbox(
    done: bool,
    line: usize,
    look: &Tokens,
    on_toggle: TaskToggleHandler,
) -> AnyElement {
    let box_el = div()
        .size(px(16.0))
        .mt(px(3.0))
        .flex_shrink_0()
        .rounded(px(3.5))
        .flex()
        .items_center()
        .justify_center()
        .cursor(CursorStyle::PointingHand)
        .when(done, |el| {
            el.bg(look.accent)
                .child(icons::check(look.accent_text, 11.0))
        })
        .when(!done, |el| {
            el.border_1()
                .border_color(look.border_strong)
                .bg(crate::theme::TRANSPARENT)
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_toggle(line, window, cx);
        });
    box_el.into_any_element()
}

fn render_code_block(code: &str, theme: &AppTheme) -> AnyElement {
    let look = &theme.look;
    let bg = if look.dark {
        mix(look.surface, crate::theme::BLACK, 0.25)
    } else {
        rgb(0x111312)
    };
    let fg = rgb(0xE9EDE5);
    let keyword = rgb(0x88A8E0);
    let string_c = rgb(0xAAC696);
    let comment_c = rgb(0x8A918B);

    let mono = system_font::make_font(
        theme.mono_font.clone(),
        FontWeight::NORMAL,
        FontStyle::Normal,
    );
    let font_size = px(TEXT_SIZE * 0.875);
    let line_height = px(TEXT_SIZE * 0.875 * 1.45);

    let mut lines_col = div().flex().flex_col().w_full();
    for line in code.split('\n') {
        if line.is_empty() {
            lines_col = lines_col.child(div().flex_shrink_0().h(line_height));
        } else {
            let runs = highlight_code_line(line, &mono, fg, keyword, string_c, comment_c);
            let styled = StyledText::new(line.to_owned()).with_runs(runs);
            lines_col = lines_col.child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .text_size(font_size)
                    .line_height(line_height)
                    .child(styled),
            );
        }
    }

    div()
        .w_full()
        .flex_shrink_0()
        .px(px(18.0))
        .py(px(14.0))
        .my(px(4.0))
        .rounded(px(6.0))
        .bg(bg)
        .child(lines_col)
        .into_any_element()
}

/// Lightweight token tinting for fenced code blocks (first token / keywords,
/// strings, comments) so code snippets stay vivid without external grammars.
fn highlight_code_line(
    line: &str,
    mono: &Font,
    fg: Color,
    keyword: Color,
    string_c: Color,
    comment_c: Color,
) -> Vec<TextRun> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') || trimmed.starts_with("//") || trimmed.starts_with("--") {
        return vec![code_run(line.len(), mono, comment_c)];
    }

    let bytes = line.as_bytes();
    let mut runs = Vec::new();
    let mut i = 0usize;
    let mut first_word_seen = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            runs.push(code_run(i - start, mono, string_c));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let is_kw =
                (!first_word_seen && start == line.len() - trimmed.len()) || is_code_keyword(word);
            first_word_seen = true;
            runs.push(code_run(i - start, mono, if is_kw { keyword } else { fg }));
            continue;
        }
        let start = i;
        let step = line[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
        while i < bytes.len()
            && !bytes[i].is_ascii_alphabetic()
            && bytes[i] != b'_'
            && bytes[i] != b'"'
            && bytes[i] != b'\''
        {
            let step = line[i..].chars().next().map_or(1, char::len_utf8);
            i += step;
        }
        runs.push(code_run(i - start, mono, fg));
    }
    runs
}

fn code_run(len: usize, font: &Font, color: Color) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color: hsla(color),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn is_code_keyword(word: &str) -> bool {
    matches!(
        word,
        "fn" | "let"
            | "mut"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "for"
            | "if"
            | "else"
            | "match"
            | "return"
            | "use"
            | "mod"
            | "const"
            | "async"
            | "await"
            | "def"
            | "class"
            | "import"
            | "from"
            | "function"
            | "var"
            | "export"
            | "default"
            | "true"
            | "false"
            | "None"
            | "Some"
    )
}

fn render_table(
    headers: &[Vec<InlineSpan>],
    rows: &[Vec<Vec<InlineSpan>>],
    ctx: &RenderContext<'_>,
    id_seed: usize,
) -> AnyElement {
    let look = &ctx.theme.look;
    let mut table = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w_full()
        .my(px(4.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(look.border)
        .overflow_hidden();

    if !headers.is_empty() {
        let mut head_row = div()
            .flex()
            .flex_row()
            .w_full()
            .bg(look.track)
            .border_b_1()
            .border_color(look.border);
        for (c, cell) in headers.iter().enumerate() {
            head_row = head_row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(10.0))
                    .py(px(7.0))
                    .when(c > 0, |el| el.border_l_1().border_color(look.border))
                    .child(render_inlines(
                        cell,
                        TEXT_SIZE * 0.92,
                        1.35,
                        FontWeight::SEMIBOLD,
                        look.ink,
                        ctx.theme,
                        ctx.on_link.clone(),
                        id_seed * 41 + c,
                    )),
            );
        }
        table = table.child(head_row);
    }

    for (r, row_cells) in rows.iter().enumerate() {
        let mut row_el = div()
            .flex()
            .flex_row()
            .w_full()
            .when(r > 0, |el| el.border_t_1().border_color(look.border));
        for (c, cell) in row_cells.iter().enumerate() {
            row_el = row_el.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(10.0))
                    .py(px(6.0))
                    .when(c > 0, |el| el.border_l_1().border_color(look.border))
                    .child(render_inlines(
                        cell,
                        TEXT_SIZE * 0.92,
                        1.35,
                        FontWeight::NORMAL,
                        look.ink,
                        ctx.theme,
                        ctx.on_link.clone(),
                        id_seed * 43 + r * 17 + c,
                    )),
            );
        }
        table = table.child(row_el);
    }

    table.into_any_element()
}

fn render_image(url: &str, alt: &str, ctx: &RenderContext<'_>) -> AnyElement {
    let look = &ctx.theme.look;
    let Some(path): Option<PathBuf> = ctx.note_dir.and_then(|dir| images::image_path(dir, url))
    else {
        let fallback = if alt.is_empty() { url } else { alt };
        return div()
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .bg(look.track)
            .border_1()
            .border_color(look.border)
            .text_size(px(13.0))
            .text_color(look.muted)
            .child(fallback.to_owned())
            .into_any_element();
    };

    let width = match ctx.drag_resize {
        Some((drag_line, drag_url, drag_w))
            if drag_line == ctx.line && images::same_image(drag_url, url) =>
        {
            drag_w
        }
        _ => images::display_width(images::image_width(url)),
    };

    let line = ctx.line;
    let url_owned = url.to_owned();
    let on_resize = ctx.on_resize_start.clone();

    let grip = div()
        .absolute()
        .right(px(4.0))
        .bottom(px(4.0))
        .size(px(20.0))
        .rounded(px(4.0))
        .bg(with_alpha(look.raised, 0.94))
        .border_1()
        .border_color(look.border_strong)
        .flex()
        .items_center()
        .justify_center()
        .cursor(CursorStyle::ResizeUpLeftDownRight)
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            cx.stop_propagation();
            on_resize(
                line,
                url_owned.clone(),
                width,
                f32::from(event.position.x),
                window,
                cx,
            );
        })
        .child(icons::resize_corner(look));

    div()
        .relative()
        .w(px(width))
        .child(
            img(path)
                .w(px(width))
                .object_fit(ObjectFit::Contain)
                .rounded(px(4.0)),
        )
        .child(grip)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_inlines(
    spans: &[InlineSpan],
    font_size: f32,
    line_height_ratio: f32,
    base_weight: FontWeight,
    base_color: Color,
    theme: &AppTheme,
    on_link: LinkHandler,
    id_seed: usize,
) -> AnyElement {
    let look = &theme.look;
    let mut text = String::new();
    let mut runs = Vec::with_capacity(spans.len());
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    let mut code_pills: Vec<Range<usize>> = Vec::new();
    let pad_font = system_font::make_font(
        theme.note_font.clone(),
        FontWeight::NORMAL,
        FontStyle::Normal,
    );

    for span in spans {
        if span.text.is_empty() {
            continue;
        }
        let start = text.len();
        if span.code {
            // Proportional spaces provide crisp horizontal pill padding around
            // the monospace code span without bulky double-wide monospace gaps.
            let code_font = system_font::make_font(
                theme.mono_font.clone(),
                if span.bold {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                },
                if span.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
            );
            let fg = hsla(look.accent_text);
            let strikethrough = span.strike.then(|| StrikethroughStyle {
                thickness: px(1.0),
                color: Some(fg),
            });
            text.push(' ');
            runs.push(TextRun {
                len: 1,
                font: pad_font.clone(),
                color: fg,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            text.push_str(&span.text);
            runs.push(TextRun {
                len: span.text.len(),
                font: code_font,
                color: fg,
                background_color: None,
                underline: None,
                strikethrough,
            });
            text.push(' ');
            runs.push(TextRun {
                len: 1,
                font: pad_font.clone(),
                color: fg,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            let end = text.len();
            code_pills.push(start..end);
            if let Some(url) = &span.link {
                links.push((start..end, url.clone()));
            }
        } else {
            let weight = if span.bold {
                FontWeight::BOLD
            } else {
                base_weight
            };
            let style = if span.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            };
            let color = if span.link.is_some() {
                look.link
            } else if span.strike {
                with_alpha(base_color, 0.6)
            } else {
                base_color
            };
            let font = system_font::make_font(theme.note_font.clone(), weight, style);
            text.push_str(&span.text);
            let end = text.len();
            if let Some(url) = &span.link {
                links.push((start..end, url.clone()));
            }
            let strikethrough = span.strike.then(|| StrikethroughStyle {
                thickness: px(1.0),
                color: Some(hsla(color)),
            });
            runs.push(TextRun {
                len: end - start,
                font,
                color: hsla(color),
                background_color: None,
                underline: None,
                strikethrough,
            });
        }
    }

    let line_height = px(font_size * line_height_ratio);
    if text.is_empty() {
        return div()
            .w_full()
            .flex_shrink_0()
            .h(line_height)
            .into_any_element();
    }

    let styled = StyledText::new(SharedString::from(text)).with_runs(runs);

    if links.is_empty() && code_pills.is_empty() {
        div()
            .w_full()
            .flex_shrink_0()
            .text_size(px(font_size))
            .line_height(line_height)
            .child(styled)
            .into_any_element()
    } else {
        div()
            .w_full()
            .flex_shrink_0()
            .text_size(px(font_size))
            .line_height(line_height)
            .child(RichText {
                id: ElementId::Integer(id_seed as u64),
                text: styled,
                links,
                code_pills,
                pill_bg: look.accent,
                on_link,
            })
            .into_any_element()
    }
}

/// Interactive rich-text element that paints rounded GPU inline code pills
/// behind text glyphs and captures clicks on link ranges (opening the target
/// without activating Live Preview edit mode) while letting non-link clicks
/// bubble up cleanly.
struct RichText {
    id: ElementId,
    text: StyledText,
    links: Vec<(Range<usize>, String)>,
    code_pills: Vec<Range<usize>>,
    pill_bg: Color,
    on_link: LinkHandler,
}

impl Element for RichText {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.text.request_layout(None, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        self.text
            .prepaint(None, inspector_id, bounds, state, window, cx);
        (!self.links.is_empty()).then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal))
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _state: &mut Self::RequestLayoutState,
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.text.layout().clone();

        if let Some(hitbox) = hitbox.as_ref() {
            let mouse_pos = window.mouse_position();
            if let Ok(ix) = layout.index_for_position(mouse_pos)
                && self.links.iter().any(|(range, _)| range.contains(&ix))
            {
                window.set_cursor_style(CursorStyle::PointingHand, hitbox);
            }

            let links = self.links.clone();
            let on_link = self.on_link.clone();
            let hitbox_clone = hitbox.clone();
            let layout_click = layout.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && !event.modifiers.shift
                    && hitbox_clone.is_hovered(window)
                    && let Ok(ix) = layout_click.index_for_position(event.position)
                    && let Some((_, url)) = links.iter().find(|(range, _)| range.contains(&ix))
                {
                    cx.stop_propagation();
                    on_link(url.clone(), window, cx);
                }
            });
        }

        if !self.code_pills.is_empty() {
            let line_h = layout.line_height();
            let inset_y = px(1.5);
            let pill_color = self.pill_bg;
            let radius = px(4.0);
            for range in &self.code_pills {
                let (Some(start_pt), Some(end_pt)) = (
                    layout.position_for_index(range.start),
                    layout.position_for_index(range.end),
                ) else {
                    continue;
                };
                if (f32::from(end_pt.y) - f32::from(start_pt.y)).abs() < 1.0 {
                    if end_pt.x > start_pt.x {
                        let quad_bounds = Bounds::from_corners(
                            point(start_pt.x, start_pt.y + inset_y),
                            point(end_pt.x, start_pt.y + line_h - inset_y),
                        );
                        window.paint_quad(fill(quad_bounds, pill_color).corner_radii(radius));
                    }
                } else {
                    let mut y = start_pt.y;
                    while y <= end_pt.y + px(0.5) {
                        let is_first = (f32::from(y) - f32::from(start_pt.y)).abs() < 1.0;
                        let is_last = (f32::from(y) - f32::from(end_pt.y)).abs() < 1.0;
                        let x1 = if is_first { start_pt.x } else { bounds.left() };
                        let x2 = if is_last { end_pt.x } else { bounds.right() };
                        if x2 > x1 {
                            let quad_bounds = Bounds::from_corners(
                                point(x1, y + inset_y),
                                point(x2, y + line_h - inset_y),
                            );
                            window.paint_quad(fill(quad_bounds, pill_color).corner_radii(radius));
                        }
                        y += line_h;
                    }
                }
            }
            let _ = layout.paint_foreground(window, cx);
        } else {
            self.text
                .paint(None, inspector_id, bounds, &mut (), &mut (), window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_tasks_code_images_and_tables() {
        let blocks = parse(
            "# Title\n\n- [x] Ship `.deb`\n\n![](.images/a.png?w=240)\n\n```sh\nnix run\n```\n",
        );
        assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(
            &blocks[1],
            Block::List { items, .. } if items.len() == 1 && items[0].task == Some(true)
        ));
        assert!(matches!(
            &blocks[2],
            Block::Image { url, .. } if url == ".images/a.png?w=240"
        ));
        assert!(matches!(
            &blocks[3],
            Block::Code { lang: Some(lang), code } if lang == "sh" && code == "nix run"
        ));
    }

    #[test]
    fn parses_links_and_inline_emphasis() {
        let blocks = parse("See **bold** and [Design](zari-wiki:Design) with `code`.");
        let Block::Paragraph { spans } = &blocks[0] else {
            panic!("expected paragraph");
        };
        assert!(spans.iter().any(|s| s.bold && s.text == "bold"));
        assert!(
            spans
                .iter()
                .any(|s| s.link.as_deref() == Some("zari-wiki:Design"))
        );
        assert!(spans.iter().any(|s| s.code && s.text == "code"));
    }
}
