//! The names a note takes from its text: its title (the first line, as the file name) and its `#` title,
//! and the characters a file name refuses. Pure: the shell and the iPhone app write the file under the
//! name these return (`platform/vault.rs`, `ios/`).

use crate::lang::tr;
use crate::markdown;

/// The line with its comment markup taken out and the commented text kept: `# Plan<!-- comment: x -->`
/// reads `# Plan`, so a commented title does not put the comment into the file name.
fn without_comments(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    for (whole, noted, _) in markdown::comments(line) {
        out.push_str(&line[at..noted.end]);
        at = whole.end;
    }
    out.push_str(&line[at..]);
    out
}

/// File or folder name stripped of what a file system or
/// a wikilink refuses; `None` if nothing is left.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !r#"/\:*?"<>|#^[]"#.contains(*c))
        .take(80)
        .collect();
    // No leading dot (hidden file) nor trailing one (refused by Windows).
    let name = name.trim().trim_matches('.').trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// File name (without extension) taken from the first non-empty line.
pub fn title_of(content: &str) -> String {
    let content = &content[markdown::front_matter(content)..];
    let first = content.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    clean_name(without_comments(first).trim().trim_start_matches('#'))
        .unwrap_or_else(|| tr("Untitled", "Sans titre").to_string())
}

/// `# …` title at the top of the note, as a file name.
pub fn h1_of(content: &str) -> Option<String> {
    let content = &content[markdown::front_matter(content)..];
    let first = content.lines().find(|l| !l.trim().is_empty())?;
    clean_name(without_comments(first.trim_start()).strip_prefix("# ")?)
}

/// Whether a note loaded from `content` follows its title (its file is renamed after it on save):
/// a new note always does, and so does one whose file name `stem` already is its title. A scratch
/// note never does; the caller checks that.
pub fn follows_at_load(stem: &str, content: &str, created: bool) -> bool {
    created || stem == title_of(content)
}

/// Whether the note follows its title from this save on: once it does, it does; and it starts to
/// when its `#` title is new or changed since it loaded (`loaded_h1`, see `h1_of`).
pub fn follows(followed: bool, loaded_h1: Option<&str>, content: &str) -> bool {
    followed || h1_of(content).is_some_and(|h1| Some(h1.as_str()) != loaded_h1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_note_and_one_named_after_its_title_follow_it() {
        assert!(follows_at_load("Untitled", "", true));
        assert!(follows_at_load("Plan", "# Plan\nx", false));
        assert!(!follows_at_load("2026-11-24", "# Plan\nx", false));
    }

    #[test]
    fn a_new_or_changed_h1_makes_the_file_follow() {
        assert!(!follows(false, Some("Plan"), "# Plan\nx"));
        assert!(follows(false, Some("Plan"), "# Plan B\nx"));
        assert!(follows(false, None, "# Plan\nx"));
        assert!(!follows(false, None, "## Plan\nx"));
        assert!(follows(true, None, "plain"));
    }

    #[test]
    fn derives_titles() {
        assert_eq!(title_of("\n# Courses: lundi\nlait"), "Courses lundi");
        assert_eq!(title_of("  [[x]] / y  "), "x  y");
        assert_eq!(title_of("\n\n"), "Untitled");
        assert_eq!(title_of("# .."), "Untitled");
        // A comment on the title is not part of the name: its text stays out, its passage stays in.
        assert_eq!(title_of("# Plan<!-- comment: check -->\nx"), "Plan");
        assert_eq!(title_of("<!-- comment: check -->\nx"), "Untitled");
        assert_eq!(h1_of("# Plan<!-- comment: check -->"), Some("Plan".into()));
        assert_eq!(h1_of("\n# Courses: lundi\n"), Some("Courses lundi".into()));
        assert_eq!(
            (h1_of("## Sous-titre"), h1_of("texte"), h1_of("# ")),
            (None, None, None)
        );
    }

    #[test]
    fn a_front_matter_is_not_the_title() {
        assert_eq!(title_of("---\ntags: x\n---\n# Plan\nx"), "Plan");
        assert_eq!(h1_of("---\ntags: x\n---\n# Plan\nx"), Some("Plan".into()));
    }

    #[test]
    fn cleans_names_of_what_a_file_name_refuses() {
        assert_eq!(clean_name(" ../a:b. "), Some("ab".into()));
        assert_eq!(clean_name(" . "), None);
    }
}
