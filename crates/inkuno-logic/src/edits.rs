//! The edits a command makes to a note's text: a style put on the selection or taken off it
//! (Bold, Italic…), a line turned into a heading, a list item or a quote, a task's box flipped,
//! lines duplicated or deleted, a block inserted, and the changed part between two texts. Pure:
//! byte offsets in, replacements out. The desktop editor applies them with its pending-changes
//! guard and its undo; the iPhone app gets them through `inkuno-ffi`.

use crate::block::{self, Turn};
use crate::markdown::{self as md, Kind};
use std::ops::Range;

/// A replacement: the byte range of the text it replaces, and what goes there.
pub type Splice = (Range<usize>, String);

/// The range (without its line break) of the line that holds byte `at`.
pub fn line_range(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// Whether the line starting at byte `line_start` is inside a code block.
fn in_code(text: &str, line_start: usize) -> bool {
    md::open_at(&md::blocks(text), line_start).is_some()
}

/// `a..b` of `text` without its edge whitespace; `None` if nothing is left.
pub fn trimmed(text: &str, a: usize, b: usize) -> Option<Range<usize>> {
    let part = text.get(a..b)?;
    let lead = part.len() - part.trim_start().len();
    let kept = part.trim().len();
    (kept > 0).then_some(a + lead..a + lead + kept)
}

/// Byte `t`, moved off the `|` of an escaped `\|` (after it when `forward`, else before it):
/// a cell's edge never splits an escape.
pub fn off_escape(text: &str, t: usize, forward: bool) -> usize {
    let b = text.as_bytes();
    let backslashes = b[..t].iter().rev().take_while(|&&x| x == b'\\').count();
    if t < b.len() && b[t] == b'|' && backslashes % 2 == 1 {
        if forward { t + 1 } else { t - 1 }
    } else {
        t
    }
}

/// The line `line` (a range of `text`) is a table line: it starts with `|`, outside a code block.
pub fn is_table_line(text: &str, line: &Range<usize>) -> bool {
    text[line.clone()].trim_start().starts_with('|') && !in_code(text, line.start)
}

/// The line before `line`, or after it when `down`.
fn next_line(text: &str, line: &Range<usize>, down: bool) -> Option<Range<usize>> {
    if down {
        (line.end < text.len()).then(|| line_range(text, line.end + 1))
    } else {
        (line.start > 0).then(|| line_range(text, line.start - 1))
    }
}

/// The line is a table's dash line: the second one, when it has only dashes.
pub fn is_dash_row(text: &str, line: &Range<usize>) -> bool {
    let first = next_line(text, line, false).filter(|l| is_table_line(text, l));
    let none_before = first
        .as_ref()
        .is_some_and(|f| next_line(text, f, false).is_none_or(|l| !is_table_line(text, &l)));
    let row = &text[line.clone()];
    none_before
        && md::is_dashes(
            &md::cells(row)
                .into_iter()
                .map(|r| row[r].to_string())
                .collect::<Vec<_>>(),
        )
}

/// The cells (text bytes) of the table line `line` that `sel` covers, cut to it.
pub fn line_cells(text: &str, line: &Range<usize>, sel: &Range<usize>) -> Vec<Range<usize>> {
    md::cells(&text[line.clone()])
        .into_iter()
        .filter_map(|cell| {
            let (from, to) = (
                (line.start + cell.start).max(sel.start),
                (line.start + cell.end).min(sel.end),
            );
            (from < to).then(|| off_escape(text, from, false)..off_escape(text, to, true))
        })
        .collect()
}

/// The spans `mark` wraps for the selection `sel`: the text of each line of it, without edge
/// whitespace and marker, without code blocks; the text of each cell on a table line that the
/// selection covers (a `|` is never inside a span); the lone cursor, outside a code block, is one,
/// empty.
pub fn mark_parts(text: &str, sel: Range<usize>) -> Vec<Range<usize>> {
    let first = line_range(text, sel.start);
    let mut parts = Vec::new();
    if sel.is_empty() {
        if !in_code(text, first.start) {
            parts.push(sel);
        }
        return parts;
    }
    let fenced = md::blocks(text);
    let mut at = first.start;
    while at <= sel.end {
        let lr = line_range(text, at);
        let line = &text[lr.clone()];
        let prose = md::open_at(&fenced, lr.start).is_none() && !md::is_fence(line);
        if prose && is_table_line(text, &lr) {
            if !is_dash_row(text, &lr) {
                parts.extend(
                    line_cells(text, &lr, &sel)
                        .into_iter()
                        .filter_map(|c| trimmed(text, c.start, c.end)),
                );
            }
        } else if prose {
            let (a, b) = (
                sel.start.max(lr.start + md::classify(line, false).1),
                sel.end.min(lr.end),
            );
            parts.extend(trimmed(text, a, b));
        }
        at = lr.end + 1;
    }
    parts
}

/// The signs of style `flag` around `part` (text bytes), if it is wholly inside a span of that
/// style (see `md::unmark`).
pub fn cut(text: &str, part: &Range<usize>, flag: u32) -> Option<(Range<usize>, Range<usize>)> {
    let lr = line_range(text, part.start);
    let line = &text[lr.clone()];
    let flags = md::flags(line, md::classify(line, false).1);
    let (open, close) = md::unmark(
        line,
        &flags,
        part.start - lr.start..part.end - lr.start,
        flag,
    )?;
    Some((
        lr.start + open.start..lr.start + open.end,
        lr.start + close.start..lr.start + close.end,
    ))
}

/// The splices that put `open` and `close` around each part that has no signs (`cuts`, see
/// `cut`); with `replace`, the parts that have some get these instead. In the order they apply
/// (from the end of the text back), and the selection after them: from the first part to the
/// last, signs outside.
pub fn restyle(
    parts: &[Range<usize>],
    cuts: &[Option<(Range<usize>, Range<usize>)>],
    open: &str,
    close: &str,
    replace: bool,
) -> (Vec<Splice>, Range<usize>) {
    let mut splices: Vec<Splice> = Vec::new();
    for (part, cut) in parts.iter().zip(cuts).rev() {
        match cut {
            Some((o, c)) if replace => {
                splices.push((c.clone(), close.to_string()));
                splices.push((o.clone(), open.to_string()));
            }
            Some(_) => {}
            None => {
                splices.push((part.end..part.end, close.to_string()));
                splices.push((part.start..part.start, open.to_string()));
            }
        }
    }
    // Where the first and the last text land: each part moves by what the signs before it added.
    let (mut shift, mut moved) = (0isize, Vec::new());
    for cut in cuts {
        let (o, c) = match cut {
            Some((o, c)) if replace => (
                open.len() as isize - o.len() as isize,
                close.len() as isize - c.len() as isize,
            ),
            Some(_) => (0, 0),
            None => (open.len() as isize, close.len() as isize),
        };
        moved.push(shift + o);
        shift += o + c;
    }
    let at = |i: usize, p: usize| (p as isize + moved[i]) as usize;
    let last = parts.len() - 1;
    (splices, at(0, parts[0].start)..at(last, parts[last].end))
}

/// What `mark` does: the splices, in the order they apply, and the selection after them. `sel`
/// is `None` when the signs were taken off: the selection follows the splices (`follow`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marked {
    pub splices: Vec<Splice>,
    pub sel: Option<Range<usize>>,
}

/// Puts style `flag` on `parts` (see `mark_parts`), or takes it off when everything they hold
/// already has it (see `md::unmark`). A lone cursor gets both signs and sits between them. Each
/// part gets its own signs, only where it lacks them: a style does not run from one line to the
/// next, nor across a `|`. `None` when there is nothing to style.
pub fn mark(text: &str, parts: &[Range<usize>], flag: u32) -> Option<Marked> {
    let &(open, close) = md::delimiters(flag).first()?;
    if parts.is_empty() {
        return None;
    }
    let cuts: Vec<_> = parts.iter().map(|part| cut(text, part, flag)).collect();
    // Everything already has it: the signs go, closing ones first so the bytes stay right.
    if cuts.iter().all(Option::is_some) {
        let splices = cuts
            .iter()
            .flatten()
            .rev()
            .flat_map(|(o, c)| [(c.clone(), String::new()), (o.clone(), String::new())])
            .collect();
        return Some(Marked { splices, sel: None });
    }
    let (splices, sel) = restyle(parts, &cuts, open, close, false);
    Some(Marked {
        splices,
        sel: Some(sel),
    })
}

/// `text` with `splices` applied in order.
pub fn apply(text: &str, splices: &[Splice]) -> String {
    let mut out = text.to_string();
    for (range, with) in splices {
        out.replace_range(range.clone(), with);
    }
    out
}

/// Where byte `p` lands once `splices` are applied in order: before a splice it stays, after it
/// it moves by the change, inside it it goes to the end of the new text.
pub fn follow(splices: &[Splice], mut p: usize) -> usize {
    for (range, with) in splices {
        p = if p <= range.start {
            p
        } else if p >= range.end {
            p + with.len() - range.len()
        } else {
            range.start + with.len()
        };
    }
    p
}

/// The splice that checks the `[ ]` box starting at byte `at`, or unchecks it.
pub fn flip_box(text: &str, at: usize) -> Splice {
    let done = text.as_bytes()[at + 1] != b' ';
    (at + 1..at + 2, if done { " " } else { "x" }.to_string())
}

/// The splice that flips the box of the task line holding byte `at` (see `md::task_box`, a
/// bullet or an ordered task). `None` for another line, or one in a code block.
pub fn flip_task(text: &str, at: usize) -> Option<Splice> {
    let lr = line_range(text, at);
    if in_code(text, lr.start) {
        return None;
    }
    let (box_at, _) = md::task_box(&text[lr.clone()])?;
    Some(flip_box(text, lr.start + box_at))
}

/// `flip_box` as a tick on `today` does it: when the box at `at` is that of an open repeating task
/// (`every Friday`), its due date moves to the next day and the box stays open (`tasks::roll`).
pub fn flip_box_on(text: &str, at: usize, today: md::Date) -> Splice {
    let lr = line_range(text, at);
    let line = &text[lr.clone()];
    let own_box = md::task_box(line).is_some_and(|(box_at, _)| lr.start + box_at == at);
    match own_box.then(|| crate::tasks::roll(line, today)).flatten() {
        Some((range, with)) => (lr.start + range.start..lr.start + range.end, with),
        None => flip_box(text, at),
    }
}

/// `flip_task` as a tick on `today` does it (see `flip_box_on`).
pub fn flip_task_on(text: &str, at: usize, today: md::Date) -> Option<Splice> {
    let lr = line_range(text, at);
    if in_code(text, lr.start) {
        return None;
    }
    let (box_at, _) = md::task_box(&text[lr.clone()])?;
    Some(flip_box_on(text, lr.start + box_at, today))
}

/// Where the content of a line starts: after its heading, list or quote marker (and, for an
/// ordered task, its box), else after its indent.
fn content_start(line: &str) -> usize {
    match md::classify(line, false).0 {
        Kind::Heading(_) | Kind::Quote | Kind::Bullet | Kind::Ordered | Kind::Task(_) => {
            md::item_prefix(line).min(line.len())
        }
        _ => md::indent_len(line),
    }
}

/// What a blank line becomes in the form `turn`: the bare marker, the caret after it.
fn blank_turned(turn: Turn) -> String {
    match turn {
        Turn::Text => String::new(),
        Turn::Heading(n) => format!("{} ", "#".repeat(n as usize)),
        Turn::Bullet => "- ".into(),
        Turn::Ordered => "1. ".into(),
        Turn::Task => "- [ ] ".into(),
        Turn::Quote => "> ".into(),
        Turn::Code => "```\n\n```".into(),
    }
}

/// A line turned into another form: its range in the old text, its new text, and where the
/// selection lands (bytes of the new text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineTurn {
    pub range: Range<usize>,
    pub text: String,
    pub sel: Range<usize>,
}

/// The line holding byte `sel.start` turned into `turn` (see `block::turned`); a blank line gets
/// the bare marker. The selection keeps its place in the line's content; a position in the old
/// marker goes to the start of the new content. `None` in a code block or on a fence.
pub fn turn_line(text: &str, sel: Range<usize>, turn: Turn) -> Option<LineTurn> {
    let lr = line_range(text, sel.start);
    let line = &text[lr.clone()];
    if in_code(text, lr.start) || md::is_fence(line) {
        return None;
    }
    if line.trim().is_empty() {
        let new = blank_turned(turn);
        // A new code block holds the caret on its empty line.
        let caret = lr.start
            + if turn == Turn::Code {
                "```\n".len()
            } else {
                new.len()
            };
        return Some(LineTurn {
            range: lr,
            text: new,
            sel: caret..caret,
        });
    }
    let new = block::turned(line, turn);
    let (was, now) = (content_start(line), content_start(&new));
    let moved = |p: usize| {
        if p > lr.end {
            return (p as isize + new.len() as isize - line.len() as isize) as usize;
        }
        let col = p.saturating_sub(lr.start);
        lr.start
            + if col >= was {
                (now + col - was).min(new.len())
            } else {
                now
            }
    };
    let sel = moved(sel.start)..moved(sel.end);
    Some(LineTurn {
        range: lr,
        text: new,
        sel,
    })
}

/// Heading `level` on the line holding byte `sel.start`, or plain text again when it is already a
/// heading of that level (see `turn_line`).
pub fn toggle_heading(text: &str, sel: Range<usize>, level: u8) -> Option<LineTurn> {
    let line = &text[line_range(text, sel.start)];
    let turn = match md::classify(line, false).0 {
        Kind::Heading(n) if n == level => Turn::Text,
        _ => Turn::Heading(level),
    };
    turn_line(text, sel, turn)
}

/// The whole lines the selection `sel` touches, without the final line break. A selection
/// that ends at the start of a line does not take it; a cursor takes its own line.
pub fn selected_lines(text: &str, sel: Range<usize>) -> Range<usize> {
    let first = line_range(text, sel.start);
    let end = if sel.is_empty() {
        sel.start
    } else {
        // The last byte selected; a line break there ends the line before it.
        let mut end = sel.end - 1;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        end.max(sel.start)
    };
    let last = line_range(text, end);
    first.start..last.end.max(first.end)
}

/// A copy of the selected lines (see `selected_lines`) right after them, and the caret at the
/// start of the copy.
pub fn duplicate_lines(text: &str, sel: Range<usize>) -> (Splice, usize) {
    let lines = selected_lines(text, sel);
    let copy = format!("\n{}", &text[lines.clone()]);
    ((lines.end..lines.end, copy), lines.end + 1)
}

/// The selected lines (see `selected_lines`) taken out with their line break, or the one before
/// them for the last line of the note; the caret where they were.
pub fn delete_lines(text: &str, sel: Range<usize>) -> (Splice, usize) {
    let lines = selected_lines(text, sel);
    let cut = if lines.end < text.len() {
        lines.start..lines.end + 1
    } else if lines.start > 0 {
        lines.start - 1..lines.end
    } else {
        lines
    };
    let at = cut.start;
    ((cut, String::new()), at)
}

/// Block `markdown` inserted at the line holding byte `at`: into it when it is empty, else on a
/// new line after it. `caret` is the caret's place in `markdown`; returns the splice and the
/// caret in the new text.
pub fn insert_block(text: &str, at: usize, markdown: &str, caret: usize) -> (Splice, usize) {
    let lr = line_range(text, at);
    if lr.is_empty() {
        ((lr.start..lr.start, markdown.to_string()), lr.start + caret)
    } else {
        (
            (lr.end..lr.end, format!("\n{markdown}")),
            lr.end + 1 + caret,
        )
    }
}

/// The body of the code block holding line `line` (0-based, the fences included): its lines
/// between the fences, joined by line breaks. `None` when the line is in no closed block.
pub fn code_body(text: &str, line: usize) -> Option<String> {
    let start = text
        .split('\n')
        .take(line)
        .map(|l| l.len() + 1)
        .sum::<usize>();
    if start > text.len() {
        return None;
    }
    let block = md::blocks(text)
        .into_iter()
        .find(|b| b.open <= start && start <= b.close)?;
    let body_start = line_range(text, block.open).end + 1;
    let code = text
        .get(body_start..block.close)
        .unwrap_or("")
        .strip_suffix('\n')
        .unwrap_or("");
    // A block of a block quote copies its code after the markers of its quote.
    if block.fence.quote > 0 {
        return Some(
            code.split('\n')
                .map(|l| md::strip_quote(l, block.fence.quote))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    Some(code.to_string())
}

/// The changed part between `old` and `new`: the length of their common start, and where the
/// change ends in `old` and in `new` (bytes, on character boundaries).
pub fn span(old: &str, new: &str) -> (usize, usize, usize) {
    let (range, inserted) = block::diff(old, new);
    (range.start, range.end, range.start + inserted.len())
}

/// Whether the change `prefix..old_end` of `old` (now `prefix..new_end` of `new`), with two
/// characters on each side, holds a code fence (```` ``` ```` or `~~~`) in either text: a fence
/// changes how every later line reads.
pub fn touches_fence(old: &str, new: &str, prefix: usize, old_end: usize, new_end: usize) -> bool {
    fn has_fence(text: &str, from: usize, to: usize) -> bool {
        let low = text[..from]
            .char_indices()
            .rev()
            .nth(1)
            .map_or(0, |(i, _)| i);
        let high = text[to..]
            .char_indices()
            .nth(2)
            .map_or(text.len(), |(i, _)| to + i);
        let part = &text[low..high];
        part.contains("```") || part.contains("~~~")
    }
    has_fence(new, prefix, new_end) || has_fence(old, prefix, old_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` after `mark` on `sel`, and the selection after it.
    fn marked(text: &str, sel: Range<usize>, flag: u32) -> (String, Range<usize>) {
        let parts = mark_parts(text, sel.clone());
        let m = mark(text, &parts, flag).unwrap();
        let sel = m
            .sel
            .clone()
            .unwrap_or_else(|| follow(&m.splices, sel.start)..follow(&m.splices, sel.end));
        (apply(text, &m.splices), sel)
    }

    #[test]
    fn bold_wraps_the_selection() {
        assert_eq!(
            marked("hello world", 6..11, md::BOLD),
            ("hello **world**".into(), 8..13)
        );
    }

    #[test]
    fn bold_unwraps_a_selection_that_holds_the_signs_or_sits_between_them() {
        assert_eq!(marked("**hi**", 0..6, md::BOLD), ("hi".into(), 0..2));
        assert_eq!(marked("**hi**", 2..4, md::BOLD), ("hi".into(), 0..2));
    }

    #[test]
    fn a_cursor_gets_both_signs_and_sits_between_them() {
        assert_eq!(marked("ab", 1..1, md::BOLD), ("a****b".into(), 3..3));
    }

    #[test]
    fn italic_inside_bold_wraps_instead_of_unwrapping() {
        assert_eq!(
            marked("**hi**", 2..4, md::ITALIC),
            ("***hi***".into(), 3..5)
        );
    }

    #[test]
    fn each_line_gets_its_own_signs_without_its_marker() {
        assert_eq!(
            marked("- one\n- two", 0..11, md::BOLD),
            ("- **one**\n- **two**".into(), 4..17)
        );
    }

    #[test]
    fn nothing_is_styled_in_a_code_block() {
        let text = "```\ncode\n```";
        assert!(mark_parts(text, 5..5).is_empty());
        assert!(mark(text, &mark_parts(text, 4..8), md::BOLD).is_none());
    }

    #[test]
    fn heading_toggles_on_the_caret_line() {
        let added = toggle_heading("a\nb", 2..2, 1).unwrap();
        assert_eq!(
            (added.range, added.text.as_str(), added.sel),
            (2..3, "# b", 4..4)
        );
        let removed = toggle_heading("# b", 3..3, 1).unwrap();
        assert_eq!(
            (removed.range, removed.text.as_str(), removed.sel),
            (0..3, "b", 1..1)
        );
        // Another level replaces the marker.
        let other = toggle_heading("## b", 4..4, 1).unwrap();
        assert_eq!((other.text.as_str(), other.sel), ("# b", 3..3));
    }

    #[test]
    fn a_line_turns_into_a_task() {
        let task = turn_line("milk", 2..2, Turn::Task).unwrap();
        assert_eq!((task.text.as_str(), task.sel), ("- [ ] milk", 8..8));
        let bullet = turn_line("- milk", 6..6, Turn::Task).unwrap();
        assert_eq!((bullet.text.as_str(), bullet.sel), ("- [ ] milk", 10..10));
        let blank = turn_line("a\n", 2..2, Turn::Task).unwrap();
        assert_eq!(
            (blank.range, blank.text.as_str(), blank.sel),
            (2..2, "- [ ] ", 8..8)
        );
        assert!(turn_line("```\nx\n```", 4..4, Turn::Task).is_none());
    }

    #[test]
    fn a_task_box_flips() {
        assert_eq!(flip_task("a\n- [ ] b", 3), Some((5..6, "x".into())));
        assert_eq!(flip_task("1. [x] b", 0), Some((4..5, " ".into())));
        assert_eq!(flip_task("- b", 0), None);
        assert_eq!(flip_task("```\n- [ ] b\n```", 4), None);
        // A repeating task moves its date and stays open.
        let today = (2026, 12, 11);
        assert_eq!(
            flip_task_on("a\n- [ ] walk every day due:2026-12-11", 3, today),
            Some((27..37, "2026-12-12".into()))
        );
        assert_eq!(flip_task_on("- [ ] b", 0, today), Some((3..4, "x".into())));
        assert_eq!(
            flip_box_on("- [x] walk every day", 2, today),
            (3..4, " ".into())
        );
    }

    #[test]
    fn duplicate_puts_the_copy_after_the_lines() {
        let (splice, caret) = duplicate_lines("one\ntwo", 1..1);
        assert_eq!(apply("one\ntwo", &[splice]), "one\none\ntwo");
        assert_eq!(caret, 4);
        let (splice, caret) = duplicate_lines("one\ntwo", 4..7);
        assert_eq!(apply("one\ntwo", &[splice]), "one\ntwo\ntwo");
        assert_eq!(caret, 8);
    }

    #[test]
    fn delete_takes_the_lines_and_a_break() {
        let (splice, caret) = delete_lines("one\ntwo\nthree", 5..5);
        assert_eq!(apply("one\ntwo\nthree", &[splice]), "one\nthree");
        assert_eq!(caret, 4);
        let (splice, caret) = delete_lines("one\ntwo", 6..6);
        assert_eq!(apply("one\ntwo", &[splice]), "one");
        assert_eq!(caret, 3);
        // A selection ending at the start of a line does not take that line.
        let (splice, _) = delete_lines("one\ntwo\nthree", 0..4);
        assert_eq!(apply("one\ntwo\nthree", &[splice]), "two\nthree");
    }

    #[test]
    fn a_block_goes_into_an_empty_line_or_after_the_text() {
        let (splice, caret) = insert_block("", 0, "- [ ] ", 6);
        assert_eq!((apply("", &[splice]), caret), ("- [ ] ".into(), 6));
        let (splice, caret) = insert_block("Note", 4, "```\n\n```", 3);
        assert_eq!(
            (apply("Note", &[splice]), caret),
            ("Note\n```\n\n```".into(), 8)
        );
    }

    #[test]
    fn code_body_is_the_text_between_the_fences() {
        let text = "```rust\nlet a = 1;\n\nb\n```\nafter";
        assert_eq!(code_body(text, 0).as_deref(), Some("let a = 1;\n\nb"));
        assert_eq!(code_body(text, 4).as_deref(), Some("let a = 1;\n\nb"));
        assert_eq!(code_body(text, 5), None);
        assert_eq!(code_body("```\n```", 1).as_deref(), Some(""));
        // A quoted block copies its code without the markers; a `>` in a plain block is code.
        let quoted = "> ```rust\n> let a = 1;\n>\n> b\n> ```";
        assert_eq!(code_body(quoted, 1).as_deref(), Some("let a = 1;\n\nb"));
        assert_eq!(code_body("```\n> kept\n```", 1).as_deref(), Some("> kept"));
    }

    #[test]
    fn a_quoted_code_body_strips_only_the_markers_of_its_quote() {
        // The code's own `>` markers stay: the block is in one quote, so one marker is stripped per line.
        assert_eq!(
            code_body("> ```\n> >>> print(1)\n> ```", 1).as_deref(),
            Some(">>> print(1)")
        );
        assert_eq!(code_body("> ```\n> > x\n> ```", 1).as_deref(), Some("> x"));
        // A block two quotes deep strips two markers.
        assert_eq!(
            code_body("> > ```\n> > > x\n> > ```", 1).as_deref(),
            Some("> x")
        );
    }

    #[test]
    fn span_finds_the_changed_part() {
        assert_eq!(span("hello world", "hello big world"), (6, 6, 10));
        assert_eq!(span("same", "same"), (4, 4, 4));
        assert!(touches_fence("a\n``", "a\n```", 4, 4, 5));
        assert!(!touches_fence("abc", "abxc", 2, 2, 3));
    }
}
