//! What a `[[link]]` means in the vault: its target, where a heading or a block starts in its
//! note, the block ids to offer after `^`, and the links a rename must rewrite.

use std::path::{Path, PathBuf};

use inkuno_logic::{
    pending::{self, Entry},
    wiki::{self, Anchor},
};

use crate::{changes::PendingEntry, text::offset_utf16};

/// What a link points at inside its note (see `inkuno_logic::wiki::Anchor`).
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LinkAnchor {
    /// The whole note, without its front matter.
    Whole,
    /// A heading (`[[Note#Heading]]`), by its title.
    Heading { title: String },
    /// A block marked with `^id` (`[[Note#^id]]`).
    Block { id: String },
}

impl From<LinkAnchor> for Anchor {
    fn from(anchor: LinkAnchor) -> Self {
        match anchor {
            LinkAnchor::Whole => Anchor::Whole,
            LinkAnchor::Heading { title } => Anchor::Heading(title),
            LinkAnchor::Block { id } => Anchor::Block(id),
        }
    }
}

impl From<Anchor> for LinkAnchor {
    fn from(anchor: Anchor) -> Self {
        match anchor {
            Anchor::Whole => Self::Whole,
            Anchor::Heading(title) => Self::Heading { title },
            Anchor::Block(id) => Self::Block { id },
        }
    }
}

/// The note a `[[…]]` names, and what of it (see `inkuno_logic::wiki::Target`).
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LinkTarget {
    pub note: String,
    pub anchor: LinkAnchor,
}

/// What `[[…]]` points at, from what is between the brackets: `Note`, `Note#Heading`, `Note#^id`;
/// an alias after `|` is left out. `None` for an empty name or a nested bracket.
#[uniffi::export]
pub fn link_target(inner: String) -> Option<LinkTarget> {
    let target = wiki::link_target(&inner)?;
    Some(LinkTarget {
        note: target.note,
        anchor: target.anchor.into(),
    })
}

/// The UTF-16 offset where the anchor starts in `text`: the heading, the block, or the top of the
/// note after its front matter (see `inkuno_logic::wiki::position`).
#[uniffi::export]
pub fn link_position(text: String, anchor: LinkAnchor) -> Option<u64> {
    wiki::position(&text, &anchor.into()).map(|at| offset_utf16(&text, at))
}

/// What an embed of the anchor shows of `text`: the section, without the front matter, the blank
/// lines around it and the `^id` of a block (see `inkuno_logic::wiki::section`).
#[uniffi::export]
pub fn link_section(text: String, anchor: LinkAnchor) -> Option<String> {
    wiki::section(&text, &anchor.into())
}

/// The ids of the blocks of `text` (`^id` at the end of a line), in order, to offer after `^`.
#[uniffi::export]
pub fn block_ids(text: String) -> Vec<String> {
    wiki::block_ids(&text)
        .into_iter()
        .map(String::from)
        .collect()
}

/// The text of note `linker` with its links rewritten after a rename, or `None` when none changes
/// (see `inkuno_logic::wiki::rewrite_links`). `old` is renamed `new`: its `[[links]]` when `wiki`.
/// When the note moved from `moved_from` to `moved_to` (both vault-relative paths), its relative
/// Markdown addresses are rewritten too. Paths are vault-relative, `/` separated.
#[uniffi::export]
pub fn rewrite_links(
    text: String,
    linker: String,
    old: String,
    new: String,
    wiki: bool,
    moved_from: Option<String>,
    moved_to: Option<String>,
) -> Option<String> {
    // The vault root is the empty path: vault-relative paths resolve from it as the desktop's do
    // from its root.
    let root = Path::new("");
    let moved = match (moved_from, moved_to) {
        (Some(from), Some(to)) => Some((PathBuf::from(from), PathBuf::from(to))),
        _ => None,
    };
    wiki::rewrite_links(
        &text,
        Some(root),
        Path::new(&linker),
        &old,
        &new,
        wiki,
        moved
            .as_ref()
            .map(|(from, to)| (from.as_path(), to.as_path())),
    )
}

/// What a rename does to one note that may link to the renamed note (see `relink_note`).
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum NoteRelink {
    /// No link of the note changes.
    Unchanged,
    /// A link to rewrite is inside a pending change, or on a line that places one: the rename is
    /// refused, as the desktop refuses it, and the note is left as it is.
    Refused,
    /// The note's own text with its links rewritten. Its pending changes keep their place: the
    /// list beside the note stays as it is.
    Rewritten { base: String },
}

/// A rename's rewrite of the links of one note, checked against its pending changes as the desktop
/// checks it (`pending::rewrite_refused`, `sidecar::rewrite_unplaces`). `base` is the note's file,
/// `pending` the changes beside it; the other arguments are those of `rewrite_links`.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn relink_note(
    base: String,
    pending: Vec<PendingEntry>,
    linker: String,
    old: String,
    new: String,
    wiki: bool,
    moved_from: Option<String>,
    moved_to: Option<String>,
) -> NoteRelink {
    let known: Vec<Entry> = pending.into_iter().map(Entry::from).collect();
    let rewrite = |text: &str| {
        rewrite_links(
            text.to_string(),
            linker.clone(),
            old.clone(),
            new.clone(),
            wiki,
            moved_from.clone(),
            moved_to.clone(),
        )
    };
    // The text the note shows: its file with its changes composed in (`sidecar::display`).
    let shown = match known.is_empty() || pending::has_pending(&base) {
        true => base.clone(),
        false => pending::compose(&base, &known),
    };
    let Some(fresh) = rewrite(&shown) else {
        return NoteRelink::Unchanged;
    };
    let fresh_base = rewrite(&base).unwrap_or_else(|| base.clone());
    // A change placed by the file and no longer placed after the rewrite: its context held a link.
    let unplaces = pending::placed(&base, &known)
        .into_iter()
        .zip(pending::placed(&fresh_base, &known))
        .any(|(before, after)| before && !after);
    match pending::rewrite_refused(&shown, &fresh) || unplaces {
        true => NoteRelink::Refused,
        false => NoteRelink::Rewritten { base: fresh_base },
    }
}

/// The vault-relative path of a file named `name` in the folder of `rel_path` (`ideas/a.md` and
/// `b.md` give `ideas/b.md`; `a.md` gives `b.md`).
#[uniffi::export]
pub fn sibling_path(rel_path: String, name: String) -> String {
    match rel_path.trim_end_matches('/').rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{name}"),
        None => name,
    }
}

/// A note that a rename may relink: its vault-relative path, its file's text and the pending changes
/// beside it.
#[derive(uniffi::Record, Clone, Debug)]
pub struct RelinkCandidate {
    pub path: String,
    pub base: String,
    pub pending: Vec<PendingEntry>,
}

/// One note a rename rewrites: its vault-relative path and its new text.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct RelinkRewrite {
    pub path: String,
    pub text: String,
}

/// The notes a rename rewrites the links of, with their new text, and whether a link to rewrite sits
/// in a pending change: then nothing may be renamed (`refused`), as the desktop refuses.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct RelinkPlan {
    pub rewrites: Vec<RelinkRewrite>,
    pub refused: bool,
}

/// The file name without its extension: `Draft.md` is `Draft`.
fn stem(file_name: &str) -> &str {
    Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file_name)
}

/// The links a note's rename rewrites across the vault (the desktop's `link_scan`): the `[[links]]` to
/// its old name, unless they stay (`inkuno_logic::wiki::relink_set`: the names match ignoring case, or
/// another of `all_note_paths` is still called the old name), and the relative addresses of its file.
/// The note is at `current_rel` and is renamed from `old_file_name` to `new_file_name`, both in the
/// folder of `current_rel`; it is left out of the rewrites (its editor holds its text). Each
/// candidate is checked against its pending changes (`relink_note`). Nothing is written.
#[uniffi::export]
pub fn relink_plan(
    current_rel: String,
    old_file_name: String,
    new_file_name: String,
    all_note_paths: Vec<String>,
    candidates: Vec<RelinkCandidate>,
) -> RelinkPlan {
    let mut plan = RelinkPlan {
        rewrites: Vec::new(),
        refused: false,
    };
    let old_rel = sibling_path(current_rel.clone(), old_file_name.clone());
    let new_rel = sibling_path(current_rel.clone(), new_file_name.clone());
    if old_rel == new_rel {
        return plan;
    }
    let (old, new) = (stem(&old_file_name), stem(&new_file_name));
    let others = all_note_paths
        .iter()
        .filter(|path| **path != current_rel)
        .map(|path| stem(path.rsplit('/').next().unwrap_or(path)));
    let rewrite_wiki = !wiki::links_kept(others, old, new);
    for note in candidates.into_iter().filter(|n| n.path != current_rel) {
        match relink_note(
            note.base,
            note.pending,
            note.path.clone(),
            old.to_string(),
            new.to_string(),
            rewrite_wiki,
            Some(old_rel.clone()),
            Some(new_rel.clone()),
        ) {
            NoteRelink::Unchanged => {}
            NoteRelink::Refused => plan.refused = true,
            NoteRelink::Rewritten { base } => plan.rewrites.push(RelinkRewrite {
                path: note.path,
                text: base,
            }),
        }
    }
    plan
}

/// The Markdown link `[title](address)` to the note `target_rel`, written in a note of the folder
/// `from_folder_rel` (`""` for the root), as the desktop's picker writes it
/// (`inkuno_logic::wiki::link_to`): relative, names percent-encoded, brackets of the title escaped.
#[uniffi::export]
pub fn markdown_link(title: String, from_folder_rel: String, target_rel: String) -> String {
    wiki::link_to(
        &title,
        Path::new(""),
        Path::new(&from_folder_rel),
        Path::new(&target_rel),
    )
}

/// The Markdown link the backlink picker writes to the vault file `target_rel` (a note, an HTML page
/// or a picture), in a note of the folder `from_folder_rel` (`""` for the root), as the desktop's
/// picker writes it (`inkuno_logic::wiki::file_link`): titled with the file's name without its
/// extension, relative, names percent-encoded; a picture embedded, `![stem](address)`.
#[uniffi::export]
pub fn backlink_markdown(from_folder_rel: String, target_rel: String) -> String {
    wiki::file_link(
        Path::new(""),
        Path::new(&from_folder_rel),
        Path::new(&target_rel),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(path: &str, base: &str, pending: Vec<PendingEntry>) -> RelinkCandidate {
        RelinkCandidate {
            path: path.into(),
            base: base.into(),
            pending,
        }
    }

    #[test]
    fn a_sibling_shares_the_folder() {
        assert_eq!(
            sibling_path("ideas/a.md".into(), "b.md".into()),
            "ideas/b.md"
        );
        assert_eq!(sibling_path("a.md".into(), "b.md".into()), "b.md");
    }

    #[test]
    fn a_rename_plans_the_rewrites_across_the_vault() {
        let paths: Vec<String> = ["Final.md", "Journal.md", "Other.md"]
            .map(String::from)
            .to_vec();
        let plan = relink_plan(
            "Final.md".into(),
            "Draft.md".into(),
            "Final.md".into(),
            paths.clone(),
            vec![
                candidate("Final.md", "# Final\nsee [[Draft]]\n", vec![]),
                candidate(
                    "Journal.md",
                    "See [[Draft]], [[draft|it]] and [the draft](Draft.md).\n",
                    vec![],
                ),
                candidate("Other.md", "[[Elsewhere]]\n", vec![]),
            ],
        );
        assert_eq!(
            plan,
            RelinkPlan {
                rewrites: vec![RelinkRewrite {
                    path: "Journal.md".into(),
                    text: "See [[Final]], [[Final|it]] and [the draft](Final.md).\n".into()
                }],
                refused: false,
            }
        );
        // Another note still called `Draft`: the `[[links]]` stay, the address follows the file.
        let mut with_twin = paths.clone();
        with_twin.push("ideas/Draft.md".into());
        let plan = relink_plan(
            "Final.md".into(),
            "Draft.md".into(),
            "Final.md".into(),
            with_twin,
            vec![candidate("Journal.md", "[[Draft]] [d](Draft.md)\n", vec![])],
        );
        assert_eq!(plan.rewrites[0].text, "[[Draft]] [d](Final.md)\n");
        // Same name: nothing to do.
        let same = relink_plan(
            "Draft.md".into(),
            "Draft.md".into(),
            "Draft.md".into(),
            paths,
            vec![candidate("Journal.md", "[[Draft]]\n", vec![])],
        );
        assert!(same.rewrites.is_empty() && !same.refused);
    }

    #[test]
    fn a_link_in_a_pending_change_refuses_the_rename() {
        let mut pending = entry("", "see [[Draft]]\n", "a\n", "b\n");
        pending.at = 2;
        let plan = relink_plan(
            "Draft.md".into(),
            "Draft.md".into(),
            "Final.md".into(),
            vec!["Draft.md".into(), "Journal.md".into()],
            vec![candidate("Journal.md", "a\nb\n", vec![pending])],
        );
        assert!(plan.refused);
        assert!(plan.rewrites.is_empty());
    }

    #[test]
    fn a_copied_link_is_relative_and_encoded() {
        assert_eq!(
            markdown_link("Plan".into(), String::new(), "ideas/Plan.md".into()),
            "[Plan](ideas/Plan.md)"
        );
        assert_eq!(
            markdown_link("My [x]".into(), "ideas".into(), "other/My x.md".into()),
            "[My \\[x\\]](../other/My%20x.md)"
        );
    }

    #[test]
    fn a_backlink_links_a_note_or_a_page_and_embeds_a_picture() {
        assert_eq!(
            backlink_markdown("ideas".into(), "Plan.md".into()),
            "[Plan](../Plan.md)"
        );
        assert_eq!(
            backlink_markdown(String::new(), "Pages/Year report.html".into()),
            "[Year report](Pages/Year%20report.html)"
        );
        assert_eq!(
            backlink_markdown("ideas".into(), "ideas/Attachments/chart.png".into()),
            "![chart](Attachments/chart.png)"
        );
    }

    fn entry(old: &str, new: &str, before: &str, after: &str) -> PendingEntry {
        PendingEntry {
            id: 1,
            author: "agent".into(),
            at: 0,
            old: old.into(),
            new: new.into(),
            before: before.into(),
            after: after.into(),
            orphan_since: None,
            created: None,
            run: None,
        }
    }

    fn relink(base: &str, pending: Vec<PendingEntry>) -> NoteRelink {
        relink_note(
            base.into(),
            pending,
            "Journal.md".into(),
            "Old".into(),
            "New".into(),
            true,
            Some("Old.md".into()),
            Some("New.md".into()),
        )
    }

    #[test]
    fn a_relink_rewrites_the_file_and_refuses_a_link_in_a_pending_change() {
        assert_eq!(relink("no link\n", vec![]), NoteRelink::Unchanged);
        assert_eq!(
            relink("See [[Old]].\n", vec![]),
            NoteRelink::Rewritten {
                base: "See [[New]].\n".into()
            }
        );
        // A change far from the link keeps its place: the link is rewritten.
        let far = entry("b\n", "c\n", "a\n", "");
        assert_eq!(
            relink("[[Old]]\n\nx\n\na\nb\n", vec![far]),
            NoteRelink::Rewritten {
                base: "[[New]]\n\nx\n\na\nb\n".into()
            }
        );
        // The link is in the change's added text, or in the text it removes: refused.
        let added = entry("", "see [[Old]]\n", "a\n", "b\n");
        assert_eq!(relink("a\nb\n", vec![added]), NoteRelink::Refused);
        let removed = entry("see [[Old]]\n", "", "a\n", "b\n");
        assert_eq!(
            relink("a\nsee [[Old]]\nb\n", vec![removed]),
            NoteRelink::Refused
        );
    }

    #[test]
    fn a_link_target_names_its_note_and_anchor() {
        assert_eq!(
            link_target("Plan".into()),
            Some(LinkTarget {
                note: "Plan".into(),
                anchor: LinkAnchor::Whole
            })
        );
        assert_eq!(
            link_target("Plan#Budget|alias".into()),
            Some(LinkTarget {
                note: "Plan".into(),
                anchor: LinkAnchor::Heading {
                    title: "Budget".into()
                }
            })
        );
        assert_eq!(
            link_target("Plan#^b1".into()).unwrap().anchor,
            LinkAnchor::Block { id: "b1".into() }
        );
        assert_eq!(link_target("|alias".into()), None);
    }

    #[test]
    fn a_heading_position_is_in_utf16() {
        let text = "é 😀\n# Budget\nrest";
        let at = link_position(
            text.into(),
            LinkAnchor::Heading {
                title: "Budget".into(),
            },
        );
        // "é 😀\n" is 5 units.
        assert_eq!(at, Some(5));
        assert_eq!(
            link_position(text.into(), LinkAnchor::Heading { title: "No".into() }),
            None
        );
    }

    #[test]
    fn a_section_stops_at_the_next_heading_of_its_level() {
        let text = "# A\nbody\n## Sub\ninside\n# B\nafter";
        assert_eq!(
            link_section(text.into(), LinkAnchor::Heading { title: "A".into() }).as_deref(),
            Some("# A\nbody\n## Sub\ninside")
        );
    }

    #[test]
    fn block_ids_are_listed_in_order() {
        assert_eq!(
            block_ids("one ^first\ntwo\nthree ^second\n".into()),
            ["first", "second"]
        );
    }

    #[test]
    fn a_rename_rewrites_the_wikilinks_of_a_note() {
        let text = "See [[Old]] and [[old|alias]] and [[Other]].";
        assert_eq!(
            rewrite_links(
                text.into(),
                "Journal.md".into(),
                "Old".into(),
                "New".into(),
                true,
                None,
                None
            )
            .as_deref(),
            Some("See [[New]] and [[New|alias]] and [[Other]].")
        );
        assert_eq!(
            rewrite_links(
                text.into(),
                "Journal.md".into(),
                "Old".into(),
                "New".into(),
                false,
                None,
                None
            ),
            None
        );
    }

    #[test]
    fn a_moved_note_keeps_the_spelling_of_its_relative_links() {
        let text = "[plan](ideas/Plan.md) and [home](../Home.md)";
        // Written from the vault's root: `ideas/Plan.md` is the note that moves.
        let moved = rewrite_links(
            text.into(),
            "Journal.md".into(),
            String::new(),
            String::new(),
            false,
            Some("ideas/Plan.md".into()),
            Some("archive/Plan.md".into()),
        )
        .unwrap();
        assert_eq!(moved, "[plan](archive/Plan.md) and [home](../Home.md)");
    }
}
