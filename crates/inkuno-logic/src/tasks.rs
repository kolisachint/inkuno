//! Tasks: the `- [ ]` lines of the notes, their metadata (due date, priority, tags), and the
//! Todoist-style filter language that picks them across the vault.
//!
//! A task line is a list item (`-`, `*`, `+`, `1.`, `1)`, any indent, or inside block quotes)
//! whose box is `[ ]`, `[x]` or `[X]`. Its metadata is plain text in the line: `due:YYYY-MM-DD`
//! (also `due: YYYY-MM-DD` and `due YYYY-MM-DD`), `p1` to `p4` (a whole word), `#tag`, and a
//! repeat phrase such as `every Friday` or `repeats monthly` (see `recur`). Fenced code is never
//! read as tasks. The day is always passed in: nothing here reads the clock.

use std::fmt;
use std::ops::Range;

use crate::lang::{fold, tr};
use crate::markdown::{self, Date, MONTHS, day_number, day_of};
use crate::recur::{self, Repeat};

/// A task of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// 0-based line of the task in the note.
    pub line: usize,
    pub done: bool,
    /// The text after the box, metadata included.
    pub text: String,
    /// `text` without its metadata, spaces collapsed.
    pub title: String,
    pub due: Option<Date>,
    /// 1 (most urgent) to 4. 4 when the line has no priority.
    pub priority: u8,
    /// The `#tags` of the line, without the `#`, each once (the first spelling kept).
    pub tags: Vec<String>,
    /// How often the task comes back, when the line says (`every Friday`).
    pub repeat: Option<Repeat>,
}

impl Task {
    /// The day the task is due on `today`'s view: its date, or, for a repeating task with none
    /// written, the first day of its repeat from today, so that it shows in the lists anyway.
    pub fn due_on(&self, today: Date) -> Option<Date> {
        self.due
            .or_else(|| (!self.done).then_some(self.repeat?.every.first_from(today)))
    }
}

/// What a chip of a task line marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipKind {
    Due,
    /// Only `p1` to `p3` have a chip: `p4` is no priority.
    Priority(u8),
    Tag,
    /// The repeat phrase (`every 2nd Tuesday at 3 pm`).
    Repeat,
}

/// A piece of a task line to draw as a chip: byte offsets in the line, `[start, end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chip {
    pub start: usize,
    pub end: usize,
    pub kind: ChipKind,
}

/// The box and the text of a task line, as byte offsets of the line.
struct Parsed {
    done: bool,
    /// The `[` of the box.
    box_at: usize,
    /// The text after the box, trimmed: `from..to`.
    from: usize,
    to: usize,
}

/// The metadata a word of a task line means.
enum Found {
    /// The day, and where its ten bytes `YYYY-MM-DD` start in the line.
    Due(Date, usize),
    Priority(u8),
    Tag(String),
    Repeat(Repeat),
}

/// One metadata word of a task line, `start..end` in bytes of the line.
struct Meta {
    start: usize,
    end: usize,
    found: Found,
}

/// The tasks of a note, in line order. Fenced code is skipped.
pub fn tasks_in(note_text: &str) -> Vec<Task> {
    outside_code(note_text)
        .filter_map(|(n, line)| task_of(n, line))
        .collect()
}

/// `(done, total)`: how many tasks of the note are checked, and how many there are.
pub fn task_counts(note_text: &str) -> (usize, usize) {
    let tasks = tasks_in(note_text);
    (tasks.iter().filter(|t| t.done).count(), tasks.len())
}

/// The chips of a task line: its due date, its priorities `p1` to `p3`, and its tags. Empty for a
/// line that is not a task.
pub fn chips(line: &str) -> Vec<Chip> {
    let Some(p) = parse(line) else {
        return Vec::new();
    };
    meta(line, p.from, p.to)
        .into_iter()
        .filter_map(|m| {
            let kind = match m.found {
                Found::Due(..) => ChipKind::Due,
                Found::Repeat(_) => ChipKind::Repeat,
                Found::Priority(n) if n <= 3 => ChipKind::Priority(n),
                Found::Priority(_) => return None,
                Found::Tag(_) => ChipKind::Tag,
            };
            Some(Chip {
                start: m.start,
                end: m.end,
                kind,
            })
        })
        .collect()
}

/// The note with the box of its task on line `line` (0-based) flipped: `[ ]` becomes `[x]` and back.
/// `None` when that line is not a task (or is inside a fenced code block).
pub fn toggle_task(note_text: &str, line: usize) -> Option<String> {
    let (_, text) = outside_code(note_text).find(|&(n, _)| n == line)?;
    let p = parse(text)?;
    let mut flipped = text.to_string();
    flipped.replace_range(p.box_at + 1..p.box_at + 2, if p.done { " " } else { "x" });
    let lines: Vec<&str> = note_text
        .split('\n')
        .enumerate()
        .map(|(n, l)| if n == line { flipped.as_str() } else { l })
        .collect();
    Some(lines.join("\n"))
}

/// `toggle_task` for the task whose text is `expected_text` (its `Task::text`): `None` when the line
/// no longer holds that task, so that a stale click does not flip another one.
pub fn toggle_task_expecting(note_text: &str, line: usize, expected_text: &str) -> Option<String> {
    if holds_text(note_text, line, expected_text) {
        toggle_task(note_text, line)
    } else {
        None
    }
}

/// The edit that completes the open repeating task on `line` (a line of text, not a note) when
/// it is ticked on `today`: its due date moves to the next day of its repeat (written at the end
/// of the line when it has none) and its box stays open, as Todoist does. Byte range in the line
/// and what replaces it. `None` for a line that is not an open repeating task.
pub fn roll(line: &str, today: Date) -> Option<(Range<usize>, String)> {
    let p = parse(line)?;
    if p.done {
        return None;
    }
    let metas = meta(line, p.from, p.to);
    let repeat = metas.iter().find_map(|m| match m.found {
        Found::Repeat(r) => Some(r),
        _ => None,
    })?;
    let due = metas.iter().find_map(|m| match m.found {
        Found::Due(d, at) => Some((d, at)),
        _ => None,
    });
    let next = iso(repeat.next(due.map(|(d, _)| d), today));
    Some(match due {
        Some((_, at)) => (at..at + 10, next),
        None => (p.to..p.to, format!(" due:{next}")),
    })
}

/// `2026-11-23`, as a note writes a day.
pub fn iso((year, month, day): Date) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

/// The edit a tick on task line `line` makes on `today`: a repeating open task moves to its next
/// day (see `roll`), any other flips its box (see `toggle_edit`). Byte range in the note and what
/// replaces it.
pub fn complete_edit(note_text: &str, line: usize, today: Date) -> Option<(Range<usize>, String)> {
    let (_, text) = outside_code(note_text).find(|&(n, _)| n == line)?;
    let start = line_start(note_text, line);
    if let Some((range, with)) = roll(text, today) {
        return Some((start + range.start..start + range.end, with));
    }
    toggle_edit(note_text, line).map(|(r, w)| (r, w.to_string()))
}

/// `complete_edit` for the task whose text is `expected_text`: `None` when the line no longer holds it.
pub fn complete_edit_expecting(
    note_text: &str,
    line: usize,
    expected_text: &str,
    today: Date,
) -> Option<(Range<usize>, String)> {
    if holds_text(note_text, line, expected_text) {
        complete_edit(note_text, line, today)
    } else {
        None
    }
}

/// The note after a tick on task line `line` on `today` (see `complete_edit`).
pub fn complete_task(note_text: &str, line: usize, today: Date) -> Option<String> {
    let (range, with) = complete_edit(note_text, line, today)?;
    let mut out = note_text.to_string();
    out.replace_range(range, &with);
    Some(out)
}

/// `complete_task` for the task whose text is `expected_text`: `None` when the line no longer holds it.
pub fn complete_task_expecting(
    note_text: &str,
    line: usize,
    expected_text: &str,
    today: Date,
) -> Option<String> {
    if holds_text(note_text, line, expected_text) {
        complete_task(note_text, line, today)
    } else {
        None
    }
}

/// The edit that adds the task `entry`, as typed in the quick entry, at the end of the note: where it
/// goes (the blank end of the note is replaced) and what is written there. A day named as `due:tomorrow`
/// or `@friday` becomes its date; an entry with no day and no repeat is due `today`, so that it shows
/// in the lists at once. `None` for an entry that names no task.
pub fn add_edit(note_text: &str, entry: &str, today: Date) -> Option<(Range<usize>, String)> {
    let line = entry_line(entry, today)?;
    let kept = note_text.trim_end().len();
    // Under a task the new one joins its list; under anything else a blank line starts one.
    let gap = match note_text[..kept].rsplit('\n').next() {
        None | Some("") => "",
        Some(last) if parse(last).is_some() => "\n",
        Some(_) => "\n\n",
    };
    Some((kept..note_text.len(), format!("{gap}{line}\n")))
}

/// The note with the task `entry` added at its end (see `add_edit`).
pub fn add_task(note_text: &str, entry: &str, today: Date) -> Option<String> {
    let (range, with) = add_edit(note_text, entry, today)?;
    let mut out = note_text.to_string();
    out.replace_range(range, &with);
    Some(out)
}

/// The task line the quick entry `entry` writes, on one line whatever was pasted. A box typed or
/// pasted with it is not doubled.
fn entry_line(entry: &str, today: Date) -> Option<String> {
    let text = entry.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = parse(&text).map_or(text.as_str(), |p| &text[p.from..p.to]);
    let words: Vec<String> = text
        .split(' ')
        .map(|word| {
            let named = word
                .get(..4)
                .filter(|start| start.eq_ignore_ascii_case("due:"))
                .map(|_| &word[4..])
                .or_else(|| word.strip_prefix('@'));
            let Some(named) = named else {
                return word.to_string();
            };
            let day = named.trim_end_matches([',', ';', '.', ')']);
            match markdown::day_named(day, today) {
                Some(date) => format!("due:{}{}", iso(date), &named[day.len()..]),
                None => word.to_string(),
            }
        })
        .collect();
    let line = format!("- [ ] {}", words.join(" "));
    let task = task_of(0, &line)?;
    if task.title.is_empty() {
        return None;
    }
    Some(match task.due.is_none() && task.repeat.is_none() {
        true => format!("{line} due:{}", iso(today)),
        false => line,
    })
}

/// Where line `line` (0-based) of the note starts, in bytes.
pub fn line_start(note_text: &str, line: usize) -> usize {
    note_text.split('\n').take(line).map(|l| l.len() + 1).sum()
}

/// The one-character edit that flips the box of task line `line`, as `toggle_task` flips it: its byte
/// range in the note and what replaces it. An open note takes it as one undo step.
pub fn toggle_edit(note_text: &str, line: usize) -> Option<(Range<usize>, &'static str)> {
    let (_, text) = outside_code(note_text).find(|&(n, _)| n == line)?;
    let p = parse(text)?;
    let at = line_start(note_text, line) + p.box_at + 1;
    Some((at..at + 1, if p.done { " " } else { "x" }))
}

/// `toggle_edit` for the task whose text is `expected_text`: `None` when the line no longer holds it.
pub fn toggle_edit_expecting(
    note_text: &str,
    line: usize,
    expected_text: &str,
) -> Option<(Range<usize>, &'static str)> {
    if holds_text(note_text, line, expected_text) {
        toggle_edit(note_text, line)
    } else {
        None
    }
}

/// Whether line `line` is a task whose text is `expected_text`.
fn holds_text(note_text: &str, line: usize, expected_text: &str) -> bool {
    outside_code(note_text)
        .find(|&(n, _)| n == line)
        .and_then(|(_, text)| parse(text).map(|p| &text[p.from..p.to] == expected_text))
        .unwrap_or(false)
}

/// Sorts tasks of notes for a list: the earlier due date first (overdue first), then the tasks
/// with no date, then by priority, by path, and by line.
pub fn sort_tasks(v: &mut [(String, Task)]) {
    v.sort_by(|(pa, a), (pb, b)| {
        (a.due.is_none(), a.due, a.priority, pa.as_str(), a.line).cmp(&(
            b.due.is_none(),
            b.due,
            b.priority,
            pb.as_str(),
            b.line,
        ))
    });
}

/// `2026-11-23`: a day as a note writes it. `None` for anything else, and for a day that does not
/// exist (`2026-02-30`).
pub fn parse_iso(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if !s.is_ascii() || b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = digits(&s[..4])? as i32;
    let month = digits(&s[5..7])?;
    let day = digits(&s[8..10])?;
    valid_date((year, month, day))
}

// ---------------------------------------------------------------------------------------------
// Task lines
// ---------------------------------------------------------------------------------------------

/// The lines of the note that are neither fences nor inside a fenced code block, with their
/// 0-based number.
fn outside_code(note_text: &str) -> impl Iterator<Item = (usize, &str)> {
    let blocks = markdown::blocks(note_text);
    let mut at = 0;
    note_text
        .split('\n')
        .enumerate()
        .filter_map(move |(n, line)| {
            let start = at;
            at += line.len() + 1;
            (!markdown::is_fence(line) && markdown::open_at(&blocks, start).is_none())
                .then_some((n, line))
        })
}

fn task_of(line_no: usize, line: &str) -> Option<Task> {
    let p = parse(line)?;
    let metas = meta(line, p.from, p.to);
    let due = metas.iter().find_map(|m| match m.found {
        Found::Due(d, _) => Some(d),
        _ => None,
    });
    let repeat = metas.iter().find_map(|m| match m.found {
        Found::Repeat(r) => Some(r),
        _ => None,
    });
    let priority = metas
        .iter()
        .find_map(|m| match m.found {
            Found::Priority(n) => Some(n),
            _ => None,
        })
        .unwrap_or(4);
    let mut tags: Vec<String> = Vec::new();
    for m in &metas {
        let Found::Tag(name) = &m.found else {
            continue;
        };
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(name)) {
            tags.push(name.clone());
        }
    }
    Some(Task {
        line: line_no,
        done: p.done,
        text: line[p.from..p.to].to_string(),
        title: title(line, p.from, p.to, &metas),
        due,
        priority,
        tags,
        repeat,
    })
}

/// The box and the text of a task line, or `None` when the line is not a task. Block quote
/// markers and the indent are skipped; the marker is `-`, `*`, `+`, or a number with `.` or `)`.
fn parse(line: &str) -> Option<Parsed> {
    let b = line.as_bytes();
    let mut at = 0;
    loop {
        while at < b.len() && matches!(b[at], b' ' | b'\t') {
            at += 1;
        }
        if b.get(at) != Some(&b'>') {
            break;
        }
        at += 1;
        if b.get(at) == Some(&b' ') {
            at += 1;
        }
    }
    match *b.get(at)? {
        b'-' | b'*' | b'+' => at += 1,
        c if c.is_ascii_digit() => {
            let digits = b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
            at += digits;
            if digits > 9 || !matches!(b.get(at), Some(b'.' | b')')) {
                return None;
            }
            at += 1;
        }
        _ => return None,
    }
    let gap = b[at..]
        .iter()
        .take_while(|&&c| matches!(c, b' ' | b'\t'))
        .count();
    if gap == 0 {
        return None;
    }
    at += gap;
    if b.get(at) != Some(&b'[') || b.get(at + 2) != Some(&b']') {
        return None;
    }
    let mark = *b.get(at + 1)?;
    if !matches!(mark, b' ' | b'x' | b'X') {
        return None;
    }
    let after = at + 3;
    // The box ends the line, or is followed by a space, a tab, or the `\r` of a CRLF line.
    if after < b.len() && !matches!(b[after], b' ' | b'\t' | b'\r') {
        return None;
    }
    let from = line.len() - line[after..].trim_start().len();
    let to = from + line[from..].trim_end().len();
    Some(Parsed {
        done: mark != b' ',
        box_at: at,
        from,
        to,
    })
}

/// The metadata words of `line[from..to]`, in order, with their byte offsets in the line. A word
/// inside an inline code span is not metadata.
fn meta(line: &str, from: usize, to: usize) -> Vec<Meta> {
    let text = &line[from..to];
    let code = code_spans(text);
    let repeat = recur::find(text, &code);
    let in_repeat = |at: usize| repeat.is_some_and(|f| (f.start..f.end).contains(&at));
    let mut out = Vec::new();
    let words = words(text);
    let mut k = 0;
    while k < words.len() {
        let (start, word) = words[k];
        k += 1;
        if code.iter().any(|span| span.contains(&start)) || in_repeat(start) {
            continue;
        }
        // `due: 2027-02-09` and `due 2027-02-09`: the date is the next word.
        let lower = word.to_ascii_lowercase();
        if (lower == "due:" || lower == "due")
            && let Some(&(at, next)) = words.get(k)
            && let Some(d) = parse_iso(&next[..next.len().min(10)])
            && next[10.min(next.len())..]
                .chars()
                .all(|c| ",;.)".contains(c))
        {
            out.push(Meta {
                start: from + start,
                end: from + at + 10,
                found: Found::Due(d, from + at),
            });
            k += 1;
            continue;
        }
        if let Some((len, found)) = meta_word(word) {
            let found = match found {
                Found::Due(d, at) => Found::Due(d, from + start + at),
                other => other,
            };
            out.push(Meta {
                start: from + start,
                end: from + start + len,
                found,
            });
        }
    }
    if let Some(f) = repeat {
        let at = out.partition_point(|m| m.start < from + f.start);
        out.insert(
            at,
            Meta {
                start: from + f.start,
                end: from + f.end,
                found: Found::Repeat(f.repeat),
            },
        );
    }
    out
}

/// The metadata a whole word is: its length in bytes and what it means. A due date's offset is
/// in the word; a comma or full stop after it is not part of it.
fn meta_word(word: &str) -> Option<(usize, Found)> {
    if let Some(name) = word.strip_prefix('#') {
        // The tag rule of the editor (`markdown::tag_len`): a name that is not all digits.
        let len = markdown::tag_len(name);
        if !name[..len].chars().any(|c| !c.is_ascii_digit()) {
            return None;
        }
        return Some((1 + len, Found::Tag(name[..len].to_string())));
    }
    if word.len() >= 4 && word.as_bytes()[..4].eq_ignore_ascii_case(b"due:") {
        let date = word[4..].trim_end_matches([',', ';', '.', ')']);
        return parse_iso(date).map(|d| (4 + date.len(), Found::Due(d, 4)));
    }
    let b = word.as_bytes();
    if b.len() == 2 && b[0].eq_ignore_ascii_case(&b'p') && (b'1'..=b'4').contains(&b[1]) {
        return Some((2, Found::Priority(b[1] - b'0')));
    }
    None
}

/// The text of `line[from..to]` without its metadata words, spaces collapsed.
fn title(line: &str, from: usize, to: usize, metas: &[Meta]) -> String {
    let mut kept = String::new();
    let mut at = from;
    for m in metas {
        kept.push_str(&line[at..m.start]);
        at = m.end;
    }
    kept.push_str(&line[at..to]);
    let mut title = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    // The dash or comma that led to metadata no longer leads anywhere: `Walk — every day`.
    loop {
        let trimmed = title
            .trim_end_matches([',', ';'])
            .trim_end()
            .trim_end_matches(" —")
            .trim_end_matches(" –")
            .trim_end_matches(" -")
            .trim_end();
        if trimmed.len() == title.len() {
            break;
        }
        title.truncate(trimmed.len());
    }
    title
}

/// The whitespace-separated words of `text`, with their byte offsets in it.
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, &text[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, &text[s..]));
    }
    out
}

/// The inline code spans of `text`: from a run of backticks to the next run of as many. A run with
/// no partner is plain text.
fn code_spans(text: &str) -> Vec<Range<usize>> {
    let b = text.as_bytes();
    let run = |from: usize| b[from..].iter().take_while(|&&c| c == b'`').count();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'`' {
            i += 1;
            continue;
        }
        let n = run(i);
        let mut j = i + n;
        let mut close = None;
        while j < b.len() {
            if b[j] == b'`' {
                let m = run(j);
                if m == n {
                    close = Some(j + m);
                    break;
                }
                j += m;
            } else {
                j += 1;
            }
        }
        match close {
            Some(end) => {
                out.push(i..end);
                i = end;
            }
            None => i += n,
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------------

/// The day when `s` is all ASCII digits.
fn digits(s: &str) -> Option<u32> {
    (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// `date` when it exists.
fn valid_date(date: Date) -> Option<Date> {
    let (_, month, day) = date;
    ((1..=12).contains(&month) && day >= 1 && day_of(day_number(date)) == date).then_some(date)
}

// ---------------------------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------------------------

/// The filter shown when a view opens.
pub const DEFAULT_FILTER: &str = "today | overdue";

/// The filters offered as presets: (name, query).
pub const PRESETS: [(&str, &str); 7] = [
    ("Today & overdue", "today | overdue"),
    ("Next 7 days", "7 days"),
    ("Priority 1", "p1"),
    ("No date", "no date"),
    ("Travel", "@travel"),
    ("Projects, by priority", "#Projects & (p1 | p2)"),
    ("Due vs no date", "!no date, no date"),
];

/// The filter language, as help: (what to type, what it picks).
pub const FILTER_HELP: [(&str, &str); 12] = [
    ("today · tomorrow · yesterday", "Tasks due on that day"),
    ("overdue", "Tasks due before today"),
    ("7 days", "Due today or in the next 6 days"),
    (
        "due before: 25 nov · due after: today · date: 2026-11-23",
        "Before, after or on a date",
    ),
    ("no date", "Tasks with no due date"),
    (
        "p1 · p2 · p3 · p4 · no priority",
        "Priority. p4 is the same as no priority",
    ),
    (
        "#Projects · #Week plan · ##Projects",
        "Folder or note. ## also takes the subfolders",
    ),
    (
        "@design · @trav*",
        "Tasks with the #design tag. * matches any text",
    ),
    (
        "search: wow!",
        "Text in the task. It runs to & | , or ), so ! and ( are text in it",
    ),
    (
        "#Notes \\(old\\)",
        "Put a backslash before & | ! ( ) , in a name",
    ),
    (
        "&   |   !   ( )",
        "And, or, not, and grouping: (p1 | p2) & !#Scratch",
    ),
    ("today, overdue", "A comma makes separate lists"),
];

/// A parsed filter: its comma-separated lists, each with its source text, trimmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub groups: Vec<(String, Expr)>,
}

/// A filter expression. `!` binds tighter than `&`, and `&` tighter than `|`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Test(Test),
}

/// One condition of a filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
    All,
    /// Due before today.
    Overdue,
    /// Due on that day (`today`, `due: <date>`).
    DueOn(DateSpec),
    /// Due strictly before that day.
    DueBefore(DateSpec),
    /// Due strictly after that day.
    DueAfter(DateSpec),
    /// Due from today to `n - 1` days ahead (`7 days`).
    Next(u32),
    NoDate,
    Priority(u8),
    /// `#Name`: the note's folder or its name. `##Name` (`subfolders`): a folder of that name at any
    /// depth, not the note's name.
    Place {
        name: String,
        subfolders: bool,
    },
    /// `@label`: a tag, with `*` standing for any text.
    Label(String),
    NoLabels,
    /// `search: text`: the text of the task contains it.
    Search(String),
}

/// A day in a filter, resolved against the day passed to `matches`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DateSpec {
    /// Days from today: `today` is 0, `tomorrow` 1, `yesterday` -1, `+3 days` 3.
    Offset(i64),
    /// A day written in full (`2026-11-23`).
    Date(Date),
    /// A day of this year, from its month and day (`25 nov`).
    MonthDay(u32, u32),
}

/// A filter that does not parse: the byte offset in the query and what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterError {
    pub at: usize,
    pub message: String,
}

impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FilterError {}

/// Parses a filter query. Operators are `&`, `|`, `!`, parentheses, and `,` between lists.
pub fn parse_filter(q: &str) -> Result<Filter, FilterError> {
    let toks = lex(q);
    if toks.is_empty() {
        return Err(FilterError {
            at: 0,
            message: tr("Empty filter", "Filtre vide").to_string(),
        });
    }
    let mut p = Parser {
        src: q,
        toks,
        at: 0,
    };
    let mut groups = Vec::new();
    loop {
        let first = p.at;
        let expr = p.or()?;
        let (start, _) = span(p.toks[first]);
        let (_, end) = span(p.toks[p.at - 1]);
        groups.push((q[start..end].to_string(), expr));
        match p.peek() {
            None => break,
            Some(Tok::Op { ch: ',', .. }) => p.at += 1,
            Some(Tok::Op { ch: ')', at }) => return Err(unbalanced(at)),
            Some(tok) => {
                return Err(FilterError {
                    at: span(tok).0,
                    message: tr(
                        "Missing & or | between two terms",
                        "& ou | manquant entre deux termes",
                    )
                    .to_string(),
                });
            }
        }
    }
    Ok(Filter { groups })
}

/// Whether the task (of the note at `note_path`, a path relative to the vault) is picked by the
/// expression, today being `today`. A done task is never picked.
pub fn matches(expr: &Expr, task: &Task, note_path: &str, today: Date) -> bool {
    !task.done && eval(expr, task, note_path, today)
}

// ---------------------------------------------------------------------------------------------
// Filter lexing and parsing
// ---------------------------------------------------------------------------------------------

const OPERATORS: &str = "&|!(),)";

/// A token of a query: an operator at a byte offset, or a run of other text (`start..end`,
/// trimmed).
#[derive(Clone, Copy, Debug)]
enum Tok {
    Op { ch: char, at: usize },
    Term { start: usize, end: usize },
}

fn span(tok: Tok) -> (usize, usize) {
    match tok {
        Tok::Op { at, .. } => (at, at + 1),
        Tok::Term { start, end } => (start, end),
    }
}

/// Whether `c` after a backslash is text rather than an operator: an operator or a backslash itself.
fn is_escapable(c: char) -> bool {
    OPERATORS.contains(c) || c == '\\'
}

/// The words of a `search:` term, the rest of the term being its text: its `!` and `(` are text too,
/// and it ends at `&`, `|`, `,` or `)`.
fn is_search(term_start: &str) -> bool {
    term_start.len() >= 7 && term_start.as_bytes()[..7].eq_ignore_ascii_case(b"search:")
}

fn lex(q: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut search = false;
    let mut escaped = false;
    for (at, c) in q.char_indices() {
        // A backslash before an operator (or a backslash) makes it text: the next char is skipped.
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' && q[at + 1..].starts_with(is_escapable) {
            escaped = true;
            start.get_or_insert(at);
            continue;
        }
        let literal = search && start.is_some() && matches!(c, '!' | '(');
        if OPERATORS.contains(c) && !literal {
            if let Some(s) = start.take() {
                out.push(term(q, s, at));
            }
            search = false;
            out.push(Tok::Op { ch: c, at });
        } else if start.is_none() && !c.is_whitespace() {
            start = Some(at);
            search = is_search(&q[at..]);
        }
    }
    if let Some(s) = start {
        out.push(term(q, s, q.len()));
    }
    out
}

/// A term's text with its escapes read: the backslash before an operator (or a backslash) is dropped.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&next) if c == '\\' && is_escapable(next) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

fn term(q: &str, start: usize, end: usize) -> Tok {
    Tok::Term {
        start,
        end: start + q[start..end].trim_end().len(),
    }
}

struct Parser<'a> {
    src: &'a str,
    toks: Vec<Tok>,
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Tok> {
        self.toks.get(self.at).copied()
    }

    fn op(&self, ch: char) -> bool {
        matches!(self.peek(), Some(Tok::Op { ch: c, .. }) if c == ch)
    }

    /// The error for a term that is missing where `at` is.
    fn missing(&self) -> FilterError {
        let at = self.peek().map_or(self.src.len(), |t| span(t).0);
        FilterError {
            at,
            message: tr("Missing term", "Terme manquant").to_string(),
        }
    }

    fn or(&mut self) -> Result<Expr, FilterError> {
        let mut left = self.and()?;
        while self.op('|') {
            self.at += 1;
            let right = self.and()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, FilterError> {
        let mut left = self.unary()?;
        while self.op('&') {
            self.at += 1;
            let right = self.unary()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, FilterError> {
        if self.op('!') {
            self.at += 1;
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, FilterError> {
        match self.peek() {
            Some(Tok::Term { start, end }) => {
                self.at += 1;
                term_expr(self.src, start, end)
            }
            Some(Tok::Op { ch: '(', .. }) => {
                self.at += 1;
                let inner = self.or()?;
                match self.peek() {
                    Some(Tok::Op { ch: ')', .. }) => {
                        self.at += 1;
                        Ok(inner)
                    }
                    Some(Tok::Op { ch: ',', at }) => Err(FilterError {
                        at,
                        message: tr(
                            "No comma inside parentheses",
                            "Pas de virgule dans les parenthèses",
                        )
                        .to_string(),
                    }),
                    _ => Err(unbalanced(
                        self.peek().map_or(self.src.len(), |t| span(t).0),
                    )),
                }
            }
            _ => Err(self.missing()),
        }
    }
}

fn unbalanced(at: usize) -> FilterError {
    FilterError {
        at,
        message: tr("Unbalanced parenthesis", "Parenthèse non équilibrée").to_string(),
    }
}

/// The condition a term (`q[start..end]`) names.
fn term_expr(q: &str, start: usize, end: usize) -> Result<Expr, FilterError> {
    let raw = unescape(&q[start..end]);
    let raw = raw.as_str();
    let fail = |message: String| FilterError { at: start, message };
    let norm = raw
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let test = match norm.as_str() {
        "all" | "view all" => Test::All,
        "overdue" | "od" => Test::Overdue,
        "no date" | "no due date" => Test::NoDate,
        "no priority" => Test::Priority(4),
        "no labels" => Test::NoLabels,
        "p1" => Test::Priority(1),
        "p2" => Test::Priority(2),
        "p3" => Test::Priority(3),
        "p4" => Test::Priority(4),
        _ => {
            if let Some(name) = raw.strip_prefix("##") {
                Test::Place {
                    name: place_name(name, &fail)?,
                    subfolders: true,
                }
            } else if let Some(name) = raw.strip_prefix('#') {
                Test::Place {
                    name: place_name(name, &fail)?,
                    subfolders: false,
                }
            } else if let Some(label) = raw.strip_prefix('@') {
                let label = label.trim();
                if label.is_empty() {
                    return Err(fail(
                        tr("Missing label after @", "Étiquette manquante après @").to_string(),
                    ));
                }
                Test::Label(label.to_string())
            } else if is_search(raw) {
                let text = raw[7..].trim();
                if text.is_empty() {
                    return Err(fail(
                        tr("Missing text after search:", "Texte manquant après search:")
                            .to_string(),
                    ));
                }
                Test::Search(text.to_string())
            } else if let Some(spec) = day_word(&norm) {
                Test::DueOn(spec)
            } else if let Some(test) = due_test(&norm, start)? {
                test
            } else if let Some(n) = next_days(&norm) {
                Test::Next(n)
            } else {
                return Err(fail(format!(
                    "{}: {raw}",
                    tr("Unknown filter", "Filtre inconnu")
                )));
            }
        }
    };
    Ok(Expr::Test(test))
}

/// The name after `#` or `##`, trimmed. Empty is an error.
fn place_name(name: &str, fail: &impl Fn(String) -> FilterError) -> Result<String, FilterError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(fail(
            tr("Missing name after #", "Nom manquant après #").to_string(),
        ));
    }
    Ok(name.to_string())
}

/// The due-date conditions: `due before: <date>`, `due after:`, `due: `, `due on:`, `date:`.
fn due_test(norm: &str, start: usize) -> Result<Option<Test>, FilterError> {
    type Make = fn(DateSpec) -> Test;
    const FORMS: [(&str, Make); 5] = [
        ("due before:", Test::DueBefore),
        ("due after:", Test::DueAfter),
        ("due on:", Test::DueOn),
        ("due:", Test::DueOn),
        ("date:", Test::DueOn),
    ];
    for (prefix, make) in FORMS {
        if let Some(rest) = norm.strip_prefix(prefix) {
            let spec = parse_date_spec(rest.trim()).ok_or_else(|| FilterError {
                at: start,
                message: format!("{}: {}", tr("Unknown date", "Date inconnue"), rest.trim()),
            })?;
            return Ok(Some(make(spec)));
        }
    }
    Ok(None)
}

/// `7 days`, `next 7 days`, `1 day`: a count of days from today.
fn next_days(norm: &str) -> Option<u32> {
    let rest = norm.strip_prefix("next ").unwrap_or(norm);
    let mut words = rest.split(' ');
    let n: u32 = words.next()?.parse().ok()?;
    let unit = words.next()?;
    (matches!(unit, "day" | "days") && words.next().is_none() && n >= 1).then_some(n)
}

/// `today`, `tomorrow`, `yesterday`: the relative days. `s` is lowercase.
fn day_word(s: &str) -> Option<DateSpec> {
    match s {
        "today" => Some(DateSpec::Offset(0)),
        "tomorrow" => Some(DateSpec::Offset(1)),
        "yesterday" => Some(DateSpec::Offset(-1)),
        _ => None,
    }
}

/// A day of a filter: `today`, `tomorrow`, `yesterday`, `+3 days`, `2026-11-23`, `25 nov`, `nov 25`.
/// `s` is lowercase.
fn parse_date_spec(s: &str) -> Option<DateSpec> {
    if let Some(spec) = day_word(s) {
        return Some(spec);
    }
    if let Some(rest) = s.strip_prefix('+') {
        let mut words = rest.split(' ');
        let days: u32 = words.next()?.parse().ok()?;
        let unit = words.next()?;
        return (matches!(unit, "day" | "days") && words.next().is_none())
            .then_some(DateSpec::Offset(i64::from(days)));
    }
    if let Some(date) = parse_iso(s) {
        return Some(DateSpec::Date(date));
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    let (day, month) = match words.as_slice() {
        [a, b] if digits(a).is_some() => (*a, *b),
        [a, b] => (*b, *a),
        _ => return None,
    };
    let day = digits(day)?;
    let month = month_of(month)?;
    (1..=markdown::month(2000, month, true).1)
        .contains(&day)
        .then_some(DateSpec::MonthDay(month, day))
}

/// The month a word names, English or French, from three letters on (`nov`, `novembre`).
fn month_of(word: &str) -> Option<u32> {
    let word = fold(word);
    if word.len() < 3 {
        return None;
    }
    MONTHS
        .iter()
        .position(|(en, fr)| fold(en).starts_with(&word) || fold(fr).starts_with(&word))
        .map(|i| i as u32 + 1)
}

// ---------------------------------------------------------------------------------------------
// Filter evaluation
// ---------------------------------------------------------------------------------------------

fn eval(expr: &Expr, task: &Task, path: &str, today: Date) -> bool {
    match expr {
        Expr::And(a, b) => eval(a, task, path, today) && eval(b, task, path, today),
        Expr::Or(a, b) => eval(a, task, path, today) || eval(b, task, path, today),
        Expr::Not(a) => !eval(a, task, path, today),
        Expr::Test(t) => test(t, task, path, today),
    }
}

fn test(t: &Test, task: &Task, path: &str, today: Date) -> bool {
    let due = task.due_on(today);
    let now = day_number(today);
    match t {
        Test::All => true,
        Test::Overdue => due.is_some_and(|d| d < today),
        Test::DueOn(s) => resolve(s, today).is_some_and(|day| due == Some(day)),
        Test::DueBefore(s) => resolve(s, today).is_some_and(|day| due.is_some_and(|d| d < day)),
        Test::DueAfter(s) => resolve(s, today).is_some_and(|day| due.is_some_and(|d| d > day)),
        Test::Next(n) => due.is_some_and(|d| (now..now + i64::from(*n)).contains(&day_number(d))),
        Test::NoDate => due.is_none(),
        Test::Priority(p) => task.priority == *p,
        Test::Place { name, subfolders } => place(name, *subfolders, path),
        Test::Label(pattern) => {
            let pattern = fold(pattern);
            task.tags.iter().any(|tag| glob(&pattern, &fold(tag)))
        }
        Test::NoLabels => task.tags.is_empty(),
        Test::Search(text) => fold(&task.text).contains(&fold(text)),
    }
}

/// The day a filter names, from `today`. `None` for a day that does not exist that year.
fn resolve(spec: &DateSpec, today: Date) -> Option<Date> {
    match spec {
        DateSpec::Offset(k) => Some(day_of(day_number(today) + k)),
        DateSpec::Date(d) => Some(*d),
        DateSpec::MonthDay(m, d) => valid_date((today.0, *m, *d)),
    }
}

/// Whether the note at `path` is the folder `name` (its immediate folder, or any folder when
/// `subfolders`), or, without `subfolders`, is the note called `name`.
fn place(name: &str, subfolders: bool, path: &str) -> bool {
    let name = fold(name);
    let parts: Vec<&str> = path.split('/').collect();
    let Some((file, folders)) = parts.split_last() else {
        return false;
    };
    if subfolders {
        return folders.iter().any(|f| fold(f) == name);
    }
    let stem = file.strip_suffix(".md").unwrap_or(file);
    folders.last().is_some_and(|f| fold(f) == name) || fold(stem) == name
}

/// Whether `text` matches `pattern`, where `*` stands for any text, possibly none. Both are folded.
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    for middle in &parts[1..parts.len() - 1] {
        match rest.find(*middle) {
            Some(at) => rest = &rest[at + middle.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A Thursday.
    const TODAY: Date = (2026, 12, 10);

    fn one(line: &str) -> Task {
        tasks_in(line).remove(0)
    }

    #[test]
    fn a_quick_entry_is_added_at_the_end_and_is_due_today() {
        let add = |note: &str, entry: &str| add_task(note, entry, TODAY);
        assert_eq!(
            add("# 20261210\n\n", " Buy  milk ").as_deref(),
            Some("# 20261210\n\n- [ ] Buy milk due:2026-12-10\n")
        );
        assert_eq!(
            add("", "Buy milk").as_deref(),
            Some("- [ ] Buy milk due:2026-12-10\n")
        );
        // Under a task it joins the list; under text a blank line comes first.
        assert_eq!(
            add("- [x] a", "b p1 #home").as_deref(),
            Some("- [x] a\n- [ ] b p1 #home due:2026-12-10\n")
        );
        assert_eq!(
            add("Some text\n\n\n", "b").as_deref(),
            Some("Some text\n\n- [ ] b due:2026-12-10\n")
        );
        assert_eq!(add("text", "  "), None);
        assert_eq!(add("text", "- [ ] "), None);
        assert_eq!(add("text", "p1 #home"), None);
    }

    #[test]
    fn a_quick_entry_keeps_its_own_day_or_repeat() {
        let line = |entry: &str| entry_line(entry, TODAY).unwrap();
        assert_eq!(line("Call due:tomorrow"), "- [ ] Call due:2026-12-11");
        assert_eq!(line("Call @Friday, p1"), "- [ ] Call due:2026-12-11, p1");
        assert_eq!(line("Call due 2027-01-02"), "- [ ] Call due 2027-01-02");
        assert_eq!(line("Walk every Friday"), "- [ ] Walk every Friday");
        assert_eq!(line("Ask @ana"), "- [ ] Ask @ana due:2026-12-10");
        assert_eq!(
            line("- [ ] Pasted\nline"),
            "- [ ] Pasted line due:2026-12-10"
        );
        assert_eq!(line("é"), "- [ ] é due:2026-12-10");
    }

    /// Whether the single task `line` of the note at `path` is picked by `query`.
    fn hit(query: &str, path: &str, line: &str) -> bool {
        let filter = parse_filter(query).unwrap();
        let task = one(line);
        filter
            .groups
            .iter()
            .any(|(_, expr)| matches(expr, &task, path, TODAY))
    }

    fn error(query: &str) -> String {
        parse_filter(query).unwrap_err().message
    }

    #[test]
    fn task_lines_take_every_bullet_and_box() {
        for line in [
            "- [ ] a",
            "* [x] a",
            "+ [X] a",
            "1. [ ] a",
            "2) [x] a",
            "    - [ ] a",
            "> - [ ] a",
            ">   > - [x] a",
        ] {
            assert!(parse(line).is_some(), "{line}");
        }
        for line in [
            "- a",
            "-[ ] a",
            "- [y] a",
            "[ ] a",
            "- [ ]a",
            "-  ",
            "1 [ ] a",
            "x - [ ] a",
        ] {
            assert!(parse(line).is_none(), "{line}");
        }
        // A box alone is a task with no text.
        assert_eq!(one("- [ ]").text, "");
    }

    #[test]
    fn done_and_text_follow_the_box() {
        let t = one("1. [X] Write   the report  ");
        assert!(t.done);
        assert_eq!(t.text, "Write   the report");
        assert_eq!(t.title, "Write the report");
        assert!(!one("- [ ] a").done);
    }

    #[test]
    fn metadata_is_read_and_removed_from_the_title() {
        let t = one("- [ ] Write report due:2026-12-11 p2 #work #Deep-Dive");
        assert_eq!(t.due, Some((2026, 12, 11)));
        assert_eq!(t.priority, 2);
        assert_eq!(t.tags, ["work", "Deep-Dive"]);
        assert_eq!(t.title, "Write report");
        assert_eq!(t.text, "Write report due:2026-12-11 p2 #work #Deep-Dive");
    }

    #[test]
    fn no_priority_is_four_and_p4_is_removed() {
        let t = one("- [ ] x p4");
        assert_eq!(t.priority, 4);
        assert_eq!(t.title, "x");
        assert_eq!(one("- [ ] x").priority, 4);
    }

    #[test]
    fn metadata_is_a_whole_word() {
        let t = one("- [ ] p12 due:2026-02-30 a#tag due:2026-12-10x P5 #");
        assert_eq!(t.due, None);
        assert_eq!(t.priority, 4);
        assert!(t.tags.is_empty());
        assert_eq!(t.title, "p12 due:2026-02-30 a#tag due:2026-12-10x P5 #");
        // Case does not matter for the words that have a fixed spelling.
        assert_eq!(one("- [ ] x P1 DUE:2026-12-10").priority, 1);
        assert_eq!(one("- [ ] x DUE:2026-12-10").due, Some(TODAY));
    }

    #[test]
    fn tags_stop_at_punctuation_and_keep_word_characters() {
        let t = one("- [ ] #travel, #a-b_c. #Vérif #été");
        assert_eq!(t.tags, ["travel", "a-b_c", "Vérif", "été"]);
        // The comma stays in the title.
        assert_eq!(one("- [ ] #travel, x").title, ", x");
    }

    #[test]
    fn a_tag_has_the_editor_rule_not_the_first_letter_rule() {
        // The editor reads a tag as letters, digits, `_`, `-` and `/` (not all digits): so do the tasks.
        assert_eq!(one("- [ ] café #été").tags, ["été"]);
        assert_eq!(one("- [ ] x #2026 #1a #proj/sub").tags, ["1a", "proj/sub"]);
    }

    #[test]
    fn a_checked_toggle_flips_only_the_task_it_was_asked_for() {
        let note = "- [ ] buy milk\n- [ ] call";
        assert_eq!(
            toggle_task_expecting(note, 1, "call").as_deref(),
            Some("- [ ] buy milk\n- [x] call")
        );
        // The line now holds another task, or none: nothing is flipped.
        assert_eq!(toggle_task_expecting(note, 0, "call"), None);
        assert_eq!(toggle_task_expecting("- [ ] call\nx", 1, "call"), None);
        assert_eq!(toggle_edit_expecting(note, 1, "call"), Some((18..19, "x")));
        assert_eq!(toggle_edit_expecting(note, 0, "call"), None);
    }

    #[test]
    fn tags_are_listed_once_whatever_the_case() {
        assert_eq!(one("- [ ] #Work #work #WORK").tags, ["Work"]);
    }

    #[test]
    fn code_spans_hide_metadata() {
        let t = one("- [ ] x `see #hidden here` #real `p1 due:2026-12-10` ``a ` #two``");
        assert_eq!(t.tags, ["real"]);
        assert_eq!(t.priority, 4);
        assert_eq!(t.due, None);
        // An unclosed backtick is plain text: the word after it is a tag.
        assert_eq!(one("- [ ] ` #tag").tags, ["tag"]);
    }

    #[test]
    fn the_vault_formats_of_dates_and_repeats_are_read() {
        let t =
            one("- [ ] Do an outdoor activity — repeats every Friday, due:2026-12-11 p1 #health");
        assert_eq!(t.due, Some((2026, 12, 11)));
        assert_eq!(t.priority, 1);
        assert_eq!(t.title, "Do an outdoor activity");
        assert_eq!(
            t.repeat.map(|r| r.every),
            Some(crate::recur::Every::Weeks(1, 1 << 4))
        );
        let t = one("- [ ] Book review - repeats:every 2nd Tuesday at 3 pm, due: 2027-02-09");
        assert_eq!(t.due, Some((2027, 2, 9)));
        assert_eq!(t.title, "Book review");
        assert_eq!(t.repeat.and_then(|r| r.time), Some((15, 0)));
        assert_eq!(
            one("- [ ] Renew — due 2026-12-15").due,
            Some((2026, 12, 15))
        );
        assert_eq!(
            one("- [ ] fix, due:2026-12-15, p2").due,
            Some((2026, 12, 15))
        );
        // `due` as a plain word stays in the title.
        assert_eq!(
            one("- [ ] pay what is due today").title,
            "pay what is due today"
        );
    }

    #[test]
    fn a_repeating_task_without_a_date_shows_from_today() {
        let t = one("- [ ] Water plants every monday");
        assert_eq!(t.due, None);
        // 2026-12-10 is a Thursday: the first Monday on or after it.
        assert_eq!(t.due_on(TODAY), Some((2026, 12, 14)));
        let f = parse_filter("7 days").unwrap();
        assert!(matches(&f.groups[0].1, &t, "a.md", TODAY));
    }

    #[test]
    fn ticking_a_repeating_task_moves_its_date_and_keeps_it_open() {
        let note = "# Tasks\n- [ ] Walk — repeats every Friday, due:2026-12-11 p1\n- [ ] once";
        let rolled = complete_task(note, 1, (2026, 12, 11)).unwrap();
        assert_eq!(
            rolled,
            "# Tasks\n- [ ] Walk — repeats every Friday, due:2026-12-18 p1\n- [ ] once"
        );
        // A plain task is checked.
        assert_eq!(
            complete_task(note, 2, (2026, 12, 11)).unwrap(),
            "# Tasks\n- [ ] Walk — repeats every Friday, due:2026-12-11 p1\n- [x] once"
        );
        // A repeat with no date gets one written at the end of the line.
        assert_eq!(
            complete_task("- [ ] Stretch every day", 0, (2026, 12, 11)).unwrap(),
            "- [ ] Stretch every day due:2026-12-12"
        );
        // The two-word form moves the date in place.
        assert_eq!(
            complete_task(
                "- [ ] Meet repeats:every 2nd Tuesday at 3 pm, due: 2027-02-09",
                0,
                (2027, 2, 9)
            )
            .unwrap(),
            "- [ ] Meet repeats:every 2nd Tuesday at 3 pm, due: 2027-03-09"
        );
        // A checked repeating task unchecks like any other.
        assert_eq!(
            complete_task("- [x] Walk every day", 0, (2026, 12, 11)).unwrap(),
            "- [ ] Walk every day"
        );
        // A stale tick does nothing.
        assert_eq!(
            complete_task_expecting(note, 2, "Walk", (2026, 12, 11)),
            None
        );
    }

    #[test]
    fn the_repeat_phrase_is_a_chip() {
        let line = "- [ ] Walk every day p1";
        let kinds: Vec<_> = chips(line)
            .iter()
            .map(|c| (c.kind, &line[c.start..c.end]))
            .collect();
        assert_eq!(
            kinds,
            [
                (ChipKind::Repeat, "every day"),
                (ChipKind::Priority(1), "p1")
            ]
        );
    }

    #[test]
    fn title_collapses_spaces() {
        assert_eq!(one("- [ ]   a   due:2026-12-10   b  ").title, "a b");
    }

    #[test]
    fn chips_mark_due_priority_and_tags_with_byte_spans() {
        let line = "- [ ] café 🙂 #travel due:2026-12-10 p1 p4 p3";
        let chips = chips(line);
        let spans: Vec<(&str, ChipKind)> = chips
            .iter()
            .map(|c| (&line[c.start..c.end], c.kind))
            .collect();
        assert_eq!(
            spans,
            [
                ("#travel", ChipKind::Tag),
                ("due:2026-12-10", ChipKind::Due),
                ("p1", ChipKind::Priority(1)),
                ("p3", ChipKind::Priority(3)),
            ]
        );
    }

    #[test]
    fn a_task_after_an_unclosed_quoted_fence_is_read() {
        let note = "> ```\n> unclosed\n\n- [ ] real task\n\n> ```js\n> x\n> ```";
        assert_eq!(tasks_in(note).len(), 1);
        assert_eq!(tasks_in(note)[0].title, "real task");
    }

    #[test]
    fn every_due_word_gets_a_chip_and_an_empty_task_line_is_a_task() {
        let line = "- [ ] a due:2026-12-10 due:2026-12-11";
        let dues = chips(line)
            .iter()
            .filter(|c| c.kind == ChipKind::Due)
            .count();
        assert_eq!(dues, 2);
        // A CRLF line with an empty task is a task, like the one with text.
        assert_eq!(tasks_in("- [ ]\r").len(), 1);
        assert!(tasks_in("- [x]\r").first().is_some_and(|t| t.done));
    }

    #[test]
    fn chips_are_byte_offsets_after_non_ascii() {
        // "été " is 6 bytes (é is two).
        let line = "- [ ] été #x";
        let chip = chips(line)[0];
        assert_eq!((chip.start, chip.end), (12, 14));
        assert_eq!(&line[chip.start..chip.end], "#x");
    }

    #[test]
    fn chips_need_a_task_line() {
        assert!(chips("plain #tag due:2026-12-10 p1").is_empty());
        assert!(chips("- [ ] nothing").is_empty());
    }

    #[test]
    fn fenced_code_is_not_read() {
        let note = "```\n- [ ] in code\n```\n- [ ] real\n~~~\n- [ ] also code\n~~~";
        let tasks = tasks_in(note);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].line, 3);
        assert_eq!(tasks[0].title, "real");
        // A fence with no closing partner opens nothing.
        assert_eq!(tasks_in("```\n- [ ] open").len(), 1);
    }

    #[test]
    fn toggle_flips_the_box_of_the_line() {
        let note = "- [ ] a\n- [x] b\n- c";
        assert_eq!(
            toggle_task(note, 0).as_deref(),
            Some("- [x] a\n- [x] b\n- c")
        );
        assert_eq!(
            toggle_task(note, 1).as_deref(),
            Some("- [ ] a\n- [ ] b\n- c")
        );
        assert_eq!(toggle_task(note, 2), None);
        assert_eq!(toggle_task(note, 9), None);
    }

    #[test]
    fn toggle_keeps_the_rest_of_the_note() {
        assert_eq!(
            toggle_task("- [ ] a\r\nx", 0).as_deref(),
            Some("- [x] a\r\nx")
        );
        assert_eq!(toggle_task("```\n- [ ] a\n```", 1), None);
    }

    #[test]
    fn counts_checked_and_total() {
        assert_eq!(task_counts("- [ ] a\n- [x] b\n- [X] c\n- d"), (2, 3));
        assert_eq!(task_counts("nothing"), (0, 0));
    }

    #[test]
    fn iso_dates_must_exist() {
        assert_eq!(parse_iso("2026-12-10"), Some(TODAY));
        assert_eq!(parse_iso("2024-02-29"), Some((2024, 2, 29)));
        assert_eq!(parse_iso("2026-02-29"), None);
        assert_eq!(parse_iso("2026-13-01"), None);
        assert_eq!(parse_iso("2026-1-01"), None);
        assert_eq!(parse_iso("été-12-10"), None);
    }

    #[test]
    fn day_words_match_their_day() {
        assert!(hit("today", "a.md", "- [ ] x due:2026-12-10"));
        assert!(!hit("today", "a.md", "- [ ] x due:2026-12-11"));
        assert!(hit("tomorrow", "a.md", "- [ ] x due:2026-12-11"));
        assert!(hit("yesterday", "a.md", "- [ ] x due:2026-12-09"));
        assert!(!hit("yesterday", "a.md", "- [ ] x due:2026-12-10"));
    }

    #[test]
    fn overdue_is_before_today() {
        for query in ["overdue", "od"] {
            assert!(hit(query, "a.md", "- [ ] x due:2026-12-09"));
            assert!(!hit(query, "a.md", "- [ ] x due:2026-12-10"));
            assert!(!hit(query, "a.md", "- [ ] x"));
        }
    }

    #[test]
    fn next_days_run_from_today() {
        for query in ["7 days", "next 7 days"] {
            assert!(hit(query, "a.md", "- [ ] x due:2026-12-10"));
            assert!(hit(query, "a.md", "- [ ] x due:2026-12-16"));
            assert!(!hit(query, "a.md", "- [ ] x due:2026-12-17"));
            assert!(!hit(query, "a.md", "- [ ] x due:2026-12-09"));
        }
        assert!(hit("3 days", "a.md", "- [ ] x due:2026-12-12"));
        assert!(!hit("3 days", "a.md", "- [ ] x due:2026-12-13"));
        assert_eq!(error("0 days"), "Unknown filter: 0 days");
    }

    #[test]
    fn no_date_has_no_due_date() {
        for query in ["no date", "no due date"] {
            assert!(hit(query, "a.md", "- [ ] x"));
            assert!(!hit(query, "a.md", "- [ ] x due:2026-12-10"));
        }
    }

    #[test]
    fn due_before_after_and_on_use_the_day_forms() {
        // Strictly before 25 November, after today, on a written day.
        assert!(hit("due before: 25 nov", "a.md", "- [ ] x due:2026-11-24"));
        assert!(!hit("due before: 25 nov", "a.md", "- [ ] x due:2026-11-25"));
        assert!(hit("due before: nov 25", "a.md", "- [ ] x due:2026-11-24"));
        assert!(hit("due after: today", "a.md", "- [ ] x due:2026-12-11"));
        assert!(!hit("due after: today", "a.md", "- [ ] x due:2026-12-10"));
        assert!(hit("due: 2026-11-23", "a.md", "- [ ] x due:2026-11-23"));
        assert!(hit("date: +3 days", "a.md", "- [ ] x due:2026-12-13"));
        assert!(hit("due on: 25 nov", "a.md", "- [ ] x due:2026-11-25"));
        assert!(hit("due: tomorrow", "a.md", "- [ ] x due:2026-12-11"));
        assert!(!hit("due: yesterday", "a.md", "- [ ] x"));
        assert!(hit(
            "due after: yesterday",
            "a.md",
            "- [ ] x due:2026-12-10"
        ));
        // Month names in French and by their first three letters.
        assert!(hit("due: 25 novembre", "a.md", "- [ ] x due:2026-11-25"));
        assert!(hit("due: 25 Nov", "a.md", "- [ ] x due:2026-11-25"));
    }

    #[test]
    fn a_day_that_does_not_exist_is_an_error() {
        assert_eq!(error("due: 2026-02-30"), "Unknown date: 2026-02-30");
        assert_eq!(error("due before: 32 nov"), "Unknown date: 32 nov");
        assert_eq!(error("due: someday"), "Unknown date: someday");
        // A 29 February is a day of this year only in a leap year.
        let filter = parse_filter("due: 29 feb").unwrap();
        let task = one("- [ ] x due:2027-02-28");
        assert!(!matches(&filter.groups[0].1, &task, "a.md", (2027, 1, 1)));
    }

    #[test]
    fn priorities() {
        assert!(hit("p1", "a.md", "- [ ] x p1"));
        assert!(!hit("p1", "a.md", "- [ ] x p2"));
        assert!(hit("no priority", "a.md", "- [ ] x"));
        assert!(hit("p4", "a.md", "- [ ] x p4"));
        assert!(!hit("p4", "a.md", "- [ ] x p3"));
    }

    #[test]
    fn folders_and_note_names() {
        let note = "Projects/todo.md";
        assert!(hit("#Projects", note, "- [ ] x"));
        assert!(hit("#todo", note, "- [ ] x"));
        assert!(hit("#PROJECTS", note, "- [ ] x"));
        // The immediate folder only, without ##.
        assert!(!hit("#Projects", "Projects/Alpha/x.md", "- [ ] x"));
        assert!(hit("#Alpha", "Projects/Alpha/x.md", "- [ ] x"));
        // A note called like the name is picked by # as well.
        assert!(hit("#Projects", "Archive/Projects.md", "- [ ] x"));
        assert!(!hit("#Projects", "Notes.md", "- [ ] x"));
        // ## takes the folder and all its subfolders, not a note of that name.
        assert!(hit("##Projects", "Projects/Alpha/x.md", "- [ ] x"));
        assert!(hit("##Projects", note, "- [ ] x"));
        assert!(!hit("##Projects", "Archive/Projects.md", "- [ ] x"));
        assert!(hit("#Week plan", "Week plan.md", "- [ ] x"));
        assert!(hit("#Week plan & p1", "Week plan.md", "- [ ] x p1"));
        assert_eq!(
            parse_filter("#Week plan & p1").unwrap().groups[0].0,
            "#Week plan & p1"
        );
        assert_eq!(error("#"), "Missing name after #");
    }

    #[test]
    fn labels_wildcards_and_no_labels() {
        assert!(hit("@travel", "a.md", "- [ ] x #travel"));
        assert!(hit("@DESIGN", "a.md", "- [ ] x #design"));
        assert!(!hit("@travel", "a.md", "- [ ] x #travels"));
        assert!(hit("@trav*", "a.md", "- [ ] x #travel-eu"));
        assert!(hit("@trav*", "a.md", "- [ ] x #trav"));
        assert!(!hit("@trav*", "a.md", "- [ ] x #avtrav"));
        assert!(hit("@*el", "a.md", "- [ ] x #travel"));
        assert!(hit("@*", "a.md", "- [ ] x #anything"));
        assert!(hit("no labels", "a.md", "- [ ] x"));
        assert!(!hit("no labels", "a.md", "- [ ] x #a"));
        assert_eq!(error("@"), "Missing label after @");
    }

    #[test]
    fn search_finds_text_in_the_task() {
        assert!(hit("search: spacing", "a.md", "- [ ] Check Spacing rules"));
        assert!(hit("search: SPACING", "a.md", "- [ ] Check spacing rules"));
        assert!(!hit("search: spacing", "a.md", "- [ ] Check margins"));
        assert_eq!(error("search:"), "Missing text after search:");
    }

    #[test]
    fn all_takes_every_open_task_and_done_never_matches() {
        assert!(hit("all", "a.md", "- [ ] x"));
        assert!(hit("view all", "a.md", "- [ ] x due:2026-01-01"));
        assert!(!hit("all", "a.md", "- [x] x"));
        assert!(!hit("!no date", "a.md", "- [x] x"));
        assert!(!hit("!all", "a.md", "- [ ] x"));
    }

    #[test]
    fn precedence_is_not_then_and_then_or() {
        // p1 | (p2 & no date)
        assert!(hit(
            "p1 | p2 & no date",
            "a.md",
            "- [ ] x p1 due:2026-12-10"
        ));
        assert!(hit("p1 | p2 & no date", "a.md", "- [ ] x p2"));
        assert!(!hit(
            "p1 | p2 & no date",
            "a.md",
            "- [ ] x p2 due:2026-12-10"
        ));
        // (!p1) & p2: the first priority word of the line is the one read.
        assert!(hit("!p1 & p2", "a.md", "- [ ] x p2"));
        assert!(!hit("!p1 & p2", "a.md", "- [ ] x p1 p2"));
    }

    #[test]
    fn parentheses_group() {
        let query = "(p1 | p2) & no date";
        assert!(hit(query, "a.md", "- [ ] x p2"));
        assert!(!hit(query, "a.md", "- [ ] x p2 due:2026-12-10"));
        assert!(!hit(query, "a.md", "- [ ] x p3"));
        assert!(hit("!(p1 | p2)", "a.md", "- [ ] x p3"));
        assert!(!hit("!(p1 | p2)", "a.md", "- [ ] x p1"));
        assert!(hit("((p3))", "a.md", "- [ ] x p3"));
        assert!(hit("#Scratch & !(p1)", "Scratch.md", "- [ ] x p2"));
    }

    #[test]
    fn commas_make_separate_lists() {
        let filter = parse_filter("today, overdue").unwrap();
        let labels: Vec<&str> = filter.groups.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["today", "overdue"]);
        let filter = parse_filter("  today ,(p1 | p2)  ").unwrap();
        let labels: Vec<&str> = filter.groups.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["today", "(p1 | p2)"]);
        let task = one("- [ ] x due:2026-12-10");
        let shown = filter
            .groups
            .iter()
            .any(|(_, e)| matches(e, &task, "a.md", TODAY));
        assert!(shown);
        let filter = parse_filter("!no date, no date").unwrap();
        let task = one("- [ ] x");
        let picks: Vec<bool> = filter
            .groups
            .iter()
            .map(|(_, e)| matches(e, &task, "a.md", TODAY))
            .collect();
        assert_eq!(picks, [false, true]);
    }

    #[test]
    fn a_search_keeps_bang_and_parentheses_as_text() {
        assert!(hit("search: wow!", "a.md", "- [ ] wow! done"));
        assert!(hit("search: the (old", "a.md", "- [ ] the (old plan"));
        // The search ends at & | , or ), which still operate.
        assert!(hit("search: wow! & p1", "a.md", "- [ ] wow! p1"));
        assert!(!hit("search: wow! & p1", "a.md", "- [ ] wow!"));
    }

    #[test]
    fn a_backslash_makes_an_operator_part_of_a_name() {
        assert!(hit(r"#Notes \(old\)", "Notes (old)/a.md", "- [ ] x"));
        assert!(!hit(r"#Notes \(old\)", "Notes/a.md", "- [ ] x"));
    }

    #[test]
    fn errors_say_what_is_wrong() {
        assert_eq!(error("(p1 | p2"), "Unbalanced parenthesis");
        assert_eq!(error("p1)"), "Unbalanced parenthesis");
        assert_eq!(error("p1 | "), "Missing term");
        assert_eq!(error("&"), "Missing term");
        assert_eq!(error("()"), "Missing term");
        assert_eq!(error("today,"), "Missing term");
        assert_eq!(error("(p1, p2)"), "No comma inside parentheses");
        assert_eq!(error("today (p1)"), "Missing & or | between two terms");
        assert_eq!(error("foo"), "Unknown filter: foo");
        assert_eq!(error("p1 p2"), "Unknown filter: p1 p2");
        assert_eq!(error(""), "Empty filter");
        assert_eq!(error("   "), "Empty filter");
        let e = parse_filter("p1 | ").unwrap_err();
        assert_eq!(e.at, 5);
        let e = parse_filter("p1 & foo").unwrap_err();
        assert_eq!(e.at, 5);
    }

    #[test]
    fn presets_and_default_parse() {
        assert!(parse_filter(DEFAULT_FILTER).is_ok());
        for (name, query) in PRESETS {
            assert!(parse_filter(query).is_ok(), "{name}: {query}");
        }
        for (what, _) in FILTER_HELP {
            assert!(!what.is_empty());
        }
    }

    #[test]
    fn sort_puts_overdue_first_then_dates_then_undated() {
        let mut second_line = one("- [ ] undated p1");
        second_line.line = 5;
        let mut v = vec![
            ("b.md".to_string(), one("- [ ] undated p1")),
            ("a.md".to_string(), one("- [ ] later due:2026-12-20 p4")),
            ("c.md".to_string(), one("- [ ] overdue due:2026-12-01 p4")),
            ("a.md".to_string(), one("- [ ] same day due:2026-12-20 p1")),
            ("a.md".to_string(), one("- [ ] undated p2")),
            ("a.md".to_string(), one("- [ ] undated p1")),
            ("a.md".to_string(), second_line),
        ];
        sort_tasks(&mut v);
        let titles: Vec<(&str, &str, usize)> = v
            .iter()
            .map(|(p, t)| (p.as_str(), t.title.as_str(), t.line))
            .collect();
        assert_eq!(
            titles,
            [
                ("c.md", "overdue", 0),
                ("a.md", "same day", 0),
                ("a.md", "later", 0),
                ("a.md", "undated", 0),
                ("a.md", "undated", 5),
                ("b.md", "undated", 0),
                ("a.md", "undated", 0),
            ]
        );
    }

    #[test]
    fn glob_matches_any_text_at_each_star() {
        assert!(glob("a*c", "abc"));
        assert!(glob("a*c", "ac"));
        assert!(glob("*b*", "abc"));
        assert!(!glob("a*c", "acb"));
        assert!(!glob("ab*ab", "aba"));
        assert!(glob("ab", "ab"));
        assert!(!glob("ab", "abc"));
    }
}
