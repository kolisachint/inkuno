//! Navigation: the left sidebar (vault tree, recent notes, outline or tags) and the right one, which
//! share the window with the note (`app-ui.md` §20).

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    path::{Path, PathBuf},
};

use gpui::{
    Context, Entity, FocusHandle, Pixels, Point, UniformListScrollHandle, Window, actions, div,
    prelude::*, px,
};

use crate::{
    lang::tr, logic::markdown::Link, logic::note::Note, platform::vault, ui::theme::Theme,
    views::editor, views::field::Field,
};

actions!(
    nav,
    [
        ShowTree,
        ShowRecent,
        ShowScratch,
        ToggleFull,
        Prev,
        Next,
        Fold,
        Unfold,
        Open,
        Close,
        NewFolder,
        Rename,
        Duplicate,
        Trash
    ]
);
// The entries of a row's menu that have no other way, for the open file, from the palette.
actions!(
    nav,
    [
        OpenAside,
        SetIcon,
        ShowFolder,
        CopyLink,
        CopyPath,
        CopyRelative,
        Reveal,
        MoveTo,
        RenameNote
    ]
);

/// Height of a row, at the interface's scale 1 (`Theme::px`).
pub const ROW: f32 = 28.;
/// Indent of a tree row per level of depth, at scale 1: tight, so deep vaults keep room.
pub const INDENT: f32 = 12.;
pub const LIST_W: Pixels = px(260.);
/// The right panel's width when none was dragged: one panel, the same width for every view.
pub const PANEL_W: Pixels = px(280.);
/// Width the panel always leaves to the note.
pub const NOTE_MIN: Pixels = px(200.);
/// The hairline between two panes or docks (owner decision 2026-11-14, app-ui.md §10 item 4): 1 px
/// of layout. Its handle is `DIVIDER_HIT` wide on each side, drawn over the neighbours.
pub const DIVIDER: Pixels = px(1.);
/// Half the width of the handle that drags a divider, laid over the panes on either side of it.
pub const DIVIDER_HIT: Pixels = px(4.);

// Old `layout` files naming a removed view fall back to the tree (`named` returns `None`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Mode {
    #[default]
    Tree,
    Recent,
    /// The vault search: the matches of a search, note by note.
    Search,
    /// Outline: the headings of the open note, a view of the right panel.
    Outline,
    /// Scratch notes: the ones not filed in the vault yet, newest first.
    Scratch,
    /// Review: the comments and pending changes of the note as one feed, a view of the right panel
    /// (`shell/review.rs`). A layout file that names it `comments` still reads it.
    Review,
    /// Versions: the saved versions of the note of the active tab, newest first; Enter compares one
    /// with the note as it is now (`shell/versions.rs`). A view of the right panel.
    Versions,
    /// The assistant: a view of the right panel.
    Assistant,
}

/// The views of the right panel, in the order of its switcher. The panel shows one at a time.
pub const VIEWS: [Mode; 4] = [Mode::Outline, Mode::Review, Mode::Versions, Mode::Assistant];

impl Mode {
    pub const ALL: [Mode; 8] = [
        Mode::Tree,
        Mode::Recent,
        Mode::Search,
        Mode::Outline,
        Mode::Scratch,
        Mode::Review,
        Mode::Versions,
        Mode::Assistant,
    ];

    /// As written in the `layout` file.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Tree => "tree",
            Mode::Recent => "recent",
            Mode::Search => "search",
            Mode::Outline => "outline",
            Mode::Scratch => "scratch",
            Mode::Review => "review",
            Mode::Versions => "versions",
            Mode::Assistant => "assistant",
        }
    }

    pub fn named(name: &str) -> Option<Mode> {
        // The view was called Comments before Review took its slot: an old layout file still reads it.
        let name = match name {
            "comments" => "review",
            other => other,
        };
        Mode::ALL.into_iter().find(|m| m.name() == name)
    }

    /// Tools the left sidebar never shows: their views live in the right dock. (P3 moves versions
    /// right; until then the palette and the keys reach them there.)
    pub fn left_banned(self) -> bool {
        matches!(
            self,
            Mode::Outline | Mode::Review | Mode::Versions | Mode::Assistant
        )
    }
}

/// Where a tool's list stands. The active tool's view lives in `Nav` itself, where every gesture
/// of the panel finds it; the others wait in `Nav::parked` (`Nav::activate`).
#[derive(Default)]
pub struct View {
    pub mode: Mode,
    pub rows: Vec<Row>,
    pub rows_from: u64,
    pub scroll: UniformListScrollHandle,
    pub reveal: bool,
}

/// Place of the left panel: hidden (the note takes its room), next to the note, or alone on the window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
    Hidden,
    Split,
    Full,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    /// Folder, expanded or not; `None` for a note.
    pub dir: Option<bool>,
}

/// A visible row of the outline dock: level (1 to 6), label, byte of its line, whether it
/// parents deeper headings, whether it is folded.
#[derive(Clone, Debug)]
pub struct OutlineRow {
    pub level: u8,
    pub label: String,
    pub at: usize,
    pub kids: bool,
    pub shut: bool,
}

/// Visible rows of the outline: `heads` (level, label, byte) with the subtrees folded in
/// `collapsed` (bytes) left out. Second: the row of the cursor's section, the last heading at
/// or before `pos`.
pub fn outline_visible(
    heads: &[(u8, String, usize)],
    pos: usize,
    collapsed: &HashSet<usize>,
) -> (Vec<OutlineRow>, Option<usize>) {
    let kids: Vec<bool> = heads
        .iter()
        .enumerate()
        .map(|(i, (level, _, _))| heads.get(i + 1).is_some_and(|(next, _, _)| *next > *level))
        .collect();
    let mut hidden: Vec<u8> = Vec::new();
    let mut rows = Vec::new();
    for (i, (level, label, at)) in heads.iter().enumerate() {
        let (level, at) = (*level, *at);
        hidden.retain(|&l| l < level);
        if !hidden.is_empty() {
            continue;
        }
        let shut = collapsed.contains(&at);
        rows.push(OutlineRow {
            level,
            label: label.to_string(),
            at,
            kids: kids[i],
            shut,
        });
        if shut && kids[i] {
            hidden.push(level);
        }
    }
    let active = rows.iter().rposition(|row| row.at <= pos);
    (rows, active)
}

/// Narrowest detail (a note's folder) worth showing; under it, it is hidden.
pub const DETAIL_MIN: f32 = 40.;

/// How a row shares `room` between its name and its detail (the folder of a recent note), `gap` between
/// them: the name keeps its whole width and the detail gives way first, cut with an ellipsis, then hidden
/// under `DETAIL_MIN`; only then does the name get cut. Returns the two widths, the detail's `0` if hidden.
pub fn share(room: f32, name: f32, detail: f32, gap: f32, min: f32) -> (f32, f32) {
    let room = room.max(0.);
    if detail <= 0. {
        return (name.min(room), 0.);
    }
    let left = room - name - gap;
    match left {
        l if l >= detail => (name, detail),
        l if l >= min => (name, l),
        _ => (name.min(room), 0.),
    }
}

/// `text` cut to fit `room`, ending with an ellipsis when it had to be (`width` measures a text); empty if
/// not even the ellipsis fits. gpui's own `truncate` leaves a hard cut when a flex row shrinks a text.
pub fn ellipsize(text: &str, room: f32, width: impl Fn(&str) -> f32) -> String {
    if width(text) <= room {
        return text.to_string();
    }
    let mut ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    ends.push(text.len());
    // The longest prefix that fits with the ellipsis (width grows with the prefix: bisection).
    let (mut low, mut high) = (0, ends.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        match width(&format!("{}…", &text[..ends[mid]])) <= room {
            true => low = mid,
            false => high = mid - 1,
        }
    }
    let cut = text[..ends[low]].trim_end();
    match width("…") <= room {
        true => format!("{cut}…"),
        false => String::new(),
    }
}

/// A file's name cut into the name and its extension (`contacts` + `.csv`, the dot with the extension); only
/// the last dot counts, and a leading or trailing dot is not an extension.
pub fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => name.split_at(dot),
        _ => (name, ""),
    }
}

impl Row {
    /// The name as shown and its extension: a note (its name has no `.md`) and a folder are never split.
    pub fn split(&self) -> (&str, &str) {
        match self.dir.is_some() || self.path.extension().is_some_and(|e| e == "md") {
            true => (&self.name, ""),
            false => split_ext(&self.name),
        }
    }

    /// The icon that says what the row is: a folder (shut or open), a note, a table, a diagram, a picture,
    /// any other file.
    pub fn icon(&self) -> &'static str {
        let ext = self
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match (self.dir, ext.as_str()) {
            (Some(true), _) => "folder-open.svg",
            (Some(false), _) => "folder.svg",
            (_, "md") => "note.svg",
            (_, "csv" | "tsv") => "table.svg",
            (_, "svg") => "diagram.svg",
            _ if vault::is_image(&self.path) => "image.svg",
            _ => "file.svg",
        }
    }
}

/// Context menu: where it opens and the targeted row (`None`: the vault itself).
#[derive(Default)]
pub struct Menu {
    pub at: Point<Pixels>,
    pub target: Option<PathBuf>,
    /// Right click in the note and not in the tree: the targeted link, if there is one.
    pub text: Option<Option<Link>>,
    /// This right click in the note targets a comment.
    pub commented: bool,
    /// This right click in the note is inside a pending change (its gestures are offered).
    pub change: bool,
    /// Opened by a block's handle: the block's gestures.
    pub block: bool,
    /// Right click on a tab: what to close.
    pub tab: Option<usize>,
    /// The entry the arrow keys are on.
    pub chosen: Option<usize>,
    /// What had the focus before it opened, to give it back.
    pub back: Option<FocusHandle>,
}

#[derive(Clone, Copy)]
pub enum Do {
    Open,
    OpenAside,
    NewNote,
    NewFolder,
    Rename,
    /// Into a folder chosen in a list: what dragging does, from the keys.
    MoveTo,
    Duplicate,
    Trash,
    /// A scratch note of the panel: filed in the vault, under its title.
    KeepInVault,
    /// A scratch note of the panel: its file deleted, as Discard does.
    DeleteScratch,
    /// A version of the panel: compared with the note as it is now, in a tab of its own.
    CompareVersion,
    /// A version of the panel: its text copied to the clipboard.
    CopyVersion,
    /// A version of the panel: its text proposed as the note's new text, as pending changes.
    RestoreVersion,
    CopyLink,
    CopyPath,
    CopyRelative,
    Reveal,
    /// Opens the icon grid for the targeted row.
    Icon,
    /// Shows the targeted folder as a list page.
    List,
    // Note menu.
    Cut,
    Copy,
    Paste,
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
    Code,
    Link,
    Comment,
    /// The pending change under the pointer: accepted, rejected, or commented.
    AcceptChange,
    RejectChange,
    CommentChange,
    /// The selection goes to the Assistant to be improved (its proposal comes back as changes).
    Improve,
    /// The chosen lines as a bulleted, numbered or task list, or as text.
    Bullets,
    Numbered,
    Tasks,
    Plain,
    /// A gesture on the cursor's table.
    Table(editor::TableOp),
    /// A gesture on the handle's block.
    Block(editor::BlockOp),
    OpenLink,
    CopyAddress,
    // Tab menu.
    CloseTab,
    CloseOtherTabs,
    CloseTabsInPane,
}

impl Do {
    /// The icon of this menu entry (16 px), if it has one.
    pub fn icon(self) -> Option<&'static str> {
        Some(match self {
            Do::Open => "note.svg",
            Do::OpenAside => "external.svg",
            Do::NewNote => "plus.svg",
            Do::NewFolder => "folder.svg",
            Do::Rename => "pencil.svg",
            Do::MoveTo => "move.svg",
            Do::Duplicate => "duplicate.svg",
            Do::Trash | Do::DeleteScratch => "trash.svg",
            Do::CopyPath | Do::CopyRelative | Do::Copy => "copy.svg",
            Do::Reveal => "folder-open.svg",
            Do::CopyLink | Do::Link => "backlink.svg",
            Do::List => "list-bullet.svg",
            Do::Cut => "c-cut.svg",
            Do::Paste => "c-paste.svg",
            Do::Bold => "c-bold.svg",
            Do::Italic => "c-italic.svg",
            Do::Underline => "c-underline.svg",
            Do::Strike => "c-strike.svg",
            Do::Highlight => "c-highlight.svg",
            Do::Code => "code.svg",
            Do::Comment => "comment.svg",
            Do::Bullets => "list-bullet.svg",
            Do::Numbered => "list-number.svg",
            Do::Tasks => "list-task.svg",
            Do::Plain => "c-text.svg",
            Do::CloseTab | Do::CloseOtherTabs | Do::CloseTabsInPane => "close.svg",
            _ => return None,
        })
    }

    /// The shortcut that does the same as this menu entry, as currently in force;
    /// nothing when the action has none.
    pub fn keys(self, cx: &gpui::App) -> String {
        use crate::{ui::keys::of, views::editor};
        match self {
            Do::Open => of(cx, &Open),
            Do::NewNote => of(cx, &crate::actions::NewNote),
            Do::NewFolder => of(cx, &NewFolder),
            Do::Rename => of(cx, &Rename),
            Do::Duplicate => of(cx, &Duplicate),
            Do::Trash => of(cx, &Trash),
            Do::KeepInVault => of(cx, &crate::actions::KeepInVault),
            Do::DeleteScratch => of(cx, &Trash),
            Do::CloseTab => of(cx, &crate::actions::ClosePane),
            Do::CloseOtherTabs => of(cx, &crate::actions::CloseOtherTabs),
            Do::CloseTabsInPane => of(cx, &crate::actions::CloseTabsInPane),
            Do::Cut => of(cx, &editor::Cut),
            Do::Copy => of(cx, &editor::Copy),
            Do::Paste => of(cx, &editor::Paste),
            Do::Bold => of(cx, &editor::Bold),
            Do::Italic => of(cx, &editor::Italic),
            Do::Underline => of(cx, &editor::Underline),
            Do::Strike => of(cx, &editor::Strike),
            Do::Highlight => of(cx, &editor::Highlight),
            Do::Code => of(cx, &editor::InlineCode),
            Do::Link => of(cx, &editor::InsertLink),
            Do::Comment => of(cx, &editor::Comment),
            Do::AcceptChange => of(cx, &editor::AcceptChange),
            Do::RejectChange => of(cx, &editor::RejectChange),
            Do::CommentChange => of(cx, &editor::CommentChange),
            Do::Bullets => of(cx, &editor::ListBullet),
            Do::Numbered => of(cx, &editor::ListOrdered),
            Do::Tasks => of(cx, &editor::ListTask),
            Do::Plain => of(cx, &editor::ListText),
            Do::Table(op) => of(cx, op.action().as_ref()),
            Do::Block(op) => of(cx, op.action().as_ref()),
            // Not a binding, but the gesture that does the same.
            Do::OpenLink => format!("{}+{}", crate::ui::keys::MOD, tr("click", "clic")),
            _ => String::new(),
        }
    }
}

/// Tree row being dragged and dropped; drawn under the pointer.
#[derive(Clone)]
pub struct Dragged {
    /// The grabbed row, or the whole multiple selection if it is part of it.
    pub paths: Vec<PathBuf>,
    pub name: String,
    pub theme: Theme,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .px_2()
            .py_1()
            .rounded(t.small())
            .bg(t.panel)
            .border_1()
            .border_color(t.border)
            .text_size(px(13.))
            .text_color(t.text)
            .child(self.name.clone())
    }
}

pub struct Nav {
    pub focus: FocusHandle,
    pub mode: Mode,
    pub panel: Panel,
    pub list_w: Pixels,
    pub dragging: bool,
    /// Selected row (note or folder).
    pub sel: Option<PathBuf>,
    /// Multiple selection (Ctrl+click, Shift+click); empty as long as a single row
    /// is chosen. `sel` is then the row Shift+click extends from.
    pub marked: HashSet<PathBuf>,
    /// The displayed document the selection last followed: when another one shows (tab, pane,
    /// picture, table…), the selection moves to it, and is free again until the next change.
    pub followed: Option<PathBuf>,
    /// Where the selected row was drawn: the menu opened from the keys opens under it.
    pub sel_at: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<Pixels>>>>,
    /// Expanded folders.
    pub open: HashSet<PathBuf>,
    /// Rows of the last frame, and the fingerprint of what they are drawn from.
    pub rows: Vec<Row>,
    pub rows_from: u64,
    pub scroll: UniformListScrollHandle,
    /// Bring the selection on screen at the next frame.
    pub reveal: bool,
    /// The folder unfolded last, when, and which unfolding it was: its rows fade in for `FADE`.
    pub unfolded: Option<(PathBuf, std::time::Instant, u32)>,
    /// The system draws the title bar (macOS, Windows): the sidebar's band does not have to serve as a
    /// handle to move the window.
    pub native_bar: bool,
    /// The traffic lights float over the note's top left now: where the system draws the bar and
    /// it is shown. macOS hides them with `app::ToggleTitleBar` and in focus mode; elsewhere as `native_bar`.
    pub lights: bool,
    /// The title bar the app draws (Linux) is shown: `false` hides it (`app::ToggleTitleBar`),
    /// saved in the layout file as `titlebar=hidden`. Without effect where the system draws it.
    pub title_bar: bool,
    // Left edge and width of the window content, at the last frame.
    pub left: Pixels,
    pub total: Pixels,
    /// The views of the tools other than the active one (`mode`).
    pub parked: HashMap<Mode, View>,
    /// The tools shown in the left dock, top to bottom (one, as the panel always was, unless more
    /// are stacked).
    pub left_shown: Vec<Mode>,
    /// The tools that live in the right dock (none at first), those shown there top to bottom,
    /// and its width.
    pub right: Vec<Mode>,
    pub right_shown: Vec<Mode>,
    /// The view the right panel shows, or showed last (kept while the panel is closed).
    pub right_view: Mode,
    pub right_w: Pixels,
    pub right_dragging: bool,
    /// Tools stacked in a dock and folded down to their header.
    pub folded: HashSet<Mode>,
    /// Byte offsets of the outline headings folded in the right dock (in-memory only: the layout
    /// file keeps no per-heading state).
    pub outline_collapsed: HashSet<usize>,
}

/// What the `layout` file says, read apart from any window (`Nav::new` restores the panel from it).
#[derive(Debug, PartialEq)]
pub struct Layout {
    pub mode: Mode,
    pub left_shown: Vec<Mode>,
    pub right: Vec<Mode>,
    pub right_shown: Vec<Mode>,
    pub right_view: Mode,
    pub folded: HashSet<Mode>,
    pub right_w: Pixels,
    pub panel: Panel,
    pub list_w: Pixels,
    pub title_bar: bool,
}

/// Reads a `layout` file. The right panel always holds the four views (`VIEWS`); a file that names
/// one of them on the left, or the old right dock, gets them back on the right. The panel shows one
/// view: `show=` names it (the panel is open), `view=` the one it last showed (the panel is closed).
pub fn read_layout(saved: &str) -> Layout {
    let mut words = saved.split_whitespace();
    let first = words.next().and_then(Mode::named);
    let mode = first.filter(|m| !m.left_banned()).unwrap_or_default();
    // Then, in any order, what an older file does not have: the right dock.
    let (positional, keyed): (Vec<&str>, Vec<&str>) = words.partition(|w| !w.contains('='));
    let key = |name: &str| {
        keyed
            .iter()
            .find_map(|w| w.strip_prefix(name)?.strip_prefix('='))
    };
    let list = |name: &str| {
        let mut tools: Vec<Mode> = Vec::new();
        for tool in key(name)
            .unwrap_or_default()
            .split(',')
            .filter_map(Mode::named)
        {
            if !tools.contains(&tool) {
                tools.push(tool);
            }
        }
        tools
    };
    // A tool on both sides stays on the left, where it always was. The views the left sidebar never
    // shows (`Mode::left_banned`) live in the right panel.
    let named = list("left");
    let mut left_shown: Vec<Mode> = named.into_iter().filter(|m| !m.left_banned()).collect();
    if !left_shown.contains(&mode) {
        left_shown.insert(0, mode);
    }
    let mut right_shown: Vec<Mode> = list("show")
        .into_iter()
        .filter(|m| VIEWS.contains(m))
        .take(1)
        .collect();
    // A view named as the first word (an older file, when it was a left tool) moves to the right and shows.
    if let Some(m) = first.filter(|m| VIEWS.contains(m))
        && right_shown.is_empty()
    {
        right_shown.push(m);
    }
    let right_view = right_shown
        .first()
        .copied()
        .or_else(|| list("view").into_iter().find(|m| VIEWS.contains(m)))
        .unwrap_or(Mode::Outline);
    let folded = list("fold").into_iter().collect();
    let mut words = positional.into_iter();
    Layout {
        mode,
        left_shown,
        right: VIEWS.to_vec(),
        right_shown,
        right_view,
        folded,
        right_w: key("width")
            .and_then(|w| w.parse().ok())
            .map_or(PANEL_W, px),
        panel: match words.next() {
            Some("split") => Panel::Split,
            Some("full") => Panel::Full,
            // `hidden`, and `rail` from before the unified sidebar (or anything else): the panel is hidden.
            _ => Panel::Hidden,
        },
        list_w: {
            let list = words.next().and_then(|w| w.parse().ok()).map_or(LIST_W, px);
            // A leftover width of the cut graph view, if an old file names one: skipped.
            let _ = words.next();
            list
        },
        title_bar: key("titlebar") != Some("hidden"),
    }
}

impl Nav {
    /// Restores the panel as it was when the app closed.
    pub fn new(focus: FocusHandle) -> Self {
        let saved = read_layout(&vault::load_layout());
        Self {
            focus,
            mode: saved.mode,
            parked: HashMap::new(),
            left_shown: saved.left_shown,
            right_w: saved.right_w,
            right: saved.right,
            right_shown: saved.right_shown,
            right_view: saved.right_view,
            right_dragging: false,
            folded: saved.folded,
            outline_collapsed: HashSet::new(),
            panel: saved.panel,
            list_w: saved.list_w,
            dragging: false,
            sel: None,
            followed: None,
            marked: HashSet::new(),
            sel_at: Default::default(),
            open: HashSet::new(),
            rows: Vec::new(),
            rows_from: 0,
            scroll: UniformListScrollHandle::new(),
            reveal: false,
            unfolded: None,
            native_bar: false,
            lights: false,
            title_bar: saved.title_bar,
            left: px(0.),
            total: px(0.),
        }
    }

    pub fn save(&self) {
        let panel = match self.panel {
            Panel::Hidden => "hidden",
            Panel::Split => "split",
            Panel::Full => "full",
        };
        let list = f32::from(self.list_w);
        let names = |tools: &mut dyn Iterator<Item = &Mode>| {
            tools.map(|m| m.name()).collect::<Vec<_>>().join(",")
        };
        let mut line = format!("{} {panel} {list}", self.left_mode().name());
        if self.left_shown.len() > 1 {
            line += &format!(" left={}", names(&mut self.left_shown.iter()));
        }
        // The right panel: its width when dragged, the view it shows (`show=`, open) or last showed (`view=`).
        if self.right_w != PANEL_W {
            line += &format!(" width={}", f32::from(self.right_w));
        }
        if self.right_view != Mode::Outline {
            line += &format!(" view={}", self.right_view.name());
        }
        if !self.right_shown.is_empty() {
            line += &format!(" show={}", self.right_view.name());
        }
        if !self.folded.is_empty() {
            let mut folded: Vec<&Mode> = self.folded.iter().collect();
            folded.sort_by_key(|m| m.name());
            line += &format!(" fold={}", names(&mut folded.into_iter()));
        }
        // The default (shown) is written as nothing, so older files and fresh vaults stay as they were.
        if !self.title_bar {
            line += " titlebar=hidden";
        }
        vault::save_layout(&format!("{line}\n"));
    }

    /// The tool's view comes into `Nav`, the active one's goes to wait.
    pub fn activate(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        let mut view = self.parked.remove(&mode).unwrap_or_else(|| View {
            mode,
            ..View::default()
        });
        std::mem::swap(&mut self.mode, &mut view.mode);
        std::mem::swap(&mut self.rows, &mut view.rows);
        std::mem::swap(&mut self.rows_from, &mut view.rows_from);
        std::mem::swap(&mut self.scroll, &mut view.scroll);
        std::mem::swap(&mut self.reveal, &mut view.reveal);
        self.parked.insert(view.mode, view);
    }

    /// The tool alone in the left dock, its view in `Nav` (tests set the panel this way).
    #[cfg(test)]
    pub fn show_alone(&mut self, mode: Mode) {
        self.activate(mode);
        self.left_shown = vec![mode];
    }

    /// The first tool of the left dock: the panel's mode, as older files say it.
    pub fn left_mode(&self) -> Mode {
        self.left_shown.first().copied().unwrap_or(self.mode)
    }

    /// Selects the note and expands the folders leading to it.
    pub fn reveal(&mut self, path: &Path) {
        self.sel = Some(path.to_path_buf());
        self.open
            .extend(path.ancestors().skip(1).map(Path::to_path_buf));
        self.reveal = true;
    }

    /// Folder where to create a note from the tree: the selection's.
    pub fn target_dir(&self) -> Option<PathBuf> {
        if self.panel == Panel::Hidden || self.mode != Mode::Tree {
            return None;
        }
        folder_of(self.sel.as_ref()?)
    }
}

/// The folder a new file goes in when `sel` is selected in the tree: itself if it is a folder, otherwise the
/// folder it is in (a note, a picture, a diagram, a table: none of them can hold a file).
impl Nav {
    /// Opens a folder of the tree and remembers it, so that its rows fade in.
    pub fn unfold(&mut self, dir: PathBuf) {
        let seq = self.unfolded.as_ref().map_or(0, |u| u.2.wrapping_add(1));
        self.unfolded = Some((dir.clone(), std::time::Instant::now(), seq));
        self.open.insert(dir);
    }

    /// Whether the row at `path` came with the last unfolding and is still fading in: the id of its fade.
    pub fn fading(&self, path: &Path) -> Option<u32> {
        let (dir, at, seq) = self.unfolded.as_ref()?;
        (at.elapsed() < crate::ui::widgets::FADE && path.starts_with(dir) && path != dir)
            .then_some(*seq)
    }
}

pub fn folder_of(sel: &Path) -> Option<PathBuf> {
    if sel.is_dir() {
        Some(sel.to_path_buf())
    } else {
        sel.parent().map(Path::to_path_buf)
    }
}

/// Visible rows of the tree: folders first, then notes, in alphabetical
/// order; the content of collapsed folders is left out. `dirs` brings the
/// folders without notes.
pub fn tree_rows(
    root: &Path,
    notes: &[Note],
    dirs: &[PathBuf],
    images: &[PathBuf],
    open: &HashSet<PathBuf>,
) -> Vec<Row> {
    let mut all: HashSet<&Path> = dirs.iter().map(PathBuf::as_path).collect();
    // Per folder: its notes then its pictures, each with the shown name.
    let mut files: HashMap<&Path, Vec<(&Path, String)>> = HashMap::new();
    let named = notes.iter().map(|n| (n.path.as_path(), n.name.clone()));
    let pictures = images.iter().map(|p| (p.as_path(), vault::image_name(p)));
    for (path, name) in named.chain(pictures) {
        let parents = path
            .ancestors()
            .skip(1)
            .take_while(|a| *a != root && a.starts_with(root));
        all.extend(parents);
        files
            .entry(path.parent().unwrap_or(root))
            .or_default()
            .push((path, name));
    }
    let mut folders: HashMap<&Path, Vec<&Path>> = HashMap::new();
    for dir in all {
        folders
            .entry(dir.parent().unwrap_or(root))
            .or_default()
            .push(dir);
    }
    let label = |dir: &Path| {
        dir.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    folders
        .values_mut()
        .for_each(|f| f.sort_by_cached_key(|d| vault::natural(&label(d))));
    files.values_mut().for_each(|f| {
        f.sort_by_cached_key(|(path, name)| (vault::is_file_shown(path), vault::natural(name)))
    });

    let mut rows = Vec::new();
    // Depth-first walk: (folder, depth of its content), subfolders first.
    fn walk(
        dir: &Path,
        depth: usize,
        folders: &HashMap<&Path, Vec<&Path>>,
        files: &HashMap<&Path, Vec<(&Path, String)>>,
        open: &HashSet<PathBuf>,
        rows: &mut Vec<Row>,
    ) {
        for sub in folders.get(dir).into_iter().flatten() {
            let unfolded = open.contains(*sub);
            rows.push(Row {
                path: sub.to_path_buf(),
                name: sub
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                depth,
                dir: Some(unfolded),
            });
            if unfolded {
                walk(sub, depth + 1, folders, files, open, rows);
            }
        }
        for (path, name) in files.get(dir).into_iter().flatten() {
            rows.push(Row {
                path: path.to_path_buf(),
                name: name.clone(),
                depth,
                dir: None,
            });
        }
    }
    walk(root, 0, &folders, &files, open, &mut rows);
    rows
}

/// The tag this path points to (`#tag`), if it is one.
pub fn tag_of(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix('#')
}

/// List page shown in place of the note.
pub struct Listing {
    /// The folder, or the tag (`#tag`), whose notes are listed.
    pub of: PathBuf,
    /// The sorting column (0: the name), and whether it is reversed.
    pub by: usize,
    pub back: bool,
    /// What is typed keeps the rows that contain it.
    pub filter: Entity<Field>,
    /// Cell being rewritten: the note, the key, its field.
    pub edit: Option<(PathBuf, String, Entity<Field>)>,
    /// The page's scroll: only the rows near the window are built.
    pub scroll: gpui::ScrollHandle,
}

/// The vault's tags in alphabetical order; under an expanded tag, its notes.
// ponytail: a note with several expanded tags appears under each, and the
// selection, held by its path, marks them all; give each row its own identity
pub use crate::logic::commands::reveal_label;

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::SystemTime};

    #[test]
    fn the_right_panel_holds_four_views_and_shows_one() {
        // No file: the four views wait on the right, hidden, Outline the one it shows; the tree on the left.
        let stock = read_layout("");
        assert_eq!(stock.right, VIEWS);
        assert!(stock.right_shown.is_empty());
        assert_eq!(stock.right_view, Mode::Outline);
        assert_eq!(stock.left_shown, [Mode::Tree]);
        assert_eq!(stock.right_w, PANEL_W);
        // An older file's right dock: the views stay on the right, and only the first one named shows.
        let older = read_layout(
            "tree split 410 right=outline,assistant width=300 show=outline,assistant\n",
        );
        assert_eq!(older.right, VIEWS);
        assert_eq!(older.right_shown, [Mode::Outline]);
        assert_eq!(older.right_view, Mode::Outline);
        assert_eq!(older.right_w, px(300.));
        assert_eq!(older.left_shown, [Mode::Tree]);
        // Views named on the left go back to the right; the left dock keeps the tree alone.
        let left = read_layout("tree split 410 left=tree,assistant,versions,outline\n");
        assert_eq!(left.left_shown, [Mode::Tree]);
        assert_eq!(left.right, VIEWS);
        // Named as the first word, a view is not the left dock's tool either.
        assert_eq!(read_layout("assistant rail 410\n").mode, Mode::Tree);
        // A layout saved with the old 40 px rail: its panel word is read as hidden, nothing else changes.
        let old = read_layout("recent rail 410\n");
        assert_eq!((old.mode, old.panel), (Mode::Recent, Panel::Hidden));
        assert_eq!(read_layout("recent hidden 410\n").panel, Panel::Hidden);
        // A closed panel keeps the view it last showed; an open one shows it.
        let closed = read_layout("tree split 410 view=review\n");
        assert_eq!(
            (closed.right_view, closed.right_shown.is_empty()),
            (Mode::Review, true)
        );
        let open = read_layout("tree split 410 view=review show=assistant\n");
        assert_eq!(
            (open.right_view, open.right_shown.clone()),
            (Mode::Assistant, vec![Mode::Assistant])
        );
        assert_eq!(Mode::named("assistant"), Some(Mode::Assistant));
        assert_eq!(Mode::named("comments"), Some(Mode::Review));
        assert_eq!(Mode::named("review"), Some(Mode::Review));
    }

    #[test]
    fn the_versions_view_lives_on_the_right_hidden_by_default() {
        // Named in a saved layout, it is a view of the right panel; an older file has no such word.
        assert_eq!(Mode::named("versions"), Some(Mode::Versions));
        assert_eq!(Mode::Versions.name(), "versions");
        assert!(Mode::ALL.contains(&Mode::Versions));
        let older = read_layout("tree split 410\n");
        assert_eq!(older.left_shown, [Mode::Tree]);
        assert!(older.right_shown.is_empty());
        // Named on the left, it moves to the right dock and shows there (P2); the left keeps the tree.
        let shown = read_layout("versions split 410\n");
        assert_eq!(shown.mode, Mode::Tree);
        assert_eq!(shown.left_shown, [Mode::Tree]);
        assert!(shown.right.contains(&Mode::Versions));
        assert_eq!(shown.right_shown, [Mode::Versions]);
    }

    #[test]
    fn the_name_keeps_its_room_before_the_folder() {
        // Both fit.
        assert_eq!(share(200., 100., 60., 4., 40.), (100., 60.));
        // The folder gives way first, cut but readable.
        assert_eq!(share(200., 100., 120., 4., 40.), (100., 96.));
        assert_eq!(share(200., 156., 120., 4., 40.), (156., 40.));
        // Under the minimum the folder is hidden and the name has all the room.
        assert_eq!(share(200., 157., 120., 4., 40.), (157., 0.));
        assert_eq!(share(200., 190., 120., 4., 40.), (190., 0.));
        // Only a name wider than the row is cut, and no folder is shown.
        assert_eq!(share(200., 300., 50., 4., 40.), (200., 0.));
        // No folder (a note at the root), no room at all.
        assert_eq!(share(200., 80., 0., 4., 40.), (80., 0.));
        assert_eq!(share(-5., 80., 10., 4., 40.), (0., 0.));
    }

    #[test]
    fn a_cut_text_ends_with_an_ellipsis_that_fits() {
        // One unit per character.
        let width = |t: &str| t.chars().count() as f32;
        assert_eq!(ellipsize("abc", 3., width), "abc");
        assert_eq!(ellipsize("abcd", 3., width), "ab…");
        assert_eq!(ellipsize("abcdef", 1., width), "…");
        assert_eq!(ellipsize("abcdef", 0.5, width), "");
        assert_eq!(ellipsize("", 0., width), "");
        // One letter that does not fit (a stem next to a long extension).
        assert_eq!(ellipsize("a", 0.5, width), "");
        assert_eq!(ellipsize("a", -3., width), "");
        assert_eq!(ellipsize("ab", 1., width), "…");
        // Never inside an accent, an emoji or a wide letter; a trailing space goes.
        assert_eq!(ellipsize("é🎉 漢字 x", 4., width), "é🎉…");
        assert_eq!(ellipsize("aa  bbbb", 5., width), "aa…");
        for room in 0..12 {
            let cut = ellipsize("Profonde note à é🎉漢", room as f32, width);
            assert!(width(&cut) <= room as f32, "{room}: {cut}");
        }
    }

    #[test]
    fn an_extension_is_split_off_a_file_name_only() {
        assert_eq!(split_ext("a.csv"), ("a", ".csv"));
        assert_eq!(split_ext("photo.PNG"), ("photo", ".PNG"));
        assert_eq!(split_ext("archive.tar.gz"), ("archive.tar", ".gz"));
        assert_eq!(split_ext(".gitignore"), (".gitignore", ""));
        assert_eq!(split_ext("sans extension"), ("sans extension", ""));
        assert_eq!(split_ext("fin."), ("fin.", ""));
        assert_eq!(split_ext(""), ("", ""));
        assert_eq!(split_ext("é 漢字 🎉.pdf"), ("é 漢字 🎉", ".pdf"));
        let row = |file: &str, name: &str, dir| Row {
            path: PathBuf::from(file),
            name: name.into(),
            depth: 0,
            dir,
        };
        // A note's name has no `.md` (its dot is part of the name); a folder is never split.
        assert_eq!(row("n.v2.md", "n.v2", None).split(), ("n.v2", ""));
        assert_eq!(
            row("Dossier.v2", "Dossier.v2", Some(false)).split(),
            ("Dossier.v2", "")
        );
        assert_eq!(row("t/a.csv", "a.csv", None).split(), ("a", ".csv"));
        // The ellipsis goes into the name, the extension stays whole.
        let width = |t: &str| t.chars().count() as f32;
        let (stem, ext) = split_ext("Très longue note de réunion.pdf");
        let cut = ellipsize(stem, 16. - width(ext), width);
        assert_eq!(format!("{cut}{ext}"), "Très longue….pdf");
        assert!(width(&format!("{cut}{ext}")) <= 16.);
    }

    #[test]
    fn the_outline_hides_folded_sections_and_marks_the_cursor_one() {
        let heads = vec![
            (1u8, "Un".to_string(), 0usize),
            (2, "Deux".to_string(), 10),
            (2, "Trois".to_string(), 20),
            (1, "Quatre".to_string(), 30),
        ];
        // No fold: every heading shows, the cursor's section is the last one at or before it.
        let (rows, active) = outline_visible(&heads, 15, &HashSet::new());
        assert_eq!(rows.len(), 4);
        assert_eq!(active, Some(1));
        assert!(rows[0].kids && !rows[1].kids && !rows[3].kids);
        assert!(rows.iter().all(|r| !r.shut));
        assert_eq!(rows[2].label, "Trois");
        // Folding "Un" hides its section; a deeper section follows the cursor into "Quatre".
        let mut shut = HashSet::new();
        shut.insert(0);
        let (rows, active) = outline_visible(&heads, 30, &shut);
        assert_eq!(
            rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
            ["Un", "Quatre"]
        );
        assert_eq!(active, Some(1));
        assert!(rows[0].shut && rows[0].kids);
        // Folding a leaf changes nothing: it parents no deeper heading.
        let mut shut = HashSet::new();
        shut.insert(20);
        let (rows, active) = outline_visible(&heads, 20, &shut);
        assert_eq!(rows.len(), 4);
        assert_eq!(active, Some(2));
    }

    #[test]
    fn every_kind_of_row_has_its_icon() {
        let row = |file: &str, dir: Option<bool>| Row {
            path: PathBuf::from(file),
            name: String::new(),
            depth: 0,
            dir,
        };
        assert_eq!(row("a/Dossier.v2", Some(false)).icon(), "folder.svg");
        assert_eq!(row("a/Dossier.v2", Some(true)).icon(), "folder-open.svg");
        for (file, icon) in [
            ("note.md", "note.svg"),
            ("NOTE.MD", "note.svg"),
            ("table.CSV", "table.svg"),
            ("t.tsv", "table.svg"),
            ("schéma.svg", "diagram.svg"),
            ("photo.PNG", "image.svg"),
            ("p.jpg", "image.svg"),
            ("doc.pdf", "file.svg"),
            ("sans extension", "file.svg"),
        ] {
            assert_eq!(row(file, None).icon(), icon, "{file}");
        }
    }

    #[test]
    fn a_file_selected_in_the_tree_is_not_a_folder() {
        let root = std::env::temp_dir().join(format!("inkuno-nav-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Dossier.v2")).unwrap();
        for file in [
            "note.md",
            "schéma.svg",
            "photo.png",
            "table.csv",
            "sans extension",
            "Dossier.v2/dedans.md",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        // A folder is its own target, even with a dot in its name; every file gives the folder it is in.
        assert_eq!(
            folder_of(&root.join("Dossier.v2")),
            Some(root.join("Dossier.v2"))
        );
        assert_eq!(folder_of(&root), Some(root.clone()));
        for file in [
            "note.md",
            "schéma.svg",
            "photo.png",
            "table.csv",
            "sans extension",
        ] {
            assert_eq!(folder_of(&root.join(file)), Some(root.clone()), "{file}");
        }
        assert_eq!(
            folder_of(&root.join("Dossier.v2/dedans.md")),
            Some(root.join("Dossier.v2"))
        );
        // What is not there any more (removed outside) is looked for beside, never inside; the root of the disk is its own folder.
        assert_eq!(folder_of(&root.join("disparu.svg")), Some(root.clone()));
        assert_eq!(folder_of(Path::new("/")), Some(PathBuf::from("/")));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn builds_tree_rows() {
        let root = Path::new("/v");
        let note = |rel: &str| Note {
            name: vault::stem(Path::new(rel)),
            path: root.join(rel),
            tags: Default::default(),
            links: Default::default(),
            aliases: Default::default(),
            mtime: SystemTime::UNIX_EPOCH,
            body: "".into(),
            lower: "".into(),
        };
        let notes = [
            note("b.md"),
            note("Z/x.md"),
            note("a/c/d.md"),
            note("a/B.md"),
            note("A.md"),
        ];
        let shown = |open: &[&str]| -> Vec<String> {
            let open = open.iter().map(|d| root.join(d)).collect();
            tree_rows(
                root,
                &notes,
                &[root.join("a/vide"), root.join("a")],
                &[root.join("a/Photo.png")],
                &open,
            )
            .iter()
            .map(|r| {
                format!(
                    "{}{}{}",
                    "  ".repeat(r.depth),
                    r.name,
                    if r.dir.is_some() { "/" } else { "" }
                )
            })
            .collect()
        };
        // Folders first, case-insensitive; everything is collapsed.
        assert_eq!(shown(&[]), ["a/", "Z/", "A", "b"]);
        // A folder without notes appears too.
        // A folder's pictures follow its notes.
        assert_eq!(
            shown(&["a"]),
            [
                "a/",
                "  c/",
                "  vide/",
                "  B",
                "  Photo.png",
                "Z/",
                "A",
                "b"
            ]
        );
        // A folder expanded inside a collapsed folder stays hidden.
        assert_eq!(shown(&["a/c", "Z"]), ["a/", "Z/", "  x", "A", "b"]);
        assert_eq!(
            shown(&["a", "a/c"]),
            [
                "a/",
                "  c/",
                "    d",
                "  vide/",
                "  B",
                "  Photo.png",
                "Z/",
                "A",
                "b"
            ]
        );
    }
}
