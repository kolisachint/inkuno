//! What becomes of a new note that is left without being written in: nothing of it stays in the vault.
//! Pure: the shell and the iPhone app ask here, then delete the file, move it to the Trash or keep it.
//! They ask only about a note they created and are leaving. A note that was there before is never asked about.

/// What to do with a new note as it is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leftover {
    /// Something was written: it stays.
    Keep,
    /// Blank, or only what the app put in it: there is nothing to lose.
    Delete,
    /// Only a heading, typed by the user: it leaves the vault, but can be taken back from the Trash.
    Trash,
}

/// What becomes of a new note that holds `text`. `draft` is what the app started it with (the heading of a
/// daily note), or an empty text.
pub fn of(text: &str, draft: &str) -> Leftover {
    let text = text.trim();
    if text.is_empty() || text == draft.trim() {
        return Leftover::Delete;
    }
    match heading(text) {
        // `#` alone, not even a word after it.
        Some("") => Leftover::Delete,
        Some(_) => Leftover::Trash,
        None => Leftover::Keep,
    }
}

/// The words of `text` when it is one `#` heading and nothing else.
fn heading(text: &str) -> Option<&str> {
    if text.contains('\n') {
        return None;
    }
    let rest = text.trim_start_matches('#');
    let level = text.len() - rest.len();
    // `#tag` is a tag, not a heading.
    let spaced = rest.is_empty() || rest.starts_with([' ', '\t']);
    // A comment is written, even on a heading.
    ((1..=6).contains(&level) && spaced && !rest.contains("<!--")).then(|| rest.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAFT: &str = "# 20261009\n\n";

    #[test]
    fn an_untouched_note_leaves_nothing() {
        assert_eq!(of("", ""), Leftover::Delete);
        assert_eq!(of(" \n\t\n", ""), Leftover::Delete);
        assert_eq!(of(DRAFT, DRAFT), Leftover::Delete);
        assert_eq!(of("# 20261009", DRAFT), Leftover::Delete);
        assert_eq!(of("", DRAFT), Leftover::Delete);
        assert_eq!(of("# ", ""), Leftover::Delete);
    }

    #[test]
    fn a_heading_that_was_typed_can_be_taken_back() {
        assert_eq!(of("# Plan\n\n", ""), Leftover::Trash);
        assert_eq!(of("### Plan", ""), Leftover::Trash);
        assert_eq!(of("# 20261009 Friday\n", DRAFT), Leftover::Trash);
        // The heading of a day in a note that did not start with it was typed.
        assert_eq!(of(DRAFT, ""), Leftover::Trash);
    }

    #[test]
    fn anything_else_stays() {
        for text in [
            "x",
            "# Plan\nx",
            "# 20261009\n\n- [ ] Milk",
            "# Plan\n## Part",
            "#tag",
            "####### seven",
            "---\ntags: x\n---\n# Plan",
            "# Plan<!-- comment: check -->",
        ] {
            assert_eq!(of(text, DRAFT), Leftover::Keep, "{text}");
        }
    }
}
