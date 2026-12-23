//! The daily note: where the note of a day lives (`Journal/2026/20261009.md`), what a new one starts
//! with, which notes are daily notes, and which template a vault uses for them.
//! Reading and writing the files is the shell's; saying which paths count is pure.

use std::path::{Component, Path};

use crate::lang::fold;
use crate::markdown::{Date, day_number, day_of};

/// The vault folder the daily notes are filed in, one folder a year under it.
pub const FOLDER: &str = "Journal";

/// `20261009`: the name of the daily note of `date`, which is its heading too.
pub fn name((year, month, day): Date) -> String {
    format!("{year:04}{month:02}{day:02}")
}

/// `Journal/2026/20261009.md`: the daily note of `date`, from the vault's root.
pub fn path(date: Date) -> String {
    format!("{FOLDER}/{:04}/{}.md", date.0, name(date))
}

/// What a new daily note starts with: its date as heading, and a line to write on.
pub fn draft(date: Date) -> String {
    format!("# {}\n\n", name(date))
}

/// The day a note's name (without extension) stands for: `20261009`, or `2026-10-09` as daily notes were
/// named before they moved to `Journal/`. `None` for another name and for a day the calendar lacks.
pub fn day(stem: &str) -> Option<Date> {
    let digits = match stem.len() {
        8 => stem.to_string(),
        10 if stem.as_bytes()[4] == b'-' && stem.as_bytes()[7] == b'-' => stem.replace('-', ""),
        _ => return None,
    };
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |range: std::ops::Range<usize>| digits[range].parse::<u32>().ok();
    let date = (part(0..4)? as i32, part(4..6)?, part(6..8)?);
    // A day the calendar has comes back unchanged from its number: 20260230 does not.
    ((1..=12).contains(&date.1) && day_of(day_number(date)) == date).then_some(date)
}

/// Whether the note at `path` (from the vault's root, or absolute) is under the `Journal` folder.
fn in_journal(path: &Path) -> bool {
    path.parent().is_some_and(|dir| {
        dir.components().any(|part| match part {
            Component::Normal(name) => name.eq_ignore_ascii_case(FOLDER),
            _ => false,
        })
    })
}

/// The day of the daily note at `path` (from the vault's root): a note named after its day in
/// `Journal/`, or one still named `2026-10-09` anywhere. `None` for any other note, so a `20261009.md` of
/// another folder is an ordinary note.
pub fn day_at(path: &Path) -> Option<Date> {
    let stem = path.file_stem()?.to_str()?;
    let date = day(stem)?;
    (stem.len() == 10 || in_journal(path)).then_some(date)
}

/// The daily note of `date` among the notes at `paths` (from the vault's root): the one at `path(date)`,
/// then another of that day in `Journal/`, then one still named `2026-10-09` anywhere.
pub fn find<'a>(paths: impl IntoIterator<Item = &'a Path>, date: Date) -> Option<&'a Path> {
    let rank = |found: &Path| match is_place(found, date) {
        true => 0,
        false if in_journal(found) => 1,
        false => 2,
    };
    paths
        .into_iter()
        .filter(|found| day_at(found) == Some(date))
        .min_by_key(|found| rank(found))
}

/// Whether the note at `path` (from the vault's root) keeps its file name whatever its heading says: every
/// daily note. Renamed after an edited heading, it would no longer be found as its day's.
pub fn keeps_name(path: &Path) -> bool {
    day_at(path).is_some()
}

/// Whether `found` (from the vault's root, or absolute) is the place of the daily note of `date`, whatever the
/// case it is written in.
pub fn is_place(found: &Path, date: Date) -> bool {
    let own = path(date);
    let text = found.to_string_lossy().replace('\\', "/");
    text.len() >= own.len()
        && text.is_char_boundary(text.len() - own.len())
        && text[text.len() - own.len()..].eq_ignore_ascii_case(&own)
}

/// The day a link's words name when no note answers it: `2026-10-09` or `20261009`, the way a `[[link]]`
/// writes it, or the path of a daily note.
pub fn day_linked(target: &str) -> Option<Date> {
    let target = target.strip_suffix(".md").unwrap_or(target);
    day(target.rsplit(['/', '\\']).next()?)
}

/// File names (without extension, accents folded) of the template a daily note is born from.
pub const NAMES: [&str; 5] = ["daily", "journal", "today", "note du jour", "aujourd'hui"];

/// Whether a template file of this name is the daily note's template.
pub fn is_template_name(stem: &str) -> bool {
    NAMES.contains(&fold(stem).as_str())
}

/// The daily template among these `(path, file name)` pairs, the first whose name counts.
pub fn pick<'a, T>(templates: impl IntoIterator<Item = (T, &'a str)>) -> Option<T> {
    templates
        .into_iter()
        .find(|(_, stem)| is_template_name(stem))
        .map(|(item, _)| item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::date_name;

    const DAY: Date = (2026, 10, 9);

    #[test]
    fn a_day_has_one_place_and_starts_with_its_heading() {
        assert_eq!(name(DAY), "20261009");
        assert_eq!(path(DAY), "Journal/2026/20261009.md");
        assert_eq!(draft(DAY), "# 20261009\n\n");
    }

    #[test]
    fn a_name_is_a_day_in_the_new_and_the_old_form() {
        assert_eq!(day("20261009"), Some(DAY));
        assert_eq!(day("2026-10-09"), Some(DAY));
        assert_eq!(date_name(DAY), "2026-10-09");
        for other in [
            "20260230",
            "2026-13-01",
            "20261300",
            "2026-1-09",
            "2026-10-9x",
            "2026100",
            "20261009 2",
            "é026-10-0",
            "Plan",
            "",
        ] {
            assert_eq!(day(other), None, "{other}");
        }
    }

    #[test]
    fn a_daily_note_is_in_the_journal_or_has_the_old_name() {
        let at = |path: &str| day_at(Path::new(path));
        assert_eq!(at("Journal/2026/20261009.md"), Some(DAY));
        assert_eq!(at("Journal/20261009.md"), Some(DAY));
        assert_eq!(at("2026-10-09.md"), Some(DAY));
        assert_eq!(at("Old/2026-10-09.md"), Some(DAY));
        assert_eq!(at("Scans/20261009.md"), None);
        assert_eq!(at("20261009.md"), None);
    }

    #[test]
    fn finds_the_note_of_a_day_its_own_place_first() {
        let all = [
            "Plan.md",
            "Scans/20261009.md",
            "Old/2026-10-09.md",
            "Journal/20261009.md",
            "Journal/2026/20261009.md",
        ];
        let found = |paths: &[&str]| {
            find(paths.iter().map(Path::new), DAY).map(|p| p.to_str().unwrap().to_string())
        };
        assert_eq!(found(&all).as_deref(), Some("Journal/2026/20261009.md"));
        assert_eq!(found(&all[..4]).as_deref(), Some("Journal/20261009.md"));
        assert_eq!(found(&all[..3]).as_deref(), Some("Old/2026-10-09.md"));
        assert_eq!(found(&all[..2]), None);
    }

    #[test]
    fn every_daily_note_keeps_its_name() {
        assert!(keeps_name(Path::new("Journal/2026/20261009.md")));
        assert!(keeps_name(Path::new("Journal/20261009.md")));
        assert!(keeps_name(Path::new("2026-10-09.md")));
        assert!(!keeps_name(Path::new("Journal/2026/Plan.md")));
        assert!(!keeps_name(Path::new("Scans/20261009.md")));
    }

    #[test]
    fn a_day_has_its_place_whatever_the_case() {
        assert!(is_place(Path::new("Journal/2026/20261009.md"), DAY));
        assert!(is_place(Path::new("/vault/journal/2026/20261009.md"), DAY));
        assert!(!is_place(Path::new("Journal/20261009.md"), DAY));
        assert!(!is_place(Path::new("é.md"), DAY));
    }

    #[test]
    fn a_link_names_a_day_by_its_date() {
        assert_eq!(day_linked("2026-10-09"), Some(DAY));
        assert_eq!(day_linked("20261009"), Some(DAY));
        assert_eq!(day_linked("../Journal/2026/20261009.md"), Some(DAY));
        assert_eq!(day_linked("Plan"), None);
    }

    #[test]
    fn knows_the_daily_template_by_its_name() {
        assert!(
            is_template_name("Daily")
                && is_template_name("Journal")
                && is_template_name("Aujourd'hui")
        );
        assert!(is_template_name("Note du jour") && is_template_name("Today"));
        assert!(!is_template_name("Réunion") && !is_template_name("Notes du jour"));
        let paths = ["/v/Templates/Réunion.md", "/v/Templates/Journal.md"];
        let found = pick(
            paths
                .iter()
                .map(|p| (*p, p.rsplit(['/', '.']).nth(1).unwrap())),
        );
        assert_eq!(found, Some("/v/Templates/Journal.md"));
        assert!(pick([("/v/Templates/Réunion.md", "Réunion")]).is_none());
    }
}
