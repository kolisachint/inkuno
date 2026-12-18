//! Palette (Ctrl+P): note search, `#tag` filter, creation, vault.
//! Also serves as a plain input field (folder name, new name).

use std::{ops::Range, path::PathBuf, sync::Arc};

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Bounds, Context, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, MouseButton, Pixels, Point, UTF16Selection, Window,
    canvas, div, ease_out_quint, prelude::*, px, svg,
};

use crate::{
    lang::tr,
    logic::markdown::ListStyle,
    logic::rank::{self, command, contains_all, fuzzy, snippet},
    ui::components::{kbd::keycaps, list_row::list_row, popover::popover, scroll::scroll_area},
    ui::line::{self, Line},
    ui::theme::Theme,
    views::editor::TableOp,
};

/// Height of a row of the list.
const ROW: f32 = 38.;

fn vault_label() -> &'static str {
    tr("Change vault…", "Changer de coffre…")
}

fn folder_label() -> &'static str {
    tr("New folder", "Nouveau dossier")
}

fn backup_label() -> &'static str {
    tr("Back up the vault…", "Sauvegarder le coffre…")
}

fn terminal_label() -> &'static str {
    tr(
        "Open a terminal in the vault",
        "Ouvrir un terminal dans le coffre",
    )
}

fn trash_label() -> &'static str {
    tr("Restore from the trash…", "Restaurer depuis la corbeille…")
}

fn list_label(style: ListStyle) -> &'static str {
    match style {
        ListStyle::Bullet => tr("Turn into a bulleted list", "Transformer en liste à puces"),
        ListStyle::Ordered => tr(
            "Turn into a numbered list",
            "Transformer en liste numérotée",
        ),
        ListStyle::Task => tr("Turn into a task list", "Transformer en liste de tâches"),
        ListStyle::Text => tr("Turn into plain text", "Transformer en texte simple"),
    }
}

fn review_label() -> &'static str {
    tr("Review of the note", "Relecture de la note")
}

fn help_label() -> &'static str {
    tr("Keyboard shortcuts, about", "Raccourcis clavier, à propos")
}

/// Appearance setting offered by the palette.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setting {
    Theme,
    Font,
    Mono,
    /// Font of the LaTeX formulas: STIX Two Math, or an installed family that sets them.
    Math,
    /// Width of the text column.
    Page,
    /// Formatting bar at the bottom of the note.
    Bar,
    /// Fades when something opens.
    Motion,
    /// Space between the lines of the text.
    Spacing,
    /// Name on the revisions a person saves (a typed line, not a list).
    Author,
    /// The command that starts the assistant (a typed line, not a list).
    Assistant,
}

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Setting::Theme => tr("Theme…", "Thème…"),
            Setting::Font => tr("Font…", "Police…"),
            Setting::Mono => tr("Code font…", "Police du code…"),
            Setting::Math => tr("Math font…", "Police des formules…"),
            Setting::Page => tr("Page width…", "Largeur de page…"),
            Setting::Bar => tr("Formatting bar…", "Barre de mise en forme…"),
            Setting::Motion => tr("Animations…", "Animations…"),
            Setting::Spacing => tr("Line spacing…", "Interligne…"),
            Setting::Author => tr("Revision author…", "Auteur des versions…"),
            Setting::Assistant => tr("Assistant command…", "Commande de l'assistant…"),
        }
    }
}

// The action names are shared with the editor's bars and the one-line field (crate inkuno-markdown).
pub use inkuno_markdown::palette::{Confirm, ConfirmAside, Dismiss, Next, Prev};

#[derive(Default)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub tags: Arc<[String]>,
    /// Whole days since the file was written; `None` when unknown.
    pub days: Option<u64>,
    /// Text of the note, and the same in lowercase, for full-text search.
    pub body: Arc<str>,
    pub lower: Arc<str>,
}

pub enum PaletteEvent {
    Open(PathBuf),
    /// Go to a place of the app: Home, the daily note, Tasks, Settings.
    Place(Place),
    /// An app command: the name of its action.
    Run(&'static str),
    Create(String),
    ChangeVault,
    Help,
    NewFolder,
    Setting(Setting),
    /// The chosen lines of the note, as a list or as text.
    Restyle(ListStyle),
    /// A gesture on the table under the cursor.
    Grid(TableOp),
    /// List of the note's comments.
    Review,
    /// Lists the vault's trash, to restore an item from it.
    Trash,
    /// Archives the vault into a folder to choose.
    Backup,
    /// Opens the system terminal in the vault folder.
    Terminal,
    /// Text submitted in an input field, or choice submitted in a list.
    Submit(String),
    /// Choice hovered in a list: to apply as a preview.
    Preview(String),
    Dismiss,
}

#[derive(Clone, Copy)]
enum Item {
    /// A place of the app to go to (v6.2): listed first, filtered by the query.
    Place(Place),
    Note(usize),
    /// Note whose text, not name, matches the search.
    Text(usize),
    Create,
    Vault,
    Help,
    Folder,
    Review,
    Trash,
    Backup,
    Terminal,
    Setting(Setting),
    Restyle(ListStyle),
    Grid(TableOp),
    /// An app command (`commands`), by its index.
    Command(usize),
}

pub struct Palette {
    /// The vault's folder: what the rows' folders are shown from.
    root: PathBuf,
    /// Submitted with Ctrl+Enter: the choice opens in the other pane.
    pub aside: bool,
    focus: FocusHandle,
    query: Line,
    entries: Vec<Entry>,
    /// The name of each entry in lowercase, done once: the list is rebuilt on every keystroke.
    names: Vec<String>,
    items: Vec<Item>,
    selected: usize,
    /// Input field: its label. No note is offered then.
    prompt: Option<String>,
    /// Choice list: `entries` are the options, without creation or commands.
    choices: bool,
    /// Search in the vault's text: one found line per choice, no note by name nor command.
    table: bool,
    /// A note is shown: its lines can become a list.
    lists: bool,
    /// The cursor is in a Markdown table: its rows and columns are managed from here.
    cells: bool,
    /// The commands the view can do, the view's own first (the first `here`): the
    /// palette finds them by what they do, and offers the `here` ones without typing anything.
    commands: Vec<crate::logic::commands::Command>,
    here: usize,
    /// Only the commands (F10, or ">" typed first), and the name of what is being looked at.
    commands_only: bool,
    context: &'static str,
    /// Margin above the frame.
    top: Pixels,
    /// Scroll of the input line, and the x of its cursor at the last frame:
    /// a text longer than the frame slides under it so the cursor stays in view.
    scroll: gpui::ScrollHandle,
    /// Scroll of the choices, and the selection it last followed: a moved selection is kept in view.
    list: gpui::ScrollHandle,
    followed: usize,
    caret: std::rc::Rc<std::cell::Cell<Option<Pixels>>>,
    theme: Theme,
}

impl EventEmitter<PaletteEvent> for Palette {}

impl Focusable for Palette {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Whether a palette command matches the search: by its label, or by one of its aliases
/// (`commands::aliases`, such as `history` for the versions).
fn offered(query: &str, action: &str, label: &str) -> bool {
    command(query, label)
        || crate::logic::commands::aliases(action)
            .iter()
            .any(|word| command(query, word))
}

impl Palette {
    /// `entries`: the notes, most recent first.
    /// The notes' folders are shown from `root`.
    pub fn with_root(mut self, root: PathBuf) -> Self {
        self.root = root;
        self
    }

    /// The folder of the file in the vault, as a path; empty at the root.
    fn folder_of(&self, path: &std::path::Path) -> String {
        path.parent()
            .and_then(|dir| dir.strip_prefix(&self.root).ok())
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn new(entries: Vec<Entry>, query: &str, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            focus: cx.focus_handle(),
            query: Line::new(query),
            names: entries.iter().map(|e| e.name.to_lowercase()).collect(),
            entries,
            items: Vec::new(),
            selected: 0,
            aside: false,
            root: PathBuf::new(),
            prompt: None,
            choices: false,
            table: false,
            lists: false,
            cells: false,
            commands: Vec::new(),
            here: 0,
            commands_only: false,
            context: "",
            top: px(72.),
            scroll: gpui::ScrollHandle::new(),
            list: gpui::ScrollHandle::new(),
            followed: 0,
            caret: Default::default(),
            theme,
        };
        this.refresh();
        this
    }

    /// The command catalogue, for the `>` mode.
    pub fn with_commands(
        mut self,
        commands: Vec<crate::logic::commands::Command>,
        here: usize,
        context: &'static str,
    ) -> Self {
        (self.commands, self.here, self.context) = (commands, here, context);
        self.refresh();
        self
    }

    pub fn with_cells(mut self, here: bool) -> Self {
        self.cells = here;
        self.refresh();
        self
    }

    pub fn with_lists(mut self, shown: bool) -> Self {
        self.lists = shown;
        self.refresh();
        self
    }

    pub fn with_table(mut self, shown: bool) -> Self {
        self.table = shown;
        self.refresh();
        self
    }

    /// Input field prefilled with `text`; Enter emits `Submit`.
    pub fn prompt(
        label: impl Into<String>,
        text: &str,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            prompt: Some(label.into()),
            ..Self::new(Vec::new(), text, theme, cx)
        };
        // `new` listed the palette's commands: an input field offers none.
        this.refresh();
        this
    }

    /// Filterable choice list (theme, font), `current` preselected:
    /// each move emits `Preview`, Enter emits `Submit`.
    pub fn choose(
        label: &str,
        options: Vec<String>,
        current: &str,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        let entries = options
            .into_iter()
            .map(|name| Entry {
                name,
                ..Entry::default()
            })
            .collect();
        let mut this = Self {
            prompt: Some(label.into()),
            choices: true,
            ..Self::new(entries, "", theme, cx)
        };
        this.refresh();
        this.selected = this
            .items
            .iter()
            .position(|i| this.choice(i) == Some(current))
            .unwrap_or(0);
        this
    }

    /// Preselects the choice at index `index` (two choices can bear the same name).
    pub fn select(mut self, index: usize) -> Self {
        self.selected = index.min(self.items.len().saturating_sub(1));
        self
    }

    /// Number of lines offered under the input.
    /// Only the commands, and the name of what is being looked at.
    #[cfg(test)]
    pub fn mode(&self) -> (bool, &'static str) {
        (self.commands_only, self.context)
    }

    /// The commands offered, by the name of their action.
    #[cfg(test)]
    pub fn runs(&self) -> Vec<&'static str> {
        self.items
            .iter()
            .filter_map(|item| {
                if let &Item::Command(n) = item {
                    Some(self.commands[n].action)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Whether the create row is listed, and is the last row (None when it is not offered).
    #[cfg(test)]
    pub fn create_is_last(&self) -> Option<bool> {
        let at = self
            .items
            .iter()
            .position(|item| matches!(item, Item::Create))?;
        Some(at + 1 == self.items.len())
    }

    #[cfg(test)]
    pub fn listed(&self) -> usize {
        self.items.len()
    }

    /// What the empty list says, under the input: that nothing matches. An input field and an empty query have
    /// nothing to say.
    fn nothing_to_show(&self) -> Option<&'static str> {
        if !self.items.is_empty() || (self.prompt.is_some() && !self.choices) {
            return None;
        }
        (!self.query.text.trim().is_empty()).then(|| tr("No result", "Aucun résultat"))
    }

    pub fn chosen(&self) -> Option<usize> {
        match self.items.get(self.selected) {
            Some(Item::Note(i)) if self.choices => Some(*i),
            _ => None,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// The label of the choice listed at `i`.
    #[cfg(test)]
    pub fn choice_at(&self, i: usize) -> Option<String> {
        self.items
            .get(i)
            .and_then(|item| self.choice(item))
            .map(str::to_string)
    }

    fn choice(&self, item: &Item) -> Option<&str> {
        match item {
            Item::Note(i) if self.choices => Some(&self.entries[*i].name),
            _ => None,
        }
    }

    /// In a choice list, the selected choice is applied as a preview.
    fn preview(&self, cx: &mut Context<Self>) {
        if let Some(name) = self.items.get(self.selected).and_then(|i| self.choice(i)) {
            cx.emit(PaletteEvent::Preview(name.to_string()));
        }
    }

    fn refresh(&mut self) {
        if self.prompt.is_some() && !self.choices {
            return self.items.clear();
        }
        let q = self.query.text.trim().to_lowercase();
        // ">" first: the palette shows only the commands, and the ">"
        // is cleared from the field.
        if !self.commands_only
            && !self.choices
            && self.prompt.is_none()
            && self.query.text.starts_with('>')
        {
            self.query = Line::new(self.query.text[1..].trim_start());
            self.commands_only = true;
        }
        if self.commands_only {
            let q = self.query.text.trim().to_lowercase();
            let found = (0..self.commands.len()).filter(|&i| {
                q.is_empty()
                    || offered(&q, self.commands[i].action, self.commands[i].label)
                    || command(&q, &self.commands[i].keys)
            });
            self.items = found.map(Item::Command).collect();
            self.selected = 0;
            return;
        }
        let mut items: Vec<Item> = if let Some(tag) = q.strip_prefix('#') {
            (0..self.entries.len())
                .filter(|&i| self.entries[i].tags.iter().any(|t| t.starts_with(tag)))
                .map(Item::Note)
                .collect()
        } else {
            let mut scored: Vec<(i32, usize)> = self
                .names
                .iter()
                .enumerate()
                .filter_map(|(i, name)| Some((fuzzy(&q, name)?, i)))
                .collect();
            // Stable sort: at equal score, the "most recent first" order is kept.
            scored.sort_by_key(|(score, _)| -score);
            let mut named = vec![false; self.entries.len()];
            for &(_, i) in &scored {
                named[i] = true;
            }
            let mut items: Vec<Item> = scored.into_iter().map(|(_, i)| Item::Note(i)).collect();
            // After the names: the notes whose text contains all the words, most recent first.
            // A single letter would bring up nearly all of them.
            if !self.choices && q.chars().count() >= 2 {
                let words: Vec<&str> = q.split_whitespace().collect();
                items.extend(
                    (0..self.entries.len())
                        .filter(|&i| !named[i] && contains_all(&self.entries[i].lower, &words))
                        .take(8)
                        .map(Item::Text),
                );
            }
            items
        };
        if self.choices {
            self.items = items;
            self.selected = 0;
            return;
        }
        items.truncate(8);
        let exact = self.names.contains(&q);
        // The places come first (v6.2 "Search or go to"), those whose name the query matches; a note
        // named exactly as typed stays above them.
        if !q.starts_with('#') {
            let places: Vec<Item> = Place::ALL
                .into_iter()
                .filter(|place| place.matches(&q))
                .map(Item::Place)
                .collect();
            let at = match exact {
                true => items
                    .iter()
                    .position(|i| matches!(i, Item::Note(n) if self.names[*n] == q))
                    .map_or(0, |at| at + 1),
                false => 0,
            };
            items.splice(at..at, places);
        }
        // Without typing anything, on a table or a diagram: what can be done there, under the recent notes.
        if q.is_empty() && self.context != "Note" {
            items.extend((0..self.here.min(self.commands.len()).min(6)).map(Item::Command));
        }
        for (label, item) in [(vault_label(), Item::Vault), (help_label(), Item::Help)] {
            if command(&q, label) {
                items.push(item);
            }
        }
        // Like the settings: offered only when searched for.
        if !q.is_empty() && command(&q, folder_label()) {
            items.push(Item::Folder);
        }
        for (label, item) in [
            (review_label(), Item::Review),
            (trash_label(), Item::Trash),
            (backup_label(), Item::Backup),
            (terminal_label(), Item::Terminal),
        ] {
            if !q.is_empty() && command(&q, label) {
                items.push(item);
            }
        }
        if (self.cells || self.table) && !q.is_empty() {
            let shown = |op: &TableOp| self.cells && command(&q, op.label());
            items.extend(TableOp::ALL.into_iter().filter(shown).map(Item::Grid));
        }
        if self.lists && !q.is_empty() {
            items.extend(
                [
                    ListStyle::Bullet,
                    ListStyle::Ordered,
                    ListStyle::Task,
                    ListStyle::Text,
                ]
                .into_iter()
                .filter(|&s| command(&q, list_label(s)))
                .map(Item::Restyle),
            );
        }
        // The app's commands, by what they do; those the palette already offers under another
        // name (table gestures, outline, daily note…) are not there twice.
        if !q.is_empty() {
            let doubled = |name: &str| {
                name.starts_with("editor::Table")
                    || matches!(
                        name,
                        "app::OpenVault"
                            | "app::ShowHome"
                            | "app::ShowTasks"
                            | "app::ToggleHelp"
                            | "app::OpenSettings"
                            | "nav::NewFolder"
                            | "app::ChooseTheme"
                            | "editor::ListBullet"
                            | "editor::ListOrdered"
                            | "editor::ListTask"
                    )
            };
            let found = (0..self.commands.len()).filter(|&i| {
                !doubled(self.commands[i].action)
                    && offered(&q, self.commands[i].action, self.commands[i].label)
            });
            items.extend(found.take(8).map(Item::Command));
        }
        // The settings do not clutter the list until searched for.
        for setting in [
            Setting::Theme,
            Setting::Font,
            Setting::Mono,
            Setting::Math,
            Setting::Page,
            Setting::Bar,
            Setting::Motion,
            Setting::Spacing,
            Setting::Author,
            Setting::Assistant,
        ] {
            if !q.is_empty() && command(&q, setting.label()) {
                items.push(Item::Setting(setting));
            }
        }
        // The create row is always the last one, under whatever matches.
        if !q.is_empty() && !q.starts_with('#') && !exact {
            items.push(Item::Create);
        }
        // With nothing typed, Enter still opens the note opened last, as before the places were listed.
        self.selected = match q.is_empty() {
            true => items
                .iter()
                .position(|i| matches!(i, Item::Note(_)))
                .unwrap_or(0),
            false => 0,
        };
        self.items = items;
    }

    fn step(&mut self, by: usize, cx: &mut Context<Self>) {
        if !self.items.is_empty() {
            self.selected = (self.selected + by) % self.items.len();
            self.preview(cx);
            cx.notify();
        }
    }

    fn confirm(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.choices {
            return cx.emit(match self.items.get(index).and_then(|i| self.choice(i)) {
                Some(name) => PaletteEvent::Submit(name.to_string()),
                None => PaletteEvent::Dismiss,
            });
        }
        if self.prompt.is_some() {
            return cx.emit(PaletteEvent::Submit(self.query.text.trim().to_string()));
        }
        cx.emit(match self.items.get(index) {
            Some(&Item::Place(place)) => PaletteEvent::Place(place),
            Some(Item::Note(i) | Item::Text(i)) => {
                PaletteEvent::Open(self.entries[*i].path.clone())
            }
            Some(Item::Create) => PaletteEvent::Create(self.query.text.trim().to_string()),
            Some(Item::Vault) => PaletteEvent::ChangeVault,
            Some(Item::Help) => PaletteEvent::Help,
            Some(Item::Folder) => PaletteEvent::NewFolder,
            Some(&Item::Restyle(style)) => PaletteEvent::Restyle(style),
            Some(&Item::Grid(op)) => PaletteEvent::Grid(op),
            Some(&Item::Command(n)) => PaletteEvent::Run(self.commands[n].action),
            Some(Item::Review) => PaletteEvent::Review,
            Some(Item::Trash) => PaletteEvent::Trash,
            Some(Item::Backup) => PaletteEvent::Backup,
            Some(Item::Terminal) => PaletteEvent::Terminal,
            Some(Item::Setting(setting)) => PaletteEvent::Setting(*setting),
            None => PaletteEvent::Dismiss,
        });
    }

    fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        self.query.insert(text);
        self.refresh();
        self.preview(cx);
        cx.notify();
    }
}

// ponytail: input reduced to "append at the end" (no movable cursor nor
// IME composition in the palette); enough for a search query.
impl EntityInputHandler for Palette {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(self.query.utf16())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.typed(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.typed(text, cx);
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        None
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Palette {
    /// A command: its icon, its label, its keys one by one; above, the title of its group
    /// when it opens it.
    fn command_row(&self, i: usize, n: usize, header: bool, cx: &Context<Self>) -> gpui::Div {
        let t = self.theme;
        let c = &self.commands[n];
        let on = i == self.selected;
        let title = header.then(|| {
            div()
                .px_4()
                .pt(t.px(10.))
                .pb(t.px(4.))
                .text_size(t.px(11.5))
                .text_color(t.soft)
                .child(c.group.title(n < self.here))
        });
        let row = list_row(on, t)
            .id(("command", i))
            .debug_selector({
                let action = c.action;
                move || format!("command-{action}")
            })
            .h(t.px(ROW))
            .flex()
            .items_center()
            .gap(t.px(11.))
            .child(
                svg()
                    .path(c.icon)
                    .size(t.px(16.))
                    .flex_none()
                    .text_color(if on { t.accent } else { t.soft }),
            )
            .child(div().flex_1().min_w_0().truncate().child(c.label))
            .child(keycaps(&c.keys, t, on).flex_none())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.confirm(i, cx)),
            );
        div().flex().flex_col().children(title).child(row)
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, top) = (self.theme, self.top);
        let focus = self.focus.clone();
        let entity = cx.entity();
        let input = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
            },
        )
        .size_0();

        // The input line scrolls under its cursor: it stays in view whatever is typed or pasted.
        let (line, layout) = self.query.shown(t);
        let (scroll, seen, at, palette) = (
            self.scroll.clone(),
            self.caret.clone(),
            self.query.cursor(),
            cx.entity_id(),
        );
        let follow = canvas(
            |_, _, _| (),
            move |_, _, _, cx| {
                let Some(caret) = layout.position_for_index(at) else {
                    return;
                };
                let frame = scroll.bounds();
                // Enough to bring the cursor back into the frame; the next frame shows it.
                let slide = if caret.x > frame.right() - t.px(2.) {
                    frame.right() - t.px(2.) - caret.x
                } else if caret.x < frame.left() {
                    frame.left() - caret.x
                } else {
                    t.px(0.)
                };
                seen.set(Some(caret.x));
                // Bounded to what can scroll: at the end, nothing more is requested.
                let mut offset = scroll.offset();
                let to = (offset.x + slide).max(-scroll.max_offset().x).min(t.px(0.));
                if (to - offset.x).abs() > t.px(0.5) {
                    offset.x = to;
                    scroll.set_offset(offset);
                    // During drawing, `Window::refresh` has no effect: request the render afterwards.
                    cx.defer(move |cx| cx.notify(palette));
                }
            },
        )
        .absolute()
        .size_0();

        // The choices scroll past 60 % of the window; a moved selection is brought into view.
        if self.followed != self.selected {
            self.followed = self.selected;
            self.list.scroll_to_item(self.selected);
        }
        let max_h = window.viewport_size().height * 0.6;
        let rows = self.items.iter().enumerate().map(|(i, item)| {
            if let &Item::Command(n) = item {
                // Without typing anything, commands go by group, each under its title.
                let grouped = self.query.text.trim().is_empty();
                let group = self.commands[n].group;
                let same = |prev: Option<&Item>| matches!(prev, Some(&Item::Command(m)) if self.commands[m].group == group);
                let header = grouped && (i == 0 || !same(i.checked_sub(1).and_then(|p| self.items.get(p))));
                return self.command_row(i, n, header, cx);
            }
            let mut hit = None;
            let (label, detail) = match item {
                Item::Note(n) => {
                    let e = &self.entries[*n];
                    // Under `#tag`, the tags; otherwise the folder.
                    let detail = if self.query.text.trim_start().starts_with('#') {
                        e.tags.iter().take(4).map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ")
                    } else {
                        self.folder_of(&e.path)
                    };
                    (e.name.clone(), detail)
                }
                Item::Text(n) => {
                    let e = &self.entries[*n];
                    let word = self.query.text.trim().to_lowercase();
                    let word = word.split_whitespace().next().unwrap_or_default().to_string();
                    // The line under the name, with the word marked (below).
                    hit = rank::snippet_line(&e.body, &e.lower, &word);
                    (e.name.clone(), snippet(&e.body, &e.lower, &word))
                }
                &Item::Place(place) => (place.label().to_string(), place.keys(cx)),
                Item::Create => (
                    format!("{} « {} »", tr("Create", "Créer"), self.query.text.trim()),
                    tr("new note", "nouvelle note").into(),
                ),
                Item::Vault => (vault_label().to_string(), crate::ui::keys::of(cx, &crate::actions::OpenVault)),
                Item::Help => (help_label().to_string(), crate::ui::keys::of(cx, &crate::actions::ToggleHelp)),
                Item::Folder => (folder_label().to_string(), crate::ui::keys::of(cx, &crate::views::nav::NewFolder)),
                Item::Review => (review_label().to_string(), String::new()),
                &Item::Restyle(style) => (list_label(style).to_string(), String::new()),
                &Item::Grid(op) => (op.label().to_string(), crate::ui::keys::of(cx, op.action().as_ref())),
                &Item::Command(n) => (self.commands[n].label.to_string(), self.commands[n].keys.clone()),
                Item::Trash => (trash_label().to_string(), String::new()),
                Item::Backup => (backup_label().to_string(), String::new()),
                Item::Terminal => (terminal_label().to_string(), String::new()),
                Item::Setting(setting) => (setting.label().to_string(), String::new()),
            };
            // Where the detail is a shortcut, not a description.
            let shortcut = matches!(
                item,
                Item::Vault | Item::Help | Item::Folder | Item::Grid(_) | Item::Place(_)
            );
            let note = matches!(item, Item::Note(_));
            let age = match item {
                Item::Note(n) => self.entries[*n].days.map(crate::lang::age),
                _ => None,
            };
            let soft = |d: gpui::Div| d.text_size(t.px(12.)).text_color(t.soft);
            // A full-text match is two lines: the name, then the matching line with the word marked.
            let two = hit.is_some();
            // The places carry the heading "Go to"; the notes after them their own, so the two read apart.
            let after_place = i > 0 && matches!(self.items.get(i - 1), Some(Item::Place(_)));
            let heading = match item {
                Item::Place(_) if i == 0 => Some(tr("Go to", "Aller à")),
                Item::Note(_) | Item::Text(_) if after_place => Some(if self.query.text.trim().is_empty() {
                    tr("Recent notes", "Notes récentes")
                } else {
                    tr("Notes", "Notes")
                }),
                _ => None,
            };
            let heading = heading.map(|title| {
                div()
                    .debug_selector(move || format!("palette-heading-{i}"))
                    .px(t.px(10.))
                    .pt(t.px(if i == 0 { 2. } else { 8. }))
                    .pb(t.px(4.))
                    .text_size(t.px(11.5))
                    .text_color(t.soft)
                    .child(title)
            });
            let row = list_row(i == self.selected, t)
                .debug_selector(move || format!("palette-item-{i}"))
                .h(t.px(if two { 48. } else { ROW }))
                .flex()
                .when(two, |d| d.flex_col().justify_center().items_start())
                .when(!two, |d| d.items_center().justify_between())
                .gap_3()
                // A note: its name, its folder after it, and on the right how long ago it was written. With a
                // text excerpt, the name keeps its place and the excerpt is shortened.
                .when(two, |d| {
                    let (line, range) = hit.take().unwrap_or((String::new(), 0..0));
                    // The matching word is marked with the accent at 22 %, the rest of the line is soft.
                    let before = line.get(..range.start).unwrap_or_default().to_string();
                    let rest = line.get(range.start..).unwrap_or_default();
                    let word = rest.get(..range.len()).unwrap_or(rest).to_string();
                    let after = rest.get(word.len()..).unwrap_or_default().to_string();
                    d.child(div().max_w_full().truncate().child(label.clone())).child(
                        div()
                            .flex()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(t.px(12.))
                            .text_color(t.soft)
                            .child(div().flex_none().child(before))
                            .child(
                                div()
                                    .flex_none()
                                    .bg(t.accent.opacity(0.22))
                                    .text_color(t.text)
                                    .child(word),
                            )
                            .child(div().flex_none().child(after)),
                    )
                })
                .when(!two && note, |d| {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(t.px(10.))
                            .child(div().min_w_0().truncate().child(label.clone()))
                            .child(soft(div()).debug_selector(move || format!("palette-folder-{i}")).truncate().flex_none().max_w(gpui::relative(0.4)).child(detail.clone())),
                    )
                })
                .when(!note && !two, |d| {
                    d.child(
                        div()
                            .truncate()
                            .when(matches!(item, Item::Text(_)), |d| d.flex_none().max_w(t.px(220.)))
                            .child(label),
                    )
                    .child(if shortcut {
                        keycaps(&detail, t, i == self.selected).debug_selector(move || format!("palette-detail-{i}")).flex_none()
                    } else {
                        div()
                            .truncate()
                            .when(!matches!(item, Item::Text(_)), |d| d.flex_none())
                            .text_color(if i == self.selected { t.text } else { t.soft })
                            .text_size(t.px(12.))
                            .child(detail)
                    })
                })
                .children(age.map(|age| soft(div()).debug_selector(move || format!("palette-age-{i}")).flex_none().w(t.px(56.)).text_right().child(age)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.confirm(i, cx)),
                );
            div().flex().flex_col().children(heading).child(row)
        });

        // The keys of the main palette, under the list; an input field and an empty list have none to show.
        let footer = (self.prompt.is_none() && !self.items.is_empty()).then(|| {
            let hint = |keys: String, what: &'static str| {
                div()
                    .flex()
                    .items_center()
                    .gap(t.px(6.))
                    .child(keycaps(&keys, t, false))
                    .child(what)
            };
            // The return key is written as ↵: `↵ open · Ctrl ↵ other pane · > commands`.
            let key = |action: &dyn gpui::Action| {
                let keys = crate::ui::keys::of(cx, action);
                keys.replace("Enter", "↵").replace('+', " ")
            };
            let hints = if self.commands_only {
                vec![hint(key(&Confirm), tr("run", "lancer"))]
            } else {
                vec![
                    hint(key(&Confirm), tr("open", "ouvrir")),
                    hint(
                        key(&ConfirmAside),
                        tr("in the other pane", "dans l'autre volet"),
                    ),
                    hint(">".into(), tr("commands", "commandes")),
                ]
            };
            div()
                .debug_selector(|| "palette-footer".into())
                .mt(t.px(6.))
                .px(t.px(18.))
                .py(t.px(10.))
                .border_t_1()
                .border_color(t.code_bg)
                .flex()
                .flex_wrap()
                .gap_x(t.px(16.))
                .gap_y(t.px(4.))
                .text_size(t.px(12.))
                .text_color(t.soft)
                .children(hints)
        });

        let root = div()
            .absolute()
            .inset_0()
            .occlude()
            // The keys of an input line serve the question being typed.
            .key_context("Palette Line")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(1, cx)))
            .on_action(
                cx.listener(|this, _: &Prev, _, cx| this.step(this.items.len().max(1) - 1, cx)),
            )
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(this.selected, cx)))
            .on_action(cx.listener(|this, _: &ConfirmAside, _, cx| {
                this.aside = true;
                this.confirm(this.selected, cx)
            }))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(PaletteEvent::Dismiss)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(PaletteEvent::Dismiss)),
            );
        line::keys(
            root,
            cx,
            |this| Some(&mut this.query),
            |this, cx| {
                this.refresh();
                this.preview(cx);
            },
        )
        .flex()
        .justify_center()
        .items_start()
        .child(
            popover(t)
                .debug_selector(|| "palette-panel".into())
                .mt(self.top)
                .w(t.px(560.))
                .max_w_full()
                .pb(t.px(if footer.is_some() { 0. } else { 6. }))
                .text_size(t.px(14.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .h(t.px(52.))
                        .px(t.px(18.))
                        .mb(t.px(6.))
                        .border_b_1()
                        .border_color(t.code_bg)
                        .flex()
                        .items_center()
                        .text_size(t.px(15.))
                        // Neither the prompt nor a long pasted address overflows the frame.
                        .overflow_hidden()
                        .child(input)
                        // The magnifier in every mode, as v2 has it.
                        .child(
                            svg()
                                .path("search.svg")
                                .size(t.px(16.))
                                .flex_none()
                                .mr(t.px(10.))
                                .text_color(t.soft),
                        )
                        // The cursor first, the prompt after it: one writes in its place.
                        .child(
                            div()
                                .id("palette-line")
                                .min_w_0()
                                .overflow_x_scroll()
                                .track_scroll(&self.scroll)
                                .flex()
                                .child(line.flex_none().pr(t.px(2.)).whitespace_nowrap())
                                .child(follow),
                        )
                        .when(self.query.text.is_empty(), |d| {
                            d.child(div().min_w_0().truncate().text_color(t.soft).child(
                                self.prompt.clone().unwrap_or_else(|| {
                                    match self.commands_only {
                                        true => tr("Search a command…", "Rechercher une commande…")
                                            .into(),
                                        false => tr(
                                            "Search or create a note, #tag…",
                                            "Chercher ou créer une note, #tag…",
                                        )
                                        .into(),
                                    }
                                }),
                            ))
                        })
                        .when(!self.query.text.is_empty(), |d| {
                            d.children(self.prompt.clone().map(|label| {
                                div()
                                    .ml_auto()
                                    .pl_3()
                                    .flex_none()
                                    .max_w(gpui::relative(0.45))
                                    .truncate()
                                    .text_size(t.px(12.))
                                    .text_color(t.soft)
                                    .child(label)
                            }))
                        })
                        // What the commands target first: the note, a table, a diagram.
                        .when(self.commands_only && !self.context.is_empty(), |d| {
                            d.child(div().flex_1()).child(
                                div()
                                    .debug_selector(|| "palette-context".into())
                                    .flex_none()
                                    .px(t.px(7.))
                                    .py(t.px(1.))
                                    .rounded(t.small())
                                    .bg(t.code_bg)
                                    .text_size(t.px(11.5))
                                    .text_color(t.soft)
                                    .child(self.context),
                            )
                        }),
                )
                .child(
                    scroll_area("palette-rows", &self.list, t, max_h, rows)
                        .debug_selector(|| "palette-rows".into()),
                )
                .children(footer)
                .children(self.nothing_to_show().map(|said| {
                    div()
                        .debug_selector(|| "palette-empty".into())
                        .px_4()
                        .py_3()
                        .text_center()
                        .text_size(t.px(13.))
                        .text_color(t.soft)
                        .child(said)
                }))
                // The panel slides into place when opening.
                .with_animation(
                    "palette-in",
                    Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
                    move |panel, delta| panel.opacity(delta).mt(top - t.px(8.) * (1. - delta)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Place, command, offered};

    #[test]
    fn a_place_is_found_by_the_start_of_its_name() {
        assert!(Place::ALL.iter().all(|p| p.matches("")));
        assert!(Place::Home.matches("ho"));
        assert!(Place::Daily.matches("today"));
        assert!(Place::Daily.matches("Daily"));
        assert!(Place::Tasks.matches("task"));
        // A word inside the name does not bring a place up over a note of that name.
        assert!(!Place::Daily.matches("note"));
        assert!(!Place::Settings.matches("ting"));
    }

    #[test]
    fn finds_commands_by_words() {
        assert!(command("folder", "New folder"));
        assert!(command("new fol", "New folder"));
        assert!(command("theme", "Thème…"));
        assert!(command("", "Change vault…"));
        // No more subsequence: scattered letters do not bring up an unrelated command.
        assert!(!command("plan", "Annuler le remplacement dans le coffre"));
        assert!(!command("nvf", "New folder"));
    }

    #[test]
    fn a_command_is_also_found_by_its_aliases() {
        assert!(offered(
            "history",
            "app::ShowVersions",
            "Versions of the note"
        ));
        assert!(offered(
            "versions",
            "app::ShowVersions",
            "Versions of the note"
        ));
        assert!(!offered("history", "nav::ShowScratch", "Scratch notes"));
    }
}

/// A place of the app the palette goes to (v6.2): listed first, under the heading "Go to".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    Daily,
    Tasks,
    Settings,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Home, Place::Daily, Place::Tasks, Place::Settings];

    /// Its name in the list.
    pub fn label(self) -> &'static str {
        match self {
            Place::Home => tr("Home", "Accueil"),
            Place::Daily => tr("Daily note", "Note du jour"),
            Place::Tasks => tr("Tasks", "Tâches"),
            Place::Settings => tr("Settings", "Réglages"),
        }
    }

    /// Whether the query names it: the start of its name, or of another word for it ("today" for the
    /// daily note). A word inside the name does not count, so "note" still picks a note called Note first.
    pub fn matches(self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        // Its name in the language shown, and the English words for it, which work in both languages.
        let other: &[&str] = match self {
            Place::Home => &["home"],
            Place::Daily => &["daily note", "today", "aujourd'hui"],
            Place::Tasks => &["tasks"],
            Place::Settings => &["settings", "preferences"],
        };
        self.label().to_lowercase().starts_with(&q) || other.iter().any(|name| name.starts_with(&q))
    }

    /// Its shortcut, where it has one.
    fn keys(self, cx: &App) -> String {
        match self {
            Place::Home => crate::ui::keys::of(cx, &crate::actions::ShowHome),
            Place::Daily => String::new(),
            Place::Tasks => crate::ui::keys::of(cx, &crate::actions::ShowTasks),
            Place::Settings => crate::ui::keys::of(cx, &crate::actions::OpenSettings),
        }
    }
}
