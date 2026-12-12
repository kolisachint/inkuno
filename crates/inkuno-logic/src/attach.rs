//! Where a file dropped or pasted on a note of a vault is kept: `Attachments/`, in the same folders
//! as the note, named after the note and then the file (its own name, or the date and time when it
//! has none worth keeping): `Notes/Career.md` gets `Attachments/Notes/Career - screen 1.png`.

use crate::markdown::percent_encode;

/// The vault folder that holds dropped and pasted files.
pub const FOLDER: &str = "Attachments";

/// The vault-relative path for a file dropped on the note at `note` (vault-relative, `Notes/Career.md`).
/// `file` is the dropped file's own name (None for pasted data); `ext` its extension, kept lowercase;
/// `stamp` the date and time (see `stamp`) used when the name says nothing (`image.png`, `IMG_0042`).
pub fn place(note: &str, file: Option<&str>, ext: &str, stamp: &str) -> String {
    let (folder, name) = note.rsplit_once('/').unwrap_or(("", note));
    let note_name = strip_md(name);
    let label = file
        .map(stem)
        .map(str::trim)
        .filter(|stem| !generic(stem))
        .unwrap_or(stamp);
    let ext = ext.trim_start_matches('.').to_lowercase();
    let mut file_name = match note_name.is_empty() {
        true => label.to_string(),
        false => format!("{note_name} - {label}"),
    };
    if !ext.is_empty() {
        file_name = format!("{file_name}.{ext}");
    }
    let file_name = file_name.replace(['/', '\\', ':'], "-");
    [FOLDER, folder, &file_name]
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("/")
}

/// The address of `target` (vault-relative) from the note at `note`, each part percent-encoded:
/// `../Attachments/Notes/Career%20-%20a.png` from `Notes/Career.md`.
pub fn link(note: &str, target: &str) -> String {
    let depth = note.matches('/').count();
    let encoded: Vec<String> = target.split('/').map(percent_encode).collect();
    format!("{}{}", "../".repeat(depth), encoded.join("/"))
}

/// The date and time a nameless file is named by: `2026-12-12 09.41.05` (no colons, which some
/// file systems refuse).
pub fn stamp(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}")
}

/// The file name of `place` (a path from `place`) without its extension: the name a dropped picture is
/// offered under, for the user to keep or change (`Notes/Career - screen 1` gives `Career - screen 1`).
pub fn label(place: &str) -> &str {
    let file = place.rsplit_once('/').map_or(place, |(_, file)| file);
    stem(file)
}

/// `place` (a path from `place`) with its file named `typed` instead: the same folder and the same
/// extension. The name is kept to one file name (a slash, a backslash or a colon becomes a dash, a
/// control character goes), the extension typed again is not doubled (`plan.PNG` for a `.png`), and
/// leading dots go, so the file is never hidden. None when nothing is left of `typed`: the offered name
/// stays.
pub fn rename(place: &str, typed: &str) -> Option<String> {
    let (folder, file) = place.rsplit_once('/').unwrap_or(("", place));
    let ext = match file.rfind('.') {
        Some(i) if i > 0 => &file[i + 1..],
        _ => "",
    };
    let mut name = typed
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') {
                '-'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_string();
    let dotted = format!(".{ext}");
    if !ext.is_empty()
        && name.len() >= dotted.len()
        && name[name.len() - dotted.len()..].eq_ignore_ascii_case(&dotted)
    {
        name.truncate(name.len() - dotted.len());
    }
    let name = name.trim().trim_start_matches('.').trim();
    if name.is_empty() {
        return None;
    }
    let file = match ext.is_empty() {
        true => name.to_string(),
        false => format!("{name}.{ext}"),
    };
    Some(match folder.is_empty() {
        true => file,
        false => format!("{folder}/{file}"),
    })
}

fn strip_md(name: &str) -> &str {
    match name.len() > 3 && name[name.len() - 3..].eq_ignore_ascii_case(".md") {
        true => &name[..name.len() - 3],
        false => name,
    }
}

fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

/// A name a camera, a phone or the clipboard gives every file: it tells nothing about the picture.
fn generic(stem: &str) -> bool {
    let lower = stem.to_lowercase();
    if lower.is_empty()
        || matches!(
            lower.as_str(),
            "image"
                | "img"
                | "photo"
                | "picture"
                | "untitled"
                | "pasted"
                | "pasted image"
                | "clipboard"
                | "file"
                | "unknown"
                | "screenshot"
        )
    {
        return true;
    }
    // `IMG_0042`, `IMG-20261212-WA0003`, `DSC01234`, `PXL_20261212_094105123`.
    ["img_", "img-", "dsc", "dscn", "pxl_", "image-", "image_"]
        .iter()
        .any(|lead| {
            lower.strip_prefix(lead).is_some_and(|rest| {
                !rest.is_empty()
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_digit() || "_-wa".contains(c))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_file_goes_beside_the_note_under_attachments() {
        let at = "2026-12-12 09.41.05";
        assert_eq!(
            place("Notes/Career.md", Some("screen 1.PNG"), "PNG", at),
            "Attachments/Notes/Career - screen 1.png"
        );
        assert_eq!(
            place("Inbox.md", Some("plan.pdf"), "pdf", at),
            "Attachments/Inbox - plan.pdf"
        );
        // A name that says nothing, or none at all: the date and time.
        assert_eq!(
            place(
                "Projects/Home/Kitchen.md",
                Some("IMG_0042.HEIC"),
                "heic",
                at
            ),
            "Attachments/Projects/Home/Kitchen - 2026-12-12 09.41.05.heic"
        );
        assert_eq!(
            place("Kitchen.md", None, "png", at),
            "Attachments/Kitchen - 2026-12-12 09.41.05.png"
        );
        assert_eq!(
            place("Kitchen.md", Some("image.png"), "png", at),
            "Attachments/Kitchen - 2026-12-12 09.41.05.png"
        );
        assert_eq!(
            place("a.md", Some("IMG-20261212-WA0003.jpg"), "jpg", at),
            "Attachments/a - 2026-12-12 09.41.05.jpg"
        );
        // A name with a slash or a colon is kept to one file name.
        assert_eq!(
            place("a.md", Some("x:y.png"), "png", at),
            "Attachments/a - x-y.png"
        );
    }

    #[test]
    fn a_dropped_picture_can_be_named_by_the_user() {
        let place = "Attachments/Notes/Career - screen 1.png";
        assert_eq!(label(place), "Career - screen 1");
        assert_eq!(label("Career - a.png"), "Career - a");
        // Same folder, same extension, the typed name.
        assert_eq!(
            rename(place, "Org chart").as_deref(),
            Some("Attachments/Notes/Org chart.png")
        );
        // The extension typed again is not doubled; spaces around go.
        assert_eq!(
            rename(place, "  plan.PNG ").as_deref(),
            Some("Attachments/Notes/plan.png")
        );
        // One file name: no folder made by a slash, no hidden file, no control character.
        assert_eq!(
            rename(place, "a/b:c\\d").as_deref(),
            Some("Attachments/Notes/a-b-c-d.png")
        );
        assert_eq!(
            rename(place, "..secret").as_deref(),
            Some("Attachments/Notes/secret.png")
        );
        assert_eq!(
            rename(place, "tab\there").as_deref(),
            Some("Attachments/Notes/tabhere.png")
        );
        // Nothing left: the offered name stays.
        assert_eq!(rename(place, "   "), None);
        assert_eq!(rename(place, ".png"), None);
        assert_eq!(rename(place, "..."), None);
        // A file of no folder and no extension.
        assert_eq!(rename("notes", "x").as_deref(), Some("x"));
    }

    #[test]
    fn the_link_climbs_from_the_note_to_its_attachment() {
        assert_eq!(
            link("Notes/Career.md", "Attachments/Notes/Career - a 1.png"),
            "../Attachments/Notes/Career%20-%20a%201.png"
        );
        assert_eq!(
            link("a.md", "Attachments/a - b.png"),
            "Attachments/a%20-%20b.png"
        );
        assert_eq!(stamp(2026, 1, 2, 3, 4, 5), "2026-01-02 03.04.05");
    }
}
