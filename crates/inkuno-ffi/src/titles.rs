//! The names a note takes from its text, as the desktop gives them: the title, which is the file name
//! the note has when it follows its title, and the `#` title that renames it when it is written.

use inkuno_logic::title;

/// The file name (without extension) a note's text gives it: its first non-blank line, without the
/// `#`, the comments and the characters a file name refuses. `Untitled` when nothing is left.
#[uniffi::export]
pub fn title_of(content: String) -> String {
    title::title_of(&content)
}

/// The note's `# ` title, its first non-blank line, as a file name; `None` when that line is not a
/// `# ` title. A title that appears or changes here renames the note's file on save.
#[uniffi::export]
pub fn h1_of(content: String) -> Option<String> {
    title::h1_of(&content)
}

/// Whether a note loaded from `content` follows its title (its file is renamed after it on save):
/// a new note (`created`) always does, and so does one whose file name `stem` already is its
/// title. A scratch note never does; the caller checks that.
#[uniffi::export]
pub fn follows_title_at_load(stem: String, content: String, created: bool) -> bool {
    title::follows_at_load(&stem, &content, created)
}

/// Whether the note follows its title from this save on: once it does, it does; and it starts to
/// when its `#` title is new or changed since it loaded (`loaded_h1`, its `h1_of` then).
#[uniffi::export]
pub fn follows_title(followed: bool, loaded_h1: Option<String>, content: String) -> bool {
    title::follows(followed, loaded_h1.as_deref(), &content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_the_desktop_names() {
        assert_eq!(title_of("\n# Courses: lundi\nlait".into()), "Courses lundi");
        assert_eq!(title_of("Plain first line".into()), "Plain first line");
        assert_eq!(title_of("\n\n".into()), "Untitled");
        assert_eq!(
            h1_of("# Plan<!-- comment: check -->".into()).as_deref(),
            Some("Plan")
        );
        assert_eq!(h1_of("Plain first line".into()), None);
        assert_eq!(h1_of("## Sous-titre".into()), None);
    }

    #[test]
    fn the_note_follows_its_title_as_on_the_desktop() {
        assert!(follows_title_at_load("Untitled".into(), "".into(), true));
        assert!(follows_title_at_load(
            "Plan".into(),
            "# Plan\nx".into(),
            false
        ));
        assert!(!follows_title_at_load(
            "2026-11-24".into(),
            "# Plan\nx".into(),
            false
        ));
        assert!(!follows_title(
            false,
            Some("Plan".into()),
            "# Plan\nx".into()
        ));
        assert!(follows_title(
            false,
            Some("Plan".into()),
            "# Plan B\nx".into()
        ));
        assert!(follows_title(false, None, "# Plan\nx".into()));
        assert!(!follows_title(false, None, "## Plan\nx".into()));
        assert!(follows_title(true, None, "plain".into()));
    }
}
