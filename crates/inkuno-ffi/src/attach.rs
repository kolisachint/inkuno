//! Where a picture dropped or pasted on a note is kept (`inkuno_logic::attach`): the same rule as
//! the desktop, so both apps file a note's pictures in the same place.

use inkuno_logic::attach;

/// The vault-relative path for a file dropped on the note at `note_path` (`Notes/Career.md`):
/// `Attachments/Notes/Career - screen 1.png`. `file_name` is the file's own name (None for pasted
/// data); `ext` its extension; the date and time name a file whose name says nothing.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn attachment_path(
    note_path: String,
    file_name: Option<String>,
    ext: String,
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> String {
    let stamp = attach::stamp(year, month, day, hour, minute, second);
    attach::place(&note_path, file_name.as_deref(), &ext, &stamp)
}

/// The address of the vault-relative `target` from the note at `note_path`, percent-encoded, as a
/// link or picture of that note writes it: `../Attachments/Notes/Career%20-%20a.png`.
#[uniffi::export]
pub fn attachment_link(note_path: String, target: String) -> String {
    attach::link(&note_path, &target)
}

/// The name a dropped picture is offered under: the file name of `path` (from `attachment_path`) without
/// its extension (`Career - screen 1`).
#[uniffi::export]
pub fn attachment_label(path: String) -> String {
    attach::label(&path).to_string()
}

/// `path` (from `attachment_path`) with its file named `typed` instead: the same folder and extension,
/// the name kept to one file name. `path` itself when nothing is left of `typed`.
#[uniffi::export]
pub fn attachment_renamed(path: String, typed: String) -> String {
    attach::rename(&path, &typed).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_picture_is_named_by_the_note_and_the_time() {
        let path = attachment_path(
            "Notes/Career.md".into(),
            None,
            "png".into(),
            2026,
            12,
            12,
            9,
            41,
            5,
        );
        assert_eq!(path, "Attachments/Notes/Career - 2026-12-12 09.41.05.png");
        assert_eq!(
            attachment_link("Notes/Career.md".into(), path),
            "../Attachments/Notes/Career%20-%202026-12-12%2009.41.05.png"
        );
    }

    #[test]
    fn a_dropped_picture_takes_the_name_typed() {
        let path = "Attachments/Notes/Career - a.png".to_string();
        assert_eq!(attachment_label(path.clone()), "Career - a");
        assert_eq!(
            attachment_renamed(path.clone(), "Org chart".into()),
            "Attachments/Notes/Org chart.png"
        );
        assert_eq!(attachment_renamed(path.clone(), " ".into()), path);
    }
}
