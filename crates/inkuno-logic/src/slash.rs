//! The blocks `/` writes: the desktop editor's slash menu and the iPhone app's Insert block
//! sheet offer the same Markdown. Pure.

use crate::lang::tr;
use crate::markdown as md;

/// A slash command: its name (what is typed after `/`), its English and French titles, and the
/// Markdown written before and after the caret.
pub type Command = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// What `/` offers, in the order of its menu: the Basic blocks (`BASIC`), then the More list. Only what
/// GitHub renders as Markdown. The `before` of a trigger (`[[`, `![[`, `@`) opens its picker, which
/// writes a link. The alerts and the front matter are typed only (`TYPED`).
pub const COMMANDS: &[Command] = &[
    ("h1", "Heading 1", "Titre 1", "# ", ""),
    ("h2", "Heading 2", "Titre 2", "## ", ""),
    ("h3", "Heading 3", "Titre 3", "### ", ""),
    ("list", "Bullet list", "Liste à puces", "- ", ""),
    ("num", "Numbered list", "Liste numérotée", "1. ", ""),
    ("todo", "Task", "Tâche à cocher", "- [ ] ", ""),
    ("quote", "Quote", "Citation", "> ", ""),
    ("code", "Code block", "Bloc de code", "```", "\n\n```"),
    ("table", "Table", "Tableau", "", ""),
    ("note", "Panel: note", "Panneau : note", "> [!NOTE]\n> ", ""),
    (
        "warning",
        "Panel: warning",
        "Panneau : attention",
        "> [!WARNING]\n> ",
        "",
    ),
    ("rule", "Divider", "Séparateur", "---\n", ""),
    ("link", "Link", "Lien", "[", "](https://)"),
    ("image", "Picture", "Image", "![[", ""),
    ("math", "Formula", "Formule", "$$\n", "\n$$"),
    (
        "mermaid",
        "Mermaid diagram",
        "Diagramme Mermaid",
        "```mermaid\n",
        "\n```",
    ),
    // The backlink opens the `[[` picker, which offers the vault's notes, HTML pages and pictures.
    (
        "backlink",
        "Backlink to a file",
        "Lien vers un fichier",
        "[[",
        "",
    ),
    ("linkdate", "Link to date", "Lien vers une date", "@", ""),
    ("tip", "Panel: tip", "Panneau : astuce", "> [!TIP]\n> ", ""),
    (
        "important",
        "Panel: important",
        "Panneau : important",
        "> [!IMPORTANT]\n> ",
        "",
    ),
    (
        "caution",
        "Panel: danger",
        "Panneau : danger",
        "> [!CAUTION]\n> ",
        "",
    ),
    (
        "meta",
        "Front matter: tags, aliases",
        "En-tête : tags, alias",
        "",
        "",
    ),
];

/// The Basic blocks of the slash menu's icon grid, in order.
pub const BASIC: [&str; 8] = ["h1", "h2", "h3", "list", "num", "todo", "quote", "code"];

/// Typed only: not in the menu's list when nothing is typed after `/`. Front matter (`/tags`) is YAML, not Markdown.
pub const TYPED: [&str; 4] = ["tip", "important", "caution", "meta"];

/// The commands that open a picker or write elsewhere than the caret: not blocks a sheet inserts.
const PICKERS: [&str; 4] = ["link", "image", "backlink", "linkdate"];

/// The rows and columns of the table `/table` writes when no grid picks its size.
const TABLE: (usize, usize) = (3, 3);

/// A block the Insert block sheet writes: its command's name, its title, its Markdown, and where
/// the caret goes in it (bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub name: &'static str,
    pub title: &'static str,
    pub markdown: String,
    pub caret: usize,
}

/// The blocks a sheet inserts, in the order of the slash menu: every command shown with nothing
/// typed, but the pickers. A table is an empty 3 × 3 one, the caret in its first cell.
pub fn templates() -> Vec<Template> {
    COMMANDS
        .iter()
        .filter(|(name, ..)| !TYPED.contains(name) && !PICKERS.contains(name))
        .map(|&(name, en, fr, before, after)| {
            let (markdown, caret) = if name == "table" {
                (md::format_table(&md::new_table(TABLE.1, TABLE.0), ""), 2)
            } else {
                (format!("{before}{after}"), before.len())
            };
            Template {
                name,
                title: tr(en, fr),
                markdown,
                caret,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_holds_the_blocks_of_the_menu() {
        let names: Vec<&str> = templates().iter().map(|t| t.name).collect();
        assert!(names.starts_with(&BASIC));
        for gone in PICKERS.iter().chain(&TYPED) {
            assert!(!names.contains(gone), "{gone} is not a block");
        }
        let code = templates().into_iter().find(|t| t.name == "code").unwrap();
        assert_eq!((code.markdown.as_str(), code.caret), ("```\n\n```", 3));
    }

    #[test]
    fn the_backlink_opens_the_file_picker_and_is_found_by_back_and_link() {
        let &(name, en, _, before, after) = COMMANDS.iter().find(|c| c.0 == "backlink").unwrap();
        assert_eq!((before, after), ("[[", ""));
        assert!(name.starts_with("back"));
        assert!(en.to_lowercase().contains("link"));
        assert!(
            !TYPED.contains(&name),
            "the backlink shows in the bare menu"
        );
    }

    #[test]
    fn the_table_is_an_empty_grid_with_the_caret_in_its_first_cell() {
        let table = templates().into_iter().find(|t| t.name == "table").unwrap();
        // The header, the dashes and two rows.
        assert_eq!(table.markdown.lines().count(), 4);
        assert!(table.markdown.lines().nth(1).unwrap().contains("---"));
        assert_eq!(&table.markdown[..table.caret], "| ");
    }
}
