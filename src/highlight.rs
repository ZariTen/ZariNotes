//! Syntax highlighting for raw Markdown inside the GPUI text editors.
//!
//! Used for the line under the cursor in live preview and for the whole
//! document in source mode. Syntax markers are dimmed, emphasis is shown with
//! real bold/italic fonts, and code is monospaced.

use std::ops::Range;

use gpui::{Font, FontStyle, FontWeight, TextRun};

use crate::theme::{Tokens, hsla, with_alpha};

type Spans = Vec<(Range<usize>, Kind)>;

struct Found {
    end: usize,
    spans: Spans,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Marker,
    Heading,
    Bold,
    Italic,
    Code,
    Link,
    Quote,
    Strike,
    CodeLine,
    FindMatch,
}

/// Convert one raw Markdown line into contiguous GPUI [`TextRun`]s covering the
/// full byte length of `line`, plus whether the next line starts inside a fence.
pub fn line_runs(
    line: &str,
    fenced: bool,
    find_match: Option<Range<usize>>,
    base_font: &Font,
    mono_font: &Font,
    look: &Tokens,
) -> (Vec<TextRun>, bool) {
    let (spans, fenced_after) = spans(line, fenced);
    if line.is_empty() {
        return (Vec::new(), fenced_after);
    }

    let find_match = find_match.filter(|r| !r.is_empty() && line.get(r.clone()).is_some());
    let merged = merge_find_match(line.len(), &spans, find_match);
    let runs = merged
        .into_iter()
        .filter(|(range, _)| !range.is_empty())
        .map(|(range, kind)| make_run(range.len(), kind, base_font, mono_font, look))
        .collect();
    (runs, fenced_after)
}

/// Merge syntax spans with an optional active find-match overlay into sorted,
/// contiguous, non-overlapping ranges covering `0..len`.
fn merge_find_match(
    len: usize,
    syntax: &[(Range<usize>, Kind)],
    find: Option<Range<usize>>,
) -> Vec<(Range<usize>, Option<Kind>)> {
    // First fill gaps in `syntax` so every byte in 0..len has an optional Kind.
    let mut base: Vec<(Range<usize>, Option<Kind>)> = Vec::with_capacity(syntax.len() * 2 + 1);
    let mut cursor = 0;
    for (range, kind) in syntax {
        let start = range.start.clamp(cursor, len);
        let end = range.end.clamp(start, len);
        if start > cursor {
            base.push((cursor..start, None));
        }
        if end > start {
            base.push((start..end, Some(*kind)));
            cursor = end;
        }
    }
    if cursor < len {
        base.push((cursor..len, None));
    }

    let Some(find_range) = find else {
        return base;
    };

    // Overlay `FindMatch` cleanly across any intersecting segments.
    let mut out = Vec::with_capacity(base.len() + 2);
    for (range, kind) in base {
        if range.end <= find_range.start || range.start >= find_range.end {
            out.push((range, kind));
            continue;
        }
        if range.start < find_range.start {
            out.push((range.start..find_range.start, kind));
        }
        let hit_start = range.start.max(find_range.start);
        let hit_end = range.end.min(find_range.end);
        if hit_end > hit_start {
            out.push((hit_start..hit_end, Some(Kind::FindMatch)));
        }
        if range.end > find_range.end {
            out.push((find_range.end..range.end, kind));
        }
    }
    out
}

fn make_run(
    len: usize,
    kind: Option<Kind>,
    base_font: &Font,
    mono_font: &Font,
    look: &Tokens,
) -> TextRun {
    let mut font = base_font.clone();
    let mut color = look.ink;
    let mut background_color = None;
    let mut strikethrough = None;

    if let Some(kind) = kind {
        match kind {
            Kind::Marker => {
                color = with_alpha(look.ink, 0.4);
            }
            Kind::Heading | Kind::Bold => {
                font.weight = FontWeight::BOLD;
            }
            Kind::Italic => {
                font.style = FontStyle::Italic;
            }
            Kind::Code | Kind::CodeLine => {
                color = look.success;
                font = mono_font.clone();
            }
            Kind::Link => {
                color = look.link;
            }
            Kind::Quote => {
                color = with_alpha(look.ink, 0.75);
                font.style = FontStyle::Italic;
            }
            Kind::Strike => {
                color = with_alpha(look.ink, 0.55);
                strikethrough = Some(gpui::StrikethroughStyle {
                    thickness: gpui::px(1.0),
                    color: Some(hsla(color)),
                });
            }
            Kind::FindMatch => {
                color = look.warning;
                font.weight = FontWeight::BOLD;
                background_color = Some(hsla(with_alpha(look.warning, 0.22)));
            }
        }
    }

    TextRun {
        len,
        font,
        color: hsla(color),
        background_color,
        underline: None,
        strikethrough,
    }
}

/// Compute highlight spans for one line. Returns the spans and whether the
/// following line starts inside a fenced code block.
pub fn spans(line: &str, fenced: bool) -> (Vec<(Range<usize>, Kind)>, bool) {
    // A closing fence is still a fence, so this runs before the inside-fence check.
    if let Some(done) = fence_line(line, fenced) {
        return done;
    }
    if fenced {
        return code_line(line);
    }
    if let Some(done) = horizontal_rule(line) {
        return done;
    }
    if let Some(done) = heading(line) {
        return done;
    }

    let mut out = Vec::new();
    let mut pos = indent_len(line);
    let fill = block_quote(line, &mut pos, &mut out);
    list_item(line, &mut pos, &mut out);
    inline(line, pos, fill, &mut out);
    (out, false)
}

/// Track whether each line in `lines` starts inside a fenced code block.
pub fn fence_states(lines: &[String]) -> Vec<bool> {
    let mut states = Vec::with_capacity(lines.len());
    let mut in_fence = false;
    for line in lines {
        states.push(in_fence);
        if is_fence(line) {
            in_fence = !in_fence;
        }
    }
    states
}

fn fence_line(line: &str, fenced: bool) -> Option<(Spans, bool)> {
    is_fence(line).then(|| (vec![(0..line.len(), Kind::Marker)], !fenced))
}

/// A line that opens or closes a fenced code block.
pub fn is_fence(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

/// `---` opens front matter. `---` or `...` closes it.
pub fn is_front_matter_mark(line: &str) -> bool {
    let line = line.trim_end();
    line == "---" || line == "..."
}

fn code_line(line: &str) -> (Spans, bool) {
    (vec![(0..line.len(), Kind::CodeLine)], true)
}

fn horizontal_rule(line: &str) -> Option<(Spans, bool)> {
    let compact: String = line
        .trim_start()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if compact.len() < 3 {
        return None;
    }
    let marker = compact.chars().next()?;
    if marker != '-' && marker != '*' && marker != '_' {
        return None;
    }
    if compact.chars().all(|c| c == marker) {
        Some((vec![(0..line.len(), Kind::Marker)], false))
    } else {
        None
    }
}

fn heading(line: &str) -> Option<(Spans, bool)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let marker_end = indent_len(line) + hashes + usize::from(!rest.is_empty());
    let mut out = Vec::new();
    out.push((0..marker_end, Kind::Marker));
    inline(line, marker_end, Some(Kind::Heading), &mut out);
    Some((out, false))
}

fn block_quote(line: &str, pos: &mut usize, out: &mut Spans) -> Option<Kind> {
    let mut fill = None;
    while line[*pos..].starts_with('>') {
        let end = *pos + 1 + usize::from(line[*pos + 1..].starts_with(' '));
        out.push((*pos..end, Kind::Marker));
        *pos = end;
        fill = Some(Kind::Quote);
    }
    fill
}

fn list_item(line: &str, pos: &mut usize, out: &mut Spans) {
    let Some(len) = list_marker(&line[*pos..]) else {
        return;
    };
    out.push((*pos..*pos + len, Kind::Marker));
    *pos += len;
    let Some(task_len) = task_box(&line[*pos..]) else {
        return;
    };
    out.push((*pos..*pos + task_len, Kind::Marker));
    *pos += task_len;
}

/// Length of a task box (`[ ] `, `[x] `, `[X] `) at the start of `s`.
pub fn task_box(s: &str) -> Option<usize> {
    ["[ ] ", "[x] ", "[X] "]
        .into_iter()
        .find(|task| s.starts_with(task))
        .map(|task| task.len())
}

fn indent_len(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Length of a list marker (`- `, `* `, `+ `, `12. `, `3) `) at the start of `s`.
pub fn list_marker(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        return Some(2);
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && b.len() > digits + 1
        && matches!(b[digits], b'.' | b')')
        && b[digits + 1] == b' '
    {
        return Some(digits + 2);
    }
    None
}

/// Highlight inline syntax in `line[start..]`. Gaps get `fill` (if any).
fn inline(line: &str, start: usize, fill: Option<Kind>, out: &mut Vec<(Range<usize>, Kind)>) {
    let b = line.as_bytes();
    let mut i = start;
    let mut gap = start;

    let flush = |out: &mut Vec<_>, from: usize, to: usize| {
        if let Some(k) = fill
            && from < to
        {
            out.push((from..to, k));
        }
    };

    while i < b.len() {
        if let Some(found) = first_syntax(line, i) {
            flush(out, gap, i);
            out.extend(found.spans);
            i = found.end;
            gap = found.end;
        } else {
            // One character, not one byte. A multibyte char must not be split.
            let step = line[i..].chars().next().map_or(1, char::len_utf8);
            i += step;
        }
    }
    flush(out, gap, b.len());
}

/// Order matters. `**` must be tried before `*`, and `[[` before `[`,
/// or the shorter marker would win.
fn first_syntax(line: &str, at: usize) -> Option<Found> {
    inline_code(line, at)
        .or_else(|| bold(line, at))
        .or_else(|| strike(line, at))
        .or_else(|| double_equals(line, at))
        .or_else(|| italic(line, at))
        .or_else(|| wiki_link(line, at))
        .or_else(|| markdown_link(line, at))
}

/// `` `code` `` with a closing tick on this line.
fn inline_code(line: &str, at: usize) -> Option<Found> {
    let after_open = line[at..].strip_prefix('`')?;
    let inner_len = after_open.find('`')?;
    let inner_start = at + 1;
    let inner_end = inner_start + inner_len;
    let end = inner_end + 1;
    Some(marked(at, inner_start..inner_end, end, Kind::Code))
}

/// `**bold**` or `__bold__`.
fn bold(line: &str, at: usize) -> Option<Found> {
    let rest = &line[at..];
    let delim = if rest.starts_with("**") {
        "**"
    } else if rest.starts_with("__") {
        "__"
    } else {
        return None;
    };
    delimited(line, at, delim, Kind::Bold)
}

/// `~~strike~~`.
fn strike(line: &str, at: usize) -> Option<Found> {
    if line[at..].starts_with("~~") {
        delimited(line, at, "~~", Kind::Strike)
    } else {
        None
    }
}

/// `==marked==`. This is painted as a link, same as before.
fn double_equals(line: &str, at: usize) -> Option<Found> {
    if line[at..].starts_with("==") {
        delimited(line, at, "==", Kind::Link)
    } else {
        None
    }
}

/// `*italic*` or `_italic_`. An underscore after a letter is a name, not emphasis.
fn italic(line: &str, at: usize) -> Option<Found> {
    let rest = &line[at..];
    let star = rest.starts_with('*');
    let underscore = rest.starts_with('_');
    if !star && !underscore {
        return None;
    }
    if underscore && at > 0 && line.as_bytes()[at - 1].is_ascii_alphanumeric() {
        return None;
    }
    delimited(line, at, &rest[..1], Kind::Italic)
}

/// `[[note]]`.
fn wiki_link(line: &str, at: usize) -> Option<Found> {
    let rest = &line[at..];
    if !rest.starts_with("[[") {
        return None;
    }
    let close = rest.find("]]")?;
    let inner_start = at + 2;
    let inner_end = at + close;
    let end = inner_end + 2;
    Some(marked(at, inner_start..inner_end, end, Kind::Link))
}

/// `[text](url)` or `![alt](url)`.
fn markdown_link(line: &str, at: usize) -> Option<Found> {
    let rest = &line[at..];
    let image = rest.starts_with("![");
    if !image && !rest.starts_with('[') {
        return None;
    }
    let open = at + usize::from(image);
    let text_end = open + line[open..].find("](")?;
    let end = text_end + line[text_end..].find(')')? + 1;
    Some(marked(at, open + 1..text_end, end, Kind::Link))
}

fn marked(start: usize, inner: Range<usize>, end: usize, kind: Kind) -> Found {
    Found {
        end,
        spans: vec![
            (start..inner.start, Kind::Marker),
            (inner.start..inner.end, kind),
            (inner.end..end, Kind::Marker),
        ],
    }
}

fn delimited(line: &str, i: usize, delim: &str, kind: Kind) -> Option<Found> {
    let d = delim.len();
    let inner_start = i + d;
    // Opening delimiter must be followed by non-space content.
    if line[inner_start..].starts_with(' ') || inner_start >= line.len() {
        return None;
    }
    let j = line[inner_start..].find(delim)?;
    if j == 0 {
        return None;
    }
    let inner_end = inner_start + j;
    Some(marked(i, inner_start..inner_end, inner_end + d, kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Appearance, tokens};

    fn kinds(line: &str) -> Vec<(&str, Kind)> {
        spans(line, false)
            .0
            .into_iter()
            .map(|(r, k)| (&line[r], k))
            .collect()
    }

    #[test]
    fn heading_and_bold() {
        assert_eq!(
            kinds("## Hi **there**"),
            [
                ("## ", Kind::Marker),
                ("Hi ", Kind::Heading),
                ("**", Kind::Marker),
                ("there", Kind::Bold),
                ("**", Kind::Marker),
            ]
        );
    }

    #[test]
    fn list_task_and_link() {
        assert_eq!(
            kinds("- [x] see [docs](http://x)"),
            [
                ("- ", Kind::Marker),
                ("[x] ", Kind::Marker),
                ("[", Kind::Marker),
                ("docs", Kind::Link),
                ("](http://x)", Kind::Marker),
            ]
        );
    }

    #[test]
    fn snake_case_is_not_italic() {
        assert!(kinds("my_var_name").is_empty());
    }

    #[test]
    fn fences_toggle() {
        assert!(spans("```rust", false).1);
        assert!(spans("let x = 1;", true).1);
        assert!(!spans("```", true).1);
    }

    #[test]
    fn line_runs_always_cover_exact_line_bytes_with_find_match() {
        let base = gpui::font("sans-serif");
        let mono = gpui::font("monospace");
        let look = tokens(Appearance::Dark);
        let line = "see **café** and `code`";
        let cafe_start = line.find("café").unwrap();
        let cafe_end = cafe_start + "café".len();
        let (runs, fenced) = line_runs(line, false, Some(cafe_start..cafe_end), &base, &mono, &look);
        assert!(!fenced);
        assert_eq!(runs.iter().map(|r| r.len).sum::<usize>(), line.len());
        assert!(runs.iter().any(|r| r.background_color.is_some()));
    }
}
