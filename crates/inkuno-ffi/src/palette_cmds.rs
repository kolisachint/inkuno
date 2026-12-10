//! The palette's commands and matching, and the short labels the screens show (counts, ages, days,
//! version names, author names, renamed files). The app keeps the symbols, the actions and the
//! clock reads; the rules are `inkuno_logic`'s.

use inkuno_logic::{
    labels,
    palette_list::{self, Hosts},
    rank, recall, revision,
};

use crate::{RevisionHeader, RevisionKind, Ymd};

/// One `>` command of the palette. `id` names the action (`today`, `new-note`, `bold`, `italic`,
/// `heading`, `save-version`, `show-outline`, `show-comments`, `show-versions`, `show-backlinks`,
/// `accept-all`, `reject-all`, `settings`, `trash`); `group` is its section's title.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct PaletteCommandInfo {
    pub id: String,
    pub group: String,
    pub title: String,
}

/// The palette's `>` commands, sections in order (Notes, Formatting, This note, Window): the open
/// note's need `has_note`; Accept/Reject all also `has_pending`, Bold/Italic/Heading
/// `has_format_host`, the panel tabs `has_panel_host`.
#[uniffi::export]
pub fn palette_commands(
    has_note: bool,
    has_pending: bool,
    has_format_host: bool,
    has_panel_host: bool,
) -> Vec<PaletteCommandInfo> {
    let hosts = Hosts {
        note: has_note,
        pending: has_pending,
        format: has_format_host,
        panel: has_panel_host,
    };
    palette_list::commands(hosts)
        .into_iter()
        .map(|c| PaletteCommandInfo {
            id: c.id.to_string(),
            group: c.group.to_string(),
            title: c.title.to_string(),
        })
        .collect()
}

/// A palette query as the phone reads it: `mode` is `notes` (search the notes), `commands` (the
/// `>` commands) or `date` (the `@` day form), and `text` what the mode searches for.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct PaletteQuery {
    pub mode: String,
    pub text: String,
}

/// The mode and the text of the typed palette query (see `palette_list::parse_query`).
#[uniffi::export]
pub fn palette_query_mode(query: String) -> PaletteQuery {
    let parsed = palette_list::parse_query(&query);
    let mode = match parsed.mode {
        palette_list::QueryMode::Notes => "notes",
        palette_list::QueryMode::Commands => "commands",
        palette_list::QueryMode::Date => "date",
    };
    PaletteQuery {
        mode: mode.to_string(),
        text: parsed.text,
    }
}

/// Whether a command's label matches the typed query, as on the desktop: the label holds it, or
/// each typed word starts one of its words (`new fol`: `New folder`). Accents and case aside.
#[uniffi::export]
pub fn command_matches(query: String, label: String) -> bool {
    rank::command(&query, &label)
}

/// The positions in `names` of those matching `query` (substring, then subsequence; accents and
/// case aside), best first; at equal score the given order is kept.
#[uniffi::export]
pub fn rank_names(query: String, names: Vec<String>) -> Vec<u32> {
    rank::ranked(&query, &names)
        .into_iter()
        .map(|i| i as u32)
        .collect()
}

/// The positions of the `limit` most recent files, newest first, from their modification times in
/// Unix seconds (`None` when unknown: last).
#[uniffi::export]
pub fn recent_order(mtimes_unix: Vec<Option<i64>>, limit: u32) -> Vec<u32> {
    palette_list::recent(&mtimes_unix, limit as usize)
        .into_iter()
        .map(|i| i as u32)
        .collect()
}

/// Whether the palette offers to create the typed note: something is typed and no name in `names`
/// is the same, case aside.
#[uniffi::export]
pub fn offers_create(query: String, names: Vec<String>) -> bool {
    palette_list::offers_create(&query, &names)
}

/// The file name (without `.md`) of a note created from typed text: without the characters a file
/// name refuses. `None` when nothing is left.
#[uniffi::export]
pub fn note_file_stem(typed: String) -> Option<String> {
    palette_list::note_file_stem(&typed)
}

/// An author name on one line: control characters become spaces, whitespace runs collapse, the
/// ends are trimmed. Empty stays empty.
#[uniffi::export]
pub fn clean_author(name: String) -> String {
    revision::clean_author(&name)
}

/// The author revisions and comments carry for the chosen name: cleaned, `unknown` when empty.
#[uniffi::export]
pub fn author_or_unknown(name: String) -> String {
    revision::author_or_unknown(&name)
}

/// How old a file is, in words (`today`, `yesterday`, `3 days ago`, `2 months ago`), counted in
/// local days from `mtime_unix` to `now_unix`; local time is `utc_offset_seconds` ahead of UTC.
#[uniffi::export]
pub fn age_label(mtime_unix: i64, now_unix: i64, utc_offset_seconds: i64) -> String {
    recall::ago(labels::days_between(
        mtime_unix,
        now_unix,
        utc_offset_seconds,
    ))
}

/// The day `days_back` days before `today`, as day and month: `21 October`.
#[uniffi::export]
pub fn day_month(today: Ymd, days_back: i64) -> String {
    labels::day_month(today.date(), days_back)
}

/// A version's name on its row and in the restore question: its memo, else `Automatic version` or
/// `Saved version`.
#[uniffi::export]
pub fn revision_title(header: RevisionHeader) -> String {
    labels::version_title(header.note.as_deref(), header.kind == RevisionKind::Auto)
}

/// The name a rename writes: the typed name trimmed, `ext` added when it has no extension of its
/// own (`dog` → `dog.png`).
#[uniffi::export]
pub fn rename_keeping_ext(typed: String, ext: String) -> String {
    labels::rename_keeping_ext(&typed, &ext)
}

/// A count with its noun: `1 note`, `3 notes`.
#[uniffi::export]
pub fn count_label(n: u64, one: String, many: String) -> String {
    labels::count_label(n, &one, &many)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_listed_and_matched() {
        let all = palette_commands(true, true, true, true);
        assert_eq!(all[0].id, "today");
        assert_eq!(all.last().unwrap().title, "Restore from Trash");
        let found: Vec<_> = all
            .iter()
            .filter(|c| command_matches("show ver".into(), c.title.clone()))
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(found, ["show-versions"]);
        assert_eq!(palette_commands(false, true, true, true).len(), 4);
    }

    #[test]
    fn names_are_ranked_and_recent_files_ordered() {
        let names = vec!["les courses".into(), "Courses".into(), "plan".into()];
        assert_eq!(rank_names("cou".into(), names), vec![1, 0]);
        assert_eq!(recent_order(vec![Some(1), None, Some(5)], 2), vec![2, 0]);
        assert!(offers_create("Idée".into(), vec!["Plan".into()]));
        assert_eq!(note_file_stem("a/b".into()).as_deref(), Some("ab"));
    }

    #[test]
    fn labels_read_as_the_app_shows_them() {
        assert_eq!(author_or_unknown("  ".into()), "unknown");
        assert_eq!(clean_author(" Ana \t Kim ".into()), "Ana Kim");
        let now = 1_795_521_600;
        assert_eq!(age_label(now - 60, now, 0), "today");
        assert_eq!(age_label(now - 3 * 86_400, now, 0), "3 days ago");
        let today = Ymd {
            year: 2026,
            month: 11,
            day: 25,
        };
        assert_eq!(day_month(today, 35), "21 October");
        assert_eq!(count_label(1, "item".into(), "items".into()), "1 item");
        assert_eq!(rename_keeping_ext("dog".into(), "png".into()), "dog.png");
        let header = RevisionHeader {
            number: 3,
            parent: None,
            author: "ana".into(),
            date: String::new(),
            kind: RevisionKind::Auto,
            note: None,
        };
        assert_eq!(revision_title(header), "Automatic version");
    }

    #[test]
    fn the_query_mode_is_named_for_the_phone() {
        let q = palette_query_mode("> Bold ".into());
        assert_eq!((q.mode.as_str(), q.text.as_str()), ("commands", "Bold"));
        let q = palette_query_mode("  @2026-11-24".into());
        assert_eq!((q.mode.as_str(), q.text.as_str()), ("date", "@2026-11-24"));
        let q = palette_query_mode("Week".into());
        assert_eq!((q.mode.as_str(), q.text.as_str()), ("notes", "Week"));
        let q = palette_query_mode("".into());
        assert_eq!((q.mode.as_str(), q.text.as_str()), ("notes", ""));
    }
}
