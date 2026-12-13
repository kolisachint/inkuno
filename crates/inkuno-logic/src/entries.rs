//! What a vault folder lists, read from the names of its items: which files show (notes, images,
//! tables, attachments), what kind each is, the iCloud placeholder that stands in for a file not yet
//! downloaded, and the order of the list (folders first, then by natural order). The folder itself is
//! read by the caller.

use std::path::Path;

/// Piece of a name for natural sort: a number compares by its value, before text.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Chunk {
    Number(u128),
    Text(String),
}

/// "Natural" sort key, like file managers use: `Note 2` before
/// `Note 10`, ignoring case.
pub fn natural(name: &str) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        let digit = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digit)
            .unwrap_or(rest.len());
        let (part, tail) = rest.split_at(end);
        chunks.push(match part.parse() {
            Ok(n) if digit => Chunk::Number(n),
            _ => Chunk::Text(part.to_lowercase()),
        });
        rest = tail;
    }
    chunks
}

/// The image extensions the desktop displays, lowercase.
pub const IMAGES: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "avif",
];

/// The images the phone displays besides: the camera's own formats.
pub const PHONE_IMAGES: [&str; 2] = ["heic", "heif"];

/// Whether the extension of `path`, ignoring case, is one of `known`.
fn has_extension(path: &Path, known: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| known.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// The file is an image the app can display.
pub fn is_image(path: &Path) -> bool {
    has_extension(path, &IMAGES)
}

/// The file is an image the phone can display: the desktop's images, and HEIC/HEIF.
pub fn is_phone_image(path: &Path) -> bool {
    is_image(path) || has_extension(path, &PHONE_IMAGES)
}

/// Files kept in the vault without being read: they are listed in the tree, found in
/// the palette, targeted by `[[name.pdf]]` and opened in the system's application.
const ATTACHMENTS: [&str; 35] = [
    "pdf", "mp4", "m4v", "mov", "mkv", "webm", "avi", "mp3", "m4a", "wav", "ogg", "opus", "flac",
    "zip", "7z", "tar", "gz", "rar", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods",
    "odp", "epub", "txt", "json", "xml", "html", "htm", "rtf", "log",
];

pub fn is_attachment(path: &Path) -> bool {
    has_extension(path, &ATTACHMENTS)
}

/// The file is an image, a table or an attachment: what the tree shows besides notes.
pub fn is_file_shown(path: &Path) -> bool {
    is_image(path) || is_table(path) || is_attachment(path)
}

/// The file is a table (CSV or TSV): listed with the notes, opened as plain text.
pub fn is_table(path: &Path) -> bool {
    has_extension(path, &["csv", "tsv"])
}

const ICLOUD: &str = ".icloud";

/// The file an iCloud placeholder stands for while it is not downloaded: `.Name.md.icloud` is
/// `Name.md`. `None` for any other name.
pub fn placeholder_of(name: &str) -> Option<&str> {
    name.strip_prefix('.')?
        .strip_suffix(ICLOUD)
        .filter(|real| !real.is_empty())
}

/// The iCloud placeholder of the file `name`: `Name.md` is `.Name.md.icloud`.
pub fn placeholder_name(name: &str) -> String {
    format!(".{name}{ICLOUD}")
}

/// What a row of the phone's list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    /// A Markdown note (`.md`).
    Note,
    /// An HTML page (`.html`, `.htm`): read-only.
    Page,
    /// An image (`is_phone_image`): read-only.
    Image,
}

/// A row of the phone's list, read from the name of a folder item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The real name: the item's, or the file an iCloud placeholder stands for.
    pub real_name: String,
    pub kind: Kind,
    /// The item is an iCloud placeholder: the file is not on disk until its download finishes.
    pub placeholder: bool,
}

/// The kind of the file `name`, as the phone lists it: notes, pages and images; `None` for any other file.
fn file_kind(name: &str) -> Option<Kind> {
    let path = Path::new(name);
    if has_extension(path, &["md"]) {
        Some(Kind::Note)
    } else if has_extension(path, &["html", "htm"]) {
        Some(Kind::Page)
    } else if is_phone_image(path) {
        Some(Kind::Image)
    } else {
        None
    }
}

/// How the phone lists the folder item `name`: a folder, a note, a page or an image. Hidden items are
/// left out, except an iCloud placeholder of a note, page or image, which lists as its real file with
/// its real kind. Other files are left out.
pub fn listed(name: &str, is_dir: bool) -> Option<Listed> {
    if let Some(real) = placeholder_of(name) {
        return Some(Listed {
            real_name: real.to_string(),
            kind: file_kind(real)?,
            placeholder: true,
        });
    }
    if name.starts_with('.') {
        return None;
    }
    let kind = if is_dir {
        Kind::Folder
    } else {
        file_kind(name)?
    };
    Some(Listed {
        real_name: name.to_string(),
        kind,
        placeholder: false,
    })
}

/// The title of a row: a folder's name, a file's name without its extension.
pub fn title(name: &str, kind: Kind) -> String {
    match kind {
        Kind::Folder => name.to_string(),
        _ => Path::new(name)
            .file_stem()
            .map_or_else(|| name.to_string(), |s| s.to_string_lossy().into_owned()),
    }
}

/// The sort key of a row of the list: folders first, then by natural order of the title, then by
/// the title itself so the order never depends on the folder's.
pub fn list_key(kind: Kind, title: &str) -> (bool, Vec<Chunk>, String) {
    (kind != Kind::Folder, natural(title), title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_names_naturally() {
        let mut names = vec![
            "Note 10",
            "note 2",
            "Note 1",
            "Notes",
            "2026-10-09",
            "2026-9-30",
            "Note 1b",
        ];
        names.sort_by_cached_key(|n| natural(n));
        assert_eq!(
            names,
            [
                "2026-9-30",
                "2026-10-09",
                "Note 1",
                "Note 1b",
                "note 2",
                "Note 10",
                "Notes"
            ]
        );
    }

    #[test]
    fn images_tables_and_attachments_are_known_by_their_extension() {
        assert!(is_image(Path::new("a.PNG")) && is_image(Path::new("b.avif")));
        assert!(!is_image(Path::new("c.heic")) && is_phone_image(Path::new("c.HEIC")));
        assert!(is_phone_image(Path::new("d.heif")) && !is_phone_image(Path::new("e.pdf")));
        assert!(is_table(Path::new("t.CSV")) && is_file_shown(Path::new("t.tsv")));
        assert!(is_attachment(Path::new("a.PDF")) && !is_attachment(Path::new(".pdf")));
        // Both spellings of an HTML page open in the app's page view, not another app.
        assert!(is_attachment(Path::new("page.html")) && is_attachment(Path::new("old.HTM")));
    }

    #[test]
    fn a_placeholder_stands_for_its_file() {
        assert_eq!(placeholder_of(".Later.md.icloud"), Some("Later.md"));
        assert_eq!(placeholder_of(".icloud"), None);
        assert_eq!(placeholder_of("..icloud"), None);
        assert_eq!(placeholder_of("Later.md"), None);
        assert_eq!(placeholder_name("Later.md"), ".Later.md.icloud");
    }

    #[test]
    fn the_phone_lists_folders_notes_pages_and_images() {
        let kind = |name: &str, dir: bool| listed(name, dir).map(|l| l.kind);
        assert_eq!(kind("Projects", true), Some(Kind::Folder));
        assert_eq!(kind("v1.2", true), Some(Kind::Folder));
        assert_eq!(kind("Ideas.MD", false), Some(Kind::Note));
        assert_eq!(kind("Sheet.htm", false), Some(Kind::Page));
        assert_eq!(kind("pic.heic", false), Some(Kind::Image));
        assert_eq!(kind("pic.avif", false), Some(Kind::Image));
        assert_eq!(kind("clip.mp4", false), None);
        assert_eq!(kind(".hidden.md", false), None);
        assert_eq!(kind(".inkuno", true), None);
    }

    #[test]
    fn a_placeholder_lists_as_its_real_file() {
        assert_eq!(
            listed(".Pic.png.icloud", false),
            Some(Listed {
                real_name: "Pic.png".into(),
                kind: Kind::Image,
                placeholder: true
            })
        );
        assert_eq!(listed(".Something.txt.icloud", false), None);
    }

    #[test]
    fn titles_drop_the_extension_of_files_only() {
        assert_eq!(title("Ideas.md", Kind::Note), "Ideas");
        assert_eq!(title("v1.2", Kind::Folder), "v1.2");
        assert_eq!(
            title("Week plan (conflict 2026-11-25).md", Kind::Note),
            "Week plan (conflict 2026-11-25)"
        );
    }

    #[test]
    fn folders_come_first_then_natural_order() {
        let mut rows = [
            (Kind::Note, "Note 10"),
            (Kind::Folder, "Zeta"),
            (Kind::Note, "note 2"),
            (Kind::Folder, "alpha"),
        ];
        rows.sort_by_cached_key(|(kind, title)| list_key(*kind, title));
        let titles: Vec<_> = rows.iter().map(|(_, t)| *t).collect();
        assert_eq!(titles, ["alpha", "Zeta", "note 2", "Note 10"]);
    }
}
