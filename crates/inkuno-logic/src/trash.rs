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
/// The set-aside name of the older revision bin while `migration_plan` moves it, relative to the
/// folder's root: kept if the move is interrupted, and the next run finishes it.
pub const MOVING: &str = ".inkuno/trash-moving";

/// One entry of `.inkuno/trash`, for `is_legacy_revision_bin`: its name, whether it is a folder,
/// and the names of what it holds (files and folders alike, by name only).
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// What `migration_plan` needs to know of a folder's disk, read by the shell before anything moves.
/// Names are matched exactly (`.trash`, not `.Trash`): on a case-insensitive disk, the home folder's
/// own `~/.Trash` is not a vault's `.trash`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutSnapshot {
    /// The layout marker (`LAYOUT`) exists: the folder never migrates again.
    pub marked: bool,
    /// `MOVING` is a folder: an interrupted move of the older revision bin.
    pub moving: bool,
    /// The revision bin (`DIR/REVISIONS`) exists.
    pub bin: bool,
    /// The entries of `DIR` when it is a folder (`None` otherwise). An entry that cannot be read is
    /// given as a file: it is not a revision history, so the trash keeps everything.
    pub trash: Option<Vec<TrashEntry>>,
    /// The folder is the scratch folder: its older `.revisions` folder moves too.
    pub scratch: bool,
    /// The scratch folder's older revision folder (`revision::LEGACY_SCRATCH_DIR`) is a folder.
    pub legacy_revisions: bool,
    /// That folder holds an entry named exactly `LEGACY_DIR` (its bin of trashed histories).
    pub legacy_revisions_trash: bool,
    /// The root holds an entry named exactly `LEGACY_DIR` (the trash of an older version).
    pub legacy_trash: bool,
}

/// One step of a layout migration, with paths relative to the folder's root. The shell runs them in
/// order and stops at the first that fails (but `RemoveEmptyDir`, which may fail silently).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationStep {
    /// Creates the folder and its parents.
    CreateDir(String),
    /// Renames `from` to `to`, which must not exist.
    Move { from: String, to: String },
    /// Moves every entry of `from` into `to` (created first), each under its name, numbered when
    /// taken (`name`): nothing is overwritten. `skip` names an entry that stays where it is.
    MoveEntries {
        from: String,
        to: String,
        skip: Option<String>,
    },
    /// Removes the folder if it is empty; a failure is not an error.
    RemoveEmptyDir(String),
    /// Writes the layout marker (`LAYOUT` holding `LAYOUT_TEXT`), atomically.
    WriteMarker,
}

/// The steps that bring a folder's layout up to date, from what `snapshot` read of it. A marked folder
/// has none. Otherwise: an interrupted move of the older revision bin finishes; or a trash holding
/// nothing but revision histories (the revision bin of an older layout, which sat at `DIR`) is set
/// aside to `MOVING` and becomes the `REVISIONS` folder of a new trash; for the scratch folder, its
/// `.revisions` (the histories, and the bin in `.revisions/.trash`) moves under `.inkuno`; an older
/// `.trash` moves its entries into the trash. The marker is written last, so running it again finds
/// nothing to move.
pub fn migration_plan(snapshot: &LayoutSnapshot) -> Vec<MigrationStep> {
    use MigrationStep::*;
    if snapshot.marked {
        return Vec::new();
    }
    let bin = format!("{DIR}/{REVISIONS}");
    let mut steps = Vec::new();
    let legacy_bin = || {
        !snapshot.bin
            && snapshot
                .trash
                .as_deref()
                .is_some_and(is_legacy_revision_bin)
    };
    if snapshot.moving {
        steps.push(CreateDir(DIR.to_string()));
        steps.push(Move {
            from: MOVING.to_string(),
            to: bin.clone(),
        });
    } else if legacy_bin() {
        steps.push(Move {
            from: DIR.to_string(),
            to: MOVING.to_string(),
        });
        steps.push(CreateDir(DIR.to_string()));
        steps.push(Move {
            from: MOVING.to_string(),
            to: bin.clone(),
        });
    }
    if snapshot.scratch && snapshot.legacy_revisions {
        let legacy = revision::LEGACY_SCRATCH_DIR;
        if snapshot.legacy_revisions_trash {
            let legacy_bin = format!("{legacy}/{LEGACY_DIR}");
            steps.push(MoveEntries {
                from: legacy_bin.clone(),
                to: bin.clone(),
                skip: None,
            });
            steps.push(RemoveEmptyDir(legacy_bin));
        }
        steps.push(MoveEntries {
            from: legacy.to_string(),
            to: revision::DIR.to_string(),
            skip: Some(LEGACY_DIR.to_string()),
        });
        steps.push(RemoveEmptyDir(legacy.to_string()));
    }
    if snapshot.legacy_trash {
        steps.push(MoveEntries {
            from: LEGACY_DIR.to_string(),
            to: DIR.to_string(),
            skip: None,
        });
        steps.push(RemoveEmptyDir(LEGACY_DIR.to_string()));
    }
    steps.push(WriteMarker);
    steps
}

/// What Empty Trash deletes, by name, from the names in the trash folder: its items (not the revision
/// bin), by name order. With `confirmed` (the items the confirmation named), only those: anything
/// trashed after the confirmation opened stays.
pub fn empty_targets(names: &[String], confirmed: Option<&[String]>) -> Vec<String> {
    let mut items: Vec<String> = names
        .iter()
        .filter(|name| is_item(name))
        .filter(|name| confirmed.is_none_or(|confirmed| confirmed.contains(name)))
        .cloned()
        .collect();
    items.sort();
    items
}

/// The folder an item at `rel_path` (vault-relative, `/` separated) goes back to from the trash: its
/// parent, `""` for the root (`ideas/plan.md` is `ideas`, `plan.md` is `""`).
pub fn origin_of(rel_path: &str) -> &str {
    let rel = rel_path.trim_end_matches('/');
    rel.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The origin record of a trashed item: the folder it came from (`""` for the root), then the item's
/// file number (its inode, which a rename keeps), one per line.
pub fn origin_render(folder: &str, file_number: u64) -> String {
    format!("{folder}\n{file_number}\n")
}

/// The folder a trashed item goes back to, from its origin record: the folder of the first line
/// (`origin_folder`), only when the second line is `file_number`, the item's number now. `None` when
/// the record belongs to another item that once had this name, predates the number, or names no
/// plain folder: the item then goes back to the root.
pub fn origin_parse(record: &str, file_number: u64) -> Option<String> {
    let mut lines = record.split('\n');
    let folder = lines.next()?;
    let number = lines.next()?;
    (number.trim() == file_number.to_string())
        .then(|| origin_folder(folder))
        .flatten()
}

/// The folder an item was in before it was trashed, read from the folder line of its origin record.
/// The result is one vault-relative line, `""` for the root. `./` and a trailing `/` are dropped.
/// `None` for an absolute path, for `..`, `.` or an empty part, for a hidden folder (`.trash`,
/// `.inkuno`), and for any control character inside the text (a `\n` that joins a second line, a
/// `\r` or a `\t`).
pub fn origin_folder(text: &str) -> Option<String> {
    let text = text.trim();
    if text.chars().any(char::is_control) || text.starts_with('/') {
        return None;
    }
    let rel = text.strip_prefix("./").unwrap_or(text);
    let rel = rel.strip_suffix('/').unwrap_or(rel);
    if rel.is_empty() {
        return Some(String::new());
    }
    // A part starting with `.` covers `.`, `..` and the hidden app folders alike.
    rel.split('/')
        .all(|part| !part.is_empty() && !part.starts_with('.'))
        .then(|| rel.to_string())
}

/// The name a trashed item's origin folder shows under its title: the folder, or `Notes` for the
/// vault root, as the tree labels it.
pub fn origin_shown(folder: &str) -> &str {
    match folder {
        "" => "Notes",
        folder => folder,
    }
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

    fn snapshot() -> LayoutSnapshot {
        LayoutSnapshot::default()
    }

    fn history(name: &str) -> TrashEntry {
        TrashEntry {
            name: name.to_string(),
            dir: true,
            children: vec!["0001.md".to_string()],
        }
    }

    fn note(name: &str) -> TrashEntry {
        TrashEntry {
            name: name.to_string(),
            dir: false,
            children: Vec::new(),
        }
    }

    #[test]
    fn a_marked_folder_never_migrates_and_a_new_one_is_only_marked() {
        let marked = LayoutSnapshot {
            marked: true,
            legacy_trash: true,
            ..snapshot()
        };
        assert!(migration_plan(&marked).is_empty());
        assert_eq!(migration_plan(&snapshot()), [MigrationStep::WriteMarker]);
    }

    #[test]
    fn an_older_revision_bin_becomes_the_bin_of_a_new_trash() {
        use MigrationStep::*;
        let old = LayoutSnapshot {
            trash: Some(vec![history("Old.md")]),
            legacy_trash: true,
            ..snapshot()
        };
        assert_eq!(
            migration_plan(&old),
            [
                Move {
                    from: ".inkuno/trash".into(),
                    to: ".inkuno/trash-moving".into()
                },
                CreateDir(".inkuno/trash".into()),
                Move {
                    from: ".inkuno/trash-moving".into(),
                    to: ".inkuno/trash/.revisions".into()
                },
                MoveEntries {
                    from: ".trash".into(),
                    to: ".inkuno/trash".into(),
                    skip: None
                },
                RemoveEmptyDir(".trash".into()),
                WriteMarker,
            ]
        );
    }

    #[test]
    fn a_trash_of_notes_or_a_mixed_one_stays_where_it_is() {
        for trash in [
            vec![note("Old.md")],
            vec![history("Old.md"), note("Stray.md")],
            vec![],
        ] {
            let snap = LayoutSnapshot {
                trash: Some(trash),
                ..snapshot()
            };
            assert_eq!(migration_plan(&snap), [MigrationStep::WriteMarker]);
        }
        // A trash that already has its bin is the current one.
        let with_bin = LayoutSnapshot {
            bin: true,
            trash: Some(vec![history("Old.md")]),
            ..snapshot()
        };
        assert_eq!(migration_plan(&with_bin), [MigrationStep::WriteMarker]);
    }

    #[test]
    fn an_interrupted_move_is_finished() {
        use MigrationStep::*;
        let snap = LayoutSnapshot {
            moving: true,
            trash: Some(vec![history("Old.md")]),
            ..snapshot()
        };
        assert_eq!(
            migration_plan(&snap),
            [
                CreateDir(".inkuno/trash".into()),
                Move {
                    from: ".inkuno/trash-moving".into(),
                    to: ".inkuno/trash/.revisions".into()
                },
                WriteMarker,
            ]
        );
    }

    #[test]
    fn the_older_scratch_revisions_move_under_inkuno() {
        use MigrationStep::*;
        let snap = LayoutSnapshot {
            scratch: true,
            legacy_revisions: true,
            legacy_revisions_trash: true,
            ..snapshot()
        };
        assert_eq!(
            migration_plan(&snap),
            [
                MoveEntries {
                    from: ".revisions/.trash".into(),
                    to: ".inkuno/trash/.revisions".into(),
                    skip: None
                },
                RemoveEmptyDir(".revisions/.trash".into()),
                MoveEntries {
                    from: ".revisions".into(),
                    to: ".inkuno/revisions".into(),
                    skip: Some(".trash".into())
                },
                RemoveEmptyDir(".revisions".into()),
                WriteMarker,
            ]
        );
        // A vault's `.revisions` is a folder of its own: it never moves.
        let vault = LayoutSnapshot {
            scratch: false,
            ..snap
        };
        assert_eq!(migration_plan(&vault), [WriteMarker]);
    }

    #[test]
    fn empty_trash_takes_the_items_or_only_the_confirmed_ones() {
        let names: Vec<String> = ["b.md", ".revisions", "a.md", "Folder"]
            .map(String::from)
            .to_vec();
        assert_eq!(empty_targets(&names, None), ["Folder", "a.md", "b.md"]);
        let confirmed = ["a.md".to_string(), "gone.md".to_string()];
        assert_eq!(empty_targets(&names, Some(&confirmed)), ["a.md"]);
        assert!(empty_targets(&names, Some(&[])).is_empty());
    }

    #[test]
    fn the_origin_is_the_parent_folder() {
        assert_eq!(origin_of("plan.md"), "");
        assert_eq!(origin_of("ideas/plan.md"), "ideas");
        assert_eq!(origin_of("ideas/deep/plan.md"), "ideas/deep");
        assert_eq!(origin_of("ideas/Folder/"), "ideas");
        assert_eq!(origin_render("ideas", 42), "ideas\n42\n");
        assert_eq!(origin_render("", 7), "\n7\n");
        assert_eq!(origin_shown(""), "Notes");
        assert_eq!(origin_shown("ideas"), "ideas");
    }

    #[test]
    fn a_record_counts_only_with_the_items_file_number() {
        let parse = |text: &str| origin_parse(text, 42);
        assert_eq!(parse("ideas/deep\n42\n").as_deref(), Some("ideas/deep"));
        assert_eq!(parse("ideas/deep/\n42\n").as_deref(), Some("ideas/deep"));
        assert_eq!(parse("ideas/deep\n42").as_deref(), Some("ideas/deep"));
        assert_eq!(parse("ideas/deep\n 42 \n").as_deref(), Some("ideas/deep"));
        assert_eq!(parse("\n42\n").as_deref(), Some(""));
        // Another item's record, one older than the number, or no plain folder: the root.
        for bad in [
            "ideas/deep\n43\n",
            "ideas/deep",
            "",
            "../outside\n42\n",
            "/absolute\n42\n",
            ".trash\n42\n",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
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
