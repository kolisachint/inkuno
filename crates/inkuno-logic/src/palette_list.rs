//! The iOS palette's lists: its `>` commands, the recent notes it opens on, and whether it offers to
//! create the typed note. The matching itself is `rank::command` and `rank::ranked`, as the desktop's.

use crate::title;

/// One `>` command: `id` names the action (the app maps it to its symbol and what it does), `group`
/// is the title of its section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,
    pub group: &'static str,
    pub title: &'static str,
}

/// What the app can do for the palette at this moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hosts {
    /// A note is open.
    pub note: bool,
    /// The open note has pending changes.
    pub pending: bool,
    /// The open note's editor applies Bold, Italic and Heading.
    pub format: bool,
    /// The open note's panel (outline, comments, versions, backlinks) can be shown.
    pub panel: bool,
}

const NOTES: &str = "Notes";
const FORMATTING: &str = "Formatting";
const THIS_NOTE: &str = "This note";
const WINDOW: &str = "Window";

/// The `>` commands, in their sections' order (Notes, Formatting, This note, Window). Those of the
/// open note need one; Accept/Reject all also need pending changes, the formatting ones an editor
/// that applies them, and the panel ones a panel to show.
pub fn commands(hosts: Hosts) -> Vec<Command> {
    let row = |id, group, title| Command { id, group, title };
    let mut list = vec![
        row("today", NOTES, "Today"),
        row("new-note", NOTES, "New note"),
    ];
    if hosts.note && hosts.format {
        list.extend([
            row("bold", FORMATTING, "Bold"),
            row("italic", FORMATTING, "Italic"),
            row("heading", FORMATTING, "Heading"),
        ]);
    }
    if hosts.note {
        list.push(row("save-version", THIS_NOTE, "Save version"));
        if hosts.panel {
            list.extend([
                row("show-outline", THIS_NOTE, "Show outline"),
                row("show-comments", THIS_NOTE, "Show comments"),
                row("show-versions", THIS_NOTE, "Show versions"),
                row("show-backlinks", THIS_NOTE, "Show backlinks"),
            ]);
        }
    }
    if hosts.note && hosts.pending {
        list.extend([
            row("accept-all", WINDOW, "Accept all changes"),
            row("reject-all", WINDOW, "Reject all changes"),
        ]);
    }
    list.extend([
        row("settings", WINDOW, "Open Settings"),
        row("trash", WINDOW, "Restore from Trash"),
    ]);
    list
}

/// The positions of the `limit` most recent files, newest first, from their modification times
/// (`None` when unknown: oldest). At equal time the given order is kept.
pub fn recent(mtimes: &[Option<i64>], limit: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..mtimes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(mtimes[i]));
    order.truncate(limit);
    order
}

/// What a palette query asks for: the notes it searches, the `>` commands, or the `@` day form of
/// the phone's palette (its note of a day, `@today`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryMode {
    Notes,
    Commands,
    Date,
}

/// A palette query read by `parse_query`: its mode, and its text with the spaces and tabs at both
/// ends removed (the `>` of a command query is not in it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub mode: QueryMode,
    pub text: String,
}

/// The mode of a typed query. A query that starts with `>` (before any space) lists the commands;
/// one whose trimmed text starts with `@` is the date form; anything else searches the notes.
pub fn parse_query(typed: &str) -> Query {
    let (mode, rest) = match typed.strip_prefix('>') {
        Some(rest) => (QueryMode::Commands, rest),
        None => (QueryMode::Notes, typed),
    };
    let text = rest.trim_matches([' ', '\t']);
    let mode = match mode {
        QueryMode::Notes if text.starts_with('@') => QueryMode::Date,
        other => other,
    };
    Query {
        mode,
        text: text.to_string(),
    }
}

/// Whether the palette offers to create the typed note: something is typed and no note has that
/// name already (case aside).
pub fn offers_create(query: &str, names: &[String]) -> bool {
    let typed = query.trim().to_lowercase();
    !typed.is_empty() && !names.iter().any(|name| name.to_lowercase() == typed)
}

/// The file name (without `.md`) of the note the palette creates for the typed text: the text
/// without the characters a file name refuses (`title::clean_name`); `None` when nothing is left.
pub fn note_file_stem(typed: &str) -> Option<String> {
    title::clean_name(typed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_a_command_a_day_or_a_note_search() {
        let q = |typed: &str| parse_query(typed);
        assert_eq!(q("> new fol").mode, QueryMode::Commands);
        assert_eq!(q("> new fol").text, "new fol");
        assert_eq!(q(">").text, "");
        assert_eq!(q("  @today ").mode, QueryMode::Date);
        assert_eq!(q("  @today ").text, "@today");
        assert_eq!(q("Plan").mode, QueryMode::Notes);
        assert_eq!(q(" \tPlan \t").text, "Plan");
        assert_eq!(q("").mode, QueryMode::Notes);
        // The space before `>` makes it a note search, as on the phone's palette.
        assert_eq!(q(" >x").mode, QueryMode::Notes);
        assert_eq!(q("a@b").mode, QueryMode::Notes);
        // Only the first `>` marks the command mode: the rest is its text.
        assert_eq!(q(">> x").text, "> x");
    }

    fn titles(list: &[Command]) -> Vec<&'static str> {
        list.iter().map(|c| c.title).collect()
    }

    #[test]
    fn the_open_note_brings_its_commands() {
        let open = Hosts {
            note: true,
            panel: true,
            ..Hosts::default()
        };
        let all = titles(&commands(open)).join("|");
        for title in [
            "New note",
            "Today",
            "Open Settings",
            "Restore from Trash",
            "Save version",
            "Show outline",
            "Show comments",
            "Show versions",
            "Show backlinks",
        ] {
            assert!(all.contains(title), "{title}");
        }
        let none = titles(&commands(Hosts::default()));
        assert!(!none.contains(&"Save version"));
        assert!(!none.contains(&"Show outline"));
        assert!(none.contains(&"Restore from Trash"));
    }

    #[test]
    fn accept_and_reject_all_need_pending_changes_on_an_open_note() {
        let pending = Hosts {
            note: true,
            pending: true,
            ..Hosts::default()
        };
        assert!(titles(&commands(pending)).contains(&"Accept all changes"));
        assert!(titles(&commands(pending)).contains(&"Reject all changes"));
        let without = Hosts {
            note: true,
            ..Hosts::default()
        };
        assert!(!titles(&commands(without)).contains(&"Accept all changes"));
        let no_note = Hosts {
            pending: true,
            ..Hosts::default()
        };
        assert!(!titles(&commands(no_note)).contains(&"Accept all changes"));
    }

    #[test]
    fn formatting_needs_an_open_note_with_an_editor() {
        let host = Hosts {
            note: true,
            format: true,
            ..Hosts::default()
        };
        let list = titles(&commands(host));
        assert!(list.contains(&"Bold") && list.contains(&"Italic") && list.contains(&"Heading"));
        let no_host = Hosts {
            note: true,
            ..Hosts::default()
        };
        assert!(!titles(&commands(no_host)).contains(&"Bold"));
        let no_note = Hosts {
            format: true,
            ..Hosts::default()
        };
        assert!(!titles(&commands(no_note)).contains(&"Italic"));
    }

    #[test]
    fn commands_come_grouped_with_unique_ids() {
        let all = commands(Hosts {
            note: true,
            pending: true,
            format: true,
            panel: true,
        });
        let groups: Vec<&str> = all.iter().map(|c| c.group).collect();
        let mut seen: Vec<&str> = groups.clone();
        seen.dedup();
        assert_eq!(seen, [NOTES, FORMATTING, THIS_NOTE, WINDOW]);
        let mut ids: Vec<&str> = all.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
    }

    #[test]
    fn recent_files_are_newest_first() {
        let mtimes = [Some(10), None, Some(30), Some(20), Some(30)];
        assert_eq!(recent(&mtimes, 3), vec![2, 4, 3]);
        assert_eq!(recent(&mtimes, 9), vec![2, 4, 3, 0, 1]);
        assert!(recent(&[], 6).is_empty());
    }

    #[test]
    fn creation_is_offered_for_a_new_name() {
        let names = ["Courses".to_string(), "Plan".into()];
        assert!(offers_create("Idées", &names));
        assert!(!offers_create(" courses ", &names));
        assert!(!offers_create("  ", &names));
    }

    #[test]
    fn a_created_note_is_named_without_refused_characters() {
        assert_eq!(note_file_stem("a/b: c").as_deref(), Some("ab c"));
        assert_eq!(note_file_stem(" Plan ").as_deref(), Some("Plan"));
        assert_eq!(note_file_stem("/:"), None);
    }
}
