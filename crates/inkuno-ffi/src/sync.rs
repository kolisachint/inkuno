//! Sync conflicts, as the iPhone app settles them: the same rules as the Mac (`inkuno_logic::sync`),
//! the Swift side only reading, writing and trashing the files.

use inkuno_logic::sync::{self, Saved, Settled};

use crate::changes::PendingEntry;

/// What to do with a conflict copy (`settle_conflict_copy`).
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum SettledCopy {
    /// The note holds everything the copy does: trash the copy.
    Same,
    /// Write `text` to the note (save its old text as a version first), then trash the copy.
    Merged { text: String },
    /// Both changed the same lines: write `entries` as the note's pending list, then trash the copy.
    Review { entries: Vec<PendingEntry> },
    /// Leave both files as they are.
    Keep,
}

/// How a note being saved meets its file (`reconcile_save`).
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum SaveReconciled {
    /// Write the editor's text as it is.
    Ours,
    /// Write `text`: both devices' changes.
    Merged { text: String },
    /// Write the editor's text, and keep `theirs` as a conflict copy beside the note.
    Clash { theirs: String },
}

/// The note a conflict copy belongs to, whichever tool left it: Inkuno (`Plan (conflict DATE).md`),
/// Dropbox (`Plan (Mac's conflicted copy).md`) or Syncthing (`Plan.sync-conflict-….md`). `None` when the
/// name is no conflict copy.
#[uniffi::export]
pub fn conflict_target(file_name: String) -> Option<String> {
    sync::target_of(&file_name)
}

/// How the conflict copy `copy` is settled against its `note` (both as their files hold them). `lists`:
/// whether either has pending changes beside it. Changes to review are signed `author`, at
/// `unix_millis`.
#[uniffi::export]
pub fn settle_conflict_copy(
    note: String,
    copy: String,
    lists: bool,
    author: String,
    unix_millis: u64,
) -> SettledCopy {
    match sync::settle_files(&note, &copy, lists) {
        Settled::Same => SettledCopy::Same,
        Settled::Keep => SettledCopy::Keep,
        Settled::Merged(text) => SettledCopy::Merged { text },
        Settled::Review(marked) => match sync::review_entries(&note, &marked, &author, unix_millis)
        {
            Some(entries) => SettledCopy::Review {
                entries: entries.into_iter().map(PendingEntry::from).collect(),
            },
            None => SettledCopy::Keep,
        },
    }
}

/// The editor's text `ours`, read or last written as `base`, against the file's text now (`disk`,
/// `None` when it is gone).
#[uniffi::export]
pub fn reconcile_save(base: String, ours: String, disk: Option<String>) -> SaveReconciled {
    match sync::reconcile(&base, &ours, disk.as_deref()) {
        Saved::Ours => SaveReconciled::Ours,
        Saved::Merged(text) => SaveReconciled::Merged { text },
        Saved::Clash { theirs } => SaveReconciled::Clash { theirs },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropbox_and_inkuno_copies_map_back() {
        assert_eq!(
            conflict_target("HooMate (sachin koli's conflicted copy).md".into()).as_deref(),
            Some("HooMate.md")
        );
        assert_eq!(
            conflict_target("Week plan (conflict 2026-11-25) 2.md".into()).as_deref(),
            Some("Week plan.md")
        );
        assert_eq!(conflict_target("Week (plan).md".into()), None);
    }

    #[test]
    fn a_clash_becomes_signed_changes() {
        let settled = settle_conflict_copy(
            "a\nmine\nz\n".into(),
            "a\ntheirs\nz\n".into(),
            false,
            "Sync conflict".into(),
            1_000,
        );
        let SettledCopy::Review { entries } = settled else {
            panic!("a review");
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].author, "Sync conflict");
        assert_eq!(
            settle_conflict_copy("a\n".into(), "a\nb\n".into(), true, "x".into(), 0),
            SettledCopy::Keep
        );
    }

    #[test]
    fn a_save_reconciles() {
        assert_eq!(
            reconcile_save("a\n".into(), "b\n".into(), None),
            SaveReconciled::Ours
        );
        assert_eq!(
            reconcile_save("a\n".into(), "b\n".into(), Some("c\n".into())),
            SaveReconciled::Clash {
                theirs: "c\n".into()
            }
        );
    }
}

/// Measures, not checks: `cargo test -p inkuno-ffi --release -- --ignored --nocapture bench_index`.
#[cfg(test)]
mod bench {
    use crate::index::{NoteInput, VaultIndex};
    use std::time::Instant;

    #[test]
    #[ignore]
    fn bench_index() {
        for notes in [2_000, 10_000] {
            let inputs: Vec<NoteInput> = (0..notes)
                .map(|i| NoteInput {
                    path: format!("folder {}/Note {i}.md", i % 40),
                    body: format!(
                        "# Note {i}\n\nArea: [[Note {}]] #tag{}\n\n- [ ] task {i}\n{}\n",
                        (i * 7) % notes,
                        i % 30,
                        "Some words about the project and its plan. ".repeat(20)
                    ),
                    mtime_unix: 1_765_000_000,
                })
                .collect();
            let start = Instant::now();
            let index = VaultIndex::new(inputs);
            let build = start.elapsed();
            let start = Instant::now();
            let hits = index.search("project plan".into(), 50).len();
            let search = start.elapsed();
            let start = Instant::now();
            let rare = index.search("Note 1234".into(), 50).len();
            let search_name = start.elapsed();
            println!(
                "{notes} notes: index build {build:?}, search words {search:?} ({hits} hits), search a name {search_name:?} ({rare} hits)"
            );
        }
    }
}
