//! Short texts the app's screens show: counts, ages, days and version names, and the file name a
//! rename writes. Pure: the clock is read by the caller and passed in.

use crate::markdown::{self, Date};

/// `1 note`, `3 notes`, `0 notes`: the count with its noun, singular for exactly one.
pub fn count_label(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The name a rename writes: the typed name trimmed, with `ext` added when the typed name has no
/// extension of its own (`dog` → `dog.png`, `dog.jpg` stays). Empty when nothing was typed.
pub fn rename_keeping_ext(typed: &str, ext: &str) -> String {
    let name = typed.trim();
    let has_ext = name
        .rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty());
    if name.is_empty() || has_ext || ext.is_empty() {
        return name.to_string();
    }
    format!("{name}.{ext}")
}

/// A version's name when its row and the restore question show it: its memo (`Before restoring
/// version 1`), else `Automatic version` or `Saved version` by its kind.
pub fn version_title(note: Option<&str>, auto: bool) -> String {
    match note.map(str::trim).filter(|note| !note.is_empty()) {
        Some(note) => note.to_string(),
        None if auto => "Automatic version".to_string(),
        None => "Saved version".to_string(),
    }
}

/// The day `days_back` days before `today`, as day and month: `21 October`.
pub fn day_month(today: Date, days_back: i64) -> String {
    let (_, month, day) = markdown::day_of(markdown::day_number(today) - days_back);
    format!("{day} {}", markdown::MONTHS[month as usize - 1].0)
}

/// The whole local days from the day of `then_unix` to the day of `now_unix` (both Unix seconds),
/// with the local time `utc_offset_seconds` ahead of UTC: a file changed late yesterday is 1 day old.
pub fn days_between(then_unix: i64, now_unix: i64, utc_offset_seconds: i64) -> i64 {
    let day = |unix: i64| (unix + utc_offset_seconds).div_euclid(86_400);
    day(now_unix) - day(then_unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_take_the_plural_but_for_one() {
        assert_eq!(count_label(1, "note", "notes"), "1 note");
        assert_eq!(count_label(0, "note", "notes"), "0 notes");
        assert_eq!(count_label(7, "item", "items"), "7 items");
    }

    #[test]
    fn a_rename_keeps_the_extension_when_none_is_typed() {
        assert_eq!(rename_keeping_ext("dog", "png"), "dog.png");
        assert_eq!(rename_keeping_ext("  dog  ", "png"), "dog.png");
        assert_eq!(rename_keeping_ext("dog.jpg", "png"), "dog.jpg");
        assert_eq!(rename_keeping_ext("dog", ""), "dog");
        assert_eq!(rename_keeping_ext(".hidden", "png"), ".hidden.png");
        assert_eq!(rename_keeping_ext("   ", "png"), "");
    }

    #[test]
    fn a_version_is_named_by_its_memo_or_its_kind() {
        assert_eq!(
            version_title(Some("Before restoring version 1"), true),
            "Before restoring version 1"
        );
        assert_eq!(version_title(Some(" "), true), "Automatic version");
        assert_eq!(version_title(None, false), "Saved version");
    }

    #[test]
    fn days_back_name_the_day_and_month() {
        assert_eq!(day_month((2026, 11, 25), 35), "21 October");
        assert_eq!(day_month((2026, 11, 25), 0), "25 November");
        assert_eq!(day_month((2026, 1, 1), 1), "31 December");
    }

    #[test]
    fn days_between_count_local_days() {
        let noon = 1_795_521_600; // 2026-11-24T12:00Z
        assert_eq!(days_between(noon, noon + 3_600, 0), 0);
        assert_eq!(days_between(noon - 13 * 3_600, noon, 0), 1);
        // One hour ago was 23:00 yesterday, local time: a day old.
        assert_eq!(days_between(noon - 3_600, noon, 12 * 3_600 + 1), 1);
        assert_eq!(days_between(noon, noon - 86_400, 0), -1);
    }
}
