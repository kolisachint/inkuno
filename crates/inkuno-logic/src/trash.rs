//! The trash of a folder (a vault, or the scratch folder): a trashed item keeps its name, numbered
//! when the name is taken. Pure: `taken` says whether a name is already in the folder (the shell asks
//! the disk). The layout is the same for every folder:
//!
//! ```text
//! <folder>/.inkuno/trash/             the trashed notes and folders, under their names
//! <folder>/.inkuno/trash/.revisions/  the revision histories of the trashed items
//! ```
//!
//! Nothing in it is deleted, except by the two confirmed gestures: Empty Trash and Purge Revisions.

use std::path::{Path, PathBuf};

use crate::revision;

/// The trash of a folder, relative to its root: `.inkuno/trash`.
pub const DIR: &str = ".inkuno/trash";
/// The bin of the revision histories of the trashed items, inside the trash: a trashed note's history
/// waits here under the name the note got in the trash.
pub const REVISIONS: &str = ".revisions";
/// The trash of a vault before `DIR`: its notes and folders are moved from it on open.
pub const LEGACY_DIR: &str = ".trash";
/// The marker of the current layout, relative to the folder's root: `.inkuno/layout`, holding
/// `LAYOUT_TEXT`. Written whenever the layout is created or migrated; a folder that has it is
/// never migrated again.
pub const LAYOUT: &str = ".inkuno/layout";
/// The text of the layout marker.
pub const LAYOUT_TEXT: &str = "2\n";

/// One entry of `.inkuno/trash`, for `is_legacy_revision_bin`: its name, whether it is a folder,
/// and the names of what it holds (files and folders alike, by name only).
pub struct TrashEntry {
    pub name: String,
    pub dir: bool,
    pub children: Vec<String>,
}

/// Whether the entries of `.inkuno/trash` are the revision bin of an older layout (which sat where
/// the notes' trash is now): every entry is a folder holding only revision files (`NNNN.md`).
/// Anything else (a trashed note, a mixed folder, nothing at all) is the current trash, and
/// nothing moves: revision files are never filed where notes belong, and notes never where the
/// revision bin belongs.
pub fn is_legacy_revision_bin(entries: &[TrashEntry]) -> bool {
    !entries.is_empty()
        && entries.iter().all(|entry| {
            entry.dir
                && entry
                    .children
                    .iter()
                    .all(|child| revision::number_of(child).is_some())
        })
}

/// The trash of the folder at `root`: `root/.inkuno/trash`.
pub fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

/// The bin of the revision histories of the trashed items of the folder at `root`.
pub fn revision_bin(root: &Path) -> PathBuf {
    dir(root).join(REVISIONS)
}

/// Whether a name in the trash folder is a trashed item (a note or a folder), not the revision bin.
pub fn is_item(name: &str) -> bool {
    name != REVISIONS
}

/// The name a trashed item gets in a folder: `name` when free, else `2 name`, `3 name`… (the first
/// free one). Nothing in the folder is replaced.
pub fn name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| match n {
            1 => name.to_string(),
            n => format!("{n} {name}"),
        })
        .find(|candidate| !taken(candidate))
        .expect("the counter never ends")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_name_is_kept() {
        assert_eq!(name("Plan.md", |_| false), "Plan.md");
    }

    #[test]
    fn a_taken_name_is_numbered_with_the_first_free_number() {
        let taken = ["Plan.md", "2 Plan.md"];
        assert_eq!(name("Plan.md", |c| taken.contains(&c)), "3 Plan.md");
    }

    #[test]
    fn only_folders_of_revision_files_are_the_old_revision_bin() {
        let entry = |name: &str, dir: bool, children: &[&str]| TrashEntry {
            name: name.to_string(),
            dir,
            children: children.iter().map(|c| c.to_string()).collect(),
        };
        // The old bin: every entry a folder of numbered files only.
        assert!(is_legacy_revision_bin(&[entry(
            "Gone.md",
            true,
            &["0001.md", "0042.md"]
        )]));
        assert!(is_legacy_revision_bin(&[
            entry("A.md", true, &["0001.md"]),
            entry("B.md", true, &["0012.md"]),
        ]));
        // Anything else is the current trash: nothing in it moves.
        assert!(!is_legacy_revision_bin(&[]));
        assert!(!is_legacy_revision_bin(&[entry("Plan.md", false, &[])]));
        assert!(!is_legacy_revision_bin(&[
            entry("Gone.md", true, &["0001.md"]),
            entry("Plan.md", false, &[]),
        ]));
        assert!(!is_legacy_revision_bin(&[entry(
            "Gone.md",
            true,
            &["0001.md", "notes.md"]
        )]));
        assert!(!is_legacy_revision_bin(&[entry(
            "Gone.md",
            true,
            &["0001.txt"]
        )]));
    }

    #[test]
    fn the_trash_and_its_revision_bin_sit_under_the_folder_inkuno() {
        let root = Path::new("/home/a/vault");
        assert_eq!(dir(root), PathBuf::from("/home/a/vault/.inkuno/trash"));
        assert_eq!(
            revision_bin(root),
            PathBuf::from("/home/a/vault/.inkuno/trash/.revisions")
        );
        // The bin is not an item of the trash; a note is.
        assert!(!is_item(".revisions"));
        assert!(is_item("Plan.md"));
    }
}
