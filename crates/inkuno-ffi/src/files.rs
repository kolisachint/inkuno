//! Where the desktop keeps what goes with a note: its pending-changes list, its revision history
//! and the trash. Paths are relative to the vault folder (or to the scratch folder), `/` separated;
//! the Swift side does the file IO with `NSFileCoordinator`. `None` for a path that the desktop
//! would not map (empty, absolute, or climbing with `..`).

use inkuno_logic::{revision, trash};

/// The parts of a vault-relative path: `.` parts and empty parts are dropped, `..` refused.
fn parts_of(rel: &str) -> Option<Vec<&str>> {
    if rel.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then_some(parts)
}

/// A single file name of a trash folder: one part, neither empty nor `.`/`..`.
fn name_of(name: &str) -> Option<&str> {
    match parts_of(name)?.as_slice() {
        [one] => Some(one),
        _ => None,
    }
}

/// The folder of the revisions of a vault note (or of a folder of notes): the same path under
/// `.inkuno/revisions/`, so `ideas/plan.md` is `.inkuno/revisions/ideas/plan.md`.
#[uniffi::export]
pub fn revision_folder(note_path: String) -> Option<String> {
    Some(format!(
        ".inkuno/revisions/{}",
        parts_of(&note_path)?.join("/")
    ))
}

/// The folder of the revisions of a scratch note, named `name`: `.inkuno/revisions/<name>`, the layout
/// of a vault (the scratch folder has the same one).
#[uniffi::export]
pub fn scratch_revision_folder(name: String) -> Option<String> {
    Some(format!(".inkuno/revisions/{}", name_of(&name)?))
}

/// The pending-changes list of a vault note: `.inkuno/pending/<note path>.json`. A scratch note's
/// list is the same with its file name alone (its path is then just the name).
#[uniffi::export]
pub fn sidecar_path(note_path: String) -> Option<String> {
    Some(format!(
        ".inkuno/pending/{}.json",
        parts_of(&note_path)?.join("/")
    ))
}

/// The bin of a trashed note's pending-changes list: `.inkuno/pending-trash/<trashed name>.json`,
/// where `trashed name` is the name the item got in the trash (see `trash_name`).
#[uniffi::export]
pub fn trashed_sidecar_path(trashed_name: String) -> Option<String> {
    Some(format!(
        ".inkuno/pending-trash/{}.json",
        name_of(&trashed_name)?
    ))
}

/// The origin record of a trashed item: `.inkuno/trash-origin/<trashed name>.txt`, which holds the
/// folder the item was in (see `trash_origin_folder`). `trashed name` is as in `trash_name`.
#[uniffi::export]
pub fn trash_origin_path(trashed_name: String) -> Option<String> {
    Some(format!(
        ".inkuno/trash-origin/{}.txt",
        name_of(&trashed_name)?
    ))
}

/// The folder an item was in before it was trashed, read from the first line of its origin record
/// (the folder). The record is `folder\nfileNumber\n` and the caller passes the folder line alone.
/// The result is one vault-relative line, `""` for the root. `./` and a trailing `/` are dropped.
/// `None` for an absolute path, for `..`, `.` or an empty part, for a hidden folder (`.trash`,
/// `.inkuno`), and for any control character inside the text (a `\n` that joins a second line, a
/// `\r` or a `\t`).
#[uniffi::export]
pub fn trash_origin_folder(text: String) -> Option<String> {
    let text = text.trim();
    if text.chars().any(char::is_control) {
        return None;
    }
    if text.starts_with('/') {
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

/// The trash of a vault, where deleted notes and folders go: `.inkuno/trash` at the root. The same
/// for the scratch folder (`scratch_trash_folder`): one layout for every folder.
#[uniffi::export]
pub fn vault_trash_folder() -> String {
    trash::DIR.to_string()
}

/// The bin of a vault's revision histories, inside its trash: `.inkuno/trash/.revisions`. A trashed
/// note's history waits there under the name the note got in the trash.
#[uniffi::export]
pub fn vault_revision_bin() -> String {
    format!("{}/{}", trash::DIR, trash::REVISIONS)
}

/// The trash of a scratch folder: `.inkuno/trash` in the scratch folder.
#[uniffi::export]
pub fn scratch_trash_folder() -> String {
    trash::DIR.to_string()
}

/// The bin of the scratch folder's revision histories: `.inkuno/trash/.revisions`.
#[uniffi::export]
pub fn scratch_revision_bin() -> String {
    format!("{}/{}", trash::DIR, trash::REVISIONS)
}

/// The trash of a vault before `vault_trash_folder`: `.trash` at the root. Its notes move into the
/// trash on open, and the revision bin of an older version (`.inkuno/trash`, before it held the trash)
/// into `vault_revision_bin`.
#[uniffi::export]
pub fn legacy_trash_folder() -> String {
    trash::LEGACY_DIR.to_string()
}

/// The folder an older scratch folder kept its revisions in: `.revisions`, moved into
/// `.inkuno/revisions` on open (its `.trash` into the revision bin).
#[uniffi::export]
pub fn legacy_scratch_revision_folder() -> String {
    revision::LEGACY_SCRATCH_DIR.to_string()
}

/// The marker of the current layout, relative to the folder's root: `.inkuno/layout`. The desktop
/// writes it whenever the layout is created or migrated; a folder that has it is never migrated
/// again. The iOS side reads and writes the files itself: it stamps the marker after settling a
/// folder, and checks it before migrating.
#[uniffi::export]
pub fn layout_marker_name() -> String {
    trash::LAYOUT.to_string()
}

/// The text of the layout marker: `layout_marker_name` holds exactly this.
#[uniffi::export]
pub fn layout_marker_text() -> String {
    trash::LAYOUT_TEXT.to_string()
}

/// One entry of `.inkuno/trash`, for `is_legacy_revision_bin`: its name, whether it is a folder,
/// and the names of what it holds.
#[derive(uniffi::Record)]
pub struct TrashEntry {
    pub name: String,
    pub dir: bool,
    pub children: Vec<String>,
}

/// Whether the entries of `.inkuno/trash` are the revision bin of an older layout: every entry a
/// folder holding only revision files (`NNNN.md`). The iOS side lists the trash and asks before
/// moving anything, with the same rule as the desktop (`inkuno_logic::trash`).
#[uniffi::export]
pub fn is_legacy_revision_bin(entries: Vec<TrashEntry>) -> bool {
    let entries: Vec<inkuno_logic::trash::TrashEntry> = entries
        .into_iter()
        .map(|entry| inkuno_logic::trash::TrashEntry {
            name: entry.name,
            dir: entry.dir,
            children: entry.children,
        })
        .collect();
    inkuno_logic::trash::is_legacy_revision_bin(&entries)
}

/// The name an item gets in a trash folder: `name` if no item of that name is there, else `2 name`,
/// `3 name`… (the first free one). `taken` lists the names in the folder. Names are compared without
/// case, as macOS and Windows file systems do, so that nothing is replaced on either.
#[uniffi::export]
pub fn trash_name(name: String, taken: Vec<String>) -> String {
    let taken: Vec<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    // ponytail: the names are read from a listing the caller made, not from the disk: a name that
    // appears between that listing and the move is not seen. The Swift side moves with
    // NSFileCoordinator, which makes the move itself refuse to replace an existing item.
    trash::name(&name, |candidate| taken.contains(&candidate.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_revision_folder_mirrors_the_note_path() {
        assert_eq!(
            revision_folder("ideas/plan.md".into()).as_deref(),
            Some(".inkuno/revisions/ideas/plan.md")
        );
        assert_eq!(
            revision_folder("./plan.md".into()).as_deref(),
            Some(".inkuno/revisions/plan.md")
        );
        assert_eq!(revision_folder("../plan.md".into()), None);
        assert_eq!(revision_folder("/plan.md".into()), None);
        assert_eq!(revision_folder(String::new()), None);
        assert_eq!(revision_folder(".".into()), None);
    }

    #[test]
    fn a_scratch_note_has_its_own_folder_and_list() {
        assert_eq!(
            scratch_revision_folder("2026-11-24-103200.md".into()).as_deref(),
            Some(".inkuno/revisions/2026-11-24-103200.md")
        );
        assert_eq!(scratch_revision_folder("a/b.md".into()), None);
        assert_eq!(
            sidecar_path("2026-11-24-103200.md".into()).as_deref(),
            Some(".inkuno/pending/2026-11-24-103200.md.json")
        );
    }

    #[test]
    fn the_pending_list_mirrors_the_note_path() {
        assert_eq!(
            sidecar_path("ideas/plan.md".into()).as_deref(),
            Some(".inkuno/pending/ideas/plan.md.json")
        );
        assert_eq!(sidecar_path("../x.md".into()), None);
        assert_eq!(
            trashed_sidecar_path("2 plan.md".into()).as_deref(),
            Some(".inkuno/pending-trash/2 plan.md.json")
        );
        assert_eq!(trashed_sidecar_path("a/plan.md".into()), None);
    }

    #[test]
    fn the_layout_marker_and_the_old_revision_bin_rule_are_shared() {
        assert_eq!(layout_marker_name(), ".inkuno/layout");
        assert_eq!(layout_marker_text(), "2\n");
        let dir = |children: &[&str]| TrashEntry {
            name: "Gone.md".into(),
            dir: true,
            children: children.iter().map(|c| c.to_string()).collect(),
        };
        assert!(is_legacy_revision_bin(vec![dir(&["0001.md"])]));
        assert!(!is_legacy_revision_bin(vec![dir(&["0001.md", "note.md"])]));
        assert!(!is_legacy_revision_bin(vec![]));
    }

    #[test]
    fn the_origin_record_sits_beside_the_trashed_name() {
        assert_eq!(
            trash_origin_path("2 plan.md".into()).as_deref(),
            Some(".inkuno/trash-origin/2 plan.md.txt")
        );
        assert_eq!(trash_origin_path("a/plan.md".into()), None);
        assert_eq!(trash_origin_path("../plan.md".into()), None);
        assert_eq!(trash_origin_path(String::new()), None);
    }

    #[test]
    fn the_origin_folder_is_a_plain_vault_path() {
        assert_eq!(
            trash_origin_folder("notes/ideas".into()).as_deref(),
            Some("notes/ideas")
        );
        assert_eq!(
            trash_origin_folder("./notes/ideas/\n".into()).as_deref(),
            Some("notes/ideas")
        );
        assert_eq!(
            trash_origin_folder("notes/ideas/".into()).as_deref(),
            Some("notes/ideas")
        );
        assert_eq!(trash_origin_folder(String::new()).as_deref(), Some(""));
        assert_eq!(trash_origin_folder("./".into()).as_deref(), Some(""));
        assert_eq!(trash_origin_folder("  \n".into()).as_deref(), Some(""));
    }

    #[test]
    fn an_origin_that_is_not_a_plain_folder_is_refused() {
        for bad in [
            "../x",
            "/x",
            "/",
            "a/../b",
            "a/./b",
            ".",
            "./.",
            ".trash",
            ".inkuno/trash-origin",
            "notes/.hidden",
            "notes//ideas",
            "./../x",
        ] {
            assert_eq!(trash_origin_folder(bad.into()), None, "{bad}");
        }
    }

    #[test]
    fn a_record_with_a_second_line_or_a_control_character_is_refused() {
        // The whole record is not a folder: its second line is the file number.
        assert_eq!(trash_origin_folder("ideas\n42".into()), None);
        assert_eq!(trash_origin_folder("ideas\n42\n".into()), None);
        assert_eq!(trash_origin_folder("ideas\r\n42".into()), None);
        assert_eq!(trash_origin_folder("ideas\tx".into()), None);
        assert_eq!(trash_origin_folder("ideas\u{7}".into()), None);
        // The folder line alone, as the caller passes it, is the folder.
        assert_eq!(
            trash_origin_folder("ideas".into()).as_deref(),
            Some("ideas")
        );
    }

    #[test]
    fn the_bins_are_where_the_desktop_keeps_them() {
        assert_eq!(vault_trash_folder(), ".inkuno/trash");
        assert_eq!(vault_revision_bin(), ".inkuno/trash/.revisions");
        assert_eq!(legacy_trash_folder(), ".trash");
        assert_eq!(legacy_scratch_revision_folder(), ".revisions");
        assert_eq!(scratch_trash_folder(), ".inkuno/trash");
        assert_eq!(scratch_revision_bin(), ".inkuno/trash/.revisions");
    }

    #[test]
    fn a_trashed_name_is_numbered_past_the_taken_ones() {
        assert_eq!(trash_name("plan.md".into(), vec![]), "plan.md");
        assert_eq!(
            trash_name("plan.md".into(), vec!["Plan.md".into()]),
            "2 plan.md"
        );
        assert_eq!(
            trash_name(
                "plan.md".into(),
                vec!["plan.md".into(), "2 plan.md".into(), "other".into()]
            ),
            "3 plan.md"
        );
    }
}
