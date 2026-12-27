//! The catalogue of commands the palette offers: for each, a short label in the person's
//! words, an icon and a group. The group of what is being viewed (a block, a table, a diagram)
//! comes first; keys come from the bindings in effect. Pure functions.

use crate::lang::tr;

/// The groups, in the order the palette shows them, after the view's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Group {
    Block,
    Table,
    Format,
    Note,
    Create,
    Go,
    Vault,
    Look,
    App,
}

impl Group {
    /// Its title; `here`: it is the group of what is being viewed.
    pub fn title(self, here: bool) -> &'static str {
        match (self, here) {
            (Group::Block, true) => tr("This block", "Ce bloc"),
            (Group::Block, false) => tr("Block", "Bloc"),
            (Group::Table, true) => tr("This table", "Ce tableau"),
            (Group::Table, false) => tr("Table", "Tableau"),
            (Group::Format, _) => tr("Formatting", "Mise en forme"),
            (Group::Note, _) => "Note",
            (Group::Create, _) => tr("Create", "Créer"),
            (Group::Go, _) => tr("Go to", "Aller à"),
            (Group::Vault, _) => tr("Vault", "Coffre"),
            (Group::Look, _) => tr("Appearance", "Apparence"),
            (Group::App, _) => "Inkuno",
        }
    }
}

/// An offered command: its action (by name), its label, its icon, its group, its keys
/// in effect (empty: none).
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub action: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub group: Group,
    pub keys: String,
}

/// All commands, group by group. An action the app does not know, or that the view cannot
/// do, is set aside by the caller.
pub fn catalog() -> Vec<(&'static str, &'static str, &'static str, Group)> {
    use Group::*;
    vec![
        (
            "editor::BlockHeading1",
            tr("Turn into heading 1", "Transformer en titre 1"),
            "c-heading.svg",
            Block,
        ),
        (
            "editor::BlockHeading2",
            tr("Turn into heading 2", "Transformer en titre 2"),
            "c-heading.svg",
            Block,
        ),
        (
            "editor::BlockBullet",
            tr("Turn into a bulleted list", "Transformer en liste à puces"),
            "list-bullet.svg",
            Block,
        ),
        (
            "editor::BlockTask",
            tr("Turn into a task list", "Transformer en liste de tâches"),
            "list-task.svg",
            Block,
        ),
        (
            "editor::BlockUp",
            tr("Move the block up", "Monter le bloc"),
            "c-up.svg",
            Block,
        ),
        (
            "editor::BlockDown",
            tr("Move the block down", "Descendre le bloc"),
            "c-down.svg",
            Block,
        ),
        (
            "editor::BlockDuplicate",
            tr("Duplicate the block", "Dupliquer le bloc"),
            "copy.svg",
            Block,
        ),
        (
            "editor::BlockDelete",
            tr("Delete the block", "Supprimer le bloc"),
            "trash.svg",
            Block,
        ),
        (
            "editor::BlockText",
            tr("Turn into text", "Transformer en texte"),
            "c-text.svg",
            Block,
        ),
        (
            "editor::BlockHeading3",
            tr("Turn into heading 3", "Transformer en titre 3"),
            "c-heading.svg",
            Block,
        ),
        (
            "editor::BlockOrdered",
            tr(
                "Turn into a numbered list",
                "Transformer en liste numérotée",
            ),
            "list-number.svg",
            Block,
        ),
        (
            "editor::BlockQuote",
            tr("Turn into a quote", "Transformer en citation"),
            "c-quote.svg",
            Block,
        ),
        (
            "editor::BlockCode",
            tr("Turn into a code block", "Transformer en bloc de code"),
            "code.svg",
            Block,
        ),
        (
            "editor::TableRowAbove",
            tr("Insert a row above", "Insérer une ligne au-dessus"),
            "c-ins-above.svg",
            Table,
        ),
        (
            "editor::TableRowBelow",
            tr("Insert a row below", "Insérer une ligne en dessous"),
            "c-ins-below.svg",
            Table,
        ),
        (
            "editor::TableColLeft",
            tr(
                "Insert a column to the left",
                "Insérer une colonne à gauche",
            ),
            "c-ins-left.svg",
            Table,
        ),
        (
            "editor::TableColRight",
            tr(
                "Insert a column to the right",
                "Insérer une colonne à droite",
            ),
            "c-ins-right.svg",
            Table,
        ),
        (
            "editor::TableMoveRowUp",
            tr("Move the row up", "Monter la ligne"),
            "c-up.svg",
            Table,
        ),
        (
            "editor::TableMoveRowDown",
            tr("Move the row down", "Descendre la ligne"),
            "c-down.svg",
            Table,
        ),
        (
            "editor::TableMoveColLeft",
            tr("Move the column left", "Décaler la colonne à gauche"),
            "c-left.svg",
            Table,
        ),
        (
            "editor::TableMoveColRight",
            tr("Move the column right", "Décaler la colonne à droite"),
            "c-right.svg",
            Table,
        ),
        (
            "editor::TableDuplicateRow",
            tr("Duplicate the row", "Dupliquer la ligne"),
            "copy.svg",
            Table,
        ),
        (
            "editor::TableDuplicateCol",
            tr("Duplicate the column", "Dupliquer la colonne"),
            "copy.svg",
            Table,
        ),
        (
            "editor::TableSortAsc",
            tr("Sort A to Z", "Trier de A à Z"),
            "c-sort-az.svg",
            Table,
        ),
        (
            "editor::TableSortDesc",
            tr("Sort Z to A", "Trier de Z à A"),
            "c-sort-za.svg",
            Table,
        ),
        (
            "editor::TableTranspose",
            tr("Swap rows and columns", "Échanger lignes et colonnes"),
            "c-transpose.svg",
            Table,
        ),
        (
            "editor::TableDeleteRow",
            tr("Delete the row", "Supprimer la ligne"),
            "row-del.svg",
            Table,
        ),
        (
            "editor::TableDeleteCol",
            tr("Delete the column", "Supprimer la colonne"),
            "col-del.svg",
            Table,
        ),
        (
            "editor::TableDelete",
            tr("Delete the table", "Supprimer le tableau"),
            "trash.svg",
            Table,
        ),
        ("editor::Bold", tr("Bold", "Gras"), "c-bold.svg", Format),
        (
            "editor::Italic",
            tr("Italic", "Italique"),
            "c-italic.svg",
            Format,
        ),
        (
            "editor::Underline",
            tr("Underline", "Souligné"),
            "c-underline.svg",
            Format,
        ),
        (
            "editor::Strike",
            tr("Strikethrough", "Barré"),
            "c-strike.svg",
            Format,
        ),
        (
            "editor::Highlight",
            tr("Highlight", "Surligner"),
            "c-highlight.svg",
            Format,
        ),
        (
            "editor::InlineCode",
            tr("Inline code", "Code en ligne"),
            "code.svg",
            Format,
        ),
        ("editor::InsertLink", tr("Link", "Lien"), "link.svg", Format),
        (
            "editor::Comment",
            tr("Comment", "Commenter"),
            "c-comment.svg",
            Format,
        ),
        (
            "editor::ToggleTask",
            tr("Tick the task", "Cocher la tâche"),
            "check.svg",
            Format,
        ),
        (
            "editor::AcceptChange",
            tr("Accept the change", "Accepter le changement"),
            "check.svg",
            Note,
        ),
        (
            "editor::RejectChange",
            tr("Reject the change", "Refuser le changement"),
            "close.svg",
            Note,
        ),
        (
            "editor::AcceptAllChanges",
            tr("Accept all changes", "Accepter tous les changements"),
            "check.svg",
            Note,
        ),
        (
            "editor::RejectAllChanges",
            tr("Reject all changes", "Refuser tous les changements"),
            "close.svg",
            Note,
        ),
        (
            "editor::CommentChange",
            tr("Comment on the change", "Commenter le changement"),
            "c-comment.svg",
            Note,
        ),
        (
            "editor::Find",
            tr("Find in the note", "Chercher dans la note"),
            "search.svg",
            Note,
        ),
        (
            "editor::FindReplace",
            tr("Replace in the note", "Remplacer dans la note"),
            "search.svg",
            Note,
        ),
        (
            "app::CopyAll",
            tr("Copy the whole note", "Copier toute la note"),
            "copy.svg",
            Note,
        ),
        (
            "nav::OpenAside",
            tr("Open in the other pane", "Ouvrir dans l'autre volet"),
            "c-split.svg",
            Note,
        ),
        (
            "nav::CopyLink",
            tr(
                "Copy the [[link]] of the note",
                "Copier le [[lien]] de la note",
            ),
            "link.svg",
            Note,
        ),
        (
            "nav::CopyPath",
            tr("Copy the path of the note", "Copier le chemin de la note"),
            "copy.svg",
            Note,
        ),
        (
            "nav::CopyRelative",
            tr(
                "Copy the relative path of the note",
                "Copier le chemin relatif de la note",
            ),
            "copy.svg",
            Note,
        ),
        ("nav::Reveal", reveal_label(), "export.svg", Note),
        (
            "nav::RenameNote",
            tr("Rename the note…", "Renommer la note…"),
            "pencil.svg",
            Note,
        ),
        (
            "nav::MoveTo",
            tr(
                "Move the note to a folder…",
                "Déplacer la note vers un dossier…",
            ),
            "folder-plus.svg",
            Note,
        ),
        (
            "nav::SetIcon",
            tr("Icon of the note…", "Icône de la note…"),
            "heart.svg",
            Note,
        ),
        (
            "nav::ShowFolder",
            tr(
                "Show the note's folder as a list",
                "Afficher le dossier de la note en liste",
            ),
            "list-bullet.svg",
            Note,
        ),
        ("editor::Undo", tr("Undo", "Annuler"), "c-undo.svg", Note),
        ("editor::Redo", tr("Redo", "Rétablir"), "c-redo.svg", Note),
        (
            "app::NewNote",
            tr("New note in folder", "Nouvelle note dans un dossier"),
            "file-plus.svg",
            Create,
        ),
        (
            "app::SaveRevision",
            tr("Save a version", "Enregistrer une version"),
            "check.svg",
            Note,
        ),
        (
            "app::AddTask",
            tr("Add a task", "Ajouter une tâche"),
            "list-task.svg",
            Create,
        ),
        (
            "app::NewScratch",
            tr("New scratch note", "Nouveau brouillon"),
            "pencil.svg",
            Create,
        ),
        (
            "nav::NewFolder",
            tr("New folder", "Nouveau dossier"),
            "folder-plus.svg",
            Create,
        ),
        (
            "nav::ShowTree",
            tr("Vault tree", "Arbre du coffre"),
            "tree.svg",
            Go,
        ),
        (
            "nav::ShowRecent",
            tr("Recent notes", "Notes récentes"),
            "clock.svg",
            Go,
        ),
        (
            "nav::ShowScratch",
            tr("Scratch notes", "Brouillons"),
            "pencil.svg",
            Go,
        ),
        (
            "app::ShowVersions",
            tr("Versions of the note", "Versions de la note"),
            "clock.svg",
            Go,
        ),
        ("app::ShowHome", tr("Home", "Accueil"), "note.svg", Go),
        ("app::ShowTasks", tr("Tasks", "Tâches"), "list-task.svg", Go),
        (
            "app::ShowNotes",
            tr(
                "Notes: every folder and note of the vault",
                "Notes : chaque dossier et note du coffre",
            ),
            "folder.svg",
            Go,
        ),
        (
            "app::GoBack",
            tr(
                "Back: the page shown before",
                "Retour : la page montrée avant",
            ),
            "chevron-left.svg",
            Go,
        ),
        (
            "app::GoForward",
            tr(
                "Forward: the page left with Back",
                "Avancer : la page quittée par Retour",
            ),
            "chevron-right.svg",
            Go,
        ),
        (
            "app::ToggleAssistant",
            tr("Assistant", "Assistant"),
            "assistant.svg",
            Go,
        ),
        (
            "app::AssistantImprove",
            tr(
                "Improve selection or note",
                "Améliorer la sélection ou la note",
            ),
            "assistant.svg",
            Go,
        ),
        (
            "app::ToggleOutline",
            tr("Outline of the note", "Plan de la note"),
            "c-outline.svg",
            Go,
        ),
        (
            "app::ShowReviewView",
            tr("Review of the note", "Relecture de la note"),
            "comment.svg",
            Go,
        ),
        (
            "app::ToggleRightPanel",
            tr(
                "Right panel: show or hide it",
                "Panneau de droite : afficher ou masquer",
            ),
            "c-rpanel.svg",
            Go,
        ),
        (
            "app::KeepInVault",
            tr(
                "Keep this scratch note in the vault",
                "Garder ce brouillon dans le coffre",
            ),
            "file-plus.svg",
            Create,
        ),
        (
            "app::SplitPane",
            tr("Split the pane to the right", "Découper le volet à droite"),
            "c-split.svg",
            Go,
        ),
        (
            "app::SplitDown",
            tr("Split the pane below", "Découper le volet en dessous"),
            "c-split-down.svg",
            Go,
        ),
        (
            "app::TabToLeft",
            tr(
                "Move the tab to the pane on the left",
                "Déplacer l'onglet vers le volet de gauche",
            ),
            "c-left.svg",
            Go,
        ),
        (
            "app::TabToRight",
            tr(
                "Move the tab to the pane on the right",
                "Déplacer l'onglet vers le volet de droite",
            ),
            "c-right.svg",
            Go,
        ),
        (
            "app::TabToUp",
            tr(
                "Move the tab to the pane above",
                "Déplacer l'onglet vers le volet du dessus",
            ),
            "c-up.svg",
            Go,
        ),
        (
            "app::TabToDown",
            tr(
                "Move the tab to the pane below",
                "Déplacer l'onglet vers le volet du dessous",
            ),
            "c-down.svg",
            Go,
        ),
        (
            "app::CloseOtherTabs",
            tr(
                "Close the other tabs of the pane",
                "Fermer les autres onglets du volet",
            ),
            "close.svg",
            Go,
        ),
        (
            "app::CloseTabsInPane",
            tr(
                "Close all the tabs of the pane",
                "Fermer tous les onglets du volet",
            ),
            "close.svg",
            Go,
        ),
        (
            "app::CloseAllFiles",
            tr(
                "Close all files (every pane)",
                "Fermer tous les fichiers (tous les volets)",
            ),
            "close.svg",
            Go,
        ),
        (
            "app::EvenPanes",
            tr("Even out the panes", "Égaliser les volets"),
            "c-split.svg",
            Go,
        ),
        (
            "app::MaximizePane",
            tr(
                "Pane on the whole window, and back",
                "Volet sur toute la fenêtre, et retour",
            ),
            "expand.svg",
            Go,
        ),
        (
            "nav::ToggleFull",
            tr("Panel on the whole window", "Panneau sur toute la fenêtre"),
            "expand.svg",
            Go,
        ),
        (
            "app::ToggleSidebar",
            tr(
                "Sidebar: show or hide the side panel",
                "Barre latérale : afficher ou masquer le panneau",
            ),
            "c-split.svg",
            Go,
        ),
        (
            "app::ToggleFocus",
            tr(
                "Focus mode: the note alone, edge to edge",
                "Mode focus : la note seule, bord à bord",
            ),
            "expand.svg",
            Look,
        ),
        (
            "app::ToggleTitleBar",
            tr(
                "Title bar: show or hide it",
                "Barre de titre : afficher ou masquer",
            ),
            "c-titlebar.svg",
            Go,
        ),
        (
            "app::OpenVault",
            tr("Change vault", "Changer de coffre"),
            "tree.svg",
            Vault,
        ),
        (
            "app::NewWindow",
            tr("New window", "Nouvelle fenêtre"),
            "c-split.svg",
            Vault,
        ),
        (
            "app::OpenVaultInNewWindow",
            tr(
                "Open folder in new window",
                "Ouvrir un dossier dans une nouvelle fenêtre",
            ),
            "tree.svg",
            Vault,
        ),
        (
            "app::CloseWindow",
            tr("Close window", "Fermer la fenêtre"),
            "c-split.svg",
            Vault,
        ),
        (
            "app::EmptyTrash",
            tr("Empty the trash…", "Vider la corbeille…"),
            "trash.svg",
            Vault,
        ),
        (
            "app::PurgeRevisions",
            tr(
                "Purge all saved versions…",
                "Purger toutes les versions enregistrées…",
            ),
            "clock.svg",
            Vault,
        ),
        (
            "app::ClearHistory",
            tr(
                "Clear the history of the note…",
                "Effacer l'historique de la note…",
            ),
            "clock.svg",
            Note,
        ),
        (
            "app::ChooseTheme",
            tr("Theme…", "Thème…"),
            "theme.svg",
            Look,
        ),
        (
            "app::ZoomIn",
            tr("Bigger text", "Texte plus grand"),
            "c-zoom-in.svg",
            Look,
        ),
        (
            "app::ZoomOut",
            tr("Smaller text", "Texte plus petit"),
            "c-zoom-out.svg",
            Look,
        ),
        (
            "app::ZoomReset",
            tr("Default text size", "Taille du texte d'origine"),
            "c-zoom-reset.svg",
            Look,
        ),
        (
            "app::ToggleHelp",
            tr("Keyboard shortcuts", "Raccourcis clavier"),
            "help.svg",
            App,
        ),
        (
            "app::Quit",
            tr("Quit Inkuno", "Quitter Inkuno"),
            "c-quit.svg",
            App,
        ),
    ]
}

/// Commands sorted by group, the view's (`here`) first; within a group, the
/// catalogue's order. Also returns how many belong to the view's group.
pub fn arrange(mut list: Vec<Command>, here: Option<Group>) -> (Vec<Command>, usize) {
    list.sort_by_key(|c| (Some(c.group) != here, c.group));
    let count = list.iter().take_while(|c| Some(c.group) == here).count();
    (list, count)
}

/// Keys as read on a keyboard ("Ctrl+Shift+C") into separate keys, to show each
/// in its badge; "Ctrl++" keeps its "+".
pub fn keycaps(keys: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = keys;
    while !rest.is_empty() {
        match rest.find('+') {
            // A leading "+" is the key itself.
            Some(0) => {
                out.push("+".into());
                rest = rest[1..].strip_prefix('+').unwrap_or(&rest[1..]);
            }
            Some(at) => {
                out.push(rest[..at].to_string());
                rest = &rest[at + 1..];
            }
            None => {
                out.push(rest.to_string());
                rest = "";
            }
        }
    }
    // Arrows and erasing read better as signs than as words.
    for key in &mut out {
        let sign = match key.as_str() {
            "Up" | "Haut" => "↑",
            "Down" | "Bas" => "↓",
            "Left" | "Gauche" => "←",
            "Right" | "Droite" => "→",
            "Backspace" | "Retour arrière" => "⌫",
            _ => continue,
        };
        *key = sign.to_string();
    }
    out
}

/// The menu entry that shows a file in the file manager, under its name on each system.
pub fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Reveal in Finder", "Afficher dans le Finder")
    } else if cfg!(windows) {
        tr("Show in Explorer", "Afficher dans l'Explorateur")
    } else {
        tr(
            "Show in the file manager",
            "Afficher dans le gestionnaire de fichiers",
        )
    }
}

/// Other words that find a command in the palette, besides its label (the palette matches the label
/// and these, word by word).
pub fn aliases(action: &str) -> &'static [&'static str] {
    match action {
        "app::ShowVersions" => &["history"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(action: &'static str, group: Group) -> Command {
        Command {
            action,
            label: action,
            icon: "",
            group,
            keys: String::new(),
        }
    }

    #[test]
    fn puts_the_group_of_the_view_first() {
        let list = vec![
            command("a", Group::Note),
            command("b", Group::Table),
            command("c", Group::Go),
            command("d", Group::Table),
        ];
        let (sorted, here) = arrange(list.clone(), Some(Group::Table));
        assert_eq!(
            sorted.iter().map(|c| c.action).collect::<Vec<_>>(),
            ["b", "d", "a", "c"]
        );
        assert_eq!(here, 2);
        let (plain, here) = arrange(list, None);
        assert_eq!(
            plain.iter().map(|c| c.action).collect::<Vec<_>>(),
            ["b", "d", "a", "c"]
        );
        assert_eq!(here, 0);
    }

    #[test]
    fn splits_keys_into_caps() {
        assert_eq!(keycaps("Ctrl+Maj+C"), ["Ctrl", "Maj", "C"]);
        assert_eq!(keycaps("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(keycaps("F10"), ["F10"]);
        assert_eq!(keycaps("Alt+Haut"), ["Alt", "↑"]);
        assert!(keycaps("").is_empty());
    }

    #[test]
    fn the_catalog_lists_the_five_change_commands() {
        let all = catalog();
        for action in [
            "editor::AcceptChange",
            "editor::RejectChange",
            "editor::AcceptAllChanges",
            "editor::RejectAllChanges",
            "editor::CommentChange",
        ] {
            assert!(
                all.iter().any(|(name, ..)| *name == action),
                "{action} is in the palette"
            );
        }
    }

    #[test]
    fn the_catalog_lists_the_assistant_improve_command() {
        let all = catalog();
        let (_, label, _, group) = all
            .iter()
            .find(|(action, ..)| *action == "app::AssistantImprove")
            .expect("Improve is in the palette");
        assert_eq!(*group, Group::Go, "with the assistant entry");
        assert!(
            label.to_lowercase().contains("improve"),
            "searchable by `improve`: {label}"
        );
    }

    #[test]
    fn the_catalog_offers_the_versions_panel_by_its_name_and_history() {
        let all = catalog();
        let (_, label, _, group) = all
            .iter()
            .find(|(action, ..)| *action == "app::ShowVersions")
            .expect("Versions of the note is in the palette");
        assert_eq!(*group, Group::Go);
        assert!(label.to_lowercase().contains("versions"), "{label}");
        assert_eq!(aliases("app::ShowVersions"), ["history"]);
        assert!(aliases("app::ShowScratch").is_empty());
    }

    #[test]
    fn the_catalog_names_each_action_once() {
        let all = catalog();
        let mut seen = std::collections::HashSet::new();
        assert!(
            all.iter().all(|(action, ..)| seen.insert(*action)),
            "an action twice"
        );
    }

    #[test]
    fn the_catalog_offers_the_notes_page_and_back_and_forward() {
        let all = catalog();
        for name in ["app::ShowNotes", "app::GoBack", "app::GoForward"] {
            assert!(all.iter().any(|(n, ..)| *n == name), "{name}");
        }
    }
}
