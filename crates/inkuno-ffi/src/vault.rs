//! The names of a vault folder: which items its list shows and in what order (`inkuno_logic::entries`),
//! the free name a new file takes and the sync-conflict copies (`inkuno_logic::names`), and the notes of the
//! scratch folder (`inkuno_logic::scratch`). The Swift side lists the folder and reads each item's
//! attributes; the rules are here.

use std::collections::HashSet;
use std::path::Path;

use inkuno_logic::{entries, names, scratch};

/// An item of a folder, as the Swift side read it.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct RawDirItem {
    /// The item's file name, as listed (an iCloud placeholder keeps its `.Name.md.icloud`).
    pub name: String,
    pub is_dir: bool,
    /// The item is in iCloud and not downloaded yet.
    pub not_downloaded: bool,
    /// When it was last modified, in Unix seconds; `None` when unknown.
    pub mtime_unix: Option<i64>,
}

/// What a row of the vault's list is.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Folder,
    /// A Markdown note (`.md`).
    Note,
    /// An HTML page (`.html`, `.htm`): read-only.
    Page,
    /// An image (png, jpg, gif, webp, svg, bmp, tiff, avif, heic, heif): read-only.
    Image,
}

impl From<entries::Kind> for EntryKind {
    fn from(kind: entries::Kind) -> Self {
        match kind {
            entries::Kind::Folder => Self::Folder,
            entries::Kind::Note => Self::Note,
            entries::Kind::Page => Self::Page,
            entries::Kind::Image => Self::Image,
        }
    }
}

impl From<EntryKind> for entries::Kind {
    fn from(kind: EntryKind) -> Self {
        match kind {
            EntryKind::Folder => Self::Folder,
            EntryKind::Note => Self::Note,
            EntryKind::Page => Self::Page,
            EntryKind::Image => Self::Image,
        }
    }
}

/// A row of the vault's list.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct ClassifiedEntry {
    /// The real file name: the item's, or the file an iCloud placeholder stands for (`Name.md` for
    /// `.Name.md.icloud`).
    pub real_name: String,
    /// The folder's name, or the file's name without its extension.
    pub title: String,
    pub kind: EntryKind,
    /// The file is not on disk until its download finishes: a placeholder, or an item not downloaded.
    pub not_downloaded: bool,
    pub mtime_unix: Option<i64>,
}

/// The rows of a folder's list, folders first, then in natural order (`Note 2` before `Note 10`,
/// ignoring case). Hidden items and other files are left out; an iCloud placeholder of a note, page or
/// image lists as its real file, with its real kind, not downloaded.
#[uniffi::export]
pub fn classify_and_sort_entries(items: Vec<RawDirItem>) -> Vec<ClassifiedEntry> {
    let mut rows: Vec<ClassifiedEntry> = items
        .into_iter()
        .filter_map(|item| {
            let listed = entries::listed(&item.name, item.is_dir)?;
            Some(ClassifiedEntry {
                title: entries::title(&listed.real_name, listed.kind),
                kind: listed.kind.into(),
                not_downloaded: listed.placeholder || item.not_downloaded,
                mtime_unix: item.mtime_unix,
                real_name: listed.real_name,
            })
        })
        .collect();
    rows.sort_by_cached_key(|row| entries::list_key(row.kind.into(), &row.title));
    rows
}

/// The title of a row: a folder's name, a file's name without its extension.
#[uniffi::export]
pub fn entry_title(file_name: String, is_folder: bool) -> String {
    let kind = match is_folder {
        true => entries::Kind::Folder,
        false => entries::Kind::Note,
    };
    entries::title(&file_name, kind)
}

/// The image extensions of the vault, lowercase, without the dot: the desktop's and HEIC/HEIF.
#[uniffi::export]
pub fn image_file_extensions() -> Vec<String> {
    entries::IMAGES
        .iter()
        .chain(entries::PHONE_IMAGES.iter())
        .map(|e| e.to_string())
        .collect()
}

/// Whether the file `name` is an image of the vault (`image_file_extensions`, ignoring case).
#[uniffi::export]
pub fn is_image_file_name(name: String) -> bool {
    entries::is_phone_image(Path::new(&name))
}

/// The iCloud placeholder that stands for the file `name` while it is not downloaded: `.Name.md.icloud`.
#[uniffi::export]
pub fn icloud_placeholder_name(name: String) -> String {
    entries::placeholder_name(&name)
}

/// The file an iCloud placeholder stands for: `.Name.md.icloud` is `Name.md`; `None` for another name.
#[uniffi::export]
pub fn icloud_placeholder_target(name: String) -> Option<String> {
    entries::placeholder_of(&name).map(String::from)
}

/// The first free name for the file (or folder) `name` among `taken`, the names of the folder: `name.ext`,
/// then `name 2.ext`, `name 3.ext`… A folder's name is numbered whole, its dots kept. Names compare
/// ignoring case, and an iCloud placeholder in `taken` (`.Name.md.icloud`) takes its file's name.
#[uniffi::export]
pub fn free_file_name(name: String, is_dir: bool, taken: Vec<String>) -> String {
    let taken = taken_set(&taken);
    names::free_name(&name, is_dir, |n| taken.contains(&n.to_lowercase()))
}

/// The name of a new note among `taken`, the names of its folder: `Untitled.md`, `Untitled 2.md`, …
/// (see `free_file_name`).
#[uniffi::export]
pub fn untitled_note_name(taken: Vec<String>) -> String {
    free_file_name("Untitled.md".into(), false, taken)
}

/// The name of the other side's version of the conflicting note `name`, made on `date`: `Week plan.md` is
/// `Week plan (conflict 2026-11-25).md` (see `free_file_name` to number it when taken).
#[uniffi::export]
pub fn conflict_copy_name(name: String, date: String) -> String {
    names::conflict_name(&name, &date)
}

/// The note a conflict copy belongs to: `Name (conflict DATE).md` and `Name (conflict DATE) 2.md` are
/// `Name.md`. `None` when the name is no conflict copy.
#[uniffi::export]
pub fn conflict_target(file_name: String) -> Option<String> {
    names::conflict_target(&file_name)
}

/// The scratch notes among the file names of the scratch folder, newest first: its `.md` files that are
/// not hidden (see `scratch_newest_first`).
#[uniffi::export]
pub fn scratch_note_names(names: Vec<String>) -> Vec<String> {
    scratch::note_names(names)
}

/// The names of `taken`, lowercase, placeholders read as their file's name.
fn taken_set(taken: &[String]) -> HashSet<String> {
    taken
        .iter()
        .map(|n| entries::placeholder_of(n).unwrap_or(n).to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, is_dir: bool) -> RawDirItem {
        RawDirItem {
            name: name.into(),
            is_dir,
            not_downloaded: false,
            mtime_unix: Some(7),
        }
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn folders_list_first_and_hidden_and_other_files_are_left_out() {
        let rows = classify_and_sort_entries(vec![
            item("Ideas.md", false),
            item("Projects", true),
            item("picture.png", false),
            item("clip.mp4", false),
            item(".inkuno", true),
            item(".hidden.md", false),
            item("photo.HEIC", false),
            item("Note 10.md", false),
            item("note 2.md", false),
        ]);
        let titles: Vec<_> = rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Projects", "Ideas", "note 2", "Note 10", "photo", "picture"]
        );
        assert_eq!(rows[0].kind, EntryKind::Folder);
        assert_eq!(rows[4].kind, EntryKind::Image);
        assert_eq!(rows[0].mtime_unix, Some(7));
    }

    #[test]
    fn a_placeholder_lists_as_its_real_file_not_downloaded() {
        let mut cloud = item("Late.md", false);
        cloud.not_downloaded = true;
        let rows = classify_and_sort_entries(vec![
            item(".Later.md.icloud", false),
            item(".Pic.png.icloud", false),
            item(".Sheet.html.icloud", false),
            item(".Something.txt.icloud", false),
            cloud,
        ]);
        let found: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.real_name.as_str(),
                    r.title.as_str(),
                    r.kind,
                    r.not_downloaded,
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("Late.md", "Late", EntryKind::Note, true),
                ("Later.md", "Later", EntryKind::Note, true),
                ("Pic.png", "Pic", EntryKind::Image, true),
                ("Sheet.html", "Sheet", EntryKind::Page, true),
            ]
        );
    }

    #[test]
    fn a_title_drops_a_files_extension_only() {
        assert_eq!(entry_title("Plan.md".into(), false), "Plan");
        assert_eq!(entry_title("v1.2".into(), true), "v1.2");
    }

    #[test]
    fn images_include_the_desktops_and_the_cameras() {
        let all = image_file_extensions();
        assert!(
            ["png", "avif", "heic", "heif", "svg"]
                .iter()
                .all(|e| all.contains(&e.to_string()))
        );
        assert!(is_image_file_name("PIC.PNG".into()));
        assert!(!is_image_file_name("pic.pdf".into()));
    }

    #[test]
    fn a_placeholder_name_round_trips() {
        assert_eq!(
            icloud_placeholder_name("Later.md".into()),
            ".Later.md.icloud"
        );
        assert_eq!(
            icloud_placeholder_target(".Later.md.icloud".into()).as_deref(),
            Some("Later.md")
        );
        assert_eq!(icloud_placeholder_target("Later.md".into()), None);
    }

    #[test]
    fn a_free_name_skips_taken_names_ignoring_case_and_placeholders() {
        assert_eq!(untitled_note_name(vec![]), "Untitled.md");
        assert_eq!(
            untitled_note_name(strings(&["untitled.md", "Untitled 2.md"])),
            "Untitled 3.md"
        );
        assert_eq!(
            untitled_note_name(strings(&[".Untitled.md.icloud"])),
            "Untitled 2.md"
        );
        assert_eq!(
            free_file_name(
                "2026-11-14-103200.md".into(),
                false,
                strings(&["2026-11-14-103200.md"])
            ),
            "2026-11-14-103200 2.md"
        );
        assert_eq!(
            free_file_name("v1.2".into(), true, strings(&["V1.2"])),
            "v1.2 2"
        );
    }

    #[test]
    fn conflict_copies_are_named_and_mapped_back() {
        let copy = conflict_copy_name("Week plan.md".into(), "2026-11-25".into());
        assert_eq!(copy, "Week plan (conflict 2026-11-25).md");
        assert_eq!(
            conflict_target(copy.clone()).as_deref(),
            Some("Week plan.md")
        );
        let numbered = free_file_name(copy.clone(), false, vec![copy]);
        assert_eq!(numbered, "Week plan (conflict 2026-11-25) 2.md");
        assert_eq!(conflict_target(numbered).as_deref(), Some("Week plan.md"));
        assert_eq!(conflict_target("Week plan.md".into()), None);
    }

    #[test]
    fn a_name_that_only_looks_like_a_conflict_copy_maps_nowhere() {
        assert_eq!(conflict_target("Week (plan).md".into()), None);
        assert_eq!(
            conflict_target("Week plan (conflict 2026-11-25) tomorrow.md".into()),
            None
        );
        assert_eq!(
            conflict_target("notes (conflict 2026-11-25)".into()).as_deref(),
            Some("notes")
        );
        assert_eq!(
            conflict_copy_name("notes".into(), "2026-11-25".into()),
            "notes (conflict 2026-11-25)"
        );
    }

    #[test]
    fn scratch_notes_are_the_visible_md_files_newest_first() {
        assert_eq!(
            scratch_note_names(strings(&[
                "2026-11-14-093000.md",
                "2026-11-14-103200.md",
                ".2026-11-14-110000.md",
                "image.png",
            ])),
            ["2026-11-14-103200.md", "2026-11-14-093000.md"]
        );
    }
}
