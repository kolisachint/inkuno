//! Sync: the copy a sync tool leaves beside a note when two devices changed it at once, and how
//! Inkuno settles it. The Mac and the iPhone app both decide here, so they settle a conflict the
//! same way; each only reads and writes the files.
//!
//! Three tools leave such copies:
//! - Inkuno itself, when a save meets lines another device changed: `Plan (conflict 2026-11-25).md`
//!   (`names::conflict_name`);
//! - Dropbox: `Plan (Sachin's conflicted copy).md`, `Plan (Mac's conflicted copy 2026-11-25).md`,
//!   numbered `… (1)` when taken;
//! - Syncthing: `Plan.sync-conflict-20261125-101500-ABCDEFG.md`.
//!
//! A copy is settled by `settle`: nothing is lost either way, and no `<<<<<<<` marker is ever written.

use std::sync::LazyLock;

use regex::Regex;

use crate::{markdown, merge, names, pending};

/// Which tool left a conflict copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    Inkuno,
    Dropbox,
    Syncthing,
}

/// `Name (who's conflicted copy[ DATE][ (N)])[ (N)| N]`: the Dropbox form, with or without its date
/// (recent clients leave it out) and its number. The apostrophe may be straight or curly.
static DROPBOX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?P<base>.*?\S) \((?:[^()]*?['’]s )?conflicted copy(?: \d{4}-\d{2}-\d{2})?(?: \(\d+\))?\)(?: \(\d+\)| \d+)?$",
    )
    .expect("a valid pattern")
});

/// `Name.sync-conflict-YYYYMMDD-HHMMSS[-DEVICE]`: the Syncthing form.
static SYNCTHING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<base>.*\S)\.sync-conflict-\d{8}-\d{6}(?:-[A-Za-z0-9]+)?$")
        .expect("a valid pattern")
});

/// The file name of the note a conflict copy belongs to, and the tool that left it. `None` when the
/// name is no conflict copy. A name that only looks like one (`Week (plan).md`) is none.
pub fn copy_of(name: &str) -> Option<(String, Maker)> {
    // Every form says « conflict »: the other names (all of a vault's notes, on each rescan) skip the patterns.
    if !name.to_ascii_lowercase().contains("conflict") {
        return None;
    }
    if let Some(target) = names::conflict_target(name) {
        return Some((target, Maker::Inkuno));
    }
    let (stem, extension) = split(name);
    let join = |base: &str| match extension {
        Some(extension) => format!("{base}.{extension}"),
        None => base.to_string(),
    };
    if let Some(found) = DROPBOX.captures(stem) {
        return Some((join(&found["base"]), Maker::Dropbox));
    }
    SYNCTHING
        .captures(stem)
        .map(|found| (join(&found["base"]), Maker::Syncthing))
}

/// The note a conflict copy belongs to (`copy_of` without the maker).
pub fn target_of(name: &str) -> Option<String> {
    copy_of(name).map(|(target, _)| target)
}

/// `name` split at its last dot: (`Plan`, `md`). A name with no dot, or a dot-file, is whole.
fn split(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.contains(' ') => {
            (stem, Some(extension))
        }
        _ => (name, None),
    }
}

/// What to do with a conflict copy, once the note and the copy are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// Everything the copy holds is in the note already: the copy can go (to the trash).
    Same,
    /// The note's new text holds both versions: write it, then the copy can go.
    Merged(String),
    /// Both changed the same lines: the note's text with the copy's differences marked as pending
    /// changes (`pending::split` turns it into the note's text and its list), to accept or reject one
    /// by one. Once the list is stored, the copy can go.
    Review(String),
    /// Nothing is settled here (the texts hold pending marks of their own): both files stay.
    Keep,
}

/// How a conflict copy is settled against its note, both as their files hold them (no pending marks).
///
/// 1. The same text, line breaks and trailing blanks aside: `Same`.
/// 2. One holds the other with only additions (characters typed, lines added): the longer one,
///    `Same` when it is the note's.
/// 3. Every difference is lines only one of them has: both, each line once (`Merged`).
/// 4. Otherwise both changed the same lines: the copy's lines are proposed as pending changes on
///    the note (`Review`), the note keeping its text until one is accepted.
///
/// A sync copy has no common base to merge onto (the tool kept no ancestor), so a line one side
/// deleted is brought back rather than lost: what is kept can be deleted again, what is lost cannot.
pub fn settle(note: &str, copy: &str) -> Settled {
    if plain(note) == plain(copy) {
        return Settled::Same;
    }
    if contains(note, copy) {
        return Settled::Same;
    }
    if contains(copy, note) {
        return Settled::Merged(copy.to_string());
    }
    let (n, c) = (merge::lines(note), merge::lines(copy));
    let one_sided = merge::hunks(&n, &c)
        .iter()
        .all(|h| h.base.is_empty() || h.side.is_empty());
    if one_sided {
        let both = merge::conflict_result(note, copy, merge::Choice::Both);
        return if both == note {
            Settled::Same
        } else {
            Settled::Merged(both)
        };
    }
    match pending::propose(note, note, copy) {
        Ok(marked) => Settled::Review(marked),
        Err(pending::Refusal::NothingChanged) => Settled::Same,
        Err(_) => Settled::Keep,
    }
}

/// `settle` for a note and its copy as their files hold them, `lists` telling whether either has
/// pending changes waiting beside it. Changes of their own (beside a file, or written in an older
/// one) are not composed with the copy's: only a copy with nothing new is settled then (`Same`).
pub fn settle_files(note: &str, copy: &str, lists: bool) -> Settled {
    let busy = lists || pending::has_pending(note) || pending::has_pending(copy);
    match settle(note, copy) {
        Settled::Same => Settled::Same,
        _ if busy => Settled::Keep,
        settled => settled,
    }
}

/// The pending changes a `Review` puts beside the note: the copy's differences, proposed by
/// `author` at `unix_millis` (one run, so the feed shows them as one card). `None` when the marks
/// do not give the note's own text back (both files are left to the reader then).
pub fn review_entries(
    note: &str,
    marked: &str,
    author: &str,
    unix_millis: u64,
) -> Option<Vec<pending::Entry>> {
    let (base, mut entries) = pending::split(marked, &[]);
    if base != note || entries.is_empty() {
        return None;
    }
    let created = markdown::utc_minute((unix_millis / 1000) as i64);
    for entry in &mut entries {
        entry.author = author.to_string();
        entry.created = Some(created.clone());
        entry.run = Some(unix_millis);
    }
    Some(entries)
}

/// The text with Windows line breaks as `\n` and no blank at its end: two texts equal here differ
/// only in what nobody sees.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end().to_string()
}

/// Whether `long` is `short` with only additions: every character of `short`, in order, is in
/// `long` (what a device that kept typing has over the other).
fn contains(long: &str, short: &str) -> bool {
    let (long, short) = (plain(long), plain(short));
    if short.len() > long.len() {
        return false;
    }
    let mut rest = long.chars();
    short.chars().all(|c| rest.any(|l| l == c))
}

/// How a note being saved meets its file, which another device may have rewritten since the editor
/// read it (`base`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// The file holds what the editor last read or wrote, or what it holds now, or is gone: the
    /// editor's text is written as it is.
    Ours,
    /// The other device changed other lines (or only it changed the note): both changes, merged.
    Merged(String),
    /// Both changed the same lines: the editor's text is written, and the file's (`theirs`) is kept
    /// as a conflict copy beside it, which `settle` then turns into changes to review.
    Clash { theirs: String },
}

/// The editor's text `ours`, read or last written as `base`, against what the file holds now
/// (`disk`, `None` when it is gone). Shared by the Mac and the iPhone save.
pub fn reconcile(base: &str, ours: &str, disk: Option<&str>) -> Saved {
    let Some(disk) = disk else {
        return Saved::Ours;
    };
    if disk == base || disk == ours {
        return Saved::Ours;
    }
    if ours == base {
        return Saved::Merged(disk.to_string());
    }
    match merge::merge_text(base, ours, disk) {
        Some(merged) => Saved::Merged(merged),
        None => Saved::Clash {
            theirs: disk.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropbox_copies_map_back_to_their_note() {
        for (copy, note) in [
            ("HooMate (sachin koli's conflicted copy).md", "HooMate.md"),
            ("Plan (Mac's conflicted copy 2026-12-14).md", "Plan.md"),
            ("Plan (Mac’s conflicted copy 2026-12-14).md", "Plan.md"),
            ("Plan (Mac's conflicted copy 2026-12-14 (1)).md", "Plan.md"),
            ("Plan (Mac's conflicted copy) (2).md", "Plan.md"),
            ("Week (plan) (Mac's conflicted copy).md", "Week (plan).md"),
            ("-   test (sachin koli's conflicted copy).md", "-   test.md"),
            ("notes (iPhone's conflicted copy)", "notes"),
            ("Plan (conflicted copy).md", "Plan.md"),
        ] {
            assert_eq!(
                copy_of(copy),
                Some((note.to_string(), Maker::Dropbox)),
                "{copy}"
            );
        }
    }

    #[test]
    fn syncthing_and_inkuno_copies_map_back_too() {
        assert_eq!(
            copy_of("Plan.sync-conflict-20261214-101500-ABCDEFG.md"),
            Some(("Plan.md".to_string(), Maker::Syncthing))
        );
        assert_eq!(
            copy_of("Plan (conflict 2026-12-14) 2.md"),
            Some(("Plan.md".to_string(), Maker::Inkuno))
        );
    }

    #[test]
    fn a_name_that_only_looks_like_a_copy_is_none() {
        for name in [
            "Week (plan).md",
            "Plan.md",
            "Why Dropbox makes a conflicted copy.md",
            "(Mac's conflicted copy).md",
            "Plan (Mac's conflicted copy) tomorrow.md",
        ] {
            assert_eq!(copy_of(name), None, "{name}");
        }
    }

    #[test]
    fn the_same_text_settles_with_nothing_to_do() {
        assert_eq!(settle("a\nb\n", "a\r\nb\r\n\n"), Settled::Same);
    }

    #[test]
    fn a_copy_the_note_already_holds_goes() {
        // The note kept typing after the copy was made: nothing of the copy is missing.
        assert_eq!(
            settle("Prototype: x\nhoomate\n", "Prototyhoomate\n"),
            Settled::Same
        );
        assert_eq!(settle("a\nb\nc\n", "a\nc\n"), Settled::Same);
    }

    #[test]
    fn a_copy_that_holds_the_note_wins() {
        assert_eq!(
            settle("a\nc\n", "a\nb\nc\n"),
            Settled::Merged("a\nb\nc\n".to_string())
        );
    }

    #[test]
    fn lines_only_one_side_has_are_all_kept() {
        assert_eq!(
            settle("top\nmine\nmiddle\nend\n", "top\nmiddle\ntheirs\nend\n"),
            Settled::Merged("top\nmine\nmiddle\ntheirs\nend\n".to_string())
        );
    }

    #[test]
    fn the_same_lines_changed_twice_become_changes_to_review() {
        let Settled::Review(marked) = settle("a\nmine\nz\n", "a\ntheirs\nz\n") else {
            panic!("a review");
        };
        assert_eq!(pending::areas(&marked).len(), 1);
        assert_eq!(pending::reject_all(&marked), "a\nmine\nz\n");
        assert_eq!(pending::accept_all(&marked), "a\ntheirs\nz\n");
    }

    #[test]
    fn the_hoomate_conflict_of_december_13_is_reviewed() {
        // The note and its Dropbox copy, cut to the lines that differ: both saves touched the top.
        let note = "# HooMate\n\nArea: [Builds](Builds.md)\n\nPrototype:[v2](v2.html)\nhoomate is a personal agent app.\n";
        let copy =
            "# HooMate\n\nArea: [Builds](Builds.md).\n\nPrototyhoomate is a personal agent app.\n";
        let Settled::Review(marked) = settle(note, copy) else {
            panic!("a review");
        };
        assert_eq!(pending::reject_all(&marked), note);
        assert_eq!(pending::accept_all(&marked), copy);
    }

    #[test]
    fn changes_already_waiting_keep_both_files_unless_nothing_is_new() {
        assert_eq!(settle_files("a\n", "a\n", true), Settled::Same);
        assert_eq!(settle_files("a\nb\n", "a\nc\n", true), Settled::Keep);
        assert_eq!(
            settle_files("a\nb\n", "a\nb\nc\n", false),
            Settled::Merged("a\nb\nc\n".to_string())
        );
    }

    #[test]
    fn review_entries_are_signed_and_give_the_note_back() {
        let note = "a\nmine\nz\n";
        let Settled::Review(marked) = settle(note, "a\ntheirs\nz\n") else {
            panic!("a review");
        };
        let entries = review_entries(note, &marked, "Sync conflict", 1_765_700_000_000).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].author, "Sync conflict");
        assert_eq!(entries[0].run, Some(1_765_700_000_000));
        assert_eq!(pending::compose(note, &entries), marked);
        assert_eq!(review_entries("other\n", &marked, "x", 0), None);
    }

    #[test]
    fn a_save_merges_or_keeps_both() {
        assert_eq!(reconcile("a\n", "a\nb\n", None), Saved::Ours);
        assert_eq!(reconcile("a\n", "a\nb\n", Some("a\n")), Saved::Ours);
        assert_eq!(
            reconcile("a\n", "a\n", Some("a\nz\n")),
            Saved::Merged("a\nz\n".to_string())
        );
        assert_eq!(
            reconcile("a\nm\nz\n", "b\nm\nz\n", Some("a\nm\ny\n")),
            Saved::Merged("b\nm\ny\n".to_string())
        );
        assert_eq!(
            reconcile("a\n", "b\n", Some("c\n")),
            Saved::Clash {
                theirs: "c\n".to_string()
            }
        );
    }
}
