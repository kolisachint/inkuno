//! Revisions of a note: explicit versions of its text, saved by a person or an agent. A revision is
//! a complete copy of the note at that moment, in a Markdown file that opens with a front matter
//! block Inkuno writes. Readable by people and by agents as plain files; the diff between two
//! revisions is derived from them, never stored.
//!
//! ```text
//! ---
//! revision: 3
//! parent: 2
//! author: sachin
//! date: 2026-11-14T10:32:00Z
//! kind: checkpoint
//! note: dropped the plugin idea, keep it local-first
//! ---
//! <the note text, byte for byte>
//! ```
//!
//! Pure: no disk here (`platform/revisions.rs` finds the files and their folders).

use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::merge;

/// Where a folder keeps the revisions of its notes, under its root: a vault, or the scratch folder
/// (one layout for both, hidden from the tree). A legacy scratch folder kept them in `.revisions`
/// (`LEGACY_SCRATCH_DIR`), moved here on open.
pub const DIR: &str = ".inkuno/revisions";
/// The folder the scratch folder kept its revisions in before `DIR`, moved on open.
pub const LEGACY_SCRATCH_DIR: &str = ".revisions";
/// The line that opens and closes the front matter.
const FENCE: &str = "---";
/// Unchanged lines shown around each change in a unified diff.
pub const CONTEXT: usize = 3;

/// Why a revision was made. `auto` is taken around each agent write (`inkuno write`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Checkpoint,
    Auto,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Checkpoint => "checkpoint",
            Kind::Auto => "auto",
        }
    }

    fn of_word(word: &str) -> Option<Kind> {
        match word {
            "checkpoint" => Some(Kind::Checkpoint),
            "auto" => Some(Kind::Auto),
            _ => None,
        }
    }
}

/// One saved version of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    /// 1-based.
    pub number: u32,
    /// The revision it was saved after; none for the first.
    pub parent: Option<u32>,
    pub author: String,
    /// UTC, RFC 3339, to the second.
    pub date: String,
    pub kind: Kind,
    /// What changed or was decided. An empty note is the same as none.
    pub note: Option<String>,
    /// The complete note text, as it was.
    pub text: String,
}

/// Why a revision file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file does not open with a `---` line.
    NoHeader,
    /// The header is never closed by a `---` line.
    Unclosed,
    /// A field is missing or unreadable (`revision`, `parent`, `kind`).
    Field(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoHeader => write!(f, "no front matter: the file does not open with ---"),
            Error::Unclosed => write!(f, "the front matter is not closed by ---"),
            Error::Field(field) => write!(f, "the field `{field}` is missing or not valid"),
        }
    }
}

/// Writes a revision file: its front matter, then the text verbatim.
pub fn render(rev: &Revision) -> String {
    let mut out = format!("{FENCE}\nrevision: {}\n", rev.number);
    if let Some(parent) = rev.parent {
        out += &format!("parent: {parent}\n");
    }
    out += &format!("author: {}\n", encode(&rev.author));
    out += &format!("date: {}\n", encode(&rev.date));
    out += &format!("kind: {}\n", rev.kind.word());
    if let Some(note) = rev.note.as_deref().filter(|note| !note.is_empty()) {
        out += &format!("note: {}\n", encode(note));
    }
    out += FENCE;
    out += "\n";
    out += &rev.text;
    out
}

/// The front matter of a revision: every field of `Revision` but the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub number: u32,
    pub parent: Option<u32>,
    pub author: String,
    pub date: String,
    pub kind: Kind,
    pub note: Option<String>,
}

impl Header {
    /// The revision this header belongs to, with its text.
    pub fn with_text(self, text: String) -> Revision {
        Revision {
            number: self.number,
            parent: self.parent,
            author: self.author,
            date: self.date,
            kind: self.kind,
            note: self.note,
            text,
        }
    }
}

impl Revision {
    /// The front matter of this revision, without its text.
    pub fn head(&self) -> Header {
        Header {
            number: self.number,
            parent: self.parent,
            author: self.author.clone(),
            date: self.date.clone(),
            kind: self.kind,
            note: self.note.clone(),
        }
    }
}

/// Reads a revision file. Unknown front matter keys are ignored; `author` and `date` default when
/// missing, `kind` to a checkpoint. The text is everything after the closing `---` line.
pub fn parse(file: &str) -> Result<Revision, Error> {
    let (head, at) = parse_header(file)?;
    Ok(head.with_text(file[at..].to_string()))
}

/// Reads the front matter at the start of a revision file, and the byte where its text starts (the
/// line after the closing `---`). Only the head of a file is needed: the text is not looked at, so
/// a file cut after its header reads the same.
pub fn parse_header(file: &str) -> Result<(Header, usize), Error> {
    let mut lines = file.split_inclusive('\n');
    let open = lines.next().ok_or(Error::NoHeader)?;
    if bare(open) != FENCE {
        return Err(Error::NoHeader);
    }
    let mut offset = open.len();
    let mut fields: Vec<(&str, &str)> = Vec::new();
    let mut closed = false;
    for line in lines {
        offset += line.len();
        let line = bare(line);
        if line == FENCE {
            closed = true;
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            fields.push((key.trim(), value.trim()));
        }
    }
    if !closed {
        return Err(Error::Unclosed);
    }
    let get = |key: &str| fields.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let number = get("revision")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| *n >= 1)
        .ok_or(Error::Field("revision"))?;
    let parent = match get("parent") {
        None => None,
        Some(v) => Some(
            v.parse::<u32>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or(Error::Field("parent"))?,
        ),
    };
    let kind = match get("kind") {
        None => Kind::Checkpoint,
        Some(v) => Kind::of_word(v).ok_or(Error::Field("kind"))?,
    };
    let author = get("author")
        .map(decode)
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let date = get("date").map(decode).unwrap_or_default();
    let note = get("note").map(decode).filter(|n| !n.is_empty());
    let head = Header {
        number,
        parent,
        author,
        date,
        kind,
        note,
    };
    Ok((head, offset))
}

/// A line without its line ending (`\n` or `\r\n`).
fn bare(line: &str) -> &str {
    line.strip_suffix('\n')
        .map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

/// A front matter value, written plain when it reads back as it is, else as a quoted string with
/// escapes, so that any text (colons, quotes, line breaks, Unicode) round-trips on one line.
pub fn encode(value: &str) -> String {
    let plain = !value.is_empty()
        && value.trim() == value
        && !value.starts_with('"')
        && !value.chars().any(char::is_control);
    if plain {
        return value.to_string();
    }
    let mut out = String::from('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The value of a front matter field: a quoted string is unescaped, anything else is taken as it
/// is. A quoted value that does not read as one is taken as it is too (a hand-edited file).
pub fn decode(raw: &str) -> String {
    raw.strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .and_then(unescape)
        .unwrap_or_else(|| raw.to_string())
}

fn unescape(inner: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return None,
            '\\' => match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    Some(out)
}

/// The file name of revision `number`: `0001.md`, and wider past 9999.
pub fn file_name(number: u32) -> String {
    format!("{number:04}.md")
}

/// The revision number a file name stands for (`0003.md` is 3); `None` for any other name.
pub fn number_of(name: &str) -> Option<u32> {
    let digits = name.strip_suffix(".md")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok().filter(|n| *n >= 1)
}

/// The number of the next revision, after the ones already saved.
pub fn next_number(saved: impl IntoIterator<Item = u32>) -> u32 {
    saved.into_iter().max().map_or(1, |last| last + 1)
}

/// The folder of the revisions of `path` (a note, or a folder whose notes have revisions): the same
/// path under `root/DIR`, so `ideas/plan.md` is `<folder>/.inkuno/revisions/ideas/plan.md`.
/// `None` when `path` is not inside `root`, or when what follows `root` climbs out of `root/DIR`
/// (a `..`, a root or a prefix component): the folder would then be a place the folder does not own.
pub fn folder(root: &Path, path: &Path) -> Option<PathBuf> {
    let rel = path.strip_prefix(root).ok()?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    let inside = rel
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside {
        return None;
    }
    Some(root.join(DIR).join(rel))
}

/// Which way the text of two revisions differs, by line, in the two renderings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Standard unified diff, with the revisions as `a/<name>@<n>` and `b/<name>@<m>`.
    Unified,
    /// CriticMarkup over the whole text: `{--removed--}` and `{++added++}`.
    Critic,
}

impl Format {
    pub fn of_word(word: &str) -> Option<Format> {
        match word {
            "unified" => Some(Format::Unified),
            "critic" => Some(Format::Critic),
            _ => None,
        }
    }
}

/// The unified diff from `old` to `new`, labelled `name@old_label` and `name@new_label`. Empty when
/// the texts are the same. Three lines of context, as `diff -u` (and `patch`) read it.
pub fn unified(name: &str, old_label: &str, new_label: &str, old: &str, new: &str) -> String {
    let changes = merge::hunks(&merge::lines(old), &merge::lines(new));
    if changes.is_empty() {
        return String::new();
    }
    let (a, b) = (merge::lines(old), merge::lines(new));
    // Each change with its context; neighbours closer than twice the context become one block.
    // The lines between two changes are the same in both texts, so the context is counted once.
    let mut blocks: Vec<(usize, usize, usize, usize, Vec<usize>)> = Vec::new();
    for (k, change) in changes.iter().enumerate() {
        let before = match k {
            0 => change.base.start,
            _ => change.base.start - changes[k - 1].base.end,
        }
        .min(CONTEXT);
        let after = match changes.get(k + 1) {
            Some(next) => next.base.start - change.base.end,
            None => a.len() - change.base.end,
        }
        .min(CONTEXT);
        let (os, oe) = (change.base.start - before, change.base.end + after);
        let (ns, ne) = (change.side.start - before, change.side.end + after);
        match blocks.last_mut() {
            Some(last) if os <= last.1 => {
                last.1 = oe;
                last.3 = ne;
                last.4.push(k);
            }
            _ => blocks.push((os, oe, ns, ne, vec![k])),
        }
    }
    let mut out = format!("--- a/{name}@{old_label}\n+++ b/{name}@{new_label}\n");
    for (os, oe, ns, ne, members) in blocks {
        // `start,count`; the count is left out when it is one, and an empty range names the
        // line before it (0 at the top), as `diff -u` does.
        let range = |start: usize, end: usize| {
            let count = end - start;
            match (count, start) {
                (1, _) => format!("{}", start + 1),
                (0, _) => format!("{start},0"),
                _ => format!("{},{count}", start + 1),
            }
        };
        out += &format!("@@ -{} +{} @@\n", range(os, oe), range(ns, ne));
        let mut i = os;
        for k in members {
            let change = &changes[k];
            for line in &a[i..change.base.start] {
                out += &marked(' ', line);
            }
            for line in &a[change.base.start..change.base.end] {
                out += &marked('-', line);
            }
            for line in &b[change.side.start..change.side.end] {
                out += &marked('+', line);
            }
            i = change.base.end;
        }
        for line in &a[i..oe] {
            out += &marked(' ', line);
        }
    }
    out
}

/// One line of a unified diff; a line without its end gets the marker `patch` expects.
fn marked(sign: char, line: &str) -> String {
    match line.strip_suffix('\n') {
        Some(body) => format!("{sign}{body}\n"),
        None => format!("{sign}{line}\n\\ No newline at end of file\n"),
    }
}

/// The text with its changes marked in CriticMarkup, line by line: a removed line is wrapped in
/// `{--…--}`, an added one in `{++…++}`, the others are kept. A line keeps its line ending outside
/// the markup. Empty change lists give the text unchanged.
pub fn critic(old: &str, new: &str) -> String {
    let changes = merge::hunks(&merge::lines(old), &merge::lines(new));
    let (a, b) = (merge::lines(old), merge::lines(new));
    let mut out = String::new();
    let mut i = 0;
    for change in &changes {
        for line in &a[i..change.base.start] {
            out += line;
        }
        for line in &a[change.base.start..change.base.end] {
            out += &wrapped("{--", "--}", line);
        }
        for line in &b[change.side.start..change.side.end] {
            out += &wrapped("{++", "++}", line);
        }
        i = change.base.end;
    }
    for line in &a[i..] {
        out += line;
    }
    out
}

/// A line inside CriticMarkup, its line ending (if any) after the closing mark.
fn wrapped(open: &str, close: &str, line: &str) -> String {
    match line.strip_suffix('\n') {
        Some(body) => format!("{open}{body}{close}\n"),
        None => format!("{open}{line}{close}"),
    }
}

/// Renders the difference between two texts in `format`.
pub fn diff(
    format: Format,
    name: &str,
    old_label: &str,
    new_label: &str,
    old: &str,
    new: &str,
) -> String {
    match format {
        Format::Unified => unified(name, old_label, new_label, old, new),
        Format::Critic => critic(old, new),
    }
}

/// What the Versions panel shows of a version on its row: `#12 · sachin`, then `· <auto>` for an
/// automatic version (`auto` is the word for it, translated by the caller) and `· <note>` when it
/// has one.
pub fn row_name(rev: &Header, auto: &str) -> String {
    let mut name = format!("#{} · {}", rev.number, rev.author);
    if rev.kind == Kind::Auto {
        name += &format!(" · {auto}");
    }
    if let Some(note) = rev.note.as_deref().filter(|note| !note.is_empty()) {
        name += &format!(" · {note}");
    }
    name
}

/// A version's date as the Versions panel shows it, in local time to the minute: `2026-11-14 11:32`.
/// `local` gives the local (year, month, day, hour, minute) of a Unix time. A date that is not
/// RFC 3339 UTC (hand-edited, short, or with a character that is not a digit) is shown as it is.
pub fn local_date(date: &str, local: impl Fn(i64) -> (i32, u32, u32, u32, u32)) -> String {
    match unix_of(date) {
        Some(unix) => {
            let (year, month, day, hour, minute) = local(unix);
            format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
        }
        None => date.to_string(),
    }
}

/// Why a version cannot be compared with the note's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareError {
    /// The note's text is the version's: there is nothing to show.
    Unchanged,
    /// The version or the note holds pending changes (or their marks): they are accepted or rejected first.
    Pending,
}

/// The compare of a version's text with the note's text now: the version's text, with each
/// difference written as a pending change (the lines the version had and the note lost are removed,
/// the new ones are added), so that the drawing of pending changes colours it. Pure: `pending::propose`
/// does the work.
pub fn compare(version: &str, now: &str) -> Result<String, CompareError> {
    use crate::pending::{Refusal, propose};
    propose(version, version, now).map_err(|refusal| match refusal {
        Refusal::NothingChanged => CompareError::Unchanged,
        _ => CompareError::Pending,
    })
}

/// The author of the revisions a person makes when none is chosen: `INKUNO_AUTHOR`, else the OS
/// user name (`USER`, then `USERNAME`), else `unknown`. `env` reads a variable.
pub fn default_author(env: impl Fn(&str) -> Option<String>) -> String {
    ["INKUNO_AUTHOR", "USER", "USERNAME"]
        .into_iter()
        .find_map(|key| {
            env(key)
                .map(|value| clean_author(&value))
                .filter(|a| !a.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// An author on one line: control characters become spaces, runs of whitespace collapse to one
/// space, the ends are trimmed. Empty stays empty (see `author_or_unknown`).
pub fn clean_author(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The author a revision or a comment carries for a chosen name: the name cleaned
/// (`clean_author`), `unknown` when nothing is left.
pub fn author_or_unknown(name: &str) -> String {
    Some(clean_author(name))
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Days since 1970-01-01 to (year, month, day), in the proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The civil date (year, month, day) of a day count since 1970-01-01: the inverse of `civil`.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from(if month > 2 { month - 3 } else { month + 9 });
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The fields of a Unix time in UTC: year, month, day, hour, minute. The same fields `clock::local`
/// gives, for a platform that has no local time.
pub fn utc_parts(unix: i64) -> (i32, u32, u32, u32, u32) {
    let (year, month, day) = civil(unix.div_euclid(86_400));
    let rest = unix.rem_euclid(86_400);
    (
        year as i32,
        month,
        day,
        (rest / 3600) as u32,
        (rest % 3600 / 60) as u32,
    )
}

/// A date as RFC 3339 UTC (`2026-11-14T10:32:00Z`, the seconds optional) read back as Unix seconds.
/// `None` for any other text, or a date that is not a day of the calendar.
pub fn unix_of(date: &str) -> Option<i64> {
    fn digits(text: &str, len: usize) -> Option<i64> {
        (text.len() == len && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    }
    let (day, time) = date.strip_suffix('Z')?.split_once('T')?;
    let mut parts = day.split('-');
    let (year, month, mday) = (
        digits(parts.next()?, 4)?,
        digits(parts.next()?, 2)?,
        digits(parts.next()?, 2)?,
    );
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&mday) {
        return None;
    }
    let mut clock = time.split(':');
    let hour = digits(clock.next()?, 2)?;
    let minute = digits(clock.next()?, 2)?;
    let second = match clock.next() {
        Some(text) => digits(text, 2)?,
        None => 0,
    };
    if clock.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let (month, mday) = (month as u32, mday as u32);
    let days = days_from_civil(year, month, mday);
    // A day the calendar does not have (30 February) reads back as another day: refused.
    if civil(days) != (year, month, mday) {
        return None;
    }
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// A Unix time as UTC RFC 3339 to the second: `2026-11-14T10:32:00Z`.
pub fn rfc3339(unix: i64) -> String {
    let (year, month, day) = civil(unix.div_euclid(86_400));
    let rest = unix.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The most a header may take on disk: a revision's front matter is a few lines, so a file that has
/// no closing line within this many bytes is not read further.
pub const HEADER_LIMIT: usize = 16 * 1024;

/// Whether the first bytes of a revision file, read so far, hold its closing `---` line: a later line
/// than the first, ended by its line break, that reads `---` (a `\r` before the break is allowed). The
/// bytes may stop inside a line or inside a character: an unfinished line closes nothing.
pub fn header_closed(head: &[u8]) -> bool {
    let mut lines = head.split_inclusive(|b| *b == b'\n');
    lines.next();
    lines.any(|line| {
        line.strip_suffix(b"\n")
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
            .is_some_and(|line| line == FENCE.as_bytes())
    })
}

/// The revision a save writes: numbered after the `saved` numbers, its parent the latest of them.
/// `None` when `latest_text` (the text of that latest revision) is `text` already: an unchanged
/// note makes no file. `unix` is the time of the save.
pub fn prepare(
    saved: &[u32],
    latest_text: Option<&str>,
    author: &str,
    unix: i64,
    kind: Kind,
    memo: Option<&str>,
    text: &str,
) -> Option<Revision> {
    let latest = saved.iter().copied().max();
    if latest.is_some() && latest_text == Some(text) {
        return None;
    }
    Some(Revision {
        number: next_number(saved.iter().copied()),
        parent: latest,
        author: author.to_string(),
        date: rfc3339(unix),
        kind,
        note: memo.map(str::to_string),
        text: text.to_string(),
    })
}

/// The notes of the two automatic revisions a restore of version `number` saves: the text before it,
/// then the restored text. `pending` when the restored text is proposed as pending changes rather
/// than written.
pub fn restore_memos(number: u32, pending: bool) -> (String, String) {
    let after = match pending {
        true => format!("version {number} restored, pending"),
        false => format!("version {number} restored"),
    };
    (format!("before restoring version {number}"), after)
}

/// One entry of the folders Purge Revisions empties, for `purge_plan`: its path relative to the
/// folder's root (`.inkuno/revisions/ideas/plan.md/0001.md`), and whether it is a folder (a link is
/// not one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeEntry {
    pub path: String,
    pub dir: bool,
}

/// What Purge Revisions deletes, from every entry (at any depth) of `DIR` and of the trash's revision
/// bin: the entries directly under either that hold revision files (a folder holding at least one at
/// any depth, or a revision file itself), then `DIR` itself when nothing stays in it (the bin stays:
/// it marks the trash as made by this layout). With how many versions go. Anything else stays.
pub fn purge_plan(entries: &[PurgeEntry]) -> (Vec<String>, usize) {
    let bin = format!("{}/{}", crate::trash::DIR, crate::trash::REVISIONS);
    let mut delete = Vec::new();
    let mut count = 0;
    for root in [DIR, bin.as_str()] {
        let under = |path: &'_ str| -> Option<String> {
            Some(path.strip_prefix(root)?.strip_prefix('/')?.to_string())
        };
        let mut stays = false;
        for top in entries
            .iter()
            .filter(|e| under(&e.path).is_some_and(|r| !r.contains('/')))
        {
            let versions = match top.dir {
                true => {
                    let inside = format!("{}/", top.path);
                    entries
                        .iter()
                        .filter(|e| !e.dir && e.path.starts_with(&inside))
                        .filter(|e| number_of(e.path.rsplit('/').next().unwrap_or("")).is_some())
                        .count()
                }
                false => usize::from(number_of(&under(&top.path).unwrap_or_default()).is_some()),
            };
            match versions {
                0 => stays = true,
                n => {
                    count += n;
                    delete.push(top.path.clone());
                }
            }
        }
        if root == DIR && !stays {
            delete.push(DIR.to_string());
        }
    }
    (delete, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rev(number: u32, text: &str) -> Revision {
        Revision {
            number,
            parent: number.checked_sub(1).filter(|n| *n >= 1),
            author: "sachin".into(),
            date: "2026-11-14T10:32:00Z".into(),
            kind: Kind::Checkpoint,
            note: None,
            text: text.into(),
        }
    }

    fn round_trip(text: &str, note: Option<&str>, author: &str) {
        let original = Revision {
            note: note.map(str::to_string),
            author: author.into(),
            ..rev(2, text)
        };
        let back = parse(&render(&original)).unwrap();
        assert_eq!(back, original, "text {text:?}, note {note:?}");
    }

    #[test]
    fn a_header_closes_on_a_whole_fence_line_after_the_first() {
        assert!(header_closed(b"---\nrevision: 1\n---\ntext"));
        assert!(header_closed(b"---\r\nrevision: 1\r\n---\r\n"));
        assert!(!header_closed(b"---\nrevision: 1\n"));
        assert!(!header_closed(b"---\n"));
        // An unfinished line may become `----`: it closes nothing yet.
        assert!(!header_closed(b"---\nrevision: 1\n---"));
        // Bytes cut inside a character are not an error.
        assert!(!header_closed(&"---\nauthor: é".as_bytes()[..14]));
        assert!(header_closed(
            &[b"---\nauthor: \xC3\n---\n".as_slice()].concat()
        ));
    }

    #[test]
    fn a_save_is_numbered_after_the_latest_and_skips_an_unchanged_text() {
        let made = prepare(
            &[2, 1],
            Some("old\n"),
            "ana",
            0,
            Kind::Auto,
            Some("memo"),
            "new\n",
        )
        .unwrap();
        assert_eq!(made.number, 3);
        assert_eq!(made.parent, Some(2));
        assert_eq!(made.date, "1970-01-01T00:00:00Z");
        assert_eq!(made.note.as_deref(), Some("memo"));
        assert_eq!(
            prepare(&[1], Some("same"), "a", 0, Kind::Auto, None, "same"),
            None
        );
        // An unreadable latest text never skips the save.
        assert_eq!(
            prepare(&[1], None, "a", 0, Kind::Auto, None, "x")
                .unwrap()
                .number,
            2
        );
        let first = prepare(&[], None, "a", 0, Kind::Checkpoint, None, "").unwrap();
        assert_eq!((first.number, first.parent), (1, None));
    }

    #[test]
    fn a_restore_names_its_two_revisions() {
        assert_eq!(
            restore_memos(4, false),
            (
                "before restoring version 4".into(),
                "version 4 restored".into()
            )
        );
        assert_eq!(restore_memos(4, true).1, "version 4 restored, pending");
    }

    #[test]
    fn a_purge_takes_what_holds_versions_and_keeps_the_rest() {
        let e = |path: &str, dir: bool| PurgeEntry {
            path: path.into(),
            dir,
        };
        let entries = [
            e(".inkuno/revisions/Plan.md", true),
            e(".inkuno/revisions/Plan.md/0001.md", false),
            e(".inkuno/revisions/Plan.md/0002.md", false),
            e(".inkuno/revisions/ideas", true),
            e(".inkuno/revisions/ideas/Deep.md", true),
            e(".inkuno/revisions/ideas/Deep.md/0001.md", false),
            e(".inkuno/revisions/stray.txt", false),
            e(".inkuno/revisions/empty", true),
            e(".inkuno/trash/.revisions/Gone.md", true),
            e(".inkuno/trash/.revisions/Gone.md/0001.md", false),
            e(".inkuno/trash/.revisions/0003.md", false),
            e(".inkuno/trash/.revisions/keep.txt", false),
            e(".inkuno/trash/Other.md", false),
        ];
        let (delete, count) = purge_plan(&entries);
        assert_eq!(count, 5);
        assert_eq!(
            delete,
            [
                ".inkuno/revisions/Plan.md",
                ".inkuno/revisions/ideas",
                ".inkuno/trash/.revisions/Gone.md",
                ".inkuno/trash/.revisions/0003.md",
            ]
        );
        // Nothing stays in the revisions folder: it goes too.
        let (delete, count) = purge_plan(&entries[..3]);
        assert_eq!(count, 2);
        assert_eq!(delete, [".inkuno/revisions/Plan.md", ".inkuno/revisions"]);
    }

    #[test]
    fn writes_the_documented_front_matter() {
        let text = render(&Revision {
            note: Some("dropped the plugin idea, keep it local-first".into()),
            ..rev(3, "# Plan\n")
        });
        assert_eq!(
            text,
            "---\nrevision: 3\nparent: 2\nauthor: sachin\ndate: 2026-11-14T10:32:00Z\n\
             kind: checkpoint\nnote: dropped the plugin idea, keep it local-first\n---\n# Plan\n"
        );
    }

    #[test]
    fn the_first_revision_has_no_parent() {
        let text = render(&rev(1, "a"));
        assert!(!text.contains("parent:"), "{text}");
        assert_eq!(parse(&text).unwrap().parent, None);
    }

    #[test]
    fn round_trips_the_text_byte_for_byte() {
        for text in [
            "",
            "\n",
            "plain\n",
            "no final newline",
            // The note starts with its own front matter: it is only body here.
            "---\ntitle: Old\n---\n# Note\n",
            // Lines that are the fence, inside the body.
            "a\n---\nb\n---\n",
            "---\n---\n",
            "CRLF\r\nline\r\n",
            "tabs\tand  spaces  \n",
            "Ünïcödé 🦀 日本語\n",
            "\"quoted\" and \\ backslash\n",
        ] {
            round_trip(text, None, "sachin");
            let back = parse(&render(&rev(4, text))).unwrap();
            assert_eq!(back.text, text);
        }
    }

    #[test]
    fn round_trips_tricky_notes_and_authors() {
        for note in [
            "colons: everywhere: here",
            "a \"quoted\" word",
            "two\nlines",
            "  spaces around  ",
            "\"starts with a quote",
            "---",
            "key: value",
            "tab\there",
            "back\\slash",
            "Ünïcödé 🦀",
            "control\u{1}char",
        ] {
            round_trip("body\n", Some(note), "sachin");
        }
        round_trip("body\n", None, "Sachin Kolisetty");
        round_trip("body\n", None, "name: with colon");
        round_trip("body\n", None, "multi\nline author");
    }

    #[test]
    fn an_empty_note_is_no_note() {
        let original = Revision {
            note: Some(String::new()),
            ..rev(1, "x")
        };
        let text = render(&original);
        assert!(!text.contains("note:"));
        assert_eq!(parse(&text).unwrap().note, None);
    }

    #[test]
    fn a_quoted_note_is_written_with_escapes_on_one_line() {
        let text = render(&Revision {
            note: Some("first\nsecond \"x\"".into()),
            ..rev(1, "x")
        });
        assert!(
            text.contains("note: \"first\\nsecond \\\"x\\\"\"\n"),
            "{text}"
        );
        assert_eq!(text.lines().filter(|l| l.starts_with("note:")).count(), 1);
    }

    #[test]
    fn reads_unknown_keys_and_missing_optional_fields() {
        let file = "---\nrevision: 5\nfuture: whatever: it is\nkind: checkpoint\n---\nbody";
        let rev = parse(file).unwrap();
        assert_eq!(rev.number, 5);
        assert_eq!(rev.parent, None);
        assert_eq!(rev.author, "unknown");
        assert_eq!(rev.date, "");
        assert_eq!(rev.note, None);
        assert_eq!(rev.text, "body");
    }

    #[test]
    fn reads_and_writes_both_kinds_of_revision() {
        let file = "---\nrevision: 2\nkind: auto\n---\n";
        assert_eq!(parse(file).unwrap().kind, Kind::Auto);
        assert!(
            render(&Revision {
                kind: Kind::Auto,
                ..rev(2, "x")
            })
            .contains("kind: auto\n")
        );
        assert_eq!(Kind::Checkpoint.word(), "checkpoint");
        assert_eq!(Kind::Auto.word(), "auto");
    }

    #[test]
    fn reads_crlf_fences_and_keeps_the_body_as_it_is() {
        let file = "---\r\nrevision: 1\r\nauthor: x\r\n---\r\nbody\r\n";
        let rev = parse(file).unwrap();
        assert_eq!(rev.author, "x");
        assert_eq!(rev.text, "body\r\n");
    }

    #[test]
    fn refuses_files_that_are_not_revisions() {
        assert_eq!(parse("# just a note\n"), Err(Error::NoHeader));
        assert_eq!(parse(""), Err(Error::NoHeader));
        assert_eq!(parse("---\nrevision: 1\n"), Err(Error::Unclosed));
        assert_eq!(
            parse("---\nauthor: x\n---\n"),
            Err(Error::Field("revision"))
        );
        assert_eq!(
            parse("---\nrevision: 0\n---\n"),
            Err(Error::Field("revision"))
        );
        assert_eq!(
            parse("---\nrevision: 1\nparent: two\n---\n"),
            Err(Error::Field("parent"))
        );
        assert_eq!(
            parse("---\nrevision: 1\nkind: manual\n---\n"),
            Err(Error::Field("kind"))
        );
    }

    #[test]
    fn a_header_is_read_without_the_text_and_says_where_it_ends() {
        let file = render(&Revision {
            note: Some("kept: local".into()),
            kind: Kind::Auto,
            ..rev(4, "# Plan\n---\nnot a closing line\n")
        });
        let (head, at) = parse_header(&file).unwrap();
        let expected = Header {
            kind: Kind::Auto,
            note: Some("kept: local".into()),
            ..rev(4, "").head()
        };
        assert_eq!(head, expected);
        assert_eq!(&file[at..], "# Plan\n---\nnot a closing line\n");
        // The header alone, cut after its closing line, reads the same.
        let cut = &file[..at];
        assert_eq!(parse_header(cut).unwrap().0, head);
        // A cut inside the header is not a revision.
        assert_eq!(
            parse_header(&file[..file.find("kind:").unwrap()]).unwrap_err(),
            Error::Unclosed
        );
    }

    #[test]
    fn a_broken_header_is_reported_by_its_field() {
        assert_eq!(parse_header("").unwrap_err(), Error::NoHeader);
        assert_eq!(parse_header("# Plan\n").unwrap_err(), Error::NoHeader);
        assert_eq!(
            parse_header("---\nrevision: 2\nauthor: ana\n").unwrap_err(),
            Error::Unclosed
        );
        assert_eq!(
            parse_header("---\nauthor: ana\n---\n").unwrap_err(),
            Error::Field("revision")
        );
        assert_eq!(
            parse_header("---\nrevision: 2\nkind: draft\n---\n").unwrap_err(),
            Error::Field("kind")
        );
        assert_eq!(
            parse_header("---\nrevision: 2\nparent: 0\n---\n").unwrap_err(),
            Error::Field("parent")
        );
    }

    #[test]
    fn numbers_files_and_the_next_revision() {
        assert_eq!(file_name(1), "0001.md");
        assert_eq!(file_name(42), "0042.md");
        assert_eq!(file_name(12_345), "12345.md");
        assert_eq!(number_of("0003.md"), Some(3));
        assert_eq!(number_of("12345.md"), Some(12_345));
        assert_eq!(number_of("0000.md"), None);
        assert_eq!(number_of("notes.md"), None);
        assert_eq!(number_of("0003.txt"), None);
        assert_eq!(number_of(".0003.md.tmp"), None);
        assert_eq!(next_number([]), 1);
        assert_eq!(next_number([1, 2, 7]), 8);
    }

    #[test]
    fn maps_vault_and_scratch_notes_to_their_folders() {
        let vault = Path::new("/home/a/vault");
        assert_eq!(
            folder(vault, &vault.join("ideas/plan.md")),
            Some(PathBuf::from(
                "/home/a/vault/.inkuno/revisions/ideas/plan.md"
            ))
        );
        assert_eq!(
            folder(vault, &vault.join("Top.md")),
            Some(PathBuf::from("/home/a/vault/.inkuno/revisions/Top.md"))
        );
        // The scratch folder has the same layout as a vault.
        let scratch = Path::new("/home/a/.config/inkuno/scratch");
        assert_eq!(
            folder(scratch, &scratch.join("2026-11-14-103200.md")),
            Some(PathBuf::from(
                "/home/a/.config/inkuno/scratch/.inkuno/revisions/2026-11-14-103200.md"
            ))
        );
        assert_eq!(folder(vault, Path::new("/elsewhere/x.md")), None);
        assert_eq!(folder(vault, vault), None);
    }

    #[test]
    fn refuses_a_path_that_climbs_out_of_the_vault_folder() {
        let vault = Path::new("/home/a/vault");
        // `..` after the vault root would land outside `.inkuno/revisions`: nothing is mapped.
        assert_eq!(folder(vault, &vault.join("sub/../../outside/x.md")), None);
        assert_eq!(folder(vault, &vault.join("sub/../../../../x.md")), None);
        assert_eq!(folder(vault, &vault.join("a/../b.md")), None);
        // A plain path under the vault is still mapped.
        assert_eq!(
            folder(vault, &vault.join("ideas/plan.md")),
            Some(PathBuf::from(
                "/home/a/vault/.inkuno/revisions/ideas/plan.md"
            ))
        );
    }

    #[test]
    fn the_author_comes_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(
            default_author(env(&[("INKUNO_AUTHOR", " ana "), ("USER", "root")])),
            "ana"
        );
        assert_eq!(default_author(env(&[("USER", "sachin")])), "sachin");
        assert_eq!(default_author(env(&[("USERNAME", "Kim")])), "Kim");
        // An empty or unreadable value is no value.
        assert_eq!(
            default_author(env(&[("INKUNO_AUTHOR", "  "), ("USER", "bo\nb")])),
            "bo b"
        );
        assert_eq!(default_author(env(&[])), "unknown");
        assert_eq!(clean_author("a\tb"), "a b");
        // Runs of whitespace collapse, as the iOS setting typed them.
        assert_eq!(clean_author("  Ana   Kim  "), "Ana Kim");
        assert_eq!(clean_author("a\r\nb"), "a b");
        assert_eq!(clean_author("   "), "");
        assert_eq!(clean_author("Sachin Kolisetty"), "Sachin Kolisetty");
        assert_eq!(author_or_unknown(" \n "), "unknown");
        assert_eq!(author_or_unknown("  Ana Kim "), "Ana Kim");
    }

    #[test]
    fn formats_dates_in_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(-1), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn unified_diff_has_headers_and_three_lines_of_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\nfour\n5\n6\n7\n8\n9\n";
        assert_eq!(
            unified("plan.md", "1", "current", old, new),
            "--- a/plan.md@1\n+++ b/plan.md@current\n@@ -1,7 +1,7 @@\n 1\n 2\n 3\n-4\n+four\n 5\n 6\n 7\n"
        );
    }

    #[test]
    fn unified_diff_counts_insertions_and_deletions() {
        let old = "a\nb\n";
        assert_eq!(
            unified("n.md", "1", "2", old, "a\nnew\nb\n"),
            "--- a/n.md@1\n+++ b/n.md@2\n@@ -1,2 +1,3 @@\n a\n+new\n b\n"
        );
        assert_eq!(
            unified("n.md", "1", "2", "x\n", ""),
            "--- a/n.md@1\n+++ b/n.md@2\n@@ -1 +0,0 @@\n-x\n"
        );
        assert_eq!(
            unified("n.md", "1", "2", "", "x\n"),
            "--- a/n.md@1\n+++ b/n.md@2\n@@ -0,0 +1 @@\n+x\n"
        );
    }

    #[test]
    fn unified_diff_merges_changes_that_share_context() {
        let old: Vec<String> = (1..=20).map(|i| format!("{i}\n")).collect();
        let edit = |lines: &[(usize, &str)]| {
            let mut new = old.clone();
            for (at, text) in lines {
                new[*at - 1] = format!("{text}\n");
            }
            new.concat()
        };
        let old = old.concat();
        // Lines 3 and 9 leave five unchanged lines between them: the context meets, one block.
        let near = unified("n.md", "1", "2", &old, &edit(&[(3, "three"), (9, "nine")]));
        assert_eq!(near.matches("\n@@ ").count(), 1, "{near}");
        // Lines 2 and 19 are far apart: two blocks.
        let far = unified(
            "n.md",
            "1",
            "2",
            &old,
            &edit(&[(2, "two"), (19, "nineteen")]),
        );
        assert_eq!(far.matches("\n@@ ").count(), 2, "{far}");
    }

    #[test]
    fn unified_diff_is_empty_when_nothing_changed() {
        assert_eq!(unified("n.md", "1", "2", "same\n", "same\n"), "");
    }

    #[test]
    fn unified_diff_marks_a_missing_final_newline() {
        let out = unified("n.md", "1", "2", "a\nb", "a\nb\n");
        assert_eq!(
            out,
            "--- a/n.md@1\n+++ b/n.md@2\n@@ -1,2 +1,2 @@\n a\n-b\n\\ No newline at end of file\n+b\n"
        );
    }

    #[test]
    fn critic_marks_removed_and_added_lines() {
        assert_eq!(
            critic("keep\nold\nend\n", "keep\nnew\nend\n"),
            "keep\n{--old--}\n{++new++}\nend\n"
        );
        assert_eq!(critic("a\n", "a\n"), "a\n");
        assert_eq!(critic("", "x\n"), "{++x++}\n");
        assert_eq!(critic("x\n", ""), "{--x--}\n");
        assert_eq!(critic("a\n", "a\nb"), "a\n{++b++}");
    }

    #[test]
    fn the_format_words_are_unified_and_critic() {
        assert_eq!(Format::of_word("unified"), Some(Format::Unified));
        assert_eq!(Format::of_word("critic"), Some(Format::Critic));
        assert_eq!(Format::of_word("html"), None);
        assert_eq!(
            diff(Format::Critic, "n.md", "1", "2", "a\n", "b\n"),
            "{--a--}\n{++b++}\n"
        );
    }

    #[test]
    fn a_row_says_the_number_the_author_the_kind_and_the_note() {
        assert_eq!(row_name(&rev(12, "x").head(), "auto"), "#12 · sachin");
        let auto = Revision {
            kind: Kind::Auto,
            note: Some("proposed, pending".into()),
            ..rev(3, "x")
        };
        assert_eq!(
            row_name(&auto.head(), "auto"),
            "#3 · sachin · auto · proposed, pending"
        );
        // The word of the automatic kind is the caller's: here a French one.
        assert_eq!(
            row_name(&auto.head(), "auto FR"),
            "#3 · sachin · auto FR · proposed, pending"
        );
        let empty = Revision {
            note: Some(String::new()),
            ..rev(4, "x")
        };
        assert_eq!(row_name(&empty.head(), "auto"), "#4 · sachin");
    }

    /// The local time of the test: one hour after UTC, whatever the machine's zone.
    fn plus_one_hour(unix: i64) -> (i32, u32, u32, u32, u32) {
        utc_parts(unix + 3600)
    }

    #[test]
    fn a_date_is_shown_in_local_time_to_the_minute() {
        assert_eq!(
            local_date("2026-11-14T23:30:00Z", plus_one_hour),
            "2026-11-15 00:30"
        );
        assert_eq!(
            local_date("2026-11-14T10:32:00Z", utc_parts),
            "2026-11-14 10:32"
        );
        assert_eq!(local_date("not a date", utc_parts), "not a date");
    }

    /// A date that is not RFC 3339 UTC (a character that is not a digit, empty, short, or a day
    /// the calendar does not have) is shown as it is, and never panics.
    #[test]
    fn a_hand_edited_date_is_shown_as_it_is() {
        assert_eq!(
            local_date("2026-11-14T10:3éZ", utc_parts),
            "2026-11-14T10:3éZ"
        );
        assert_eq!(local_date("", utc_parts), "");
        assert_eq!(local_date("2026-11-14T1Z", utc_parts), "2026-11-14T1Z");
        assert_eq!(
            local_date("2026-02-30T10:00:00Z", utc_parts),
            "2026-02-30T10:00:00Z"
        );
    }

    #[test]
    fn a_date_reads_back_as_unix_seconds() {
        assert_eq!(unix_of("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_of("1969-12-31T23:59:59Z"), Some(-1));
        assert_eq!(unix_of("2024-02-29T12:00:00Z"), Some(1_709_208_000));
        assert_eq!(unix_of("2024-02-29T12:00Z"), Some(1_709_208_000));
        for unix in [0, 951_782_400, 1_709_208_000, 1_700_000_000, -86_401] {
            assert_eq!(unix_of(&rfc3339(unix)), Some(unix), "{}", rfc3339(unix));
        }
        assert_eq!(unix_of("2026-11-14 10:32:00Z"), None);
        assert_eq!(unix_of("2026-11-14T10:32:00"), None);
        assert_eq!(unix_of("2026-13-01T00:00:00Z"), None);
    }

    /// The civil fields of fixed Unix times, leap days included.
    #[test]
    fn utc_fields_follow_the_calendar_with_leap_days() {
        assert_eq!(utc_parts(0), (1970, 1, 1, 0, 0));
        // 2000 is a leap year (divisible by 400): its 29th of February exists.
        assert_eq!(utc_parts(951_782_400), (2000, 2, 29, 0, 0));
        assert_eq!(utc_parts(951_868_800), (2000, 3, 1, 0, 0));
        // 2024-02-29 12:00 UTC.
        assert_eq!(utc_parts(1_709_208_000), (2024, 2, 29, 12, 0));
        // 2100 is not a leap year: the day after 28 February is 1 March.
        assert_eq!(utc_parts(4_107_542_400), (2100, 3, 1, 0, 0));
        assert_eq!(utc_parts(-1), (1969, 12, 31, 23, 59));
    }

    #[test]
    fn a_compare_writes_each_difference_as_a_pending_change() {
        // One changed line, one removed line, one added line, in the version's order.
        let version = "a\nb\nc\n";
        let now = "a\nB\nc\nd\n";
        assert_eq!(
            compare(version, now).unwrap(),
            "a\n{--\nb\n--}\n{++\nB\n++}\nc\n{++\nd\n++}\n"
        );
        // A removed line only.
        assert_eq!(compare("a\nb\n", "a\n").unwrap(), "a\n{--\nb\n--}\n");
        // The same text: nothing to show.
        assert_eq!(compare("a\n", "a\n"), Err(CompareError::Unchanged));
        // Marks in either text: refused.
        assert_eq!(
            compare("a\n{++\nx\n++}\n", "a\n"),
            Err(CompareError::Pending)
        );
        assert_eq!(
            compare("a\n", "a\n{--\nx\n--}\n"),
            Err(CompareError::Pending)
        );
    }
}
