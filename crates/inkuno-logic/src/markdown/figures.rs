//! The figures of a note, what an editor draws instead of their source: ```mermaid blocks, `$$`
//! formula blocks and inline `$…$` formulas; and the pictures the note embeds, outside code,
//! tables, figure blocks and formulas.

use std::ops::Range;

use super::{
    CODE, Kind, blocks, body, classify, classify_in, fence_in, flags, front_matter, maths, open_at,
    picture, quote_depth, quote_in, strip_quote,
};

/// What a figure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FigureKind {
    /// A ```mermaid (or ~~~mermaid) fenced block.
    Mermaid,
    /// A `$$` block, or a `$$…$$` line on its own: drawn under its lines.
    MathDisplay,
    /// A `$…$` run in a line (or `$$…$$` among other text): drawn in the line.
    MathInline,
}

/// A figure of the note: its kind, its source, and where it sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figure {
    pub kind: FigureKind,
    /// The diagram or formula source, without fences or dollars.
    pub source: String,
    /// The 0-based lines it covers, fences and `$$` lines included (the one line of inline math).
    pub first_line: usize,
    pub last_line: usize,
    /// The bytes it covers: from the start of its first line to the end of its last one (without
    /// the line break), the `$…$` run for inline math.
    pub range: Range<usize>,
}

/// One line of the note, as the editor reads it.
struct Line<'a> {
    start: usize,
    text: &'a str,
    kind: Kind,
    marker: usize,
    /// A fence, a line of a code block, or a line of the front matter: source, never a figure.
    code: bool,
}

fn note_lines(text: &str) -> Vec<Line<'_>> {
    let code_blocks = blocks(text);
    let meta = front_matter(text);
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        let open = open_at(&code_blocks, at);
        let (mut kind, marker) = if at < meta {
            (Kind::Meta, 0)
        } else {
            classify_in(line, open)
        };
        // A quoted line holds the block its content is (a fence, a code line, a `$$` line…).
        if kind == Kind::Quote
            && let Some(quoted) = quote_in(line, open)
        {
            kind = quoted.inner;
        }
        out.push(Line {
            start: at,
            text: line,
            kind,
            marker,
            code: open.is_some() || matches!(kind, Kind::Fence | Kind::Code | Kind::Meta),
        });
        at += line.len() + 1;
    }
    out
}

/// The 0-based index of the line starting at byte `at`.
fn line_of(lines: &[Line], at: usize) -> usize {
    lines.partition_point(|l| l.start <= at).saturating_sub(1)
}

/// The ```mermaid (or ~~~mermaid, any case) blocks of `text`, in order. Blocks are read as `blocks`
/// reads them: a fence that never closes opens nothing, and a block ends at a fence of its own
/// character and at least its length, so a tilde line inside a backtick block is source.
pub fn mermaid_blocks(text: &str) -> Vec<Figure> {
    let lines = note_lines(text);
    mermaid_in(text, &lines)
}

fn mermaid_in(text: &str, lines: &[Line]) -> Vec<Figure> {
    blocks(text)
        .into_iter()
        .filter_map(|block| {
            let first = line_of(lines, block.open);
            let opener = lines[first].text;
            // A quoted opener (`> ```mermaid`) is a fence of its quote: its info string is read after the markers.
            let (fence, info) = fence_in(opener)?;
            let word = info.split_whitespace().next().unwrap_or("");
            if !word.eq_ignore_ascii_case("mermaid") {
                return None;
            }
            let last = line_of(lines, block.close);
            Some(Figure {
                kind: FigureKind::Mermaid,
                source: block_source(&lines[first + 1..last], fence.quote),
                first_line: first,
                last_line: last,
                range: block.open..block.end,
            })
        })
        .collect()
}

/// The source of a block from its lines between the fences: joined by line breaks. A block of a block
/// quote (of depth `quote`) reads its lines after that many markers; a plain block keeps its lines as they are
/// (a `>` there is source).
fn block_source(lines: &[Line], quote: usize) -> String {
    lines
        .iter()
        .map(|line| strip_quote(line.text, quote))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The figures of `text`, in text order: ```mermaid blocks, `$$` blocks, and inline formulas.
/// A `$$` block runs from a `$$` line to the next one (a `$$` line with none after it opens
/// nothing), and a `$$…$$` line on its own is a block of one line, like the desktop editor.
/// Inline formulas follow `maths` (pandoc's rule): none in code, in a code span, in a line's marker,
/// or in a `$$` block. An unreadable formula is still a figure: the renderer refuses it.
pub fn figures(text: &str) -> Vec<Figure> {
    let lines = note_lines(text);
    let mut found = mermaid_in(text, &lines);
    let mut in_display = vec![false; lines.len()];
    for figure in display_blocks(&lines) {
        in_display[figure.first_line..=figure.last_line].fill(true);
        found.push(figure);
    }
    for (index, line) in lines.iter().enumerate() {
        if line.code || in_display[index] || !line.text.contains('$') {
            continue;
        }
        found.extend(
            inline_maths(line)
                .into_iter()
                .map(|(range, source)| Figure {
                    kind: FigureKind::MathInline,
                    source,
                    first_line: index,
                    last_line: index,
                    range: line.start + range.start..line.start + range.end,
                }),
        );
    }
    found.sort_by_key(|f| f.range.start);
    found
}

/// Whether `figure` shows its source («live»): any caret/selection line range in `caret_lines`
/// intersects the figure's line span, or a revealed line lies in it. Line ranges are inclusive
/// (`start..=end` lines), as are selections. This is the one rule both platforms use: a block
/// figure is live while the caret is anywhere between its first and last line, an inline formula
/// while the caret is on its line.
pub fn figure_live(
    figure: &Figure,
    caret_lines: &[Range<usize>],
    revealed_lines: &[usize],
) -> bool {
    lines_live(
        figure.first_line..figure.last_line,
        caret_lines,
        revealed_lines,
    )
}

/// `figure_live` on a figure's inclusive line span (`first..last` lines), for a platform that
/// already holds the figure's lines instead of the `Figure`.
pub fn lines_live(
    lines: Range<usize>,
    caret_lines: &[Range<usize>],
    revealed_lines: &[usize],
) -> bool {
    caret_lines
        .iter()
        .any(|c| c.start <= lines.end && lines.start <= c.end)
        || revealed_lines
            .iter()
            .any(|line| (lines.start..=lines.end).contains(line))
}

/// Whether the byte span `span` shows its source: any caret/selection in `carets` intersects it
/// (the ends included, so a caret at the span's last byte is in), or a revealed byte offset in
/// `revealed` lies in it. The byte twin of `figure_live`, for an editor that already tracks the
/// span it folds instead of re-reading `figures`.
pub fn span_live(span: &Range<usize>, carets: &[Range<usize>], revealed: &[usize]) -> bool {
    carets
        .iter()
        .any(|c| c.start <= span.end && span.start <= c.end)
        || revealed
            .iter()
            .any(|at| span.start <= *at && *at <= span.end)
}

/// The 0-based line a tap on a drawn block figure reveals: `fraction` is the tap's height within
/// the drawing (0 at its top, 1 at its bottom, clamped; `NaN` counts as the top). The drawing's
/// top is the block's first body line and its bottom the last, so the tap scales across the body
/// lines between the fences (`first_line + 1..last_line`) and never lands on a fence while the
/// body is non-empty; an empty body keeps the opening line. The one tap rule both platforms use.
pub fn figure_tap_line(first_line: usize, last_line: usize, fraction: f64) -> usize {
    let body = last_line.saturating_sub(first_line + 1);
    if body == 0 {
        return first_line;
    }
    let fraction = if fraction.is_nan() {
        0.
    } else {
        fraction.clamp(0., 1.)
    };
    first_line + 1 + ((fraction * body as f64) as usize).min(body - 1)
}

/// The indices (into `figures(text)`) of the figures of `text` that show their source, given the
/// caret/selection byte ranges and the revealed 0-based lines. A caret's line is the line of its
/// first byte; a selection's, every line it touches.
pub fn live_figures(text: &str, carets: &[Range<usize>], revealed_lines: &[usize]) -> Vec<usize> {
    let line_at = |at: usize| {
        text[..at.min(text.len())]
            .bytes()
            .filter(|b| *b == b'\n')
            .count()
    };
    let caret_lines: Vec<Range<usize>> = carets
        .iter()
        .map(|c| {
            let lo = line_at(c.start);
            let hi = if c.end > c.start {
                line_at(c.end.saturating_sub(1))
            } else {
                lo
            };
            lo..hi
        })
        .collect();
    figures(text)
        .iter()
        .enumerate()
        .filter(|(_, figure)| figure_live(figure, &caret_lines, revealed_lines))
        .map(|(index, _)| index)
        .collect()
}

/// The formulas of a line that are drawn: past its marker, out of code spans.
fn inline_maths(line: &Line) -> Vec<(Range<usize>, String)> {
    let flags = flags(line.text, line.marker);
    maths(line.text)
        .into_iter()
        .filter(|(range, ..)| range.start >= line.marker && flags[range.start] & CODE == 0)
        .map(|(range, source, _)| (range, source.to_string()))
        .collect()
}

/// The `$$` blocks: from a `$$` line to the next one, and the `$$…$$` lines on their own.
fn display_blocks(lines: &[Line]) -> Vec<Figure> {
    // A `$$` line is one of its own or of a block quote (`> $$`): read after the markers.
    let dollars = |line: &Line| !line.code && body(line.text).trim() == "$$";
    let mut found = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        if line.code {
            i += 1;
            continue;
        }
        if dollars(line) {
            let Some(end) = (i + 1..lines.len()).find(|&k| dollars(&lines[k])) else {
                // No `$$` after it: neither this line nor a later one opens a block.
                break;
            };
            let quote = quote_depth(line.text);
            let source = lines[i + 1..end]
                .iter()
                .filter(|l| !l.code)
                .map(|l| strip_quote(l.text, quote))
                .collect::<Vec<_>>()
                .join("\n");
            found.push(Figure {
                kind: FigureKind::MathDisplay,
                source,
                first_line: i,
                last_line: end,
                range: line.start..lines[end].start + lines[end].text.len(),
            });
            i = end + 1;
            continue;
        }
        let trimmed = body(line.text).trim();
        if trimmed.starts_with("$$")
            && let [(range, source, true)] = maths(trimmed).as_slice()
            && *range == (0..trimmed.len())
        {
            found.push(Figure {
                kind: FigureKind::MathDisplay,
                source: source.to_string(),
                first_line: i,
                last_line: i,
                range: line.start..line.start + line.text.len(),
            });
        }
        i += 1;
    }
    found
}

/// A picture the note embeds: `![alt](src)`, `![[src]]` or `<img src="…">`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotePicture {
    /// The 0-based line holding the markup.
    pub line: usize,
    /// The markup's bytes in the text.
    pub range: Range<usize>,
    /// The alternative text, as written.
    pub alt: String,
    /// The source: a path (percent-decoded) or a URL.
    pub src: String,
    /// The source has a scheme (`https:`, `data:`): it is never read from the vault.
    pub remote: bool,
    /// The vault-relative path of the file (see `picture_path`); `None` for a remote source or a
    /// path that leaves the vault.
    pub path: Option<String>,
    /// What shows under the picture: the alt text, or the file name when it is empty.
    pub caption: String,
}

/// The pictures of `text`, a note at the vault-relative `note_path`, in text order. Lines in code
/// blocks, the front matter, tables and figure blocks hold source, not pictures, and a picture
/// inside a formula belongs to the formula.
pub fn note_pictures(text: &str, note_path: &str) -> Vec<NotePicture> {
    let lines = note_lines(text);
    let figures = figures(text);
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.code
            || line.kind == Kind::Table
            || figures.iter().any(|f| {
                f.kind != FigureKind::MathInline && (f.first_line..=f.last_line).contains(&index)
            })
        {
            continue;
        }
        let math: Vec<Range<usize>> = figures
            .iter()
            .filter(|f| f.kind == FigureKind::MathInline && f.first_line == index)
            .map(|f| f.range.start - line.start..f.range.end - line.start)
            .collect();
        for picture in pictures(line.text) {
            let range = picture.range;
            if math
                .iter()
                .any(|m| m.start < range.end && range.start < m.end)
            {
                continue;
            }
            let remote = has_scheme(&picture.src);
            let path = (!remote)
                .then(|| picture_path(&picture.src, note_path))
                .flatten();
            let caption = if picture.alt.is_empty() {
                file_name(&picture.src).to_string()
            } else {
                picture.alt.clone()
            };
            found.push(NotePicture {
                line: index,
                range: line.start + range.start..line.start + range.end,
                alt: picture.alt,
                src: picture.src,
                remote,
                path,
                caption,
            });
        }
    }
    found
}

/// Every picture of the line (see `picture`), in order. One in a code span is source, and an
/// escaped `\![` is not a picture.
pub fn pictures(line: &str) -> Vec<super::Picture> {
    let (_, marker) = classify(line, false);
    let flags = flags(line, marker);
    let mut out = Vec::new();
    let mut from = 0;
    while from < line.len()
        && let Some(mut found) = picture(&line[from..])
    {
        found.range = from + found.range.start..from + found.range.end;
        from = found.range.end;
        let start = found.range.start;
        if flags[start] & CODE == 0 && !line[..start].ends_with('\\') {
            out.push(found);
        }
    }
    out
}

/// Whether the source names a scheme (`https:`, `data:`, `file:`): it is not a path in the vault.
pub fn has_scheme(src: &str) -> bool {
    let Some(colon) = src.find(':') else {
        return false;
    };
    let scheme = &src[..colon];
    scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// The vault-relative path of the picture `src` (already decoded) of the note at `note_path`: from
/// the vault root for a leading `/`, else from the note's folder, `.` and `..` resolved, as
/// `wiki::note_at` resolves a link (no `.md` added). `None` for an empty path, a source with a
/// scheme, or a path above the vault root.
pub fn picture_path(src: &str, note_path: &str) -> Option<String> {
    if src.trim().is_empty() || has_scheme(src) {
        return None;
    }
    let mut parts: Vec<&str> = match src.starts_with('/') {
        true => Vec::new(),
        false => {
            let mut folder: Vec<&str> = note_path.split('/').filter(|p| !p.is_empty()).collect();
            folder.pop();
            folder
        }
    };
    for part in src.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The last name of a path or URL (`chart.png` of `media/chart.png`), the source itself when it
/// has none.
fn file_name(src: &str) -> &str {
    src.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(src)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(FigureKind, String, usize, usize)> {
        figures(text)
            .into_iter()
            .map(|f| (f.kind, f.source, f.first_line, f.last_line))
            .collect()
    }

    #[test]
    fn mermaid_blocks_close_only_with_their_own_fence() {
        // A tilde line inside a backtick Mermaid block is source; a backtick Mermaid line inside a
        // tilde block is not a block of its own.
        let text = "```mermaid\ngraph\n~~~\nA-->B\n```\n\n~~~md\n```mermaid\nnot\n```\n~~~\n\n~~~mermaid\nX\n~~~ \n";
        let sources: Vec<String> = mermaid_blocks(text).into_iter().map(|f| f.source).collect();
        assert_eq!(sources, ["graph\n~~~\nA-->B", "X"]);
        assert!(mermaid_blocks("```mermaid\ngraph\n~~~\n").is_empty());
    }

    #[test]
    fn finds_a_mermaid_block_with_its_lines_and_range() {
        let text = "# T\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\ndone\n";
        let found = figures(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, FigureKind::Mermaid);
        assert_eq!(found[0].source, "flowchart LR\n  A --> B");
        assert_eq!((found[0].first_line, found[0].last_line), (2, 5));
        assert_eq!(
            &text[found[0].range.clone()],
            "```mermaid\nflowchart LR\n  A --> B\n```"
        );
        // Any case, and other fences are code; an empty block is a figure with no source.
        let text = "```Mermaid\nA\n```\n\n```rust\nlet x = 1;\n```\n";
        assert_eq!(kinds(text), [(FigureKind::Mermaid, "A".into(), 0, 2)]);
        assert_eq!(
            kinds("```mermaid\n```"),
            [(FigureKind::Mermaid, String::new(), 0, 1)]
        );
        assert!(figures("```mermaid\nA --> B\n").is_empty());
    }

    #[test]
    fn quoted_mermaid_and_formulas_are_figures_of_their_quote() {
        // A fence in a block quote: its source is read after the markers.
        let text = "> ```mermaid\n> A --> B\n> ```\n\nafter";
        let found = figures(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, FigureKind::Mermaid);
        assert_eq!(found[0].source, "A --> B");
        assert_eq!((found[0].first_line, found[0].last_line), (0, 2));
        assert_eq!(
            &text[found[0].range.clone()],
            "> ```mermaid\n> A --> B\n> ```"
        );
        // A `$$` block in a quote.
        let text = "> $$\n> \\frac{1}{2}\n> $$\n";
        assert_eq!(
            kinds(text),
            [(FigureKind::MathDisplay, "\\frac{1}{2}".into(), 0, 2)]
        );
        // A `>` in a plain formula is source, not a quote marker.
        assert_eq!(
            kinds("$$\na > b\n$$\n"),
            [(FigureKind::MathDisplay, "a > b".into(), 0, 2)]
        );
        // A quoted code block is code: none of its lines is a figure.
        assert!(figures("> ```\n> $$\n> ```\n").is_empty());
    }

    #[test]
    fn finds_display_math() {
        let text = "before\n\n$$\\int_0^1 x^2$$\n\nafter\n";
        assert_eq!(
            kinds(text),
            [(FigureKind::MathDisplay, "\\int_0^1 x^2".into(), 2, 2)]
        );
        let text = "$$\n\\frac{1}{2}\n$$\n";
        let found = figures(text);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].kind, found[0].source.as_str()),
            (FigureKind::MathDisplay, "\\frac{1}{2}")
        );
        assert_eq!((found[0].first_line, found[0].last_line), (0, 2));
        assert_eq!(&text[found[0].range.clone()], "$$\n\\frac{1}{2}\n$$");
        // An opener with no closer is source.
        assert!(figures("$$\nx\n").is_empty());
    }

    #[test]
    fn no_math_in_code() {
        // `$$x$$` in a plain fence is source; in a mermaid fence it is the diagram's source.
        let text = "```\n$$x$$\n```\n\n```mermaid\n$$x$$\n```\n";
        assert_eq!(kinds(text), [(FigureKind::Mermaid, "$$x$$".into(), 4, 6)]);
        // A `$$` line inside a fence does not close the formula.
        let text = "$$\na\n```\n$$\n```\nb\n$$";
        let found = figures(text);
        assert_eq!((found[0].first_line, found[0].last_line), (0, 6));
        // The front matter holds no figure.
        assert!(figures("---\nprice: $a$\n---\n").is_empty());
    }

    #[test]
    fn finds_inline_math() {
        let text = "Euler's $e^{i\\pi}+1=0$ sits here.\n";
        let found = figures(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, FigureKind::MathInline);
        assert_eq!(found[0].source, "e^{i\\pi}+1=0");
        assert_eq!(&text[found[0].range.clone()], "$e^{i\\pi}+1=0$");
        // A code span holds no formula, nor `$ $`; `$$…$$` among text is drawn in the line.
        let sources: Vec<String> = figures("`$x$` and $$y$$ and $ $ and $z$.\n")
            .into_iter()
            .map(|f| f.source)
            .collect();
        assert_eq!(sources, ["y", "z"]);
        // Prices are not formulas (pandoc's rule).
        assert!(figures("5 $ and 10 $, or $5 and $10\n").is_empty());
        // An unreadable formula is still found: the renderer refuses it.
        assert_eq!(
            figures("$\\unknowncommand$\n")[0].source,
            "\\unknowncommand"
        );
    }

    #[test]
    fn a_figure_is_live_on_its_lines_or_revealed() {
        let text = "before $a$ here\n\n```mermaid\nA --> B\nC --> D\n```\n\n$$\nx\n$$\nafter";
        let found = figures(text);
        // Inline (line 0), mermaid (2..=5), display (7..=9).
        let live = |at: usize, revealed: &[usize]| {
            live_figures(text, std::slice::from_ref(&(at..at)), revealed)
        };
        assert_eq!(live(0, &[]), [0], "caret at the line's start");
        assert_eq!(live(text.find("$a$").unwrap() + 2, &[]), [0]);
        assert_eq!(
            live(text.find("here").unwrap(), &[]),
            [0],
            "anywhere on the line"
        );
        assert_eq!(
            live(text.find("```mermaid").unwrap(), &[]),
            [1],
            "the opening fence"
        );
        assert_eq!(live(text.find("A --> B").unwrap(), &[]), [1], "a body line");
        assert_eq!(live(text.find("C --> D").unwrap() + 3, &[]), [1]);
        assert_eq!(
            live(text.rfind("```").unwrap(), &[]),
            [1],
            "the closing fence"
        );
        assert_eq!(live(text.find("\nx\n").unwrap() + 1, &[]), [2]);
        assert_eq!(live(text.find("after").unwrap(), &[]), Vec::<usize>::new());
        // A selection touching a figure's lines makes it live; one ending at its first byte does not
        // reach the line below.
        let mermaid = text.find("```mermaid").unwrap();
        assert_eq!(
            live_figures(text, std::slice::from_ref(&(mermaid - 1..mermaid + 1)), &[]),
            [1]
        );
        assert_eq!(
            live_figures(text, std::slice::from_ref(&(0..mermaid)), &[]),
            [0]
        );
        // Revealed lines, as the block menu's Show Markdown passes them.
        assert_eq!(live_figures(text, &[], &[3]), [1]);
        assert_eq!(live_figures(text, &[], &[0, 8]), [0, 2]);
        assert_eq!(live_figures(text, &[], &[1, 6]), Vec::<usize>::new());
        // `figure_live` itself, on line ranges.
        let mermaid_fig = &found[1];
        for (line, want) in [(4, true), (6, false)] {
            assert_eq!(
                figure_live(mermaid_fig, std::slice::from_ref(&(line..line)), &[]),
                want,
                "caret line {line}"
            );
        }
        for (line, want) in [(2, true), (6, false)] {
            assert_eq!(
                figure_live(mermaid_fig, &[], std::slice::from_ref(&line)),
                want,
                "revealed line {line}"
            );
        }
        // The byte twin: inclusive ends, a caret just past the span is out.
        for ((lo, hi), want) in [((9, 9), true), ((0, 2), true), ((10, 10), false)] {
            assert_eq!(
                span_live(&(2..9), std::slice::from_ref(&(lo..hi)), &[]),
                want,
                "caret {lo}..{hi}"
            );
        }
        for (at, want) in [(9, true), (10, false)] {
            assert_eq!(
                span_live(&(2..9), &[], std::slice::from_ref(&at)),
                want,
                "revealed byte {at}"
            );
        }
    }

    #[test]
    fn a_tap_on_a_block_figure_lands_on_its_body_lines() {
        // Lines 2..=5: fences at 2 and 5, body 3 and 4. The tap's height scales across the body.
        for (fraction, want) in [
            (0., 3),
            (0.49, 3),
            (0.5, 4),
            (0.99, 4),
            (1., 4),
            (1.5, 4),
            (-0.5, 3),
            (f64::NAN, 3),
            (f64::INFINITY, 4),
        ] {
            assert_eq!(figure_tap_line(2, 5, fraction), want, "fraction {fraction}");
        }
        // An empty body (and a one-line span) keeps the opening line.
        assert_eq!(figure_tap_line(2, 3, 0.9), 2);
        assert_eq!(figure_tap_line(2, 2, 0.9), 2);
    }

    #[test]
    fn figures_come_in_text_order() {
        let text = "$a$\n\n```mermaid\nB\n```\n\n$$c$$\n";
        let starts: Vec<usize> = figures(text).iter().map(|f| f.range.start).collect();
        assert_eq!(starts, [0, 5, 23]);
    }

    #[test]
    fn note_pictures_skip_code_tables_and_formulas() {
        let text = "![A chart](media/chart.png)\n\n```\n![x](code.png)\n```\n| ![t](t.png) |\n$![m](m.png)$ ![](b%20c.png)\n";
        let found = note_pictures(text, "notes/plan.md");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].line, 0);
        assert_eq!(&text[found[0].range.clone()], "![A chart](media/chart.png)");
        assert_eq!(found[0].path.as_deref(), Some("notes/media/chart.png"));
        assert_eq!(found[0].caption, "A chart");
        assert_eq!(found[1].line, 6);
        assert_eq!(found[1].src, "b c.png");
        assert_eq!(found[1].caption, "b c.png");
        assert_eq!(found[1].path.as_deref(), Some("notes/b c.png"));
    }

    #[test]
    fn note_pictures_read_every_form() {
        let text =
            "![[carte.png|200]] <img src=\"/assets/a.png\" alt=\"A\"> ![Up](https://x.test/a.png)";
        let found = note_pictures(text, "plan.md");
        let got: Vec<(&str, bool, Option<&str>, &str)> = found
            .iter()
            .map(|p| {
                (
                    p.src.as_str(),
                    p.remote,
                    p.path.as_deref(),
                    p.caption.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("carte.png", false, Some("carte.png"), "carte.png"),
                ("/assets/a.png", false, Some("assets/a.png"), "A"),
                ("https://x.test/a.png", true, None, "Up"),
            ]
        );
        // In a code span or escaped, a picture is source.
        assert!(note_pictures("`![a](b.png)` \\![c](d.png)", "x.md").is_empty());
    }

    #[test]
    fn picture_paths_resolve_like_links() {
        assert_eq!(
            picture_path("../img/a.png", "notes/sub/plan.md").as_deref(),
            Some("notes/img/a.png")
        );
        assert_eq!(
            picture_path("/img/./a.png", "notes/plan.md").as_deref(),
            Some("img/a.png")
        );
        assert_eq!(picture_path("a.png", "plan.md").as_deref(), Some("a.png"));
        assert_eq!(picture_path("../a.png", "plan.md"), None);
        assert_eq!(picture_path("", "plan.md"), None);
        assert_eq!(picture_path("data:image/png;base64,AAA", "plan.md"), None);
        assert!(has_scheme("HTTPS://x") && has_scheme("data:x"));
        assert!(!has_scheme("img.png") && !has_scheme("my pic:1.png") && !has_scheme("1a:b"));
    }
}
