//! Line-by-line Markdown analysis: pure functions, no dependency on the UI.

mod comments;
mod dates;
mod figures;
mod front;
mod lists;
mod pictures;
mod search;
mod tables;

pub use comments::*;
pub use dates::*;
pub use figures::*;
pub use front::*;
pub use lists::*;
pub use pictures::*;
pub use search::*;
pub use tables::*;

use std::ops::Range;

use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Para,
    Heading(u8),
    Bullet,
    Ordered,
    Task(bool),
    Quote,
    Fence,
    Code,
    Rule,
    Table,
    /// Line of the front matter block: neither heading nor rule, whatever it contains.
    Meta,
    /// The underline of a setext heading (`===` or `---` under a line of text). Its whole text is
    /// markup: hidden off the caret like a marker. Only `setext_lines` gives it, never `classify_in`.
    Setext,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Link {
    Wiki(String),
    Url(String),
    /// `[text](path)`, `[text](path#anchor)`: a note of the vault, by its path as written
    /// (percent-decoded), relative to the folder of the linking note, or to the vault root for a
    /// leading `/`. An anchor is a heading, as written.
    Note {
        path: String,
        anchor: Option<String>,
    },
    /// `[text](#heading)`: a heading of the same note.
    Heading(String),
    Tag(String),
    /// A footnote reference `[^label]` (see `footnote_ref`): whether it is defined is known
    /// document-wide only (see `footnotes`), so per-line readers style every reference as a link
    /// and let the layout downgrade the undefined ones (see `footnote_flags`).
    Footnote(String),
}

// Inline styles, one word of flags per byte of text.
pub const BOLD: u32 = 1;
pub const ITALIC: u32 = 2;
pub const CODE: u32 = 4;
pub const STRIKE: u32 = 8;
pub const DIM: u32 = 16;
pub const LINK: u32 = 32;
pub const TAG: u32 = 64;
pub const MARK: u32 = 128;
// Highlight `==text==` and underline `<u>text</u>` (Markdown has no underline: the HTML tag serves).
pub const HIGHLIGHT: u32 = 2048;
pub const UNDER: u32 = 4096;
// Text that steps back but is still read (front matter, the address of a link, comments): `DIM` for the
// rest of the code, drawn readable.
pub const QUIET: u32 = 8192;
// Code block coloring.
pub const KEYWORD: u32 = 256;
pub const STRING: u32 = 512;
pub const NUMBER: u32 = 1024;
pub const COMMENT: u32 = 16384;
pub const TYPE: u32 = 32768;
pub const FUNCTION: u32 = 65536;
/// The chips of a task line (`tasks::chips`), which the editors draw as pills: its due date, its
/// priority `p1` to `p3` and its repeat phrase. Set by `task_flags`, not by `flags`.
pub const DUE: u32 = 1 << 17;
pub const P1: u32 = 1 << 18;
pub const P2: u32 = 1 << 19;
pub const P3: u32 = 1 << 20;
pub const REPEAT: u32 = 1 << 21;
/// Every bit `task_flags` sets.
pub const TASK_CHIPS: u32 = DUE | P1 | P2 | P3 | REPEAT;

pub const INDENT: &str = "    ";

/// Bytes of leading indent (spaces and tabs) of `line`.
pub fn indent_len(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// The opener of a code fence: its character (`` ` `` or `~`), the length of its run, and the depth of
/// the block quote it is in (0: not quoted). A quoted fence (`> ```rust`) is a fence of the quote's
/// content: its lines are the lines of that quote, marked by the same `>` depth (see `fence_in`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fence {
    pub ch: u8,
    pub len: usize,
    pub quote: usize,
}

/// The fence of `line` and its info string (what follows the run, trimmed), if it is a fence:
/// three or more backticks or tildes; the info string of a backtick fence holds no backtick.
// ponytail: the indent is not limited to three spaces, so a fence inside a list item keeps working;
// a fence indented by four spaces outside any list is read as a fence, not as indented code.
pub fn fence_of(line: &str) -> Option<(Fence, &str)> {
    let rest = line.trim_start_matches([' ', '\t']);
    let ch = *rest.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = rest.bytes().take_while(|&b| b == ch).count();
    let info = rest[len..].trim();
    if len < 3 || (ch == b'`' && info.contains('`')) {
        return None;
    }
    Some((Fence { ch, len, quote: 0 }, info))
}

/// The fence of `line` as `fence_of` reads it, the line being quoted or not: a fence inside a block
/// quote is read after its markers, and its `quote` is their depth.
pub fn fence_in(line: &str) -> Option<(Fence, &str)> {
    let (quote, at) = quote_prefix(line).unwrap_or((0, 0));
    let (fence, info) = fence_of(&line[at..])?;
    Some((Fence { quote, ..fence }, info))
}

/// Whether `line` is a plain fence (not inside a block quote). See `fence_in` for the quoted ones.
pub fn is_fence(line: &str) -> bool {
    fence_of(line).is_some()
}

/// Whether `line` closes a block opened by `open`: a fence of the same character, at least as long,
/// with nothing after it, in the same block quote.
pub fn closes(line: &str, open: Fence) -> bool {
    matches!(fence_in(line), Some((f, info))
        if info.is_empty() && f.ch == open.ch && f.len >= open.len && f.quote == open.quote)
}

/// A fenced code block: its opener, the byte offsets of the starts of its opening and closing lines,
/// and the end of the closing line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    pub fence: Fence,
    pub open: usize,
    pub close: usize,
    pub end: usize,
}

/// A line of the note as the block scan reads it.
struct ScanLine {
    start: usize,
    end: usize,
    /// The block quote depth of the line (0: not quoted).
    depth: usize,
    /// The fence the line is, and whether it can close (nothing after its run).
    fence: Option<(Fence, bool)>,
}

/// The code blocks of `text`, in order. A fence opens a block only if a fence closing it comes
/// later (a lone ``` opens nothing); a block ends at the first closing fence, as in CommonMark.
pub fn blocks(text: &str) -> Vec<Block> {
    blocks_with(text, None)
}

/// `blocks`, the fence line starting at byte `set_aside` (if any) taken as plain text: the editor
/// sets aside the fence being typed, so that it waits for its partner and the block after it
/// keeps its code.
/// One pass forward, one back: the cost does not grow with the square of the fences.
pub fn blocks_with(text: &str, set_aside: Option<usize>) -> Vec<Block> {
    let mut lines: Vec<ScanLine> = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        let fence = match fence_in(line) {
            Some((fence, info)) if set_aside != Some(at) => Some((fence, info.is_empty())),
            _ => None,
        };
        lines.push(ScanLine {
            start: at,
            end: at + line.len(),
            depth: quote_depth(line),
            fence,
        });
        at += line.len() + 1;
    }
    // Scanning back: an opener has a closer after it when the longest closing run of its character
    // in its quote, after it, is at least as long. Fences of another quote depth never pair with it,
    // and a line of a shallower quote (or none) ends the deeper quotes: the closers behind it do not count.
    let mut longest: Vec<((usize, bool), usize)> = Vec::new();
    let mut has_closer = vec![false; lines.len()];
    for (i, line) in lines.iter().enumerate().rev() {
        if let Some((fence, closable)) = line.fence {
            let k = (fence.quote, fence.ch == b'~');
            let seen = longest
                .iter()
                .find(|(key, _)| *key == k)
                .map_or(0, |(_, n)| *n);
            has_closer[i] = seen >= fence.len;
            if closable {
                match longest.iter_mut().find(|(key, _)| *key == k) {
                    Some((_, n)) => *n = (*n).max(fence.len),
                    None => longest.push((k, fence.len)),
                }
            }
        }
        longest.retain(|((quote, _), _)| *quote <= line.depth);
    }
    // Forward: the first closer after an opener with a closer pairs with it (the one found is reachable,
    // since no shallower line stands before it).
    let mut out = Vec::new();
    let mut open: Option<(Fence, usize)> = None;
    for (i, line) in lines.iter().enumerate() {
        let Some((fence, closable)) = line.fence else {
            continue;
        };
        let (start, end) = (line.start, line.end);
        match open {
            None if has_closer[i] => open = Some((fence, start)),
            Some((o, from))
                if closable && fence.ch == o.ch && fence.len >= o.len && fence.quote == o.quote =>
            {
                out.push(Block {
                    fence: o,
                    open: from,
                    close: start,
                    end,
                });
                open = None;
            }
            _ => {}
        }
    }
    out
}

/// The opener of the code block that the line starting at byte `at` is in, if any. The opening
/// fence line is not in its block; the closing one is.
pub fn open_at(blocks: &[Block], at: usize) -> Option<Fence> {
    let i = blocks.partition_point(|b| b.close < at);
    blocks
        .get(i)
        .filter(|b| b.open < at && at <= b.close)
        .map(|b| b.fence)
}

/// The lines of `text` that are neither fences nor inside a code block, with their byte offsets.
/// Indented code lines are not prose either, like fenced code (see `code_ranges`).
pub fn prose_lines(text: &str) -> Vec<(usize, &str)> {
    let blocks = blocks(text);
    let code = code_ranges(text);
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split('\n') {
        if fence_in(line).is_none() && open_at(&blocks, at).is_none() && !in_ranges(&code, at) {
            out.push((at, line));
        }
        at += line.len() + 1;
    }
    out
}

/// The line is a table line: `classify(line, false)` calls it `Kind::Table`, without the rest of the work.
pub fn is_table_line(line: &str) -> bool {
    line[indent_len(line)..].starts_with('|')
}

/// Number of lines reduced to `$$` in the text, quoted or not.
pub fn count_dollars(text: &str) -> usize {
    text.split('\n')
        .filter(|line| body(line).trim() == "$$")
        .count()
}

/// Kind of the line and length (in bytes) of its marker, for a line that is inside a code block
/// when `in_code` (taken as a ``` block: see `classify_in` for the opener of any block).
pub fn classify(line: &str, in_code: bool) -> (Kind, usize) {
    classify_in(
        line,
        in_code.then_some(Fence {
            ch: b'`',
            len: 3,
            quote: 0,
        }),
    )
}

/// A block quote line: its depth (the `>` markers), the byte where its content starts (after the last
/// marker and one optional space, with up to three spaces before a nested marker) and the kind the
/// content has on its own line (`Para`, `Heading`, `Bullet`, `Ordered`, `Task`, `Fence`, `Code`, `Rule`,
/// `Table`). Inside a quoted code block the content is `Code`, or the `Fence` that closes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Quoted {
    pub depth: usize,
    pub at: usize,
    pub inner: Kind,
}

/// The depth of the block quote `line` is in and the byte where its content starts, if it is quoted:
/// the `>` markers after the indent, each with an optional space.
fn quote_prefix(line: &str) -> Option<(usize, usize)> {
    quote_prefix_up_to(line, usize::MAX)
}

/// `quote_prefix` reading at most `max` markers: the markers past `max` are content.
fn quote_prefix_up_to(line: &str, max: usize) -> Option<(usize, usize)> {
    let mut at = indent_len(line);
    let mut depth = 0;
    while depth < max && line[at..].starts_with('>') {
        depth += 1;
        at += 1;
        if line[at..].starts_with(' ') {
            at += 1;
        }
        let gap = line[at..]
            .bytes()
            .take(3)
            .take_while(|&b| b == b' ')
            .count();
        if depth < max && line[at + gap..].starts_with('>') {
            at += gap;
        }
    }
    (depth > 0).then_some((depth, at))
}

/// The content of `line` after at most `depth` of its block quote markers (each with its optional
/// space): the markers past those are content. A code block in a quote of depth `depth` reads its
/// lines this way, so that `> > x` in a depth-1 block is `> x`.
pub fn strip_quote(line: &str, depth: usize) -> &str {
    quote_prefix_up_to(line, depth).map_or(line, |(_, at)| &line[at..])
}

/// The content of `line` after its block quote markers: the whole line when it is not quoted.
pub fn body(line: &str) -> &str {
    quote_prefix(line).map_or(line, |(_, at)| &line[at..])
}

/// The depth of the block quote `line` is in (0: not quoted).
pub fn quote_depth(line: &str) -> usize {
    quote_prefix(line).map_or(0, |(depth, _)| depth)
}

/// The quote of `line`, if it is a block quote line (`>` after its indent, with or without a space).
pub fn quote(line: &str) -> Option<Quoted> {
    quote_in(line, None)
}

/// `quote`, the line being in the code block `open` when given: a line of the block's quote holds
/// the block's code (or its closing fence), not a paragraph.
pub fn quote_in(line: &str, open: Option<Fence>) -> Option<Quoted> {
    let (depth, at) = quote_prefix(line)?;
    let inner = match open {
        Some(open) if open.quote == depth => {
            if closes(line, open) {
                Kind::Fence
            } else {
                Kind::Code
            }
        }
        _ => classify_in(&line[at..], None).0,
    };
    Some(Quoted { depth, at, inner })
}

/// Kind of the line and length (in bytes) of its marker, indentation included. `open` is the opener of
/// the code block the line is in, if any: inside it, only the closing fence is a fence, the rest is code.
pub fn classify_in(line: &str, open: Option<Fence>) -> (Kind, usize) {
    let indent = indent_len(line);
    let rest = &line[indent..];
    match open {
        // A plain block: only its closing fence is a fence, the rest is code.
        Some(open) if open.quote == 0 => {
            return if closes(line, open) {
                (Kind::Fence, line.len())
            } else {
                (Kind::Code, 0)
            };
        }
        // A block in a block quote: the lines of that quote are quoted, their content is the block's.
        Some(open) => {
            return match quote_prefix(line) {
                Some((depth, at)) if depth == open.quote => (Kind::Quote, at),
                _ => (Kind::Code, 0),
            };
        }
        None if is_fence(line) => return (Kind::Fence, line.len()),
        None => {}
    }
    // Four columns of indent or more: no heading and no rule (indented code, or a continuation).
    let shallow = indent_columns(line) < 4;
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    // An empty heading (`#`, `## `) is a heading too: its marker is the whole line then.
    if shallow
        && (1..=6).contains(&hashes)
        && (rest[hashes..].is_empty() || rest[hashes..].starts_with(' '))
    {
        return (
            Kind::Heading(hashes as u8),
            (indent + hashes + 1).min(line.len()),
        );
    }
    // A rule: three or more of one mark, spaces and tabs between them; it wins over a list item (`- - -`).
    let t = rest.trim_end();
    if let Some(c) = t
        .chars()
        .next()
        .filter(|c| shallow && ['-', '*', '_'].contains(c))
        && t.chars().all(|x| x == c || x == ' ' || x == '\t')
        && t.matches(c).count() >= 3
    {
        return (Kind::Rule, line.len());
    }
    if rest.starts_with('|') {
        return (Kind::Table, 0);
    }
    if let Some(q) = quote(line) {
        // The marker runs to the content's own marker: a list item's or a heading's prefix is hidden with the quote's.
        let inner = match q.inner {
            Kind::Heading(_) | Kind::Bullet | Kind::Ordered | Kind::Task(_) => {
                classify_in(&line[q.at..], None).1
            }
            _ => 0,
        };
        return (Kind::Quote, q.at + inner);
    }
    let b = rest.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        let after = &rest[2..];
        if after.starts_with("[ ] ") {
            return (Kind::Task(false), indent + 6);
        }
        if after.starts_with("[x] ") || after.starts_with("[X] ") {
            return (Kind::Task(true), indent + 6);
        }
        return (Kind::Bullet, indent + 2);
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") "))
    {
        return (Kind::Ordered, indent + digits + 2);
    }
    (Kind::Para, 0)
}

/// An address that can be opened: a known protocol, then something, without a space.
pub fn is_url(text: &str) -> bool {
    let known = ["http://", "https://", "mailto:", "file://"]
        .iter()
        .any(|p| text.len() > p.len() && text.starts_with(p));
    known && !text.contains(char::is_whitespace)
}

/// A footnote label like `[^label]`: its length and its label, when `rest` starts with one and the
/// label holds (one or more characters, no `]`, not only whitespace, no `|` so that the bars of
/// tables keep working). Matching is case-insensitive; the label keeps its first-seen casing.
fn footnote_label(rest: &str) -> Option<(usize, &str)> {
    let body = rest.strip_prefix("[^")?;
    let end = body.find(']')?;
    let label = &body[..end];
    (!label.is_empty() && !label.trim().is_empty() && !label.contains('|'))
        .then_some((end + 3, label))
}

/// Spans of inline code on one line (fences are tracked document-wide, not here): a footnote
/// inside them is code, not a reference. An unclosed backtick is literal text, like elsewhere.
fn code_spans(line: &str) -> Vec<Range<usize>> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'`' {
            let n = b[i..].iter().take_while(|&&c| c == b'`').count();
            let mark = &line[i..i + n];
            if let Some(end) = line[i + n..].find(mark) {
                out.push(i..i + n + end + n);
                i += n + end + n;
                continue;
            }
        }
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// Footnote references `[^label]` of the line, with their label, outside inline code: `![^…]` is
/// an image marker, and `[[^…]]` or a reference inside a `[[wikilink]]` belongs to that link,
/// not to a footnote. A definition's own marker matches too (see `footnote_def`); readers that
/// need references only skip it by its range.
pub fn footnote_ref(line: &str) -> Vec<(Range<usize>, String)> {
    if !line.contains("[^") {
        return Vec::new();
    }
    let b = line.as_bytes();
    let code = code_spans(line);
    // Wikilink spans, found like `links` finds them: a reference inside one belongs to the link.
    let mut wikis = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if line[i..].starts_with("[[")
            && let Some(end) = line[i..].find("]]")
        {
            wikis.push(i..i + end + 2);
            i += end + 2;
            continue;
        }
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let rest = &line[i..];
        if rest.starts_with("[^")
            && (i == 0 || (b[i - 1] != b'!' && b[i - 1] != b'['))
            && let Some((len, label)) = footnote_label(rest)
        {
            let r = i..i + len;
            if !code.iter().any(|c| c.contains(&r.start))
                && !wikis.iter().any(|w| w.contains(&r.start))
            {
                out.push((r, label.to_string()));
            }
            i += len;
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// If the line defines a footnote (`[^label]: text`, at most three spaces of indent): its label,
/// the range of its `[^label]` marker and where its text starts. More-indented lines continue the
/// definition; they are not definitions themselves.
pub fn footnote_def(line: &str) -> Option<(String, Range<usize>, usize)> {
    // At most three spaces of indent; a tab indents past them, like a code block.
    let mut indent = 0;
    for c in line.chars() {
        match c {
            ' ' => indent += 1,
            '\t' => indent += 4,
            _ => break,
        }
        if indent > 3 {
            return None;
        }
    }
    let rest = &line[indent..];
    let (len, label) = footnote_label(rest)?;
    let after = rest[len..].strip_prefix(':')?;
    let gap = after.len() - after.trim_start_matches([' ', '\t']).len();
    Some((
        label.to_string(),
        indent..indent + len,
        indent + len + 1 + gap,
    ))
}

/// A footnote of the note: its label (first-seen casing), its number (1-based, in the order its
/// references first appear; 0 when nothing references it), the byte where its definition starts
/// and the bytes of its references.
#[derive(Debug, PartialEq)]
pub struct FootDef {
    pub label: String,
    pub display: usize,
    pub at: usize,
    pub refs: Vec<usize>,
}

/// The footnotes defined in the text, outside code blocks and front matter: references without a
/// definition stay literal (they are not listed), and of several definitions the first wins.
/// Matching is case-insensitive. A definition spans its indented continuation lines, which carry
/// no markers of their own; references inside a definition (its body or its continuation lines)
/// count as references.
pub fn footnotes(text: &str) -> Vec<FootDef> {
    if !text.contains("[^") {
        return Vec::new();
    }
    let meta = front_matter(text);
    let mut found: Vec<FootDef> = Vec::new();
    // References met before their definition, in order: the display numbers follow them.
    let mut pending: Vec<(String, usize)> = Vec::new();
    for (at, line) in prose_lines(&text[meta..]) {
        let start = meta + at;
        let marker = footnote_def(line).map(|(label, marker, _)| {
            let key = label.to_lowercase();
            if !found.iter().any(|d| d.label.to_lowercase() == key) {
                // First-seen casing: an earlier reference may have named it already.
                let seen = pending
                    .iter()
                    .find(|(l, _)| l.to_lowercase() == key)
                    .map(|(l, _)| l.clone())
                    .unwrap_or(label);
                found.push(FootDef {
                    label: seen,
                    display: 0,
                    at: start,
                    refs: Vec::new(),
                });
            }
            marker
        });
        for (r, label) in footnote_ref(line) {
            if marker.as_ref() != Some(&r) {
                pending.push((label, start + r.start));
            }
        }
    }
    for (label, pos) in &pending {
        let key = label.to_lowercase();
        if let Some(def) = found.iter_mut().find(|d| d.label.to_lowercase() == key) {
            def.refs.push(*pos);
        }
        // References without a definition stay literal: they are not listed.
    }
    // Display numbers, 1-based, in the order references first appear.
    let mut n = 0;
    for (label, _) in pending {
        let key = label.to_lowercase();
        if let Some(def) = found
            .iter_mut()
            .find(|d| d.display == 0 && d.label.to_lowercase() == key)
        {
            n += 1;
            def.display = n;
        }
    }
    found
}

/// How many `[^` markers the text holds outside code blocks and front matter: a cheap pre-scan
/// (inline code is not excluded, so it can only overcount); zero means `footnotes` is empty.
pub fn count_footnotes(text: &str) -> usize {
    if !text.contains("[^") {
        return 0;
    }
    let meta = front_matter(text);
    prose_lines(&text[meta..])
        .into_iter()
        .map(|(_, line)| line.match_indices("[^").count())
        .sum()
}

/// Back to literal text for the references of `line` that `defined` does not know: only defined
/// labels keep the link style that `links_and_comments` gives every reference. Only the brackets
/// lose `DIM` (a label keeps its emphasis, if any); the label loses `LINK`.
pub fn footnote_flags(line: &str, flags: &mut [u32], defined: &dyn Fn(&str) -> bool) {
    for (r, label) in footnote_ref(line) {
        if !defined(&label) {
            for f in &mut flags[r.start..r.start + 2] {
                *f &= !(DIM | LINK);
            }
            for f in &mut flags[r.end - 1..r.end] {
                *f &= !(DIM | LINK);
            }
            for f in &mut flags[r.start + 2..r.end - 1] {
                *f &= !LINK;
            }
        }
    }
}

/// If `rest` starts with a `[text](address)` link: the range of the text and that of the address.
// ponytail: only addresses with a protocol, without `)`; a link to a vault file
// is written `[[note]]`. Count parentheses if addresses containing them show up.
pub fn web_link(rest: &str) -> Option<(Range<usize>, Range<usize>)> {
    // A `](` that an escaping backslash holds is part of the label.
    let close = rest
        .match_indices("](")
        .map(|(at, _)| at)
        .find(|&at| !rest[..at].ends_with('\\'))?;
    let end = close + 2 + rest[close + 2..].find(')')?;
    let (text, url) = (1..close, close + 2..end);
    let ok = rest.starts_with('[')
        && !unescaped(&rest[text.clone()]).contains(['[', ']'])
        && !rest[url.clone()].is_empty()
        && !rest[url.clone()].contains(char::is_whitespace);
    ok.then_some((text, url))
}

/// What a `[text](address)` link with a relative address points to: a note (`Note.md`, `sub/Note.md#h`,
/// `../Note.md`, `/Note.md`, `Note%20Name.md`) or a heading of this note (`#h`). `None` for an address
/// with a protocol (see `is_url`), another scheme, or a `<…>` address.
fn relative(address: &str, text: &str) -> Option<Link> {
    let scheme = address.split_once(':').is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    let balanced = address.matches('(').count() == address.matches(')').count();
    if scheme
        || !balanced
        || address.starts_with('<')
        || unescaped(text).contains(['<', '['])
        || is_url(address)
    {
        return None;
    }
    let (path, anchor) = match address.split_once('#') {
        Some((path, anchor)) => (path, Some(percent_decode(anchor)).filter(|a| !a.is_empty())),
        None => (address, None),
    };
    match (path, anchor) {
        ("", Some(anchor)) => Some(Link::Heading(anchor)),
        ("", None) => None,
        (path, anchor) => Some(Link::Note {
            path: percent_decode(path),
            anchor,
        }),
    }
}

/// A label without its escaping backslashes before brackets (`\[`, `\]`).
fn unescaped(label: &str) -> String {
    label.replace("\\[", "[").replace("\\]", "]")
}

/// The text of a percent-encoded address (`Note%20Name` is `Note Name`); bad escapes stay as written.
pub fn percent_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (b[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The slug GitHub gives a heading, which its `#anchor` names: lowercase, spaces as `-`, the
/// punctuation dropped except `-` and `_`.
pub fn slug(heading: &str) -> String {
    heading
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect()
}

/// The byte where the heading that `anchor` names starts in `text` (the first one with its slug).
pub fn heading_at(text: &str, anchor: &str) -> Option<usize> {
    let wanted = slug(anchor);
    headings(text)
        .into_iter()
        .find(|(_, label, _)| slug(label) == wanted)
        .map(|(.., at)| at)
}

/// The embedded images of the line (`![alt](src)`), with their byte range, alt text and source.
/// An image in a code span is source, not an image; an escaped `\\![` is source too.
pub fn images(line: &str) -> Vec<(Range<usize>, String, String)> {
    let (_, marker) = classify(line, false);
    let flags = flags(line, marker);
    let code = |range: &Range<usize>| range.clone().any(|i| flags[i] & CODE != 0);
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'!'
            && line[i + 1..].starts_with('[')
            && (i == 0 || b[i - 1] != b'\\')
            && let Some((text, url)) = web_link(&line[i + 1..])
        {
            let end = i + 1 + url.end + 1;
            if !code(&(i..end)) {
                out.push((
                    i..end,
                    unescaped(&line[i + 1 + text.start..i + 1 + text.end]),
                    line[i + 1 + url.start..i + 1 + url.end].to_string(),
                ));
            }
            i = end;
            continue;
        }
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// Wikilinks, `[text](address)` links, URLs, tags and footnote references of the line, with
/// their byte range.
pub fn links(line: &str) -> Vec<(Range<usize>, Link)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let rest = &line[i..];
        if rest.starts_with("[[")
            && let Some(e) = rest.find("]]")
        {
            let target = rest[2..e].split(['|', '#']).next().unwrap_or("").trim();
            if !target.is_empty() {
                out.push((i..i + e + 2, Link::Wiki(target.to_string())));
            }
            i += e + 2;
            continue;
        }
        // `![…](…)` is an image, not a link.
        if b[i] == b'['
            && (i == 0 || b[i - 1] != b'!')
            && let Some((_, url)) = web_link(rest)
            && is_url(&rest[url.clone()])
        {
            out.push((i..i + url.end + 1, Link::Url(rest[url.clone()].to_string())));
            i += url.end + 1;
            continue;
        }
        // `[text](note.md#heading)`, `[text](#heading)`: a relative address (see `relative`).
        if b[i] == b'['
            && (i == 0 || b[i - 1] != b'!')
            && let Some((text, url)) = web_link(rest)
            && let Some(link) = relative(&rest[url.clone()], &rest[text])
        {
            out.push((i..i + url.end + 1, link));
            i += url.end + 1;
            continue;
        }
        // Extended autolinks (GFM): a bare address, or `www.` (which opens as `http://`).
        let www = rest.starts_with("www.")
            && (i == 0 || b"\t *_~(".contains(&b[i - 1]) || b[i - 1].is_ascii_whitespace());
        if ["http://", "https://", "ftp://"]
            .iter()
            .any(|p| rest.starts_with(p))
            || www
        {
            let end = autolink_end(rest);
            let bare = if www { 4 } else { 0 };
            if end > bare {
                let url = if www {
                    format!("http://{}", &rest[..end])
                } else {
                    rest[..end].to_string()
                };
                out.push((i..i + end, Link::Url(url)));
                i += end;
                continue;
            }
        }
        if b[i] == b'#' && (i == 0 || b[i - 1].is_ascii_whitespace()) {
            let n = tag_len(&rest[1..]);
            let tag = &rest[1..1 + n];
            if tag.chars().any(|c| !c.is_ascii_digit()) {
                out.push((i..i + 1 + n, Link::Tag(tag.to_lowercase())));
                i += 1 + n;
                continue;
            }
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    // E-mail addresses (GFM), where no range above takes them: `mailto:` links.
    for (at, _) in line.match_indices('@') {
        let local = line[..at]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| is_local(c))
            .last();
        // A local part after a backslash (`\+@`) is escaped text, not an address.
        let Some((start, _)) = local.filter(|&(k, _)| !line[..k].ends_with('\\')) else {
            continue;
        };
        let rest = &line[at + 1..];
        let dom = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)))
            .unwrap_or(rest.len());
        let dom = rest[..dom].trim_end_matches('.');
        let valid = dom.contains('.')
            && !dom.ends_with(['-', '_'])
            && dom.split('.').all(|seg| !seg.is_empty());
        let range = start..at + 1 + dom.len();
        if valid
            && !out
                .iter()
                .any(|(r, _)| r.start < range.end && range.start < r.end)
        {
            out.push((range.clone(), Link::Url(format!("mailto:{}", &line[range]))));
        }
    }
    // Footnote references, found separately (they skip code spans and wikilinks): merged in
    // text order. They never overlap the ranges above (see `footnote_ref`).
    if line.contains("[^") {
        let mut feet: Vec<(Range<usize>, Link)> = footnote_ref(line)
            .into_iter()
            .map(|(r, label)| (r, Link::Footnote(label)))
            .collect();
        out.append(&mut feet);
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// Length in bytes of the tag name at the start of `s` (what follows a `#`): its letters, digits, `_`,
/// `-` and `/`. A tag is a name that is not all digits; `markdown::tags` and the tasks read it so.
pub fn tag_len(s: &str) -> usize {
    s.chars()
        .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
        .map(char::len_utf8)
        .sum()
}

/// Length of the raw HTML tag at the start of `rest` (`<name …>` or `</name>`), if it holds no `<`.
fn html_tag(rest: &str) -> Option<usize> {
    let name = rest.strip_prefix("</").or_else(|| rest.strip_prefix('<'))?;
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let end = rest.find('>')?;
    (!rest[1..end].contains('<')).then_some(end + 1)
}

/// Characters of the local part of an e-mail address (GFM).
fn is_local(c: char) -> bool {
    c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c)
}

/// The end of the extended autolink at the start of `rest` (GFM): up to a space or a `<`, without the
/// trailing punctuation, without an entity's `;` (`&hl;`), and without a `)` that closes no `(` of it.
fn autolink_end(rest: &str) -> usize {
    let mut end = rest
        .find(|c: char| c.is_whitespace() || c == '<')
        .unwrap_or(rest.len());
    loop {
        let t = &rest[..end];
        if t.ends_with(|c: char| "?!.,:*_~'\"".contains(c))
            || t.ends_with(')') && t.matches(')').count() > t.matches('(').count()
        {
            end -= 1;
        } else if t.ends_with(';')
            && let Some(amp) = t.rfind('&')
            && t[amp + 1..t.len() - 1]
                .chars()
                .all(|c| c.is_ascii_alphanumeric())
            && amp + 1 < t.len() - 1
        {
            end = amp;
        } else {
            return end;
        }
    }
}

/// The `[ ]` and `[x]` of the line from byte `from`, alone between spaces, `|` or
/// the line's edges: not `[[ ]]`, not `[x](link)`, not `a[ ]`.
fn boxes(line: &str, from: usize) -> impl Iterator<Item = Range<usize>> + '_ {
    let b = line.as_bytes();
    (from..b.len().saturating_sub(2)).filter_map(move |i| {
        let token = b[i] == b'[' && matches!(b[i + 1], b' ' | b'x' | b'X') && b[i + 2] == b']';
        let open = i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'|');
        let shut = i + 3 == b.len() || matches!(b[i + 3], b' ' | b'\t' | b'|');
        (token && open && shut).then_some(i..i + 3)
    })
}

/// The line's checkboxes, outside inline code.
pub fn checkboxes(line: &str, from: usize) -> Vec<Range<usize>> {
    let mut flags = vec![0u32; line.len()];
    inline(line, from, &mut flags);
    boxes(line, from)
        .filter(|r| flags[r.start] & CODE == 0)
        .collect()
}

/// Highlight colors: the name (the class of `<mark class="name">`), the first one is that of `==`.
pub const MARKS: [&str; 5] = ["yellow", "green", "blue", "pink", "purple"];

/// `<mark>` or `<mark class="name">` at the start of `rest` (name of a known color), or `</mark>` when
/// `closing`: its length.
fn mark_tag(rest: &str, closing: bool) -> Option<usize> {
    if closing {
        return rest.starts_with("</mark>").then_some(7);
    }
    let end = rest.strip_prefix("<mark")?.find('>')? + 6;
    let tag = &rest[..end];
    (tag == "<mark>"
        || MARKS
            .iter()
            .any(|name| tag == format!("<mark class=\"{name}\">")))
    .then_some(end)
}

/// The number (in `MARKS`) of an opening `<mark>`'s color, 0 for `<mark>` and for `==`.
pub fn mark_color(open: &str) -> usize {
    MARKS
        .iter()
        .position(|name| open == format!("<mark class=\"{name}\">"))
        .unwrap_or(0)
}

/// How a highlight of color `color` is written: `(opening, closing)`.
pub fn mark_signs(color: usize) -> (String, &'static str) {
    match color {
        0 => ("==".into(), "=="),
        _ => (
            format!("<mark class=\"{}\">", MARKS[color.min(MARKS.len() - 1)]),
            "</mark>",
        ),
    }
}

/// Fills `flags` with the inline styles of `line` from byte `from`: all of them.
pub fn inline(line: &str, from: usize, flags: &mut [u32]) {
    emphasis(line, from, flags);
    let b = line.as_bytes();
    // A `[ ]` or `[x]` checkbox: colored, bold once checked.
    for r in boxes(line, from) {
        if flags[r.start] & CODE == 0 {
            let checked = if b[r.start + 1] == b' ' { 0 } else { BOLD };
            flags[r.clone()]
                .iter_mut()
                .for_each(|f| *f |= MARK | checked);
        }
    }
    links_and_comments(line, from, flags);
}

/// Fills `flags` with the styles made by marks alone (`**`, `*`, `_`, `~~`, `==`, `<u>`, `<mark>`, backticks):
/// the marks are `DIM`. Texts that are not notes (a diagram's) read only this part.
pub fn emphasis(line: &str, from: usize, flags: &mut [u32]) {
    let b = line.as_bytes();
    // Word characters, Unicode letters and digits included: the character starting at `at`, or ending before it.
    let after = |at: usize| {
        line.get(at..)
            .and_then(|s| s.chars().next())
            .is_some_and(char::is_alphanumeric)
    };
    let before = |at: usize| {
        line[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    };
    // Raw inline HTML tags: no delimiter inside one opens or closes a run (`<a href="__">`). The highlight
    // and underline tags are marks of this pass, not raw HTML.
    let tags: Vec<Range<usize>> = line
        .match_indices('<')
        .filter(|(k, _)| {
            !["<u>", "</u>", "<mark", "</mark>"]
                .iter()
                .any(|t| line[*k..].starts_with(t))
        })
        .filter_map(|(k, _)| html_tag(&line[k..]).map(|n| k..k + n))
        .collect();
    let inside = |at: usize| tags.iter().any(|t| t.contains(&at));
    // CommonMark's flanking of the `_` run holding byte `at`: (it can open, it can close).
    let flank = |at: usize| {
        let s = (0..at)
            .rev()
            .take_while(|&k| b[k] == b'_')
            .last()
            .unwrap_or(at);
        let e = (at..b.len())
            .take_while(|&k| b[k] == b'_')
            .last()
            .map_or(at + 1, |k| k + 1);
        let punct = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
        let prev = line[..s].chars().next_back().unwrap_or(' ');
        let next = line[e..].chars().next().unwrap_or(' ');
        let left = !next.is_whitespace() && (!punct(next) || prev.is_whitespace() || punct(prev));
        let right = !prev.is_whitespace() && (!punct(prev) || next.is_whitespace() || punct(next));
        (
            left && (!right || punct(prev)),
            right && (!left || punct(next)),
        )
    };
    let mut active = 0u32;
    // The current highlight opened with `<mark>` (otherwise with `==`): it closes the same way.
    let mut tagged = false;
    let mut i = from;
    while i < b.len() {
        let rest = &line[i..];
        if let Some(t) = tags.iter().find(|t| t.start == i) {
            flags[t.clone()].iter_mut().for_each(|f| *f |= active);
            i = t.end;
            continue;
        }
        if b[i] == b'`'
            && let Some(end) = rest[1..].find('`')
        {
            flags[i] |= DIM;
            flags[i + 1 + end] |= DIM;
            flags[i + 1..i + 1 + end]
                .iter_mut()
                .for_each(|f| *f |= CODE);
            i += end + 2;
            continue;
        }
        let (n, flag) = if rest.starts_with("**") {
            (2, BOLD)
        } else if rest.starts_with("~~") {
            (2, STRIKE)
        } else if rest.starts_with("__") {
            (2, BOLD)
        } else if let Some(n) = if active & HIGHLIGHT != 0 {
            mark_tag(rest, true).filter(|_| tagged)
        } else {
            mark_tag(rest, false)
        } {
            (n, HIGHLIGHT)
        } else if rest.starts_with("==") && !(tagged && active & HIGHLIGHT != 0) {
            (2, HIGHLIGHT)
        } else if rest.starts_with("<u>") && active & UNDER == 0 {
            (3, UNDER)
        } else if rest.starts_with("</u>") && active & UNDER != 0 {
            (4, UNDER)
        } else if b[i] == b'*' || b[i] == b'_' {
            (1, ITALIC)
        } else {
            (0, 0)
        };
        // Whether the delimiter `flag` of `n` bytes at `i` opens or closes here.
        let ok = |n: usize, flag: u32| {
            let underscore = b[i] == b'_';
            // `==`: not stuck to a word (`abc==` of an address), nor the `{==` `==}` of a comment.
            let sound = |at: usize| {
                b.get(at.wrapping_sub(1)) != Some(&b'{') && b.get(at + 2) != Some(&b'}')
            };
            if flag == UNDER {
                n == 4 || rest[n..].contains("</u>")
            } else if flag == HIGHLIGHT && rest.starts_with('<') {
                // `<mark>`: an opening one that has its closing one, or the closing one of the one that opened.
                active & flag != 0 || rest[n..].contains("</mark>")
            } else if flag == HIGHLIGHT {
                if active & flag == 0 {
                    !before(i)
                        && sound(i)
                        && rest[2..]
                            .chars()
                            .next()
                            .is_some_and(|c| !c.is_whitespace() && c != '=')
                        && rest[2..]
                            .match_indices("==")
                            .any(|(j, _)| sound(i + 2 + j) && !after(i + 4 + j))
                } else {
                    sound(i) && !after(i + 2)
                }
            } else if underscore {
                if active & flag == 0 {
                    flank(i).0
                        && rest[n..]
                            .match_indices(&rest[..n])
                            .any(|(j, _)| !inside(i + n + j) && flank(i + n + j).1)
                } else {
                    flank(i).1
                }
            } else if active & flag == 0 {
                rest[n..].chars().next().is_some_and(|c| !c.is_whitespace())
                    && rest[n..]
                        .match_indices(&rest[..n])
                        .any(|(j, _)| !inside(i + n + j))
            } else {
                true
            }
        };
        // A `__` that neither opens nor closes is a single `_`.
        let (mut n, mut flag) = (n, flag);
        if flag == BOLD && b[i] == b'_' && !ok(n, flag) {
            (n, flag) = (1, ITALIC);
        }
        if flag != 0 && ok(n, flag) {
            flags[i..i + n].iter_mut().for_each(|f| *f |= DIM | active);
            if flag == HIGHLIGHT && active & flag == 0 {
                tagged = rest.starts_with('<');
            }
            active ^= flag;
            i += n;
            continue;
        }
        let n = rest.chars().next().map_or(1, char::len_utf8);
        flags[i..i + n].iter_mut().for_each(|f| *f |= active);
        i += n;
    }
}

/// Links, tags, footnote references and comments: what notes add to the styles of the marks.
fn links_and_comments(line: &str, from: usize, flags: &mut [u32]) {
    for (r, link) in links(line) {
        // A relative address in code is text: the web addresses there keep their styles, as before.
        let code = |r: &Range<usize>| flags[r.clone()].iter().any(|f| f & CODE != 0);
        if r.start < from || !matches!(link, Link::Url(_)) && code(&r) {
            continue;
        }
        match link {
            Link::Tag(_) => flags[r].iter_mut().for_each(|f| *f |= TAG),
            // `[text](address)`: the text is the link, the rest fades. Relative addresses too.
            Link::Url(_) | Link::Note { .. } | Link::Heading(_) => match web_link(&line[r.start..])
            {
                Some((text, address)) => {
                    flags[r.clone()].iter_mut().for_each(|f| *f |= DIM);
                    flags[r.start + text.start..r.start + text.end]
                        .iter_mut()
                        .for_each(|f| *f = *f & !DIM | LINK);
                    flags[r.start + address.start..r.start + address.end]
                        .iter_mut()
                        .for_each(|f| *f |= QUIET);
                }
                None => flags[r].iter_mut().for_each(|f| *f |= LINK),
            },
            Link::Wiki(_) => {
                flags[r.start..r.start + 2]
                    .iter_mut()
                    .for_each(|f| *f |= DIM);
                flags[r.end - 2..r.end].iter_mut().for_each(|f| *f |= DIM);
                flags[r.start + 2..r.end - 2]
                    .iter_mut()
                    .for_each(|f| *f |= LINK);
            }
            // `[^label]`: the brackets fade, the label is the link.
            Link::Footnote(_) => {
                flags[r.start..r.start + 2]
                    .iter_mut()
                    .for_each(|f| *f |= DIM);
                flags[r.end - 1..r.end].iter_mut().for_each(|f| *f |= DIM);
                flags[r.start + 2..r.end - 1]
                    .iter_mut()
                    .for_each(|f| *f |= LINK);
            }
        }
    }
    // `[text](address)` with another scheme (`tel:`, `x-app:`): styled as a link, not clickable,
    // as before relative addresses were read. The links above keep their own styles.
    let held: Vec<usize> = links(line)
        .iter()
        .filter(|(_, l)| matches!(l, Link::Url(_) | Link::Note { .. } | Link::Heading(_)))
        .map(|(r, _)| r.start)
        .collect();
    for (at, _) in line.match_indices('[') {
        let rest = &line[at..];
        if at < from
            || at > 0 && line.as_bytes()[at - 1] == b'!'
            || flags[at] & CODE != 0
            || held.contains(&at)
        {
            continue;
        }
        // Not a link when a code span cuts it, the address has unbalanced parentheses or starts with `<`,
        // or the text holds a tag (`<a title="](x)">`).
        let plain = |(text, url): &(Range<usize>, Range<usize>)| {
            let address = &rest[url.clone()];
            !is_url(address)
                && !address.starts_with('<')
                && address.matches('(').count() == address.matches(')').count()
                && !rest[text.clone()].contains('<')
                && !flags[at..at + url.end + 1].iter().any(|f| f & CODE != 0)
        };
        if let Some((text, url)) = web_link(rest).filter(plain) {
            let whole = at..at + url.end + 1;
            flags[whole].iter_mut().for_each(|f| *f |= DIM);
            flags[at + text.start..at + text.end]
                .iter_mut()
                .for_each(|f| *f = *f & !DIM | LINK);
            flags[at + url.start..at + url.end]
                .iter_mut()
                .for_each(|f| *f |= QUIET);
        }
    }
    for (whole, noted, said) in comments(line) {
        // The new form's passage starts at the line's start (or a cell's, or the previous comment's), before
        // the prefix: what counts is where its marker starts, not the whole.
        let at = match is_html_comment(&line[whole.clone()]) {
            true => noted.end,
            false => whole.start,
        };
        if at < from || flags[at] & CODE != 0 {
            continue;
        }
        // The new form: the whole marker fades, its text with it (hidden off the live line); the
        // passage keeps its styles.
        if is_html_comment(&line[whole.clone()]) {
            flags[noted.end..whole.end].fill(DIM);
            continue;
        }
        // The earlier form: its text keeps its styles (the editor highlights it), the rest fades.
        flags[whole.start..noted.start].fill(DIM);
        flags[noted.end..whole.end].fill(DIM);
        flags[said].fill(DIM | ITALIC | QUIET);
    }
}

/// The highlighted spans of `line` (`==text==` or `<mark>`), without their marks, with their color (see
/// `MARKS`), for the editor to paint: the whole line after its bullet, or each cell for a table line.
pub fn highlights(line: &str, table: bool) -> Vec<(Range<usize>, usize)> {
    let mut found = Vec::new();
    if !line.contains("==") && !line.contains("<mark") {
        return found;
    }
    let pieces: Vec<Range<usize>> = if table {
        cells(line)
    } else {
        std::iter::once(classify(line, false).1..line.len()).collect()
    };
    for piece in pieces {
        let f = flags(&line[piece.clone()], 0);
        let mut i = 0;
        while i < f.len() {
            if f[i] & HIGHLIGHT == 0 {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < f.len() && f[j] & HIGHLIGHT != 0 {
                j += 1;
            }
            // The closing mark, and the marks of another style before it, do not carry the background.
            let mut end = j;
            while end > i && f[end - 1] & DIM != 0 {
                end -= 1;
            }
            if end > i {
                let before = &line[piece.start..piece.start + i];
                let color = before
                    .rfind("<mark")
                    .filter(|_| before.ends_with('>'))
                    .map_or(0, |m| mark_color(&before[m..]));
                found.push((piece.start + i..piece.start + end, color));
            }
            i = j;
        }
    }
    found
}

/// The tags (`#word`) of a line outside inline code, as byte ranges: the passages the editor draws as pills.
/// `table`: the line is a table row, whose cells are read one by one.
pub fn tags(line: &str, table: bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if !line.contains('#') {
        return found;
    }
    let pieces: Vec<Range<usize>> = if table {
        cells(line)
    } else {
        std::iter::once(classify(line, false).1..line.len()).collect()
    };
    for piece in pieces {
        let f = flags(&line[piece.clone()], 0);
        let mut i = 0;
        while i < f.len() {
            if f[i] & TAG == 0 || f[i] & CODE != 0 {
                i += 1;
                continue;
            }
            let j = (i..f.len())
                .find(|&j| f[j] & TAG == 0 || f[j] & CODE != 0)
                .unwrap_or(f.len());
            found.push(piece.start + i..piece.start + j);
            i = j;
        }
    }
    found
}

/// The styles the formatting bar applies, in the order of its buttons.
pub const STYLES: [u32; 6] = [BOLD, ITALIC, UNDER, STRIKE, HIGHLIGHT, CODE];

/// The ways a style is written: `(opening, closing)`, the first is the one applied.
pub fn delimiters(flag: u32) -> &'static [(&'static str, &'static str)] {
    match flag {
        // The first pair is the one written; `__` is also read back (see `emphasis`).
        BOLD => &[("**", "**"), ("__", "__")],
        ITALIC => &[("*", "*"), ("_", "_")],
        STRIKE => &[("~~", "~~")],
        HIGHLIGHT => &[("==", "==")],
        UNDER => &[("<u>", "</u>")],
        CODE => &[("`", "`")],
        _ => &[],
    }
}

/// Adds the chip bits of a task line (`DUE`, `P1` to `P3`, `REPEAT`) to its `flags`, one word per
/// byte of `line`. Code spans are left alone; a line that is not a task is left as it is. Tags
/// keep their own bit (`TAG`).
pub fn task_flags(line: &str, flags: &mut [u32]) {
    for chip in crate::tasks::chips(line) {
        let bit = match chip.kind {
            crate::tasks::ChipKind::Due => DUE,
            crate::tasks::ChipKind::Priority(1) => P1,
            crate::tasks::ChipKind::Priority(2) => P2,
            crate::tasks::ChipKind::Priority(_) => P3,
            crate::tasks::ChipKind::Repeat => REPEAT,
            crate::tasks::ChipKind::Tag => continue,
        };
        let end = chip.end.min(flags.len());
        for f in flags[chip.start.min(end)..end].iter_mut() {
            if *f & CODE == 0 {
                *f |= bit;
            }
        }
    }
}

/// The inline styles of `line` (see `inline`), one word per byte.
pub fn flags(line: &str, from: usize) -> Vec<u32> {
    let mut flags = vec![0u32; line.len()];
    inline(line, from.min(line.len()), &mut flags);
    flags
}

/// The span of style `flag` that holds `sel` (bytes of `line`, `flags` taken from `flags`): the
/// ranges of its opening and closing marks, enough to remove it. `None` if `sel` is not
/// entirely inside such a span. A lone cursor counts when it touches the span, or
/// when it is between the opening and closing marks.
// ponytail: removes the whole span, without splitting it around a smaller selection;
// a selection straddling two spans of the same style removes neither (the style is applied again).
pub fn unmark(
    line: &str,
    flags: &[u32],
    sel: Range<usize>,
    flag: u32,
) -> Option<(Range<usize>, Range<usize>)> {
    let has = |i: usize| flags.get(i).is_some_and(|f| f & flag != 0);
    let pivot = if sel.is_empty() {
        let at = sel.start;
        let touching = [Some(at), at.checked_sub(1)]
            .into_iter()
            .flatten()
            .find(|&i| has(i) && flags[i] & DIM == 0);
        match touching {
            Some(i) => i,
            None => {
                // `**|**`: an empty span, the cursor between its marks.
                return delimiters(flag).iter().find_map(|(open, close)| {
                    (line[..at].ends_with(open) && line[at..].starts_with(close))
                        .then(|| (at - open.len()..at, at..at + close.len()))
                });
            }
        }
    } else {
        let mut text = sel.clone().filter(|&i| flags[i] & DIM == 0).peekable();
        text.peek()?;
        if !text.all(has) {
            return None;
        }
        sel.clone().find(|&i| flags[i] & DIM == 0)?
    };
    let (mut s, mut e) = (pivot, pivot + 1);
    while s > 0 && has(s - 1) {
        s -= 1;
    }
    while e < line.len() && has(e) {
        e += 1;
    }
    let mut signs: Vec<(String, &str)> = delimiters(flag)
        .iter()
        .map(|(open, close)| (open.to_string(), *close))
        .collect();
    // A color highlight is written `<mark class="…">…</mark>`.
    if flag == HIGHLIGHT
        && let Some(m) = line[..s].rfind("<mark")
        && mark_tag(&line[m..], false) == Some(s - m)
    {
        signs.push((line[m..s].to_string(), "</mark>"));
    }
    signs.iter().find_map(|(open, close)| {
        // The closing mark carries the style of the bytes it closes: it is in the span, or just after.
        let inside = e >= close.len()
            && line[..e].ends_with(close)
            && flags[e - close.len()..e].iter().all(|f| f & DIM != 0);
        [inside.then(|| e - close.len()), Some(e)]
            .into_iter()
            .flatten()
            .find_map(|end| {
                (line[..s].ends_with(open.as_str()) && line[end..].starts_with(close))
                    .then(|| (s - open.len()..s, end..end + close.len()))
            })
    })
}

const KEYWORDS: &[&str] = &[
    "False",
    "None",
    "Self",
    "True",
    "and",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "def",
    "default",
    "defer",
    "do",
    "done",
    "elif",
    "else",
    "end",
    "enum",
    "except",
    "export",
    "extends",
    "false",
    "fi",
    "final",
    "finally",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "go",
    "if",
    "impl",
    "import",
    "in",
    "interface",
    "is",
    "lambda",
    "let",
    "loop",
    "match",
    "mod",
    "mut",
    "namespace",
    "new",
    "nil",
    "not",
    "null",
    "or",
    "package",
    "private",
    "protected",
    "pub",
    "public",
    "return",
    "self",
    "static",
    "struct",
    "super",
    "switch",
    "then",
    "this",
    "throw",
    "trait",
    "true",
    "try",
    "type",
    "use",
    "using",
    "var",
    "void",
    "where",
    "while",
    "with",
    "yield",
];

/// Colors a line of code: comments, strings, numbers, keywords, types (CamelCase) and calls (`name(`).
// ponytail: a single line-by-line lexer for all languages, with no state from one
// line to the next (`/* */` comments and multi-line strings ignored).
// Move to a grammar per language (tree-sitter) if coloring becomes wrong.
pub fn code(line: &str, lang: &str, flags: &mut [u32]) {
    let comment = match lang {
        "py" | "python" | "sh" | "bash" | "zsh" | "fish" | "shell" | "yaml" | "yml" | "toml"
        | "rb" | "ruby" | "r" | "perl" | "make" | "makefile" | "dockerfile" | "conf" | "ini"
        | "nix" | "elixir" => "#",
        "sql" | "lua" | "haskell" | "hs" | "elm" | "ada" => "--",
        _ => "//",
    };
    let rust = matches!(lang, "rs" | "rust");
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        if rest.starts_with(comment) {
            flags[i..].fill(DIM | ITALIC | QUIET | COMMENT);
            return;
        }
        let c = rest.chars().next().unwrap();
        let (n, flag) = if matches!(c, '"' | '\'' | '`') {
            let mut end = None;
            let mut escaped = false;
            for (j, x) in rest.char_indices().skip(1) {
                if !escaped && x == c {
                    end = Some(j + 1);
                    break;
                }
                escaped = !escaped && x == '\\';
            }
            match end {
                // In Rust, `'a` is a lifetime: only `'x'` or `'\n'` is a character.
                Some(n)
                    if rust
                        && c == '\''
                        && rest[..n].chars().count() > 3
                        && !rest[1..].starts_with('\\') =>
                {
                    (1, 0)
                }
                Some(n) => (n, STRING),
                None if c == '"' => (rest.len(), STRING),
                None => (1, 0),
            }
        } else if c.is_alphabetic() || c == '_' {
            let n = rest
                .find(|x: char| !x.is_alphanumeric() && x != '_')
                .unwrap_or(rest.len());
            let word = &rest[..n];
            (
                n,
                if KEYWORDS.contains(&word) {
                    KEYWORD
                } else if word.starts_with(char::is_uppercase) && word.contains(char::is_lowercase)
                {
                    TYPE
                } else if rest[n..].starts_with('(') {
                    FUNCTION
                } else {
                    0
                },
            )
        } else if c.is_ascii_digit() {
            let n = rest
                .find(|x: char| !x.is_ascii_alphanumeric() && x != '.' && x != '_')
                .unwrap_or(rest.len());
            (n, NUMBER)
        } else {
            (c.len_utf8(), 0)
        };
        flags[i..i + n].fill(flag);
        i += n;
    }
}

/// Content (fences excluded) of the code block that contains byte `at`. A
/// fence without a closing one opens no block.
pub fn code_block(text: &str, at: usize) -> Option<Range<usize>> {
    blocks(text).into_iter().find_map(|b| {
        // The content starts after the opening line and ends before the break that precedes the closing one.
        let first = text[b.open..]
            .find('\n')
            .map_or(text.len(), |i| b.open + i + 1);
        let content = first..b.close.saturating_sub(1);
        (first..b.close).contains(&at).then_some(content)
    })
}

const SYMBOLS: &[(&str, &str)] = &[
    ("<->", "↔"),
    ("<=>", "⇔"),
    ("->", "→"),
    ("<-", "←"),
    ("=>", "⇒"),
    ("!=", "≠"),
    ("<=", "≤"),
    (">=", "≥"),
];

/// Symbols to display in place of their ASCII spelling (`->` becomes `→`), outside
/// code and links: (start byte, replaced length, symbol). The text does not change.
pub fn symbols(line: &str, from: usize, flags: &[u32]) -> Vec<(usize, usize, &'static str)> {
    let b = line.as_bytes();
    // A symbol stuck to another operator (`-->`, `!==`, `<--`) stays as is.
    let glued = |i: Option<usize>| {
        i.and_then(|i| b.get(i))
            .is_some_and(|c| b"-=<>!".contains(c))
    };
    let mut out = Vec::new();
    let mut i = from;
    while i < b.len() {
        let found = SYMBOLS.iter().find(|(ascii, _)| {
            b[i..].starts_with(ascii.as_bytes())
                && flags[i..i + ascii.len()]
                    .iter()
                    .all(|f| f & (CODE | LINK) == 0)
                && !glued(i.checked_sub(1))
                && !glued(Some(i + ascii.len()))
        });
        match found {
            Some((ascii, sign)) => {
                out.push((i, ascii.len(), *sign));
                i += ascii.len();
            }
            None => i += 1,
        }
    }
    out
}

/// First image of the line, `![alt](path)` or `![[path]]`: its range
/// and its path.
pub fn image(line: &str) -> Option<(Range<usize>, String)> {
    let start = line.find("![")?;
    let rest = &line[start + 2..];
    let (len, path) = if let Some(inner) = rest.strip_prefix('[') {
        let end = inner.find("]]")?;
        (end + 5, inner[..end].split('|').next()?)
    } else {
        let open = rest.find("](")?;
        let end = open + rest[open..].find(')')?;
        (end + 3, rest[open + 2..end].split(" \"").next()?)
    };
    let path = path.trim().replace("%20", " ");
    (!path.is_empty()).then(|| (start..start + len, path))
}

/// First formula of the line, `$$…$$` or `$…$`: its range, its source, and
/// whether it is display math (`$$`).
pub fn math(line: &str) -> Option<(Range<usize>, &str, bool)> {
    maths(line).into_iter().next()
}

/// The formulas of the line, `$$…$$` or `$…$`, in order: each one's range, source, and whether
/// it is display math (`$$`).
pub fn maths(line: &str) -> Vec<(Range<usize>, &str, bool)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(i) = line[from..].find('$') {
        let start = from + i;
        let n = if line[start..].starts_with("$$") {
            2
        } else {
            1
        };
        let body = &line[start + n..];
        if let Some(len) = body.find(&"$$"[..n])
            && len > 0
                        // Like pandoc: a `$` stuck to the formula, and not followed by a digit,
                        // to leave "5 $ et 10 $" or "$5 et $10" alone.
            && (n == 2
                || !(body.starts_with(' ')
                    || body[..len].ends_with(' ')
                    || body[len + 1..].starts_with(|c: char| c.is_ascii_digit())))
        {
            found.push((start..start + len + 2 * n, body[..len].trim(), n == 2));
            from = start + len + 2 * n;
            continue;
        }
        from = start + n;
    }
    found
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Tags and wikilinks (lowercase) of a whole note, outside code blocks, deduplicated.
/// Displayed images appear in it by their file name.
pub fn index(text: &str) -> (Vec<String>, Vec<String>) {
    // Front matter tags (`tags: [a, b]`) count as the text's, with or without `#`.
    let mut tags: Vec<String> = Vec::new();
    for tag in front_values(text, "tags") {
        let tag = tag.trim_start_matches('#').to_string();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    let mut wikis = Vec::new();
    for (_, line) in prose_lines(&text[front_matter(text)..]) {
        for (_, link) in links(line) {
            let (list, item) = match link {
                Link::Tag(t) => (&mut tags, t),
                Link::Wiki(w) => (&mut wikis, w.to_lowercase()),
                Link::Footnote(_) | Link::Url(_) | Link::Note { .. } | Link::Heading(_) => continue,
            };
            if !list.contains(&item) {
                list.push(item);
            }
        }
        // A displayed image counts as a link to its file.
        if let Some((_, path)) = image(line) {
            let name = file_name(&path).to_lowercase();
            if !wikis.contains(&name) {
                wikis.push(name);
            }
        }
    }
    (tags, wikis)
}

/// The text where wikilinks to `old` target `new` (alias and anchor kept,
/// code blocks and front matter left as is); `None` if no link changes.
pub fn relink(text: &str, old: &str, new: &str) -> Option<String> {
    let old = old.to_lowercase();
    let meta = front_matter(text);
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..meta]);
    let body = &text[meta..];
    let fenced = blocks(body);
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        let mut done = 0;
        let prose = fence_in(line).is_none() && open_at(&fenced, at).is_none();
        at += line.len();
        if prose {
            for (range, link) in links(line) {
                if matches!(link, Link::Wiki(target) if target.to_lowercase() == old) {
                    // `[[target|alias]]` or `[[target#anchor]]`: only the target changes.
                    let inner = &line[range.start + 2..range.end - 2];
                    let rest = inner.find(['|', '#']).map_or("", |i| &inner[i..]);
                    out.push_str(&line[done..range.start + 2]);
                    out.push_str(new);
                    out.push_str(rest);
                    done = range.end - 2;
                }
            }
        }
        out.push_str(&line[done..]);
    }
    let out = format!("{}{}", &out[..meta], reembed(&out[meta..], &old, new));
    (out != text).then_some(out)
}

/// The text where `![…](folder/old)` images name the file `new`.
fn reembed(text: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let fenced = blocks(text);
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let prose = fence_in(line).is_none() && open_at(&fenced, at).is_none();
        at += line.len();
        if prose
            && let Some((range, path)) = image(line)
            && !line[range.clone()].starts_with("![[")
            && file_name(&path).to_lowercase() == old
        {
            // The name as written: with its spaces, or as `%20`.
            let name = file_name(&path);
            let spot = [name.to_string(), name.replace(' ', "%20")]
                .into_iter()
                .find_map(|written| Some((line[range.clone()].rfind(&written)?, written.len())));
            if let Some((at, len)) = spot {
                out.push_str(&line[..range.start + at]);
                out.push_str(&new.replace(' ', "%20"));
                out.push_str(&line[range.start + at + len..]);
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

// ----- Callouts and tables -----

/// Kind of callout opened by a `> [!NOTE]` quote (GitHub syntax).
pub fn callout(line: &str) -> Option<Range<usize>> {
    let open = line.find('>')? + 1;
    let open = open + indent_len(&line[open..]);
    let close = line[open..].strip_prefix("[!")?.find(']')?;
    Some(open..open + close + 3)
}

// ----- Gestures on a table: pure functions on the `table` grid (the header, the dash line, the
// body). A "visible" rank does not count the dash line: 0 is the header, 1 the first body row.
// Each gesture returns the changed grid, always rectangular and with its dashes; `None` when nothing is left.

/// A setext heading underline: `===` (level 1) or `---` (level 2). Up to three
/// spaces of indent, then one run of the same character, trailing spaces or tabs only.
/// `***`, `= =` and four-space indented runs are not underlines.
pub fn setext_level(line: &str) -> Option<u8> {
    if indent_columns(line) > 3 || line.trim().is_empty() {
        return None;
    }
    let rest = &line[indent_len(line)..];
    let c = rest.as_bytes()[0];
    if c != b'=' && c != b'-' {
        return None;
    }
    // One run of the same character, trailing spaces or tabs only: `= =` is no underline.
    let run = rest.trim_end_matches([' ', '\t']);
    run.bytes()
        .all(|b| b == c)
        .then_some(if c == b'=' { 1 } else { 2 })
}

/// Headings of the text: level (1 to 6), label, start of their line. A code block line
/// is not a heading, nor is a front matter line; as on screen, a ``` without a
/// closing fence opens no block. A paragraph line (or run of lines) underlined with
/// `===` or `---` is a setext heading (levels 1 and 2); the underline itself is not listed.
/// A heading over several lines names them all, joined with a space.
pub fn headings(text: &str) -> Vec<(u8, String, usize)> {
    let meta = front_matter(text);
    let body = &text[meta..];
    let prose = prose_lines(body);
    let kinds: Vec<Kind> = prose
        .iter()
        .map(|(_, line)| classify(line, false).0)
        .collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < prose.len() {
        let (at, line) = prose[i];
        if let (Kind::Heading(_), marker) = classify(line, false) {
            let level = line.trim_start().bytes().take_while(|&b| b == b'#').count() as u8;
            found.push((level, line[marker..].trim().to_string(), meta + at));
            i += 1;
            continue;
        }
        if let Some((end, level)) = setext_run(&prose, &kinds, i) {
            let label = prose[i..=end]
                .iter()
                .map(|(_, line)| line.trim())
                .collect::<Vec<_>>()
                .join(" ");
            found.push((level, label, meta + prose[i].0));
            i = end + 2;
            continue;
        }
        i += 1;
    }
    found
}

/// The setext heading that starts at `prose[i]`, if any: the index of its last text line and its
/// level. The text is a run of adjacent paragraph lines (no fence, no blank line between them) closed
/// by the underline on the next line. The run's first line is not an underline, nor a line
/// indented four columns or more; the underline itself is never text. Shared by `headings` and
/// `setext_lines`, so the outline and the rendering read the same headings.
fn setext_run(prose: &[(usize, &str)], kinds: &[Kind], i: usize) -> Option<(usize, u8)> {
    let text = |j: usize| {
        let line = prose[j].1;
        kinds[j] == Kind::Para
            && !line.trim().is_empty()
            && setext_level(line).is_none()
            && indent_columns(line) < 4
    };
    if i >= prose.len() || !text(i) {
        return None;
    }
    let adjacent = |j: usize| prose[j].0 == prose[j - 1].0 + prose[j - 1].1.len() + 1;
    let mut end = i;
    while end + 1 < prose.len() && adjacent(end + 1) && text(end + 1) {
        end += 1;
    }
    let under = end + 1;
    if under < prose.len() && adjacent(under) {
        return setext_level(prose[under].1).map(|level| (end, level));
    }
    None
}

/// The setext headings of `text` by line: the byte start of each line of a heading, with `Heading(level)`
/// for its text lines and `Kind::Setext` for its underline, in order. Front matter and code blocks
/// have none. Read with `classify_marked`, which gives those lines their kinds.
pub fn setext_lines(text: &str) -> Vec<(usize, Kind)> {
    let meta = front_matter(text);
    let body = &text[meta..];
    let prose = prose_lines(body);
    let kinds: Vec<Kind> = prose
        .iter()
        .map(|(_, line)| classify(line, false).0)
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < prose.len() {
        if let Some((end, level)) = setext_run(&prose, &kinds, i) {
            for &(at, _) in &prose[i..=end] {
                out.push((meta + at, Kind::Heading(level)));
            }
            out.push((meta + prose[end + 1].0, Kind::Setext));
            i = end + 2;
            continue;
        }
        i += 1;
    }
    out
}

/// Kind and marker length of the line starting at byte `at` of the text `setext_lines` was read from:
/// a setext line takes its kind there (a text line has no marker; an underline is all marker), any
/// other line is classified as `classify_in` does.
pub fn classify_marked(
    setext: &[(usize, Kind)],
    at: usize,
    line: &str,
    open: Option<Fence>,
) -> (Kind, usize) {
    match setext.binary_search_by_key(&at, |&(start, _)| start) {
        Ok(i) => match setext[i].1 {
            Kind::Setext => (Kind::Setext, line.len()),
            kind => (kind, 0),
        },
        Err(_) => classify_in(line, open),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        all_comments, apply_edits, comment_on, comments, migrate_comments, migration_edits,
    };

    #[test]
    fn task_chips_have_their_own_bits() {
        let line = "- [ ] Walk every day due:2026-12-11 p1 `p2` #home";
        let mut f = flags(line, 6);
        task_flags(line, &mut f);
        let bit_at = |needle: &str| f[line.find(needle).unwrap()] & TASK_CHIPS;
        assert_eq!(bit_at("every"), REPEAT);
        assert_eq!(bit_at("due:"), DUE);
        assert_eq!(bit_at("p1"), P1);
        // Code and tags are not chips of this kind; plain text has none.
        assert_eq!(bit_at("p2"), 0);
        assert_eq!(bit_at("#home"), 0);
        assert_eq!(bit_at("Walk"), 0);
        let mut plain = flags("Walk every day p1", 0);
        task_flags("Walk every day p1", &mut plain);
        assert!(plain.iter().all(|b| b & TASK_CHIPS == 0));
    }

    #[test]
    fn migration_keeps_the_text_of_code_and_html_comments() {
        // Inline code, fenced code, indented code and a multi-line HTML comment keep their text.
        let inline = "Write `{==a==}{>>b<<}` to comment.\n";
        assert_eq!(migrate_comments(inline), inline);
        let fenced = "```\n{==a==}{>>b<<}\n```\n";
        assert_eq!(migrate_comments(fenced), fenced);
        let indented = "Text\n\n    {==a==}{>>b<<}\n\nafter {==c==}{>>d<<}\n";
        assert_eq!(
            migrate_comments(indented),
            "Text\n\n    {==a==}{>>b<<}\n\nafter c<!-- comment: d -->\n"
        );
        let html = "<!-- draft\n{==a==}{>>b<<}\n-->\n{==c==}{>>d<<}\n";
        assert_eq!(
            migrate_comments(html),
            "<!-- draft\n{==a==}{>>b<<}\n-->\nc<!-- comment: d -->\n"
        );
        let one_line = "<!-- {==a==}{>>b<<} -->\n";
        assert_eq!(migrate_comments(one_line), one_line);
        // A comment in the new form keeps its text; the earlier form after it is migrated.
        assert_eq!(
            migrate_comments("x<!-- comment: {>>y<<} --> {==a==}{>>b<<}\n"),
            "x<!-- comment: {>>y<<} --> a<!-- comment: b -->\n"
        );
        // Markers inside inline code stay; a passage holding a code span is migrated with it.
        assert_eq!(
            migrate_comments("{==a `x`==}{>>b<<} `{>>c<<}`\n"),
            "a `x`<!-- comment: b --> `{>>c<<}`\n"
        );
        // An indented line of a list item is a paragraph of the item, not code.
        assert_eq!(
            migrate_comments("- item\n\n    {==a==}{>>b<<}\n"),
            "- item\n\n    a<!-- comment: b -->\n"
        );
    }

    #[test]
    fn the_edits_of_a_migration_apply_to_the_text_as_migrate_comments_gives_it() {
        let text = "{==a==}{>>b<<} c {==d==}{>>e<<}\n";
        let edits = migration_edits(text);
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0].0, 0..14);
        assert_eq!(apply_edits(text, &edits), migrate_comments(text));
        assert_eq!(
            apply_edits(text, &edits),
            "a<!-- comment: b --> c d<!-- comment: e -->\n"
        );
        assert!(migration_edits("nothing to do\n").is_empty());
    }

    #[test]
    fn code_and_html_comments_are_not_read_as_comments() {
        // A comment written inside inline code is code, not a comment.
        assert_eq!(comments("Use `<!-- comment: x -->` here"), []);
        assert_eq!(
            comments("`{>>x<<}` and {>>y<<}"),
            [(14..21, 14..14, 17..18)]
        );
        // An indented code line is code too, a list item's indented line is not.
        assert_eq!(
            all_comments("Text\n\n    <!-- comment: x -->\n\n`<!-- comment: y -->`\n"),
            []
        );
        let listed = all_comments("- item\n\n    <!-- comment: z -->\n");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].said, "z");
    }

    #[test]
    fn an_html_comment_of_another_text_hides_what_is_in_it() {
        // A `<!-- … -->` that is not in the new form is not a comment, over one line or several, and
        // neither is anything inside it.
        assert_eq!(comments("<!-- note <!-- comment: y --> z"), []);
        assert_eq!(comments("<!-- note {>>x<<} -->"), []);
        assert_eq!(all_comments("<!-- draft\n<!-- comment: a -->\n-->\n"), []);
        assert_eq!(all_comments("<!--\n{==a==}{>>b<<}\n-->\n"), []);
        // The comments after it are read, and so is one before it on its line.
        let after = all_comments("<!-- draft\nline\n--> <!-- comment: b -->\n");
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].said, "b");
        assert_eq!(comments("<!-- comment: ok --> <!-- plain -->").len(), 1);
        // A comment in the new form is not hidden by a comment inside it, and a fenced block is code.
        assert_eq!(comments("<!-- comment: a --> b").len(), 1);
        assert_eq!(
            all_comments("```\n<!-- draft\n```\n<!-- comment: c -->\n").len(),
            1
        );
    }

    #[test]
    fn a_comment_cannot_close_its_markup_early_or_inject_markdown() {
        // The comment would close `<!--` at `-->` and let the link land in the note as Markdown.
        let text = "A passage here and more.\n";
        let said = "Fine --> [see](https://example.com) <!-- x";
        let out = comment_on(text, "passage here", said).unwrap();
        assert_eq!(
            out,
            "A passage here<!-- comment: Fine -- > [see](https://example.com) <! -- x --> and more.\n"
        );
        let notes = all_comments(&out);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(notes[0].noted, "A passage here");
        assert_eq!(
            notes[0].said,
            "Fine -- > [see](https://example.com) <! -- x"
        );
        assert_eq!(&out[notes[0].end..], " and more.\n");
    }

    #[test]
    fn every_closing_mark_in_a_comment_is_broken_even_when_they_overlap() {
        let out = comment_on("alpha\n", "alpha", "a-->b-->-->c").unwrap();
        let notes = all_comments(&out);
        assert_eq!(notes.len(), 1);
        assert!(!notes[0].said.contains("-->"), "{:?}", notes[0].said);
        assert_eq!(notes[0].said, "a-- >b-- >-- >c");
        assert_eq!(&out[notes[0].end..], "\n");
    }

    #[test]
    fn a_passage_holding_comment_marks_is_refused() {
        let text = "a {== b ==} c {>> d <<} e\n";
        for passage in [
            "{==",
            "==}",
            "{>>",
            "<<}",
            "<!-- comment:",
            "<!-- comment @Ana 2026-11-24T10:02Z:",
            "-->",
        ] {
            let refused = comment_on(text, &format!("x{passage}y"), "note").unwrap_err();
            assert_eq!(refused, "the passage holds comment marks", "{passage}");
        }
        assert_eq!(
            comment_on(text, "a {== b", "note").unwrap_err(),
            "the passage holds comment marks"
        );
        // Only the marks are refused: a passage with the other punctuation is placed.
        assert!(comment_on("Hi = x }\n", "x }", "note").is_ok());
    }

    #[test]
    fn sets_a_front_matter_key() {
        let note = "---\nauteur: Herbert\ntags: [sf, roman]\nlu:\n  - 2020\n  - 2023\n---\n# Dune\n\nauteur: pas ici\n";
        // Only one key changes, the rest of the file is the same to the byte.
        assert_eq!(
            set_front(note, "auteur", " Frank Herbert "),
            note.replacen("auteur: Herbert", "auteur: Frank Herbert", 1)
        );
        assert_eq!(set_front(note, "auteur", "Herbert"), note);
        // A list stays a list, inline.
        assert_eq!(
            set_front(note, "tags", "sf,classique"),
            note.replace("[sf, roman]", "[sf, classique]")
        );
        assert_eq!(
            set_front(note, "lu", "2024"),
            note.replace("lu:\n  - 2020\n  - 2023\n", "lu: [2024]\n")
        );
        // Missing key: added at the end of the front matter, created if there is none; empty: nothing.
        assert_eq!(
            set_front(note, "note", "9"),
            note.replace("---\n# Dune", "note: 9\n---\n# Dune")
        );
        assert_eq!(
            set_front("# Emma\n", "note", "10"),
            "---\nnote: 10\n---\n# Emma\n"
        );
        assert_eq!(set_front("# Emma\n", "note", " "), "# Emma\n");
        // Value emptied: the key goes, and the front matter with its last key.
        assert_eq!(
            set_front(note, "lu", ""),
            note.replace("lu:\n  - 2020\n  - 2023\n", "")
        );
        assert_eq!(
            set_front("---\nnote: 9\n---\n# Emma\n", "note", ""),
            "# Emma\n"
        );
        assert_eq!(
            set_front("---\r\nnote: 9\r\n---\r\n# Emma", "note", "8"),
            "---\r\nnote: 8\r\n---\r\n# Emma"
        );

        let keys = ["Note".to_string(), "auteur".into(), "note".into()];
        let row = ["Dune".to_string(), "Herbert".into(), "9".into()];
        assert!(
            row_kept(&keys, &row, "")
                && row_kept(&keys, &row, "herb")
                && row_kept(&keys, &row, " Auteur: HER ")
        );
        assert!(
            !row_kept(&keys, &row, "note:herb")
                && !row_kept(&keys, &row, "austen")
                && row_kept(&keys, &row, "note:9")
        );
    }

    use super::*;

    /// One character per byte: `b` for the bytes that are strong text, `.` for the rest.
    fn strong(line: &str) -> String {
        flags(line, 0)
            .iter()
            .map(|&f| {
                if f & BOLD != 0 && f & DIM == 0 {
                    'b'
                } else {
                    '.'
                }
            })
            .collect()
    }

    #[test]
    fn double_underscores_are_strong_with_the_intraword_rule() {
        assert_eq!(strong("__a b__"), "..bbb..");
        assert_eq!(strong("**a** __b__"), "..b.....b..");
        // Inside a word, `_` neither opens nor closes.
        assert_eq!(strong("foo__bar__"), "..........");
        assert_eq!(strong("__foo__bar"), "..........");
    }

    #[test]
    fn an_empty_atx_heading_is_a_heading() {
        assert_eq!(classify("#", false), (Kind::Heading(1), 1));
        assert_eq!(classify("## ", false), (Kind::Heading(2), 3));
        assert_eq!(classify("###", false), (Kind::Heading(3), 3));
        assert_eq!(classify("#######", false), (Kind::Para, 0));
        assert_eq!(classify("#a", false), (Kind::Para, 0));
        assert_eq!(
            headings("# \n#\n"),
            [(1, String::new(), 0), (1, String::new(), 3)]
        );
    }

    #[test]
    fn indented_code_is_not_prose() {
        // An indented line after a blank line is code: prose skips it, keeping the blank lines around it.
        assert_eq!(
            prose_lines("a\n\n    code\n\nb\n"),
            [(0, "a"), (2, ""), (12, ""), (13, "b"), (15, "")]
        );
        // A list item's indented lines are its paragraphs, not code; so is a lazy continuation.
        assert_eq!(prose_lines("- item\n\n    cont\n").len(), 4);
        assert_eq!(prose_lines("para\n    more\n").len(), 3);
        // No headings, tags, footnotes or links are read in indented code.
        let text = "# Title\n\n    # not a heading\n    #tag is not a tag\n    [^a] is not a footnote\n\n[^a]: defined\n";
        assert_eq!(headings(text), [(1, "Title".to_string(), 0)]);
        assert!(index(text).0.is_empty() && index(text).1.is_empty());
        // The definition is listed, but the reference inside the code block is not attached to it.
        let feet = footnotes(text);
        assert_eq!(feet.len(), 1);
        assert!(feet[0].refs.is_empty());
        assert_eq!(count_footnotes(text), 1);
    }

    /// The kind of each line of `text` as the editor reads it: `classify_marked` over `setext_lines`,
    /// with the code blocks of the text given as `classify_in` expects them.
    fn setext_kinds(text: &str) -> Vec<Kind> {
        let marks = setext_lines(text);
        let fenced = blocks(text);
        let mut at = 0;
        text.split('\n')
            .map(|line| {
                let start = at;
                at += line.len() + 1;
                classify_marked(&marks, start, line, open_at(&fenced, start)).0
            })
            .collect()
    }

    #[test]
    fn setext_underlines_style_the_text_and_hide_the_underline() {
        // H1 via `===`, H2 via `---`: the text line takes the level, the underline is markup.
        assert_eq!(
            setext_kinds(
                "Setext level one\n================\n\nSetext level two\n----------------\n"
            ),
            [
                Kind::Heading(1),
                Kind::Setext,
                Kind::Para,
                Kind::Heading(2),
                Kind::Setext,
                Kind::Para,
            ]
        );
        // A marker of up to three spaces, trailing spaces: still an underline.
        assert_eq!(
            setext_kinds("T\n   ===   \n"),
            [Kind::Heading(1), Kind::Setext, Kind::Para]
        );
        // The text is the whole run of paragraph lines above the underline.
        assert_eq!(
            setext_kinds("a\nb\n===\n"),
            [Kind::Heading(1), Kind::Heading(1), Kind::Setext, Kind::Para]
        );
        // The outline reads the same headings as the rendering.
        assert_eq!(
            headings("Setext level one\n================\n"),
            [(1, "Setext level one".to_string(), 0)]
        );
    }

    #[test]
    fn a_dash_rule_stays_a_rule_where_no_text_is_underlined() {
        // After a blank line, a list item, a quote, a table or at the start: a thematic break.
        assert_eq!(
            setext_kinds("text\n\n---\n"),
            [Kind::Para, Kind::Para, Kind::Rule, Kind::Para]
        );
        assert_eq!(
            setext_kinds("- item\n---\n"),
            [Kind::Bullet, Kind::Rule, Kind::Para]
        );
        assert_eq!(
            setext_kinds("> quote\n---\n"),
            [Kind::Quote, Kind::Rule, Kind::Para]
        );
        assert_eq!(
            setext_kinds("| a |\n---\n"),
            [Kind::Table, Kind::Rule, Kind::Para]
        );
        assert_eq!(
            setext_kinds("# Atx\n===\n"),
            [Kind::Heading(1), Kind::Para, Kind::Para]
        );
        // A second underline of a run is text, not a heading of the first underline's text.
        assert_eq!(
            setext_kinds("Title\n===\n==="),
            [Kind::Heading(1), Kind::Setext, Kind::Para]
        );
        // Four columns of indent: code, so the line below it is no underline of a heading.
        assert!(setext_lines("    code\n===\n").is_empty());
    }

    #[test]
    fn front_matter_and_code_fences_have_no_setext_headings() {
        // Front matter: its closing `---` is not an underline; the body after it may be a heading.
        assert!(setext_lines("---\ntitle: x\n---\nBody\n").is_empty());
        assert_eq!(
            setext_lines("---\ntitle: x\n---\nBody\n===\n"),
            [(17, Kind::Heading(1)), (22, Kind::Setext)]
        );
        // A `---` at line 0 without a closer is no front matter, and nothing above it is text.
        assert_eq!(
            setext_kinds("---\nBody\n"),
            [Kind::Rule, Kind::Para, Kind::Para]
        );
        // Inside a fence, text and underlines are code: no heading.
        assert!(setext_lines("```\nline\n===\n```\n").is_empty());
        assert_eq!(
            setext_kinds("```\nline\n===\n```\n"),
            [Kind::Fence, Kind::Code, Kind::Code, Kind::Fence, Kind::Para]
        );
    }

    #[test]
    fn setext_underline_makes_the_line_above_a_heading() {
        assert_eq!(setext_level("==="), Some(1));
        assert_eq!(setext_level("  ---  "), Some(2));
        assert_eq!(setext_level("-"), Some(2));
        assert_eq!(setext_level("***"), None);
        assert_eq!(setext_level("= ="), None);
        assert_eq!(setext_level("    ---"), None);
        assert_eq!(setext_level("> ---"), None);
        // The underline makes the line above a heading; it is not listed itself.
        assert_eq!(headings("Title\n=====\n"), [(1, "Title".to_string(), 0)]);
        assert_eq!(headings("Sub\n---\n"), [(2, "Sub".to_string(), 0)]);
        // A blank line breaks the paragraph: only the line above the underline counts.
        assert_eq!(headings("Title\n\n=====\n"), []);
        // Several lines share one underline; the label spans them.
        assert_eq!(headings("a\nb\n===\n"), [(1, "a b".to_string(), 0)]);
        // After a heading, a list item, a quote or a fence the underline is text, not a closer.
        assert_eq!(headings("# Atx\n===\n"), [(1, "Atx".to_string(), 0)]);
        assert_eq!(headings("- item\n---\n"), []);
        assert_eq!(headings("> quote\n---\n"), []);
        assert_eq!(headings("```\n---\n```\n"), []);
        assert_eq!(headings("===\n"), []);
    }

    #[test]
    fn spaced_thematic_breaks_are_rules_not_items() {
        for line in ["- - -", "* * *", "_ _ _", "-  -\t-  ", "***", "- - - -    "] {
            assert_eq!(classify(line, false).0, Kind::Rule, "{line:?}");
        }
        assert_eq!(classify("- foo", false).0, Kind::Bullet);
        assert_eq!(classify("- - foo", false).0, Kind::Bullet);
        assert_eq!(classify("- -", false).0, Kind::Bullet);
        assert_eq!(classify("-*-", false).0, Kind::Para);
    }

    #[test]
    fn four_columns_of_indent_stop_a_heading_and_a_rule() {
        assert_eq!(classify("   # a", false), (Kind::Heading(1), 5));
        assert_eq!(classify("    # a", false).0, Kind::Para);
        assert_eq!(classify("\t# a", false).0, Kind::Para);
        assert_eq!(classify("   ---", false).0, Kind::Rule);
        assert_eq!(classify("    ***", false).0, Kind::Para);
        assert_ne!(classify("    - - -", false).0, Kind::Rule);
    }

    #[test]
    fn local_link_destinations_are_links() {
        // Relative addresses (notes, headings of this note) are links, as the web ones are.
        for line in [
            "[x](/path)",
            "[x](foo.md)",
            "[x](#anchor)",
            "[x](mailto:a@b.c)",
        ] {
            let url = web_link(line).map(|(_, u)| line[u].to_string());
            assert!(url.is_some(), "{line}");
            assert!(!links(line).is_empty(), "{line}");
        }
        let f = flags("see [x](/path) now", 0);
        assert!(
            f[5] & LINK != 0 && f[6] & LINK == 0 && f[12] & QUIET != 0,
            "{f:?}"
        );
        assert_eq!(f.iter().filter(|&&x| x & LINK != 0).count(), 1);
        assert!(web_link("[x](a b)").is_none() && web_link("[x]()").is_none());
        assert!(links("![x](/img.png)").is_empty());
        // Not links at all: unbalanced parentheses, a `<` destination, a code span across the link.
        for line in ["[x](a(b)", "[x](<a>)", "[`a](/b)`"] {
            assert!(flags(line, 0).iter().all(|f| f & LINK == 0), "{line}");
        }
    }

    #[test]
    fn intraword_underscores_follow_unicode_letters() {
        let italic = |line: &str| {
            flags(line, 0)
                .iter()
                .any(|f| f & ITALIC != 0 && f & DIM == 0)
        };
        assert!(!italic("пристаням_стремятся_"));
        assert!(!italic("__пристаням__стремятся"));
        assert!(!italic("café_au_lait_"));
        assert!(italic("_é_"));
        assert!(italic("_пристань_ с"));
        assert!(!strong("пристаням__стремятся__").contains('b'));
    }

    #[test]
    fn extended_autolinks_follow_the_gfm_trailing_rules() {
        let urls = |line: &str| -> Vec<String> {
            links(line)
                .into_iter()
                .filter_map(|(_, l)| match l {
                    Link::Url(u) => Some(u),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(
            urls("Visit www.commonmark.org/help."),
            ["http://www.commonmark.org/help"]
        );
        assert_eq!(
            urls("(www.google.com/search?q=Markup+(business))"),
            ["http://www.google.com/search?q=Markup+(business)"]
        );
        assert_eq!(
            urls("www.google.com/search?q=commonmark&hl;"),
            ["http://www.google.com/search?q=commonmark"]
        );
        assert_eq!(
            urls("www.commonmark.org/he<lp"),
            ["http://www.commonmark.org/he"]
        );
        assert_eq!(urls("ftp://foo.bar.baz."), ["ftp://foo.bar.baz"]);
        assert_eq!(
            urls("hello@mail+xyz.example and hello+xyz@mail.example."),
            ["mailto:hello+xyz@mail.example"]
        );
        assert_eq!(urls("a.b-c_d@a.b."), ["mailto:a.b-c_d@a.b"]);
        assert!(
            urls("a.b-c_d@a.b-").is_empty()
                && urls("www.").is_empty()
                && urls("awww.x.org").is_empty()
        );
        assert!(urls(r"<foo\+@bar.example.com>").is_empty());
    }

    #[test]
    fn bold_can_be_removed_from_underscores() {
        let line = "a __b__ c";
        let f = flags(line, 0);
        let sel = 4..5;
        assert_eq!(unmark(line, &f, sel, BOLD), Some((2..4, 5..7)));
    }

    #[test]
    fn delimiters_inside_raw_html_tags_do_not_count() {
        assert!(!strong("__<a href=\"__\">").contains('b'));
        assert!(
            !flags("*<img title=\"*\"/>", 0)
                .iter()
                .any(|f| f & ITALIC != 0 && f & DIM == 0)
        );
        assert_eq!(html_tag("<a href=\"x\">y"), Some(12));
        assert_eq!(html_tag("</b> x"), Some(4));
        assert_eq!(html_tag("< b>"), None);
        assert_eq!(html_tag("<a <b>"), None);
    }

    #[test]
    fn classifies_lines() {
        assert_eq!(classify("# Titre", false), (Kind::Heading(1), 2));
        assert_eq!(classify("### T", false), (Kind::Heading(3), 4));
        assert_eq!(classify("#tag", false), (Kind::Para, 0));
        assert_eq!(classify("- a", false), (Kind::Bullet, 2));
        assert_eq!(classify("    * a", false), (Kind::Bullet, 6));
        assert_eq!(classify("- [ ] a", false), (Kind::Task(false), 6));
        assert_eq!(classify("- [x] a", false), (Kind::Task(true), 6));
        assert_eq!(classify("12. a", false), (Kind::Ordered, 4));
        assert_eq!(classify("> q", false), (Kind::Quote, 2));
        assert_eq!(classify(">q", false), (Kind::Quote, 1));
        assert_eq!(classify("> > q", false), (Kind::Quote, 4));
        assert_eq!(classify(">", false), (Kind::Quote, 1));
        assert_eq!(classify("> - a", false), (Kind::Quote, 4));
        assert_eq!(classify("> 1. a", false), (Kind::Quote, 5));
        assert_eq!(classify("> # T", false), (Kind::Quote, 4));
        assert_eq!(classify("> - [x] a", false), (Kind::Quote, 8));
        assert_eq!(classify("---", false), (Kind::Rule, 3));
        assert_eq!(classify("```rust", false), (Kind::Fence, 7));
        assert_eq!(classify("- a", true), (Kind::Code, 0));
        assert_eq!(classify("texte", false), (Kind::Para, 0));
    }

    #[test]
    fn quotes_read_their_depth_and_content() {
        let q = |line: &str| quote(line).map(|q| (q.depth, q.at, q.inner));
        assert_eq!(q("> text"), Some((1, 2, Kind::Para)));
        assert_eq!(q(">text"), Some((1, 1, Kind::Para)));
        assert_eq!(q(">"), Some((1, 1, Kind::Para)));
        assert_eq!(q("> > > deep"), Some((3, 6, Kind::Para)));
        assert_eq!(q(">>> deep"), Some((3, 4, Kind::Para)));
        assert_eq!(q(">  > two"), Some((2, 5, Kind::Para)));
        assert_eq!(q("  > indented"), Some((1, 4, Kind::Para)));
        assert_eq!(q("> - item"), Some((1, 2, Kind::Bullet)));
        assert_eq!(q("> 1. item"), Some((1, 2, Kind::Ordered)));
        assert_eq!(q("> - [ ] todo"), Some((1, 2, Kind::Task(false))));
        assert_eq!(q("> > # Title"), Some((2, 4, Kind::Heading(1))));
        assert_eq!(q("> ```rust"), Some((1, 2, Kind::Fence)));
        assert_eq!(q("> ---"), Some((1, 2, Kind::Rule)));
        assert_eq!(q("plain > text"), None);
        // A quote's marker is the whole prefix up to the content's own marker.
        assert_eq!(classify("> > - a", false), (Kind::Quote, 6));
        assert_eq!(classify("  > > # a", false), (Kind::Quote, 8));
    }

    #[test]
    fn a_code_block_inside_a_quote_is_read_after_its_markers() {
        // The block is the quote's: its fences are quoted at its depth, and its lines are its code.
        let text = "> ```rust\n> fn main() {}\n> ```\n\nafter";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].fence.quote, 1);
        assert_eq!(
            (found[0].open, found[0].close),
            (0, text.find("> ```\n").unwrap())
        );
        let open = Some(found[0].fence);
        assert_eq!(classify_in("> fn main() {}", open), (Kind::Quote, 2));
        assert_eq!(
            quote_in("> fn main() {}", open).map(|q| q.inner),
            Some(Kind::Code)
        );
        assert_eq!(quote_in("> ```", open).map(|q| q.inner), Some(Kind::Fence));
        assert_eq!(classify_in("> ```", open), (Kind::Quote, 2));
        // Outside the block, the quoted opener reads as a fence of the quote.
        assert_eq!(
            quote_in("> ```rust", None).map(|q| q.inner),
            Some(Kind::Fence)
        );
        assert_eq!(open_at(&found, text.find("after").unwrap()), None);
        // A quoted fence that never closes opens nothing; a fence of another depth does not close it.
        assert!(blocks("> ```\n> x").is_empty());
        assert!(blocks("> ```\n> > ```").is_empty());
        // Nested quotes: a block of depth two.
        let nested = "> > ```\n> > x\n> > ```";
        assert_eq!(blocks(nested)[0].fence.quote, 2);
        assert_eq!(
            classify_in("> > x", Some(blocks(nested)[0].fence)),
            (Kind::Quote, 4)
        );
    }

    #[test]
    fn a_plain_block_holds_quoted_fences_as_code_and_formulas_count_in_quotes() {
        let text = "```\n> ```\n```";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].fence.quote, 0);
        assert_eq!(classify_in("> ```", Some(found[0].fence)), (Kind::Code, 0));
        assert_eq!(classify_in("```", Some(found[0].fence)).0, Kind::Fence);
        // A display formula in a quote is a `$$` line of the quote, as in the open.
        assert_eq!(count_dollars("> $$\n> a^2\n> $$\n\n$$\nb\n$$"), 4);
        assert_eq!(body("> > text"), "text");
        assert_eq!(body("plain"), "plain");
        assert_eq!((quote_depth("> > x"), quote_depth("x")), (2, 0));
    }

    #[test]
    fn finds_links() {
        let l = links("voir [[Ma note|alias]] et #projet/x sur https://a.b/c).");
        assert_eq!(l[0].1, Link::Wiki("Ma note".into()));
        assert_eq!(l[1].1, Link::Tag("projet/x".into()));
        assert_eq!(l[2].1, Link::Url("https://a.b/c".into()));
        assert!(links("a#b et #123").is_empty());
        // List page: front matter keys make the columns, in order of appearance.
        let (dune, emma) = (
            "---\nauteur: Herbert\nnote: 9\ntags: [sf, désert]\n---\n# Dune",
            "---\nnote: 10\nlu: oui\n---\n",
        );
        assert_eq!(front_keys(dune), ["auteur", "note", "tags"]);
        let (keys, rows) = list_table(&[dune, emma, "# Sans en-tête"]);
        assert_eq!(keys, ["auteur", "note", "tags", "lu"]);
        assert_eq!(
            rows,
            [
                vec!["Herbert", "9", "sf, désert", ""],
                vec!["", "10", "", "oui"],
                vec![""; 4]
            ]
        );
        use std::cmp::Ordering::{Greater, Less};
        assert_eq!(
            (
                cell_order("9", "10"),
                cell_order("b", "A"),
                cell_order("", "z"),
                cell_order("1,5", "1.25")
            ),
            (Less, Greater, Greater, Greater)
        );
        // Replacements: the text as is, or a regular expression and its groups.
        let put = |query: &str, with: &str, word, regex| {
            replacements(
                "Le chat, le chien.\nle rat",
                query,
                with,
                false,
                word,
                regex,
            )
        };
        assert_eq!(
            put("le", "un", true, false),
            [
                (0..2, "un".to_string()),
                (9..11, "un".into()),
                (19..21, "un".into())
            ]
        );
        assert_eq!(
            put(r"le (\w+)", "$1 (le)", false, true),
            [
                (0..7, "chat (le)".to_string()),
                (9..17, "chien (le)".into()),
                (19..25, "rat (le)".into())
            ]
        );
        assert_eq!(put("^le", "x", false, true).len(), 2);
        assert_eq!(put("ch|ra", "", true, true), []);
        assert!(put("(", "", false, true).is_empty() && put("x*", "", false, true).is_empty());
        assert_eq!(
            replacements("A a", "a", "b", true, false, true),
            [(2..3, "b".to_string())]
        );
        // A regular expression that does not compile is said; text is never one, nor an empty search.
        assert!(
            broken("(", false, true)
                && broken("[a", true, true)
                && !broken("a*", false, true)
                && !broken("(", false, false)
                && !broken("", false, true)
        );
        // Replacing with what contains the search does not loop; `$1` without a group is empty.
        assert_eq!(put("le", "lele", true, false).len(), 3);
        assert_eq!(put("le", "${1}x", true, true)[0].1, "x");
        let all = Swap {
            query: "le".into(),
            with: "un".into(),
            case: false,
            word: true,
            regex: false,
        };
        assert_eq!(
            swap_except("Le chat, le chien.", &all, &[]),
            Some(("un chat, un chien.".into(), 2))
        );
        assert_eq!(swap_except("rien", &all, &[]), None);
        // Comment names: by content, numbered when the first cells are alike, by position when empty.
        let grid = |rows: &[&[&str]]| {
            rows.iter()
                .map(|r| r.iter().map(|c| c.to_string()).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        let rows = grid(&[
            &["Nom", "", "Âge"],
            &["---", "---", "---"],
            &["Léa", "", "1"],
            &["Léa", "", "2"],
            &["", "", ""],
        ]);
        let (names, cols) = scopes(&rows);
        assert_eq!(
            names,
            ["Row \"Nom\"", "Row \"Léa\" (1)", "Row \"Léa\" (2)", "Row 4"]
        );
        assert_eq!(cols, ["Column \"Nom\"", "Column 2", "Column \"Âge\""]);
        // A line follows its row when it is renamed or moved up, goes with it when it is deleted, and the others stay.
        let old = (names.clone(), cols.clone());
        let after = grid(&[
            &["Nom", "", "Âge"],
            &["---", "---", "---"],
            &["Léa", "", "2"],
            &["", "", ""],
        ]);
        let new = scopes(&after);
        let lines = [
            "<!-- comment: Row \"Léa\" (1): a -->",
            "<!-- comment: Row \"Léa\" (2): b -->",
            "<!-- comment: Column 2: c -->",
            "<!-- comment: Table: d -->",
            "<!-- comment: libre -->",
            "  <!-- comment: Row 4: e -->",
        ];
        let moved = [Some(0), None, Some(1), Some(2)];
        let kept = [Some(0), Some(1), Some(2)];
        assert_eq!(
            retarget(&lines, &old, &new, (&moved, &kept), false),
            [
                None,
                Some("<!-- comment: Row \"Léa\": b -->".to_string()),
                Some(lines[2].to_string()),
                Some(lines[3].to_string()),
                Some(lines[4].to_string()),
                Some("  <!-- comment: Row 3: e -->".to_string())
            ]
        );
        assert_eq!(
            retarget(&lines, &old, &new, (&[None; 4], &[None; 3]), true),
            [None, None, None, None, Some(lines[4].to_string()), None]
        );
        // Comments: the text, the comment, and where the whole starts; not in code.
        // The earlier CriticMarkup form is still read.
        let line = "un {==mot **fort**==}{>>à revoir<<} et {==deux==}{>><<} {==seul==}";
        assert_eq!(
            comments(line),
            [(3..36, 6..18, 24..33), (40..56, 43..47, 53..53)]
        );
        // The new form: the passage runs from the start of the line (or the previous comment) to its marker.
        let fresh = "un mot<!-- comment: à revoir --> et deux<!-- comment:  --> seul";
        assert_eq!(
            comments(fresh),
            [(0..33, 0..6, 20..29), (34..59, 34..41, 55..55)]
        );
        // A comment on its own has nothing commented, at its start.
        assert_eq!(
            comments("  <!-- comment: seul -->"),
            [(2..24, 2..2, 16..20)]
        );
        let note = format!("# T\n{line}\n```\n{line}\n```");
        let found: Vec<_> = all_comments(&note)
            .into_iter()
            .map(|n| (n.noted, n.said, n.at, n.inside))
            .collect();
        assert_eq!(
            found,
            [("mot **fort**", "à revoir", 7, 28), ("deux", "", 44, 57)]
        );
        // A comment on its own has nothing commented, and a full one is not counted twice.
        assert_eq!(
            comments("a {>>seul<<} b {==x==}{>>y<<}"),
            [(2..12, 2..2, 5..9), (15..29, 18..19, 25..26)]
        );
        // The earlier form is rewritten to the new one, texts kept, outside code.
        let old = "# T\n{==mot **fort**==}{>>à revoir<<} et {==deux==}{>><<} {>>seul<<}\n```\n{>>code<<}\n```\n";
        assert_eq!(
            migrate_comments(old),
            "# T\nmot **fort**<!-- comment: à revoir --> et deux<!-- comment:  --> <!-- comment: seul -->\n```\n{>>code<<}\n```\n"
        );
        assert_eq!(
            migrate_comments(&migrate_comments(old)),
            migrate_comments(old)
        );
        assert_eq!(migrate_comments("plain\n"), "plain\n");
        assert_eq!(comments("{>>pas fini"), []);
        // Where a comment is: in a cell, a header, or a line under a table named by what it is about.
        let table = "| a | b |\n| - | - |\n| {==x==}{>>1<<} | y |\n| u | {==v==}{>>2<<} |\n\n{>>Row \"x\" (2): trois<<}\n\n{>>Column 2: quatre<<}\n\n{>>Table: cinq<<}\n\n{>>libre<<}";
        let scopes: Vec<_> = all_comments(table)
            .into_iter()
            .map(|n| (n.scope, n.said))
            .collect();
        assert_eq!(
            scopes,
            [
                ("Cell A1".into(), "1"),
                ("Cell B2".into(), "2"),
                ("Row x (2)".into(), "trois"),
                ("Column 2".into(), "quatre"),
                ("Table".into(), "cinq"),
                (String::new(), "libre")
            ]
        );
        assert_eq!(
            split_scope("Row \"a\": b\": c"),
            Some(("Row a".into(), "b\": c"))
        );
        assert_eq!(split_scope("Column \"\": x"), Some(("Column ".into(), "x")));
        assert_eq!(
            (
                split_scope("Row x: y"),
                split_scope("Rowing: y"),
                split_scope("Table:x")
            ),
            (None, None, None)
        );
        assert_eq!(
            (
                column_letters(0),
                column_letters(25),
                column_letters(26),
                column_letters(701),
                column_letters(702)
            ),
            (
                "A".into(),
                "Z".into(),
                "AA".into(),
                "ZZ".into(),
                "AAA".into()
            )
        );
        let mut flags = vec![0u32; line.len()];
        inline(line, 0, &mut flags);
        assert!(flags[3..6].iter().all(|f| *f == DIM) && flags[6] == 0 && flags[12] == BOLD);
        assert!(
            flags[18..24].iter().all(|f| *f == DIM)
                && flags[24..33].iter().all(|f| *f == DIM | ITALIC | QUIET)
                && flags[36] == 0
        );
        // Dates after `@`. October 9, 2026 is a Friday.
        let today = (2026, 10, 9);
        assert_eq!(
            (
                day_number((1970, 1, 1)),
                day_number((2000, 3, 1)),
                day_of(day_number((2024, 2, 29)))
            ),
            (0, 11_017, (2024, 2, 29))
        );
        assert_eq!(day_of(day_number((2026, 12, 31)) + 1), (2027, 1, 1));
        // October 2026 starts on a Thursday and has 31 days; February 2024 has 29.
        assert_eq!(
            (
                month(2026, 10, true),
                month(2026, 10, false),
                month(2024, 2, true)
            ),
            ((3, 31), (4, 31), (3, 29))
        );
        assert_eq!(
            (
                add_months((2026, 1, 31), 1),
                add_months((2026, 12, 5), 1),
                add_months((2026, 1, 5), -1)
            ),
            ((2026, 2, 28), (2027, 1, 5), (2025, 12, 5))
        );
        let found = |q: &str| {
            dates(q, today)
                .into_iter()
                .map(|(_, fr, date)| (fr, date))
                .collect::<Vec<_>>()
        };
        assert_eq!(found("").len(), 10);
        assert_eq!(found("dem"), [("demain", (2026, 10, 10))]);
        assert_eq!(found("Aujourd’"), [("aujourd'hui", today)]);
        assert_eq!(found("yes"), [("hier", (2026, 10, 8))]);
        assert_eq!(found("vendredi"), [("vendredi", (2026, 10, 16))]);
        assert_eq!(found("mon"), [("lundi", (2026, 10, 12))]);
        assert_eq!(found("t").len(), 4);
        assert_eq!(found("2026-11-02"), [("", (2026, 11, 2))]);
        assert!(
            found("2026-02-30").is_empty()
                && found("2026-1-2").is_empty()
                && found("zz").is_empty()
        );
        // `[text](address)`: a single link, over its whole range; neither an image nor a path.
        let l = links("lire [la doc](https://a.b/c#d) et ![img](https://a.b/i.png)");
        assert_eq!(l[0], (5..30, Link::Url("https://a.b/c#d".into())));
        assert_eq!(l[1], (41..58, Link::Url("https://a.b/i.png".into())));
        assert_eq!(l.len(), 2);
        // The innermost brackets make the link: `[a [b](c)` links `c` only.
        let l = links("[x](fichier.md) [y]( ) [a [b](c)");
        assert_eq!(
            l.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>(),
            [0..15, 26..32]
        );
        assert_eq!(
            web_link("[la doc](mailto:a@b.c) suite"),
            Some((1..7, 9..21))
        );
        assert!(
            is_url("https://a.b")
                && !is_url("https://")
                && !is_url("https://a b")
                && !is_url("a.b")
        );
        let mut flags = vec![0u32; 31];
        inline("lire [la doc](https://a.b/c#d).", 0, &mut flags);
        assert!(
            flags[5] == DIM
                && flags[6..12].iter().all(|f| *f == LINK)
                && flags[12..14] == [DIM; 2]
                && flags[14..29].iter().all(|f| *f == DIM | QUIET)
                && flags[29] == DIM
                && flags[30] == 0
        );
        let (tags, wikis) = index("#A\n```\n#b [[z]]\n```\n#a #c [[X]] [[x|alias]] [[Y]]");
        assert_eq!(tags, vec!["a", "c"]);
        assert_eq!(wikis, vec!["x", "y"]);
    }

    #[test]
    fn links_to_notes_and_headings() {
        let note = |path: &str, anchor: Option<&str>| Link::Note {
            path: path.into(),
            anchor: anchor.map(Into::into),
        };
        let one = |line: &str| links(line).into_iter().map(|(_, l)| l).collect::<Vec<_>>();
        assert_eq!(one("[x](Note.md)"), [note("Note.md", None)]);
        assert_eq!(one("[x](sub/Note.md)"), [note("sub/Note.md", None)]);
        assert_eq!(one("[x](../Note.md)"), [note("../Note.md", None)]);
        assert_eq!(one("[x](Note%20Name.md)"), [note("Note Name.md", None)]);
        assert_eq!(
            one("[x](Note.md#Mon%20titre)"),
            [note("Note.md", Some("Mon titre"))]
        );
        assert_eq!(
            one("[x](Note%20A.md#Un%20titre)"),
            [note("Note A.md", Some("Un titre"))]
        );
        assert_eq!(
            one("[x](/abs/in/vault.md)"),
            [note("/abs/in/vault.md", None)]
        );
        assert_eq!(one("[x](#heading)"), [Link::Heading("heading".into())]);
        // Not links: an empty address, an anchor alone on an empty target, another scheme, `<…>`.
        assert!(one("[x]()").is_empty() && one("[x](#)").is_empty());
        assert!(one("[x](tel:0123)").is_empty() && one("[x](<a b.md>)").is_empty());
        // Such an address styles as it did: the text is a link, not clickable, the address fades.
        let f = flags("see [x](tel:0123) now", 0);
        assert!(
            f[5] & LINK != 0 && f[12] & QUIET != 0 && f[4] & DIM != 0,
            "{f:?}"
        );
        // Images and wikilinks keep their own targets; the web addresses are unchanged.
        assert!(one("![x](pic.png)").is_empty());
        assert_eq!(
            one("[[Note]] [x](n.md)"),
            [Link::Wiki("Note".into()), note("n.md", None)]
        );
        assert_eq!(one("[x](https://a.b)"), [Link::Url("https://a.b".into())]);
        assert_eq!(
            one("[x](mailto:a@b.cd)"),
            [Link::Url("mailto:a@b.cd".into())]
        );
        // Bad escapes stay as written; the heading slug follows GitHub.
        assert_eq!(percent_decode("100%+%zz%2"), "100%+%zz%2");
        assert_eq!(slug("Mon Titre, déjà!"), "mon-titre-déjà");
        assert_eq!(slug("A_b-c d"), "a_b-c-d");
        let text = "# Intro\n\ntexte\n## Mon Titre\n";
        assert_eq!(
            heading_at(text, "mon-titre"),
            Some(text.find("## ").unwrap())
        );
        assert_eq!(heading_at(text, "Intro"), Some(0));
        assert_eq!(heading_at(text, "absent"), None);
    }

    #[test]
    fn images_are_found_with_alt_and_source() {
        assert_eq!(
            images("see ![A chart](media/chart.png) here"),
            [(4..31, "A chart".into(), "media/chart.png".into())]
        );
        // A code span holds no image; an escaped opener is source.
        assert!(images("`![a](b.png)` and \\![c](d.png)").is_empty());
        // A title after the source reads as no image, as with links.
        assert!(images("![a](b.png \"t\")").is_empty());
    }

    #[test]
    fn relinks_renamed_notes() {
        let text =
            "[[Test]] et [[test|alias]], [[ Test#titre]]\n```\n[[Test]]\n```\n[[Testé]] [[Test]]";
        let want = "[[Essai]] et [[Essai|alias]], [[Essai#titre]]\n```\n[[Test]]\n```\n[[Testé]] [[Essai]]";
        assert_eq!(relink(text, "Test", "Essai").as_deref(), Some(want));
        assert_eq!(relink(text, "Autre", "Essai"), None);
        // A renamed image: both spellings follow, the rest of the line too.
        let text = "![a](img/Le%20chat.png \"t\") ![[le chat.png|300]] le chat.png";
        let want = "![a](img/Un%20chien.png \"t\") ![[Un chien.png|300]] le chat.png";
        assert_eq!(
            relink(text, "Le chat.png", "Un chien.png").as_deref(),
            Some(want)
        );
        assert_eq!(
            index("![x](img/Le%20chat.png)\n![[B.svg]]").1,
            ["le chat.png", "b.svg"]
        );
    }

    #[test]
    fn styles_inline() {
        let line = "a **b** `c*` snake_case_x *é*";
        let mut f = vec![0u32; line.len()];
        inline(line, 0, &mut f);
        assert_eq!(f[2], DIM);
        assert_eq!(f[4], BOLD);
        assert_eq!(f[5], DIM | BOLD);
        assert_eq!(f[9], CODE);
        assert_eq!(f[10], CODE);
        assert!(f[13..25].iter().all(|&x| x == 0));
        assert_eq!(f[27], ITALIC);
        assert_eq!(f[28], ITALIC);
    }

    #[test]
    fn styles_highlight_and_underline() {
        let on = |line: &str| flags(line, 0);
        // `==text==`: marks dimmed, text highlighted; `<u>text</u>`: underlined.
        let f = on("a ==b c== d");
        assert!(
            f[2..4].iter().all(|x| *x == DIM)
                && f[4..7].iter().all(|x| *x == HIGHLIGHT)
                && f[7..9].iter().all(|x| *x == DIM | HIGHLIGHT)
                && f[9] == 0
                && f[0] == 0
        );
        let f = on("a <u>b</u> c");
        assert!(
            f[2..5].iter().all(|x| *x == DIM)
                && f[5] == UNDER
                && f[6..10].iter().all(|x| *x == DIM | UNDER)
                && f[10] == 0
        );
        // Not an operator `==`, nor a single `==`, nor a `<u>` never closed, nor a lone `</u>`.
        for line in [
            "a == b == c",
            "a ==b",
            "x==y==z",
            "====",
            "a === b ===",
            "<u>ouvert",
            "fermé</u>",
            "base64 abc== et def== fin",
            "?q==a&r==b",
        ] {
            assert!(
                on(line)
                    .iter()
                    .all(|x| x & (HIGHLIGHT | UNDER) == 0 && *x & DIM == 0),
                "{line}: {:?}",
                on(line)
            );
        }
        // The `{==`…`==}` of a comment stay a comment, even next to a highlight.
        let line = "==a== puis {==mot==}{>>note<<} et ==b==";
        let f = on(line);
        assert!(
            f[2] == HIGHLIGHT
                && f[line.find("mot").unwrap()] == 0
                && f[line.find("b==").unwrap()] == HIGHLIGHT,
            "{f:?}"
        );
        let f = on("==a {==mot==}{>>n<<}");
        assert!(
            f.iter().all(|x| x & HIGHLIGHT == 0),
            "an opener without a clean closer: {f:?}"
        );
        // In inline code, nothing changes; with other styles, flags add up.
        assert!(
            on("`==a==` `<u>b</u>`")
                .iter()
                .all(|x| x & (HIGHLIGHT | UNDER) == 0)
        );
        let f = on("**==a <u>é</u>==**");
        assert_eq!(f[4] & (BOLD | HIGHLIGHT), BOLD | HIGHLIGHT);
        assert_eq!(f[9] & (BOLD | HIGHLIGHT | UNDER), BOLD | HIGHLIGHT | UNDER);
    }

    #[test]
    fn tags_are_found_outside_code() {
        let found = |line: &str, table: bool| {
            tags(line, table)
                .into_iter()
                .map(|r| line[r].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found("un #test et #a/b-c, #é", false),
            ["#test", "#a/b-c", "#é"]
        );
        assert_eq!(found("#seul", false), ["#seul"]);
        assert_eq!(found("`#code` et #vrai", false), ["#vrai"]);
        for none in ["", "#", "# titre", "a#b", "#123", "##x", "vide `#a #b`"] {
            assert!(found(none, false).is_empty(), "{none}");
        }
        assert_eq!(found("| #a | b #c |", true), ["#a", "#c"]);
    }

    #[test]
    fn highlights_in_color() {
        let on = |line: &str| flags(line, 0);
        // `<mark>` and `<mark class="color">` highlight like `==`, marks dimmed; an unknown color is not a color.
        for line in [
            "a <mark>b c</mark> d",
            "a <mark class=\"green\">b c</mark> d",
        ] {
            let f = on(line);
            let at = line.find("b c").unwrap();
            assert!(
                f[at..at + 3].iter().all(|x| *x == HIGHLIGHT)
                    && f[at - 1] == DIM
                    && f[0] == 0
                    && *f.last().unwrap() == 0,
                "{line} {f:?}"
            );
        }
        for line in [
            "<mark class=\"rouge\">x</mark>",
            "<mark>jamais fermé",
            "</mark> seul",
            "<markdown>x</mark>",
            "<mark class=\"green>x</mark>",
        ] {
            assert!(on(line).iter().all(|x| x & HIGHLIGHT == 0), "{line}");
        }
        // A highlight opened by `==` does not close with `</mark>`, nor the reverse.
        assert!(
            on("==a</mark> b==")[2..]
                .iter()
                .take(8)
                .all(|x| x & HIGHLIGHT != 0)
        );
        assert!(
            on("<mark>a== b</mark>")
                .iter()
                .skip(6)
                .take(5)
                .all(|x| x & HIGHLIGHT != 0)
        );
        // The colors read for painting, and the marks written.
        let line =
            "a ==b== <mark class=\"blue\">c</mark> <mark>d</mark> <mark class=\"purple\">é</mark>";
        let got: Vec<_> = highlights(line, false)
            .into_iter()
            .map(|(r, color)| (&line[r], color))
            .collect();
        assert_eq!(got, [("b", 0), ("c", 2), ("d", 0), ("é", 4)]);
        assert_eq!(mark_signs(0), ("==".to_string(), "=="));
        assert_eq!(
            mark_signs(3),
            ("<mark class=\"pink\">".to_string(), "</mark>")
        );
        assert_eq!(mark_signs(99).0, "<mark class=\"purple\">");
        for color in 0..MARKS.len() {
            let (open, close) = mark_signs(color);
            let line = format!("un {open}mot{close} ici");
            let at = line.find("mot").unwrap();
            let cut = unmark(&line, &flags(&line, 0), at..at + 3, HIGHLIGHT);
            assert_eq!(cut, Some((3..at, at + 3..at + 3 + close.len())), "{line}");
            assert_eq!(highlights(&line, false), [(at..at + 3, color)], "{line}");
        }
    }

    #[test]
    fn finds_footnotes() {
        // References: range and label.
        assert_eq!(footnote_ref("see [^a] here"), [(4..8, "a".to_string())]);
        assert_eq!(
            footnote_ref("[^one] and [^two]"),
            [(0..6, "one".to_string()), (11..17, "two".to_string())]
        );
        // Labels hold spaces but nothing else: no `]`, no `|` (tables keep their bars),
        // not empty, not only whitespace.
        assert_eq!(footnote_ref("[^a b]"), [(0..6, "a b".to_string())]);
        for line in ["[^]", "[^ ]", "[^\t]", "[^a|b]", "[^a"] {
            assert_eq!(footnote_ref(line), [], "{line:?}");
        }
        // A colon or text after the marker does not stop it.
        assert_eq!(footnote_ref("[^a:]"), [(0..5, "a:".to_string())]);
        assert_eq!(footnote_ref("[^a]x"), [(0..4, "a".to_string())]);
        // Not a reference: an image marker, a wikilink, a reference inside one.
        assert_eq!(footnote_ref("![^a]"), []);
        assert_eq!(footnote_ref("[[^a]]"), []);
        assert_eq!(footnote_ref("[[a [^b]]]"), []);
        assert_eq!(links("[[^a]]").len(), 1);
        assert!(matches!(&links("[[^a]]")[0].1, Link::Wiki(_)));
        // Outside inline code only (single backticks and longer spans); an unclosed
        // backtick is literal text.
        assert_eq!(footnote_ref("`[^a]`"), []);
        assert_eq!(footnote_ref("`` `[^a]` ``"), []);
        assert_eq!(footnote_ref("`code` [^a]"), [(7..11, "a".to_string())]);
        assert_eq!(footnote_ref("`open [^a]"), [(6..10, "a".to_string())]);
        // No collision with checkboxes, tasks, links or tags.
        assert_eq!(
            footnote_ref("[ ] and [x] and [^a]"),
            [(16..20, "a".to_string())]
        );
        let web = links("[t](https://a.b) [^a] #tag");
        assert_eq!(web.len(), 3);
        assert!(matches!(&web[1].1, Link::Footnote(l) if l == "a"));
        // `links` carries the references, in text order; the style fades the brackets.
        let line = "see [^a]!";
        let f = flags(line, 0);
        let (r, _) = footnote_ref(line)[0].clone();
        assert_eq!(&line[r.clone()], "[^a]");
        assert!(f[r.start] & DIM != 0 && f[r.start] & LINK == 0);
        assert!(f[r.start + 2] & LINK != 0 && f[r.start + 2] & DIM == 0);
        assert!(f[r.end - 1] & DIM != 0);
        // Definitions: label, marker range, text start; at most three spaces of indent.
        assert_eq!(footnote_def("[^a]: text"), Some(("a".to_string(), 0..4, 6)));
        assert_eq!(
            footnote_def("   [^a]:  text"),
            Some(("a".to_string(), 3..7, 10))
        );
        assert_eq!(footnote_def("[^a]:"), Some(("a".to_string(), 0..4, 5)));
        for line in ["[^a] text", "[^a] : text", "    [^a]: text", "\t[^a]: text"] {
            assert_eq!(footnote_def(line), None, "{line:?}");
        }
        // The document pass: definitions outside code and front matter, references
        // attached, numbers in first-reference order.
        let text = "See [^b] and [^a].\n\n[^a]: first\n[^b]: second\n";
        let feet = footnotes(text);
        assert_eq!(
            feet.iter()
                .map(|d| (d.label.as_str(), d.display))
                .collect::<Vec<_>>(),
            [("a", 2), ("b", 1)]
        );
        assert!(feet[0].at < feet[1].at);
        assert_eq!(feet[0].refs.len(), 1);
        // First-seen casing, case-insensitive match.
        let feet = footnotes("See [^Ab].\n\n[^aB]: text\n");
        assert_eq!(feet.len(), 1);
        assert_eq!(feet[0].label, "Ab");
        assert_eq!(feet[0].display, 1);
        assert_eq!(feet[0].refs.len(), 1);
        // Undefined references stay literal: they are not listed.
        assert_eq!(footnotes("See [^x].\n"), []);
        // Of several definitions the first wins; references after it still count.
        let dup = "See [^a].\n\n[^a]: one\n[^a]: two\n";
        let feet = footnotes(dup);
        assert_eq!(feet.len(), 1);
        assert_eq!(&dup[feet[0].at..feet[0].at + 8], "[^a]: on");
        assert_eq!(feet[0].refs.len(), 1);
        // Several references share one number; definitions without references get none.
        let feet = footnotes("[^a] then [^a].\n\n[^a]: one\n[^b]: alone\n");
        assert_eq!(feet[0].display, 1);
        assert_eq!(feet[0].refs.len(), 2);
        assert!(feet[0].refs[0] < feet[0].refs[1]);
        assert_eq!(feet[1].display, 0);
        assert!(feet[1].refs.is_empty());
        // Continuation lines belong to the definition; their references count.
        let text = "[^a]: first\n    continued [^b]\n\n[^b]: second\n";
        let feet = footnotes(text);
        assert_eq!(feet.len(), 2);
        assert!(feet[0].refs.is_empty());
        assert_eq!(feet[1].refs.len(), 1);
        // Fences, front matter and code hide markers; an unclosed fence does not.
        assert_eq!(footnotes("```\n[^a]: x\n```\n"), []);
        assert_eq!(footnotes("---\ntitle: [^a]\n---\n\n[^a]: x\n").len(), 1);
        assert_eq!(count_footnotes("---\ntitle: [^a]\n---\n"), 0);
        assert_eq!(count_footnotes("```\n[^a]\n```\n"), 0);
        assert_eq!(count_footnotes("```\n[^a]\n"), 1);
        assert_eq!(count_footnotes("no markers"), 0);
        assert_eq!(count_footnotes("one [^a] `[^b]`"), 2);
        assert_eq!(footnotes("one [^a] `[^b]`\n\n[^a]: x\n").len(), 1);
        // The layout downgrades undefined references to literal text.
        let line = "a [^x] b";
        let mut f = flags(line, 0);
        assert!(f[2] & LINK != 0 || f[2] & DIM != 0);
        footnote_flags(line, &mut f, &|_| false);
        assert!(f[2..6].iter().all(|x| x & (DIM | LINK) == 0));
        let mut f = flags(line, 0);
        footnote_flags(line, &mut f, &|l| l == "x");
        assert_eq!(f, flags(line, 0));
    }

    #[test]
    fn finds_the_highlighted_text() {
        fn found(line: &str, table: bool) -> Vec<&str> {
            highlights(line, table)
                .into_iter()
                .map(|(r, _)| &line[r])
                .collect()
        }
        assert_eq!(found("a ==b c== d ==e==", false), ["b c", "e"]);
        assert_eq!(found("- ==puce== et", false), ["puce"]);
        assert_eq!(found("==a **b** c== d", false), ["a **b** c"]);
        assert_eq!(found("**==a==**", false), ["a"]);
        assert_eq!(
            found("| ==Titre== | autre | ==é🙂== |", true),
            ["Titre", "é🙂"]
        );
        // Nothing to paint: no `==`, a single one, an address, a comment, code.
        for line in [
            "",
            "a b",
            "a == b",
            "abc== et def==",
            "{==mot==}{>>n<<}",
            "`==a==`",
            "==a",
        ] {
            assert!(found(line, false).is_empty(), "{line}");
        }
    }

    #[test]
    fn finds_the_marks_to_remove() {
        let cut =
            |line: &str, sel: Range<usize>, flag: u32| unmark(line, &flags(line, 0), sel, flag);
        // A cursor in the span, at its edge, or between its marks; outside everything, nothing.
        assert_eq!(cut("a **bc** d", 5..5, BOLD), Some((2..4, 6..8)));
        assert_eq!(cut("a **bc** d", 4..4, BOLD), Some((2..4, 6..8)));
        assert_eq!(cut("a **bc** d", 6..6, BOLD), Some((2..4, 6..8)));
        assert_eq!(cut("a ****", 4..4, BOLD), Some((2..4, 4..6)));
        assert_eq!(cut("a **bc** d", 0..0, BOLD), None);
        assert_eq!(cut("a **bc** d", 9..9, BOLD), None);
        assert_eq!(cut("a **bc** d", 8..8, BOLD), None);
        // A selection: entirely in the span (marks included or not), otherwise nothing.
        assert_eq!(cut("a **bc** d", 4..6, BOLD), Some((2..4, 6..8)));
        assert_eq!(cut("a **bc** d", 2..8, BOLD), Some((2..4, 6..8)));
        assert_eq!(cut("a **bc** d", 4..5, BOLD), Some((2..4, 6..8)));
        assert_eq!(cut("a **bc** d", 0..6, BOLD), None);
        assert_eq!(cut("a **bc** d", 4..10, BOLD), None);
        assert_eq!(cut("a **bc** d", 2..4, BOLD), None);
        // Each style has its marks; another style is not removed.
        assert_eq!(cut("~~x~~", 2..3, STRIKE), Some((0..2, 3..5)));
        assert_eq!(cut("==x==", 2..2, HIGHLIGHT), Some((0..2, 3..5)));
        assert_eq!(cut("<u>x</u>", 3..4, UNDER), Some((0..3, 4..8)));
        assert_eq!(cut("a `x` b", 3..3, CODE), Some((2..3, 4..5)));
        assert_eq!(cut("*x* et _y_", 1..1, ITALIC), Some((0..1, 2..3)));
        assert_eq!(cut("*x* et _y_", 8..8, ITALIC), Some((7..8, 9..10)));
        assert_eq!(cut("**x**", 2..3, ITALIC), None);
        // Nested styles: bold around italic, and italic inside bold.
        assert_eq!(cut("**a *b* c**", 3..3, BOLD), Some((0..2, 9..11)));
        assert_eq!(cut("**a *b* c**", 5..5, BOLD), Some((0..2, 9..11)));
        assert_eq!(cut("**a *b* c**", 5..6, ITALIC), Some((4..5, 6..7)));
        assert_eq!(cut("<u>**é**</u>", 5..7, BOLD), Some((3..5, 7..9)));
        assert_eq!(cut("<u>**é**</u>", 5..7, UNDER), Some((0..3, 9..13)));
        // Non-ASCII text around: bytes, not characters.
        let line = "日本 ==語 é🙂== fin";
        let at = line.find("é").unwrap();
        assert_eq!(
            cut(line, at..at, HIGHLIGHT),
            Some((
                line.find("==").unwrap()..line.find("==").unwrap() + 2,
                line.rfind("==").unwrap()..line.rfind("==").unwrap() + 2
            ))
        );
        // An unclosed span is not one.
        assert_eq!(cut("a **bc d", 5..5, BOLD), None);
        assert_eq!(cut("", 0..0, BOLD), None);
    }

    #[test]
    fn colors_code() {
        let line = r#"let x = f("a // b", 42); // fin"#;
        let mut f = vec![0u32; line.len()];
        code(line, "rust", &mut f);
        assert_eq!((f[0], f[4], f[8]), (KEYWORD, 0, FUNCTION));
        assert!(f[10..18].iter().all(|&x| x == STRING));
        assert_eq!((f[20], f[25]), (NUMBER, DIM | ITALIC | QUIET | COMMENT));
        // A lifetime is not a string; `#` comments in Python, not in Rust.
        let line = "fn f<'a>(x: &'a str) # '\\n'";
        let mut f = vec![0u32; line.len()];
        code(line, "rust", &mut f);
        assert!(f[3..21].iter().all(|&x| x == 0) && f[23] == STRING);
        code(line, "python", &mut f);
        assert_eq!(f[21], DIM | ITALIC | QUIET | COMMENT);
        // A CamelCase name is a type, a name right before `(` a call; a SHOUTED name is neither.
        let line = "Vec::<u8>::make(MAX, log(x))";
        let mut f = vec![0u32; line.len()];
        code(line, "rust", &mut f);
        assert_eq!((f[0], f[11], f[16], f[21]), (TYPE, FUNCTION, 0, FUNCTION));
    }

    #[test]
    fn finds_code_blocks() {
        let text = "a\n```rust\nun\ndeux\n```\nb\n```\nouvert";
        assert_eq!(code_block(text, 10).map(|r| &text[r]), Some("un\ndeux"));
        assert_eq!(code_block(text, 16).map(|r| &text[r]), Some("un\ndeux"));
        // Outside a block, on a fence, or after a ``` never closed.
        assert_eq!(
            (
                code_block(text, 0),
                code_block(text, 3),
                code_block(text, 30)
            ),
            (None, None, None)
        );
    }

    #[test]
    fn finds_symbols_and_images() {
        let line = "a -> b != c `x -> y` <-> --> !== [[a->b]]";
        let mut f = vec![0u32; line.len()];
        inline(line, 0, &mut f);
        assert_eq!(
            symbols(line, 0, &f),
            vec![(2, 2, "→"), (7, 2, "≠"), (21, 3, "↔")]
        );
        assert_eq!(
            image("voir ![un chat](img/le%20chat.png \"titre\") ici"),
            Some((5..42, "img/le chat.png".into()))
        );
        assert_eq!(
            image("![[photo.jpg|300]]"),
            Some((0..18, "photo.jpg".into()))
        );
        assert_eq!((image("![]()"), image("[lien](a.png)")), (None, None));
        assert_eq!(math("soit $x^2$ et $y$"), Some((5..10, "x^2", false)));
        assert_eq!(
            maths("soit $x^2$ et $y$")
                .iter()
                .map(|(r, s, _)| (r.clone(), *s))
                .collect::<Vec<_>>(),
            [(5..10, "x^2"), (14..17, "y")]
        );
        assert_eq!(
            math("$$ \\frac{1}{2} $$"),
            Some((0..17, "\\frac{1}{2}", true))
        );
        assert_eq!(
            (math("$5 et $10"), math("5 $ et 10 $"), math("prix : 3$")),
            (None, None, None)
        );
    }

    #[test]
    fn continues_lists() {
        assert_eq!(on_enter("- a", 3, None), Enter::Insert("\n- ".into()));
        assert_eq!(
            on_enter("  9. a", 6, None),
            Enter::Insert("\n  10. ".into())
        );
        assert_eq!(
            on_enter("- [x] a", 7, None),
            Enter::Insert("\n- [ ] ".into())
        );
        assert_eq!(on_enter("> a", 3, None), Enter::Insert("\n> ".into()));
        assert_eq!(on_enter("- ", 2, None), Enter::Clear);
        assert_eq!(on_enter("  x", 3, None), Enter::Insert("\n  ".into()));
        assert_eq!(
            on_enter(
                "- a",
                3,
                Some(Fence {
                    ch: b'`',
                    len: 3,
                    quote: 0
                })
            ),
            Enter::Insert("\n".into())
        );
    }

    #[test]
    fn opens_on_the_body() {
        let front = "---\ntags: [a]\n---\n";
        assert_eq!(
            body_start(&format!("{front}# Titre\n\nCorps\n")),
            format!("{front}# Titre\n\n").len()
        );
        assert_eq!(body_start("# Titre\nCorps"), "# Titre\n".len());
        // Nothing after the title: the end of the note.
        assert_eq!(body_start("# Titre\n\n"), "# Titre\n\n".len());
        assert_eq!(body_start("# Titre"), "# Titre".len());
        assert_eq!(body_start(""), 0);
        assert_eq!(
            body_start(&format!("{front}seul")),
            format!("{front}seul").len()
        );
    }

    #[test]
    fn reads_the_front_matter() {
        let block = "---\ntags: [a]\n# pas un titre\n---\n";
        let text = format!("{block}# Titre\n[[Vieux]] #tag\n");
        assert_eq!(front_matter(&text), block.len());
        assert_eq!(
            front_matter("---\r\na: 1\r\n...\r\nsuite"),
            "---\r\na: 1\r\n...\r\n".len()
        );
        assert_eq!(front_matter("---\na: 1\n---"), "---\na: 1\n---".len());
        // Not on line 1, or never closed: ordinary text (the `---` line stays a rule).
        for plain in [
            "",
            "---",
            "---\na: 1\n",
            "\n---\na\n---\n",
            "# T\n---\na\n---\n",
            "----\na\n---\n",
        ] {
            assert_eq!(front_matter(plain), 0, "{plain:?}");
        }
        // No heading, tag or link to rewrite in the block; the rest of the note reads as before.
        assert_eq!(headings(&text), [(1, "Titre".to_string(), block.len())]);
        let linked = "---\nvoir: \"[[Vieux]]\" #non\n---\n[[Vieux]] #oui\n".to_string();
        assert_eq!(
            index(&linked),
            (vec!["oui".to_string()], vec!["vieux".to_string()])
        );
        assert_eq!(
            relink(&linked, "vieux", "Neuf").unwrap(),
            "---\nvoir: \"[[Vieux]]\" #non\n---\n[[Neuf]] #oui\n"
        );
        assert_eq!(
            relink("---\nvoir: \"[[Vieux]]\"\n---\nrien\n", "vieux", "Neuf"),
            None
        );
        // Front matter tags and aliases, in their three spellings.
        let inline = "---\ntags: [projet, \"#idée\", projet]\naliases: Inkuno app, 'Inkuno'\ntagsx: [non]\n---\n#corps #projet\n";
        assert_eq!(index(inline).0, ["projet", "idée", "corps"]);
        assert_eq!(aliases(inline), ["Inkuno app", "Inkuno"]);
        let dashes = "---\naliases:\n  - \"Un nom\"\n  - Autre\ntags:\n- a\n---\n";
        assert_eq!(
            (aliases(dashes), index(dashes).0),
            (
                vec!["Un nom".to_string(), "Autre".to_string()],
                vec!["a".to_string()]
            )
        );
        assert!(
            aliases("aliases: [hors bloc]\n").is_empty()
                && aliases("---\naliases:\n---\n").is_empty()
        );
    }

    #[test]
    fn lists_headings() {
        let text = "# Un\ntexte #pas\n\n### Trois ##\n```\n# code\n```\n| # | t |\n#serré\n## Deux\n```\n# après un bloc jamais fermé\n";
        let third = text.find("###").unwrap();
        assert_eq!(
            headings(text),
            [
                (1, "Un".to_string(), 0),
                (3, "Trois ##".to_string(), third),
                (2, "Deux".to_string(), text.find("## Deux").unwrap()),
                (
                    1,
                    "après un bloc jamais fermé".to_string(),
                    text.rfind("# ").unwrap()
                )
            ]
        );
        assert!(headings("```\n# a\n```\n```\n# b\n```").is_empty());
    }

    #[test]
    fn finds_passages() {
        let text = "Été, été. L'ÉTÉ d'**été**\nétés";
        assert_eq!(find(text, "été", false, false).len(), 5);
        assert_eq!(find(text, "été", true, false).len(), 3);
        assert_eq!(find(text, "été", false, true).len(), 4);
        let bold = find(text, "**été**", true, true);
        assert_eq!(
            (bold.len(), bold[0].clone()),
            (1, text.find("**").unwrap()..text.find('\n').unwrap())
        );
        assert_eq!(find("aaaa", "aa", true, false), [0..2, 2..4]);
        assert!(find(text, "", false, false).is_empty() && find("", "a", false, false).is_empty());
        // A letter that grows when lowercased ("İ": two characters) shifts nothing.
        let found = find("İstanbul", "stan", false, false);
        assert_eq!(
            (found.len(), found[0].clone()),
            (1, "İ".len().."İstan".len())
        );
    }

    #[test]
    fn fills_a_template() {
        let at = |t: &str| fill(t, "Plan", "2026-10-13", "09:05");
        assert_eq!(
            at("# {{title}}\n{{date}} {{time}}\n"),
            ("# Plan\n2026-10-13 09:05\n".to_string(), 24)
        );
        // The cursor: at the first mark, which disappears; without a mark, at the end.
        assert_eq!(at("a {{cursor}}b {{cursor}}c"), ("a b c".to_string(), 2));
        assert_eq!(at("fin"), ("fin".to_string(), 3));
        // Case and spaces do not count; an unknown word, or a brace never closed, stays.
        assert_eq!(
            at("{{ Title }}|{{DATE}}|{{ time }}").0,
            "Plan|2026-10-13|09:05"
        );
        assert_eq!(at("{{inconnu}} et {{title").0, "{{inconnu}} et {{title");
        assert_eq!(at("{{}} {{ }}").0, "{{}} {{ }}");
        // What is inserted is not reread, and Unicode goes through: title with braces, accents, emojis.
        assert_eq!(
            fill("{{title}}", "{{date}} é😀", "d", "t"),
            ("{{date}} é😀".to_string(), "{{date}} é😀".len())
        );
        assert_eq!(
            fill("é {{cursor}}😀 {{title}}", "日本", "", ""),
            ("é 😀 日本".to_string(), "é ".len())
        );
        // Empty, and many braces: `{{{title}}}` leaves one brace on each side.
        assert_eq!(at(""), (String::new(), 0));
        assert_eq!(at("{{{title}}}").0, "{{{title}}}");
        assert_eq!(at("{{title}}{{title}}").0, "PlanPlan");
    }

    #[test]
    fn makes_a_template_of_a_note() {
        assert_eq!(
            templatize("# Réunion\n\nOrdre du jour\n"),
            "# {{title}}\n\nOrdre du jour\n"
        );
        // No title: one is added; the front matter stays at the top; a `#` in a code block is not a heading.
        assert_eq!(templatize("texte"), "# {{title}}\n\ntexte");
        assert_eq!(
            templatize("---\ntags: [a]\n---\n# Nom\nsuite"),
            "---\ntags: [a]\n---\n# {{title}}\nsuite"
        );
        assert_eq!(
            templatize("---\ntags: [a]\n---\ntexte"),
            "---\ntags: [a]\n---\n# {{title}}\n\ntexte"
        );
        assert_eq!(
            templatize("```\n# code\n```\n"),
            "# {{title}}\n\n```\n# code\n```\n"
        );
        assert_eq!(templatize(""), "# {{title}}\n\n");
        // A `##` is not the title; without a final line break, the title is still replaced.
        assert_eq!(templatize("## Deux\n# Un"), "## Deux\n# {{title}}");
        // Filled afterwards, it gives back a note titled with the chosen name.
        assert_eq!(
            fill(&templatize("# Réunion\nx"), "Lundi", "", "").0,
            "# Lundi\nx"
        );
    }

    #[test]
    fn restyles_lines_into_lists() {
        let to = |block: &str, style| restyle(block, style).0;
        assert_eq!(to("a\nb", ListStyle::Bullet), "- a\n- b");
        // Indents kept, numbering per level.
        assert_eq!(
            to("- a\n  - b\n  - c\n- d", ListStyle::Ordered),
            "1. a\n  1. b\n  2. c\n2. d"
        );
        assert_eq!(to("1. a\n   2. b", ListStyle::Bullet), "- a\n   - b");
        // A checked box stays checked from one task to the other, not from one list to the other.
        assert_eq!(to("- [x] a\n- [ ] b", ListStyle::Ordered), "1. a\n2. b");
        assert_eq!(to("- a\n- [x] b", ListStyle::Task), "- [ ] a\n- [x] b");
        // A mixed selection takes the requested style; already in that style, it becomes text again.
        assert_eq!(
            to("- a\n1. b\ntexte", ListStyle::Bullet),
            "- a\n- b\n- texte"
        );
        assert_eq!(to("- a\n- b", ListStyle::Bullet), "a\nb");
        assert_eq!(to("- [x] a\n- [ ] b", ListStyle::Task), "a\nb");
        assert_eq!(to("  - a\n  - b", ListStyle::Text), "a\nb");
        // Headings, tables, quotes, code and empty lines stay as they are.
        let block = "# T\n\n```\ncode\n```\n| a |\n> q\ntexte\n\nsuite";
        assert_eq!(
            to(block, ListStyle::Bullet),
            "# T\n\n```\ncode\n```\n| a |\n> q\n- texte\n\n- suite"
        );
        assert_eq!(
            to(block, ListStyle::Ordered),
            "# T\n\n```\ncode\n```\n| a |\n> q\n1. texte\n\n2. suite"
        );
        assert_eq!(
            to("# T\n```\n- a\n```", ListStyle::Ordered),
            "# T\n```\n- a\n```"
        );
        // Four levels, and tabs for indent: one counter per level, which restarts when going back up.
        assert_eq!(
            to(
                "- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t\t- e\n- f",
                ListStyle::Ordered
            ),
            "1. a\n\t1. b\n\t\t1. c\n\t\t\t1. d\n\t\t2. e\n2. f"
        );
        assert_eq!(
            to(
                "1. a\n    1. b\n        1. c\n            1. d",
                ListStyle::Task
            ),
            "- [ ] a\n    - [ ] b\n        - [ ] c\n            - [ ] d"
        );
        // A single line, empty or made of spaces; a one-character text.
        assert_eq!(to("", ListStyle::Bullet), "");
        assert_eq!(to("   ", ListStyle::Bullet), "   ");
        assert_eq!(to("é", ListStyle::Ordered), "1. é");
        // A round trip gives back the original list.
        let flat = "- a\n- b\n- c";
        assert_eq!(to(&to(flat, ListStyle::Ordered), ListStyle::Bullet), flat);
        assert_eq!(to(&to(flat, ListStyle::Task), ListStyle::Bullet), flat);
        // Start of the content before and after, to restore the cursor.
        assert_eq!(
            restyle("  - ab\n\ntexte", ListStyle::Ordered).1,
            vec![(4, 5), (0, 0), (0, 3)]
        );
    }

    #[test]
    fn renumbers_around_cursor() {
        let (t, c) = renumber("1. a\n1. b\n    - x\n5. c\n\n7. z", 9).unwrap();
        assert_eq!(t, "1. a\n2. b\n    - x\n3. c\n\n7. z");
        assert_eq!(c, 9);
        let (t, c) = renumber("9. a\n9. b", 9).unwrap();
        assert_eq!((t.as_str(), c), ("9. a\n10. b", 10));
        assert_eq!(renumber("1. a\n2. b", 0), None);
        assert_eq!(renumber("texte", 0), None);
    }
    #[test]
    fn reads_and_writes_tables() {
        assert_eq!(classify("| a | b |", false), (Kind::Table, 0));
        assert_eq!(callout("> [!NOTE] titre"), Some(2..9));
        assert_eq!(callout("> note"), None);
        // An escaped `|` or one inside a link does not separate; the final `|` is optional.
        let line = r"| a \| b | [[n|alias]] |  | fin";
        let found: Vec<&str> = cells(line).into_iter().map(|r| &line[r]).collect();
        assert_eq!(found, [r"a \| b", "[[n|alias]]", "", "fin"]);
        assert_eq!(cells("|   |")[0], 2..2);

        // Aligned columns, dashes added under the header, rows completed.
        let (rows, added) = table("| Nom | Âge |\n| Élodie |");
        assert!(added);
        assert_eq!(
            format_table(&rows, ""),
            "| Nom    | Âge |\n| ------ | --- |\n| Élodie |     |"
        );
        // The requested alignment is kept; an already formatted table does not move.
        let text = "  | a   | b   |\n  | :-- | --: |\n  | 1   | 2   |";
        let (rows, added) = table(text);
        assert!(!added);
        assert_eq!(format_table(&rows, "  "), text);
        assert_eq!(
            format_table(&new_table(2, 2), ""),
            "|     |     |\n| --- | --- |\n|     |     |"
        );
    }
    /// Several hundred random tables (fixed seed): varied
    /// cells (accents, ideographs, emojis, `\|`, aliased links, code, empty or
    /// very long), irregular rows. The written table reads back identically,
    /// keeps the same number of cells everywhere, and no longer moves once formatted.
    #[test]
    fn tables_survive_random_content() {
        const PIECES: &[&str] = &[
            "a",
            "é",
            "Élodie",
            "日本語",
            "😀",
            "x y",
            r"\|",
            "[[note|alias]]",
            "`code`",
            "**gras**",
            "12,5",
            "-",
            ":",
            "http://a.b/c?d=e",
            "",
            "",
            "très long texte de cellule qui ne tient sur aucune page raisonnable ",
        ];
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for case in 0..600 {
            let cols = 1 + next(6);
            let rows = 1 + next(7);
            let cell = |next: &mut dyn FnMut(usize) -> usize| {
                let n = next(4);
                (0..n)
                    .map(|_| PIECES[next(PIECES.len())])
                    .collect::<Vec<_>>()
                    .join(if next(2) == 0 { "" } else { " " })
            };
            // Irregular rows, without a final `|` one time in four.
            let lines: Vec<String> = (0..rows)
                .map(|_| {
                    let n = 1 + next(cols);
                    let body = (0..n)
                        .map(|_| format!(" {} ", cell(&mut next).trim()))
                        .collect::<Vec<_>>()
                        .join("|");
                    format!("|{body}{}", if next(4) == 0 { "" } else { "|" })
                })
                .collect();
            let (grid, _) = table(&lines.join("\n"));
            let width = grid[0].len();
            assert!(
                grid.iter().all(|row| row.len() == width),
                "case {case}: {grid:?}"
            );
            let text = format_table(&grid, "");
            // Same number of cells on each row, whatever the content.
            for line in text.lines() {
                assert_eq!(cells(line).len(), width, "case {case}: {line}");
            }
            // Read back, the written table gives the same cells, and the same text.
            let (again, added) = table(&text);
            assert!(!added, "case {case}");
            // The dash line reads back at its written width; the rest identically.
            let data = |g: &[Vec<String>]| {
                g.iter()
                    .enumerate()
                    .filter(|(i, _)| *i != 1)
                    .map(|(_, r)| r.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(data(&again), data(&grid), "case {case}");
            assert_eq!(format_table(&again, ""), text, "case {case}");
            // Pasted from another table, it stays a grid of the same shape.
            let pasted = paste_grid(&text).unwrap();
            assert_eq!(pasted.len(), grid.len() - 1, "case {case}");
            assert!(pasted.iter().all(|row| row.len() == width), "case {case}");
        }
    }

    /// A test table written as Markdown, read back as a grid.
    fn grid(text: &str) -> Vec<Vec<String>> {
        table(text).0
    }

    #[test]
    fn edits_a_table_by_rows_and_columns() {
        let t = grid("| Nom | Âge |\n| :-- | --: |\n| Léa | 31 |\n| Max | 7 |");
        let flat = |g: &[Vec<String>]| g.iter().map(|r| r.join("|")).collect::<Vec<_>>().join("/");
        assert_eq!(visible_rows(&t), 3);
        // Insert: never before the header, never past the end.
        assert_eq!(flat(&insert_row(&t, 0)), "Nom|Âge/:--|--:/|/Léa|31/Max|7");
        assert_eq!(flat(&insert_row(&t, 2)), "Nom|Âge/:--|--:/Léa|31/|/Max|7");
        assert_eq!(flat(&insert_row(&t, 99)), "Nom|Âge/:--|--:/Léa|31/Max|7/|");
        assert_eq!(
            flat(&insert_col(&t, 1)),
            "Nom||Âge/:--|---|--:/Léa||31/Max||7"
        );
        assert_eq!(
            flat(&insert_col(&t, 9)),
            "Nom|Âge|/:--|--:|---/Léa|31|/Max|7|"
        );
        // Delete: the header goes with its row, the next one becomes it; nothing left: the table goes.
        assert_eq!(
            flat(&delete_rows(&t, 2..3).unwrap()),
            "Nom|Âge/:--|--:/Léa|31"
        );
        assert_eq!(
            flat(&delete_rows(&t, 0..1).unwrap()),
            "Léa|31/:--|--:/Max|7"
        );
        assert_eq!(flat(&delete_rows(&t, 1..3).unwrap()), "Nom|Âge/:--|--:");
        assert_eq!(delete_rows(&t, 0..3), None);
        assert_eq!(flat(&delete_cols(&t, 0..1).unwrap()), "Âge/--:/31/7");
        assert_eq!(delete_cols(&t, 0..2), None);
        // Move: alignment follows its column, the header goes to the row that takes its place.
        assert_eq!(flat(&move_col(&t, 0, 1)), "Âge|Nom/--:|:--/31|Léa/7|Max");
        assert_eq!(flat(&move_row(&t, 1, 2)), "Nom|Âge/:--|--:/Max|7/Léa|31");
        assert_eq!(flat(&move_row(&t, 2, 0)), "Max|7/:--|--:/Nom|Âge/Léa|31");
        // Duplicate.
        assert_eq!(
            flat(&duplicate_row(&t, 1)),
            "Nom|Âge/:--|--:/Léa|31/Léa|31/Max|7"
        );
        assert_eq!(
            flat(&duplicate_row(&t, 0)),
            "Nom|Âge/:--|--:/Nom|Âge/Léa|31/Max|7"
        );
        assert_eq!(
            flat(&duplicate_col(&t, 1)),
            "Nom|Âge|Âge/:--|--:|--:/Léa|31|31/Max|7|7"
        );
        // Sort: the header stays, the sort is natural, empty cells stay at the end in both directions.
        let n = grid("| n |\n| - |\n| 10 |\n| |\n| 9 |\n| 2 |");
        assert_eq!(flat(&sort_rows(&n, 0, true)), "n/-/2/9/10/");
        assert_eq!(flat(&sort_rows(&n, 0, false)), "n/-/10/9/2/");
        // Transpose: the first row becomes the header.
        assert_eq!(flat(&transpose(&t)), "Nom|Léa|Max/---|---|---/Âge|31|7");
        // A single header, two body rows: everything stays a valid grid.
        for g in [
            insert_row(&t, 1),
            insert_col(&t, 0),
            move_col(&t, 1, 0),
            transpose(&t),
        ] {
            assert!(
                g.len() >= 2 && is_dashes(&g[1]) && g.iter().all(|r| r.len() == g[0].len()),
                "{g:?}"
            );
        }
    }

    #[test]
    fn table_edits_keep_a_valid_grid() {
        let mut seed = 0x9E3779B97F4A7C15u64;
        let mut next = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for case in 0..400 {
            let (cols, body) = (1 + next(5), next(6));
            let mut g = new_table(cols, 1 + body);
            for row in g
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| *i != 1)
                .map(|(_, r)| r)
            {
                row.iter_mut()
                    .for_each(|c| *c = ["", "a", "b c", "10", "9"][next(5)].to_string());
            }
            // A random sequence of gestures: the grid stays rectangular, with its dashes, or disappears.
            for step in 0..12 {
                let (r, c) = (next(visible_rows(&g) + 1), next(g[0].len() + 1));
                let done = match next(11) {
                    0 => Some(insert_row(&g, r)),
                    1 => Some(insert_col(&g, c)),
                    2 => delete_rows(&g, r..r + 1 + next(2)),
                    3 => delete_cols(&g, c..c + 1 + next(2)),
                    4 => Some(move_row(&g, r, next(visible_rows(&g) + 1))),
                    5 => Some(move_col(&g, c, next(g[0].len() + 1))),
                    6 => Some(duplicate_row(&g, r)),
                    7 => Some(duplicate_col(&g, c)),
                    8 => Some(sort_rows(&g, c, next(2) == 0)),
                    9 => Some(transpose(&g)),
                    _ => Some(g.clone()),
                };
                let Some(next_grid) = done else { break };
                g = next_grid;
                assert!(
                    g.len() >= 2
                        && is_dashes(&g[1])
                        && g.iter()
                            .all(|row| row.len() == g[0].len() && !row.is_empty()),
                    "case {case} geste {step}: {g:?}"
                );
                // Written then read back, it does not change shape.
                let again = table(&format_table(&g, "")).0;
                assert_eq!(
                    (again.len(), again[0].len()),
                    (g.len(), g[0].len()),
                    "case {case} geste {step}"
                );
            }
        }
    }

    #[test]
    fn pasted_text_stays_in_its_cell() {
        assert_eq!(cell_text("a|b"), r"a\|b");
        assert_eq!(cell_text(r"a\|b"), r"a\|b");
        assert_eq!(cell_text("une\r\n\r\n  deux  \n"), "une deux");
        assert_eq!(cell_text("\tx\t"), "x");
        assert_eq!(cell_text("a\tb"), "a b");
        assert_eq!(paste_grid("texte\nsur deux lignes"), None);
        assert_eq!(paste_grid("a|b"), None);
        assert_eq!(
            paste_grid("a\tb\n\nc\t\n"),
            Some(vec![
                vec!["a".into(), "b".into()],
                vec!["c".into(), String::new()]
            ])
        );
        assert_eq!(
            paste_grid("1\t2\r\n3\t4"),
            Some(vec![
                vec!["1".into(), "2".into()],
                vec!["3".into(), "4".into()]
            ])
        );
        // The dashes of a Markdown table are not data.
        assert_eq!(
            paste_grid("| a | b |\n| :-- | --: |\n| c | d |")
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            paste_grid("| a | b |").unwrap(),
            vec![vec!["a".to_string(), "b".to_string()]]
        );
        assert_eq!(
            paste_grid("a\t\"x|y\""),
            Some(vec![vec!["a".into(), "\"x\\|y\"".into()]])
        );
    }

    #[test]
    fn copied_cells_are_a_markdown_table_that_pastes_back() {
        let g = |rows: &[&[&str]]| {
            rows.iter()
                .map(|r| r.iter().map(|c| c.to_string()).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        assert_eq!(grid_markdown(&[]), "");
        assert_eq!(grid_markdown(&g(&[&["a"]])), "| a   |\n| --- |");
        assert_eq!(
            grid_markdown(&g(&[&["Nom", "Âge"], &["Léa", "31"]])),
            "| Nom | Âge |\n| --- | --- |\n| Léa | 31  |"
        );
        let cases: Vec<Vec<Vec<String>>> = vec![
            g(&[&["a"], &["b"]]),
            g(&[&["", ""], &["", "x"]]),
            g(&[
                &["a|b", "c\\d"],
                &["l1\nl2", " pad "],
                &["😀", "日本語"],
                &["é", "[[x|y]]"],
            ]),
            g(&[&["h1", "h2"]]),
            vec![
                (0..30).map(|i| format!("c{i}")).collect(),
                (0..30).map(|i| i.to_string()).collect(),
            ],
            std::iter::once(vec!["k".to_string(), "v".to_string()])
                .chain((0..1000).map(|i| vec![format!("n{i}"), i.to_string()]))
                .collect(),
        ];
        for (n, cells) in cases.iter().enumerate() {
            let text = grid_markdown(cells);
            // Every line is a table line, in one piece, however the cells look.
            assert!(
                text.lines().all(|l| l.starts_with('|') && l.ends_with('|')),
                "case {n}: {text}"
            );
            let back = paste_grid(&text).unwrap();
            assert_eq!(back.len(), cells.len(), "case {n}");
            let unescaped = |c: &str| c.replace("\\|", "|");
            for (row, want) in back.iter().zip(cells) {
                let want: Vec<String> = want.iter().map(|c| cell_text(c)).collect();
                assert_eq!(
                    row.iter().map(|c| unescaped(c)).collect::<Vec<_>>(),
                    want.iter().map(|c| unescaped(c)).collect::<Vec<_>>(),
                    "case {n}"
                );
            }
            // Outside a table, it is a table again.
            if cells.len() > 1 {
                assert!(paste_table(&text).is_some(), "case {n}");
            }
        }
    }

    #[test]
    fn pastes_tables_from_anywhere() {
        let md = "| a | b |\n|:--|--:|\n| longue | 2 |";
        assert_eq!(
            paste_table(md).unwrap(),
            "| a      | b   |\n| :----- | --: |\n| longue | 2   |"
        );
        // Cells from a web page or spreadsheet: the first row is the header.
        assert_eq!(
            paste_table("Nom\tÂge\nLéa\t31").unwrap(),
            "| Nom | Âge |\n| --- | --- |\n| Léa | 31  |"
        );
        // No columns, unequal columns, a single line or indented code: text.
        assert_eq!(paste_table("a\nb"), None);
        assert_eq!(paste_table("a\tb\nc"), None);
        assert_eq!(paste_table("a\tb"), None);
        assert_eq!(paste_table("| a | b |"), None);
        assert_eq!(paste_table("\ta\n\tb"), None);
    }

    #[test]
    fn aligns_by_display_width_and_stays_compact_when_wide() {
        // An ideograph and an emoji take two columns.
        let (rows, _) = table("| a | b |\n| 日本 | 😀 |");
        assert_eq!(
            format_table(&rows, ""),
            "| a    | b   |\n| ---- | --- |\n| 日本 | 😀  |"
        );
        // Too wide to stay aligned: a single space around each cell.
        let long = "x".repeat(120);
        let (rows, _) = table(&format!("| a | b |\n| {long} | c |"));
        assert_eq!(
            format_table(&rows, ""),
            format!("| a | b |\n| --- | --- |\n| {long} | c |")
        );
        // Rewritten, it no longer moves.
        let once = format_table(&rows, "");
        assert_eq!(format_table(&table(&once).0, ""), once);
        let (rows, _) = table(&format!("| a | b |\n|:-:|--:|\n| {long} | c |"));
        assert!(format_table(&rows, "").contains("| :-: | --: |"));
    }

    #[test]
    fn finds_checkboxes_anywhere() {
        fn found(line: &str) -> Vec<&str> {
            checkboxes(line, 0).into_iter().map(|r| &line[r]).collect()
        }
        assert_eq!(found("[ ] a [x] b [X]"), ["[ ]", "[x]", "[X]"]);
        assert_eq!(found("| [ ] | fait [x] | a |"), ["[ ]", "[x]"]);
        assert_eq!(found("|[ ]|"), ["[ ]"]);
        // No link, no stuck word, no code, no escape, no other content.
        assert!(found("[[ ]] [x](lien) a[ ] [ ]b `[ ]` \\[ ] [y] [  ]").is_empty());
        // The checkbox of a list task is the marker's, which is skipped.
        assert_eq!(checkboxes("- [ ] a [ ] b", 6).len(), 1);
        // A checked box is bold.
        let mut flags = vec![0u32; 7];
        inline("[x] [ ]", 0, &mut flags);
        assert!(flags[..3].iter().all(|f| f & (MARK | BOLD) == MARK | BOLD));
        assert!(flags[4..].iter().all(|f| f & MARK != 0 && f & BOLD == 0));
    }

    /// The shortcuts that avoid classifying each line say the same as `classify` and `is_fence`.
    #[test]
    fn shortcuts_agree_with_the_line_by_line_scan() {
        let lines = [
            "",
            "|",
            "| a |",
            "  | a |",
            "\t| a |",
            "- | x",
            "# | x",
            "|---|",
            "```",
            "  ```rust",
            "x ```",
            "``````",
            "$$",
            " $$ ",
            "a $$ b",
            "$$$$",
            "> | q",
            "~~~",
            "---",
            "|-",
            "1. | x",
        ];
        for text in [
            lines.join("\n"),
            lines.join("\n\n"),
            lines.iter().rev().cloned().collect::<Vec<_>>().join("\n"),
            "```\n```".to_string(),
        ] {
            let dollars = text.split('\n').filter(|l| l.trim() == "$$").count();
            assert_eq!(count_dollars(&text), dollars, "{text:?}");
        }
        for l in lines {
            assert_eq!(
                is_table_line(l),
                classify(l, false).0 == Kind::Table,
                "{l:?}"
            );
        }
    }

    fn backtick() -> Fence {
        Fence {
            ch: b'`',
            len: 3,
            quote: 0,
        }
    }

    #[test]
    fn fences_are_backticks_or_tildes_of_three_or_more() {
        let (f, info) = fence_of("~~~python").unwrap();
        assert_eq!(
            (f, info),
            (
                Fence {
                    ch: b'~',
                    len: 3,
                    quote: 0
                },
                "python"
            )
        );
        assert_eq!(
            fence_of("````").unwrap().0,
            Fence {
                ch: b'`',
                len: 4,
                quote: 0
            }
        );
        assert_eq!(fence_of("~~~ a`b").unwrap().1, "a`b");
        // A backtick fence's info string holds no backtick: that line is text.
        assert!(fence_of("``x`").is_none());
        assert!(fence_of("``").is_none());
        assert!(fence_of("~~").is_none());
        assert!(fence_of("x ```").is_none());
        // Up to three spaces of indent make a fence, and so does the indent of a list item.
        assert!(is_fence("   ```"));
        assert!(is_fence("  ~~~"));
        assert!(is_fence("    ```"));
    }

    #[test]
    fn a_block_closes_only_with_the_same_character_at_least_as_long() {
        // A tilde block holds backtick fences as text, and closes at its own tildes.
        let text = "~~~python\n```\nx\n~~~";
        assert_eq!(blocks(text).len(), 1);
        assert_eq!(
            blocks(text)[0].fence,
            Fence {
                ch: b'~',
                len: 3,
                quote: 0
            }
        );
        assert_eq!(
            classify_in(
                "```",
                Some(Fence {
                    ch: b'~',
                    len: 3,
                    quote: 0
                })
            )
            .0,
            Kind::Code
        );
        // A closer of another character does not close a backtick block.
        let text = "```\na\n~~~\nb\n```";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].fence, backtick());
        assert_eq!(open_at(&found, text.find("~~~").unwrap()), Some(backtick()));
        // A longer closer closes; a shorter one does not.
        let text = "````\na\n```\nb\n````";
        assert_eq!(blocks(text).len(), 1);
        assert_eq!(blocks(text)[0].end, text.len());
        let text = "```\na\n````\nb\n```";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].close, text.find("````").unwrap());
        // A closer with text after its run is not one.
        assert!(!closes("```python", backtick()));
        assert!(closes("   ```", backtick()));
    }

    #[test]
    fn a_lone_fence_opens_no_block_and_the_first_pair_wins() {
        assert!(blocks("```\nx").is_empty());
        assert!(blocks("~~~\nx\n```").is_empty());
        // A fence after a closed block with no partner opens nothing.
        let text = "```\na\n```\n~~~\nb";
        assert_eq!(blocks(text).len(), 1);
        // The set-aside line waits for its partner: the next pair keeps its block.
        let text = "```\n```\nx\n```";
        let set = text.find("```\nx").unwrap();
        let found = blocks_with(text, Some(0));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].open, set);
        assert_eq!(blocks(text)[0].open, 0);
    }

    #[test]
    fn strip_quote_removes_at_most_the_given_markers() {
        assert_eq!(strip_quote("> > x", 1), "> x");
        assert_eq!(strip_quote("> > x", 2), "x");
        assert_eq!(strip_quote("> > x", 3), "x");
        assert_eq!(strip_quote(">>> a", 1), ">> a");
        assert_eq!(strip_quote("> q", 0), "> q");
        // The gap spaces before a further marker are taken only when that marker is taken too.
        assert_eq!(strip_quote(">   > x", 1), "  > x");
    }

    #[test]
    fn a_quoted_block_ends_where_its_quote_ends() {
        // The first quoted fence is never closed: the blank line after its quote ends the quote, so it
        // cannot pair with the fences after the task; those two form the only block.
        let text = "> ```\n> unclosed\n\n- [ ] real task\n\n> ```js\n> x\n> ```";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].fence.quote, 1);
        assert_eq!(found[0].open, text.find("> ```js").unwrap());
        assert_eq!(found[0].close, text.rfind("> ```").unwrap());
        // A closer behind a line of a shallower quote does not close a deeper block: the inner quote ended.
        assert!(blocks("> > ```\n> y\n> > ```").is_empty());
    }

    #[test]
    fn code_blocks_hold_their_lines_between_fences() {
        let text = "a\n~~~rust\nlet x = 1;\n~~~\nb";
        assert_eq!(code_block(text, 12), Some(10..20));
        assert_eq!(&text[10..20], "let x = 1;");
        // The fences are not code, nor is the text outside the block.
        assert_eq!(code_block(text, 4), None);
        assert_eq!(code_block(text, 0), None);
    }

    #[test]
    fn indented_code_starts_after_a_blank_line_outside_lists() {
        // The first line of the note.
        assert!(starts_indented_code("    code", std::iter::empty()));
        // After a blank line, under a paragraph.
        assert!(starts_indented_code("    code", ["", "Intro"]));
        // A continuation of a list item, or a nested item, is not code.
        assert!(!starts_indented_code("    more", ["", "- item"]));
        assert!(!starts_indented_code(
            "    - sub",
            ["", "  more", "1. item"]
        ));
        // Less than four columns, or blank: not code.
        assert!(!starts_indented_code("  code", ["", "Intro"]));
        assert!(!starts_indented_code("    ", ["", "Intro"]));
        // A list that an unindented line ended is a list no more.
        assert!(starts_indented_code("    code", ["", "Intro", "- item"]));
    }

    #[test]
    fn a_passage_starts_after_the_block_marker() {
        use super::comments;
        // The passage is the words, not the bullet, heading or quote mark in front of them.
        for (line, passage) in [
            ("- un mot<!-- comment: x -->", "un mot"),
            ("## Tasks<!-- comment: x -->", "Tasks"),
            ("> citation<!-- comment: x -->", "citation"),
            ("- [ ] Settings page<!-- comment: x -->", "Settings page"),
            ("  1. item<!-- comment: x -->", "item"),
        ] {
            let found = comments(line);
            let (_, noted, _) = &found[0];
            assert_eq!(&line[noted.clone()], passage, "{line}");
        }
        // Nothing before the marker: the comment is on its own.
        let found = comments("- <!-- comment: x -->");
        assert!(found[0].1.is_empty());
    }

    #[test]
    fn a_comment_marker_in_inline_code_is_text() {
        use super::comments;
        assert!(comments("Write `a<!-- comment: b -->` to comment.").is_empty());
        let found = comments("`code` a<!-- comment: b --> here");
        assert_eq!(found.len(), 1);
        assert_eq!(
            &"`code` a<!-- comment: b --> here"[found[0].1.clone()],
            "`code` a"
        );
    }
}
