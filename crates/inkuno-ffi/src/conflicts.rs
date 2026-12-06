//! A sync conflict: two versions of one note, merged cleanly onto their base when they can be, and
//! otherwise compared line by line for the person to keep one or both (see `inkuno_logic::merge`).

use inkuno_logic::merge::{self, Choice};

/// What a conflict keeps of the two versions: both, ours (this device's) or theirs (the copy's).
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    Both,
    Ours,
    Theirs,
}

impl From<ConflictChoice> for Choice {
    fn from(choice: ConflictChoice) -> Self {
        match choice {
            ConflictChoice::Both => Choice::Both,
            ConflictChoice::Ours => Choice::Ours,
            ConflictChoice::Theirs => Choice::Theirs,
        }
    }
}

/// One line of a version, and whether the other version changed it.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct ConflictLine {
    pub text: String,
    pub changed: bool,
}

/// `ours` with what `theirs` changed since `base` put in (see `merge_onto`, here applied). `None`
/// when both sides changed the same lines differently: the conflict is shown.
#[uniffi::export]
pub fn merge_texts(base: String, ours: String, theirs: String) -> Option<String> {
    merge::merge_text(&base, &ours, &theirs)
}

/// The text a conflict's `choice` writes to the note. With `Both`, the shared lines appear once and
/// each block the two changed appears twice, `theirs` first (see `inkuno_logic::merge::conflict_result`).
#[uniffi::export]
pub fn conflict_result(ours: String, theirs: String, choice: ConflictChoice) -> String {
    merge::conflict_result(&ours, &theirs, choice.into())
}

/// The lines of `text` (split on `\n`), each marked when `other` changed it.
#[uniffi::export]
pub fn conflict_lines(text: String, other: String) -> Vec<ConflictLine> {
    merge::conflict_lines(&text, &other)
        .into_iter()
        .map(|(line, changed)| ConflictLine {
            text: line.to_string(),
            changed,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_merge_is_the_merged_text() {
        assert_eq!(
            merge_texts(
                "one\ntwo\nthree\n".into(),
                "one\ntwo typed\nthree\n".into(),
                "one\ntwo\nthree agent\n".into()
            )
            .as_deref(),
            Some("one\ntwo typed\nthree agent\n")
        );
        assert_eq!(
            merge_texts(
                "one\ntwo\n".into(),
                "one\nmine\n".into(),
                "one\ntheirs\n".into()
            ),
            None
        );
    }

    #[test]
    fn the_choice_writes_both_or_one_side() {
        let (ours, theirs) = ("one\nmine\nthree", "one\ntheirs\nthree");
        assert_eq!(
            conflict_result(ours.into(), theirs.into(), ConflictChoice::Both),
            "one\ntheirs\nmine\nthree"
        );
        assert_eq!(
            conflict_result(ours.into(), theirs.into(), ConflictChoice::Ours),
            ours
        );
        assert_eq!(
            conflict_result(ours.into(), theirs.into(), ConflictChoice::Theirs),
            theirs
        );
    }

    #[test]
    fn the_changed_lines_are_marked() {
        let lines = conflict_lines("one\nmine".into(), "one\ntheirs".into());
        assert_eq!(
            lines,
            [
                ConflictLine {
                    text: "one".into(),
                    changed: false
                },
                ConflictLine {
                    text: "mine".into(),
                    changed: true
                },
            ]
        );
    }
}
