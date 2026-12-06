//! Names a new file takes in a folder: the first free one (`Untitled.md`, `Untitled 2.md`, …), and the
//! copy a sync conflict leaves next to its note (`Week plan (conflict 2026-11-25).md`). Whether a name is
//! taken is the caller's question (the disk, or a listing): nothing here reads a folder.

use std::path::Path;

/// `name` split into its stem and its extension, as a path reads them: `plan.md` is (`plan`, `md`),
/// `archive.tar.gz` (`archive.tar`, `gz`). A folder is never split: `v1.2` stays whole.
fn split(name: &str, folder: bool) -> (&str, Option<&str>) {
    let path = Path::new(name);
    match (folder, path.extension().and_then(|e| e.to_str())) {
        (false, Some(extension)) => (
            path.file_stem().and_then(|s| s.to_str()).unwrap_or(name),
            Some(extension),
        ),
        _ => (name, None),
    }
}

/// The first free name of `stem` with `extension`: `stem.extension`, then `stem 2.extension`,
/// `stem 3.extension`… `taken` says whether a name is in use. The extension may hold dots (`tar.gz`).
pub fn free(stem: &str, extension: Option<&str>, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| {
            let numbered = match n {
                1 => stem.to_string(),
                n => format!("{stem} {n}"),
            };
            match extension {
                Some(extension) => format!("{numbered}.{extension}"),
                None => numbered,
            }
        })
        .find(|name| !taken(name))
        .expect("a free name")
}

/// A free name for the file (or the folder) `name`: `name.ext`, then `name 2.ext`, `name 3.ext`… A
/// folder's name is numbered whole, its dots kept. Nothing is ever overwritten.
pub fn free_name(name: &str, folder: bool, taken: impl Fn(&str) -> bool) -> String {
    let (stem, extension) = split(name, folder);
    free(stem, extension, taken)
}

/// The name of the other side's version of the conflicting note `name`, kept next to it as Dropbox and
/// Syncthing do (plain-folder sync keeps both versions, no markers in the note):
/// `Week plan.md` on `2026-11-25` is `Week plan (conflict 2026-11-25).md`.
pub fn conflict_name(name: &str, date: &str) -> String {
    let (stem, extension) = split(name, false);
    match extension {
        Some(extension) => format!("{stem} (conflict {date}).{extension}"),
        None => format!("{stem} (conflict {date})"),
    }
}

/// `conflict_name`, numbered when that name is taken (`… (conflict 2026-11-25) 2.md`): nothing is
/// overwritten.
pub fn free_conflict_name(name: &str, date: &str, taken: impl Fn(&str) -> bool) -> String {
    free_name(&conflict_name(name, date), false, taken)
}

/// The note a conflict copy belongs to: `Name (conflict DATE).md` is `Name.md`, and the numbered copy
/// `Name (conflict DATE) 2.md` too. `None` when the name is no conflict copy: no date, no name before
/// the marker, or anything but a number after it.
pub fn conflict_target(name: &str) -> Option<String> {
    let (stem, extension) = split(name, false);
    let (base, rest) = stem.split_once(" (conflict ")?;
    let (date, after) = rest.split_once(')')?;
    let base = base.trim();
    let after = after.trim();
    if date.is_empty() || base.is_empty() || !after.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(match extension {
        Some(extension) => format!("{base}.{extension}"),
        None => base.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn among<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |name| names.contains(&name)
    }

    #[test]
    fn a_free_name_is_numbered_after_the_taken_ones() {
        assert_eq!(free_name("Untitled.md", false, among(&[])), "Untitled.md");
        assert_eq!(
            free_name(
                "Untitled.md",
                false,
                among(&["Untitled.md", "Untitled 2.md"])
            ),
            "Untitled 3.md"
        );
        assert_eq!(free_name("notes", false, among(&["notes"])), "notes 2");
    }

    #[test]
    fn a_folder_name_keeps_its_dots() {
        assert_eq!(free_name("v1.2", true, among(&["v1.2"])), "v1.2 2");
        assert_eq!(free_name("v1.2", false, among(&["v1.2"])), "v1 2.2");
    }

    #[test]
    fn an_extension_with_dots_stays_whole() {
        let taken = among(&["Vault 2026-11-25.tar.gz"]);
        assert_eq!(
            free("Vault 2026-11-25", Some("tar.gz"), taken),
            "Vault 2026-11-25 2.tar.gz"
        );
    }

    #[test]
    fn a_conflict_copy_is_named_by_its_date_and_numbered_when_taken() {
        assert_eq!(
            conflict_name("Week plan.md", "2026-11-25"),
            "Week plan (conflict 2026-11-25).md"
        );
        assert_eq!(
            conflict_name("notes", "2026-11-25"),
            "notes (conflict 2026-11-25)"
        );
        let taken = among(&["Week plan (conflict 2026-11-25).md"]);
        assert_eq!(
            free_conflict_name("Week plan.md", "2026-11-25", taken),
            "Week plan (conflict 2026-11-25) 2.md"
        );
    }

    #[test]
    fn a_conflict_copy_maps_back_to_its_note() {
        assert_eq!(
            conflict_target("Week plan (conflict 2026-11-25).md").as_deref(),
            Some("Week plan.md")
        );
        assert_eq!(
            conflict_target("Week plan (conflict 2026-11-25) 2.md").as_deref(),
            Some("Week plan.md")
        );
        assert_eq!(
            conflict_target("notes (conflict 2026-11-25)").as_deref(),
            Some("notes")
        );
        let name = conflict_name("Été.md", "2026-11-25");
        assert_eq!(conflict_target(&name).as_deref(), Some("Été.md"));
    }

    #[test]
    fn a_name_that_only_looks_like_a_copy_is_none() {
        assert_eq!(conflict_target("Week plan.md"), None);
        assert_eq!(conflict_target("Week plan (conflict ).md"), None);
        assert_eq!(conflict_target(" (conflict 2026-11-25).md"), None);
        assert_eq!(conflict_target("Plan (conflict 2026-11-25) draft.md"), None);
        assert_eq!(conflict_target("Plan (conflict 2026-11-25.md"), None);
    }
}
