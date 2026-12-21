//! Live-styled Markdown editor: the text stays raw Markdown, only the
//! rendering changes (sizes, weights, colors).

mod block_shape;
mod blocks;
mod changes;
mod clipboard;
mod completion;
mod cursor;
mod edit;
mod file_lines;
mod find;
mod format_bar;
pub mod grid;
mod grid_math;
mod images;
mod input;
mod language;
mod layout;
mod links;
mod listing;
mod mouse;
mod notes;
mod paint;
mod render;
mod style;
mod table;
mod toolbar;

use crate::logic::lines::FileLines;
use grid::TableRow;

pub use blocks::*;
use cursor::*;
use edit::*;
use find::*;
#[cfg(not(any(test, feature = "test-support")))]
use format_bar::*;
#[cfg(any(test, feature = "test-support"))]
pub use format_bar::*;
use images::*;
use language::*;
pub use layout::*;
use mouse::*;
pub use notes::*;
use paint::*;
pub use table::*;

use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    fs,
    hash::{BuildHasherDefault, Hash, Hasher},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, BorderStyle, Bounds, ClipboardEntry, ClipboardItem, ContentMask, Context, Corners,
    CursorStyle, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, Font, FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior,
    Hsla, Image, ImageFormat, ImgResourceLoader, InspectorElementId, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderImage, Resource, Rgba,
    ScrollEvent, ShapedLine, SharedString, Size, StrikethroughStyle, Style, TextAlign, TextRun,
    TransformationMatrix, UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, div, fill,
    font, point, prelude::*, px, quad, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    lang::tr,
    logic::block,
    logic::edits,
    logic::markdown::{self as md, Enter, Kind, Link, ListStyle},
    platform::vault,
    ui::assets::mono,
    ui::assets::sans,
    ui::figure,
    ui::svg,
    ui::theme::Theme,
    ui::theme::syntax,
    views::viewer::Source,
};

actions!(
    editor,
    [
        AlignLeft,
        AlignCenter,
        AlignRight,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        Home,
        End,
        DocStart,
        DocEnd,
        PageUp,
        PageDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectDocStart,
        SelectDocEnd,
        SelectAll,
        Newline,
        Indent,
        Outdent,
        ToggleTask,
        ListBullet,
        ListOrdered,
        ListTask,
        ListText,
        ListCycle,
        TableRowAbove,
        TableRowBelow,
        TableColLeft,
        TableColRight,
        TableDuplicateRow,
        TableDuplicateCol,
        TableMoveRowUp,
        TableMoveRowDown,
        TableMoveColLeft,
        TableMoveColRight,
        TableDeleteRow,
        TableDeleteCol,
        TableDeleteSpan,
        TableDelete,
        TableSortAsc,
        TableSortDesc,
        TableTranspose,
        BlockText,
        BlockHeading1,
        BlockHeading2,
        BlockHeading3,
        BlockBullet,
        BlockOrdered,
        BlockTask,
        BlockQuote,
        BlockCode,
        BlockDuplicate,
        BlockUp,
        BlockDown,
        BlockDelete,
        Bold,
        Italic,
        Underline,
        Strike,
        Highlight,
        InlineCode,
        SelectNext,
        InsertLink,
        Comment,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        Cancel,
        Find,
        FindReplace,
        FindNext,
        FindPrev,
        FindEnter,
        FindSwitch,
        FindCase,
        FindWord,
        FindRegex,
        ReplaceAll,
        AcceptChange,
        RejectChange,
        AcceptAllChanges,
        RejectAllChanges,
        CommentChange,
    ]
);

/// Floor kept at the bottom of the note for the formatting bar or its button. Kept at zero: the
/// text uses the full height, and the corner buttons the shell draws (the assistant, the comments
/// bubble) float over it.
pub(super) const FOOTER: Pixels = px(0.);
const TOP: Pixels = px(20.);
/// Top margin when the window buttons would cover the first line: under their bottom edge and shadow.
const PILL_CLEAR: Pixels = px(56.);
pub const MAX_WIDTH: Pixels = px(800.);
/// Margin kept on each side of the page, narrow or full.
const SIDE: Pixels = px(24.);

/// The thin bar under a table or a code block too wide for the page: its thumb, the frame of the block, the key
/// of the block (its first byte) and how far the block scrolls (its overflow).
#[derive(Clone, Copy)]
pub(super) struct ScrollBar {
    pub(super) thumb: Bounds<Pixels>,
    pub(super) frame: Bounds<Pixels>,
    pub(super) start: usize,
    pub(super) overflow: Pixels,
}

/// Side of the copy button, right of the opening line of a code block.
const COPY_SIZE: Pixels = px(22.);
/// Inset of a folded code block's badges (its chip, its wrap switch and its copy button) from the top border
/// of its box and from its right edge, in the opening strip where they sit on one centre line.
const BADGE_INSET: f32 = 8.;
/// Gap between two badges of a code block's opening strip, and between the last one and the edge.
const BADGE_GAP: f32 = 6.;

/// Height of the opening strip of a folded code block, from its row's top: the 3 px above its box, an
/// inset, the copy button, and the same inset under it.
pub(super) fn strip_height(t: &Theme, s: f32) -> Pixels {
    t.px(3.) + px(BADGE_INSET * s) * 2. + COPY_SIZE
}
/// Size of formulas relative to the text: the math font looks small at equal size.
const MATH_SCALE: f32 = 1.2;
/// Space between a line and the image it points to.
const IMAGE_GAP: Pixels = px(8.);
/// Gap above a body block's line (paragraph, list item, quote or callout line), at 15 px text.
const BLOCK_GAP: Pixels = px(9.);
/// Padding inside a callout's box, above its label and under its last line (v2 `.alert` 10 px), at 15 px text.
const CALLOUT_ROOM: Pixels = px(10.);
/// Height of the line that says a figure or a picture cannot be read.
const BROKEN: Pixels = px(20.);
/// `file` is inside `root`, once `..` and symbolic links are resolved: a received
/// note must not display a file from the disk outside the vault.
// ponytail: an image folder linked by a symbolic link outside the vault is
// not followed; allow the link's target if someone needs it.
/// The picture file written `path` in a note: in the note's folder, at the vault root (the last of
/// `dirs`), then by its name anywhere in the vault (`images`); never outside the vault.
pub fn find_picture(
    dirs: &[PathBuf],
    images: &HashMap<String, PathBuf>,
    path: &str,
) -> Option<PathBuf> {
    let root = dirs.last();
    let found = dirs
        .iter()
        .map(|d| d.join(path))
        .find(|p| p.is_file() && root.is_some_and(|r| inside(r, p)));
    found.or_else(|| {
        images
            .get(&path.rsplit('/').next()?.to_lowercase())
            .cloned()
    })
}

fn inside(root: &Path, file: &Path) -> bool {
    let (Ok(root), Ok(file)) = (fs::canonicalize(root), fs::canonicalize(file)) else {
        return false;
    };
    file.starts_with(root)
}

pub enum EditorEvent {
    Changed,
    Open(Link),
    /// The same, with Shift: to open in the other pane.
    OpenAside(Link),
    /// Right click in the note: where, the link found there, whether it targets a comment, whether the keys
    /// opened it, and whether it is inside a pending change.
    Menu(Point<Pixels>, Option<Link>, bool, bool, bool),
    /// Click on a block handle: its menu, at that spot.
    BlockMenu(Point<Pixels>),
    /// A diagram, formula or picture to view large.
    View(Source),
    /// A click on a commented passage: the comment's start (the Comments view shows its card).
    CommentAt(usize),
    /// A comment was just started (Comment on a selection or a line, a cell, a row): where the caret is in
    /// it (as a card's `inside`), and the passage, cell or row it is on. The shell opens its draft card.
    CommentStarted {
        inside: usize,
        noted: String,
    },
    /// A link to a heading or a block of a note, to open: the note and where in it; with Shift, aside.
    OpenAt(crate::logic::wiki::Target, bool),
    /// A short message for the shell to show once: an edit refused for a pending change, a
    /// change action with no change to act on, or the reason a comment was refused.
    Notice(String),
    /// Asks for the line of a comment on the pending change whose text is this (the shell opens the
    /// prompt). The text names the change, since an outside edit may move it while the prompt is open.
    AskChangeComment(String),
}

/// Which lines show their source (their Markdown markers). The editor shows the clicked or edited line's;
/// a read-only view (`crate::reader`) may show none (Read) or every line's (Source).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Markers {
    /// No line: the note reads as a page.
    None,
    /// The clicked or edited line (Typora-style): the editor's way.
    #[default]
    Clicked,
    /// Every line: the Markdown source, styled.
    All,
}

/// The shaped "Preview" caption cached between frames: its text, its colour's bits, its line.
type PreviewCaption = std::cell::RefCell<Option<(String, (u32, u32, u32, u32), ShapedLine)>>;

pub struct Editor {
    focus: FocusHandle,
    /// Which lines show their markers (see `Markers`).
    markers: Markers,
    content: String,
    sel: Range<usize>,
    reversed: bool,
    /// The other cursors (Alt+click, next occurrence): their selection, and whether it is
    /// backwards. What the main cursor does, they do too (see `each`).
    more: Vec<(Range<usize>, bool)>,
    /// The following cursors replay the first one's gesture: a single undo step.
    held: bool,
    marked: Option<Range<usize>>,
    selecting: bool,
    /// Word or line grabbed by a double or triple click (and whether it is a line):
    /// dragging extends it word by word or line by line.
    anchor: Option<(Range<usize>, bool)>,
    goal_x: Option<Pixels>,
    undo: History,
    redo: History,
    last_edit: Option<Instant>,
    /// Where the last change started (`usize::MAX` after a load or an undo): the ``` there is the one being typed.
    edited_at: usize,
    /// Start of the line showing its source (its markers): the clicked line, then the edited one.
    /// The other lines hide their inline and block markers, Typora-style. Plain cursor moves
    /// (keyboard, search jumps) leave it alone; typing sets it to the edited line.
    revealed: Option<usize>,
    /// Footnote definitions of the text (see `md::footnotes`), refreshed with the layout:
    /// navigation and the pointer only follow defined labels.
    feet: Vec<md::FootDef>,
    /// The pending changes of the text (`logic::pending`), read again at each change of the text.
    pending: Rc<[crate::logic::pending::Area]>,
    /// Who the comments written here are by: the revisions' author, set by the shell (`set_author`).
    author: String,
    /// Revision `feet` was computed for.
    feet_rev: u64,
    /// Last definition jumped to from its label, and which of its references was shown:
    /// repeated clicks cycle through them.
    foot_jump: Option<(usize, usize)>,
    notes: Rc<[String]>,
    /// Each note's name and aliases with its file: the links the pickers write point there.
    targets: Rc<[(String, PathBuf)]>,
    /// Folders to look for images in: the note's, then the vault.
    dirs: Vec<PathBuf>,
    /// The vault and the note's path in it, for a note of a vault: where dropped files go.
    attach: Option<(PathBuf, String)>,
    /// Vault images by file name (lowercase): wherever they are
    /// stored, a note finds them.
    images: HashMap<String, PathBuf>,
    /// The vault's HTML pages, which the `[[` picker offers besides notes and pictures.
    pages: Vec<PathBuf>,
    /// Start of the line whose code block was just copied.
    copied: Option<usize>,
    /// Start of the line whose copy button is hovered.
    hover: Option<usize>,
    /// Line whose "full size" button is hovered.
    view_hover: Option<usize>,
    /// Line whose picture, formula or figure is under the pointer (its "enlarge" button shows).
    big_hover: Option<usize>,
    /// Areas of the copy buttons, by line start: they turn the pointer into a hand.
    copy_hitboxes: Vec<(usize, Hitbox)>,
    view_hitboxes: Vec<(usize, Hitbox)>,
    big_hitboxes: Vec<(usize, Hitbox)>,
    /// Diagrams and formulas of the last frame, by hash of their source.
    figures: Figures,
    /// The shaped "Preview" caption of a live line's strip, cached between frames (paint runs
    /// every frame; shaping it per live row would redo the same line): its text, its colour's
    /// bits, and the line.
    preview_caption: PreviewCaption,
    /// Figures being drawn.
    waiting: Vec<Job>,
    /// Lines styled in the last frame, by hash of their text and
    /// of their context.
    shaped: FastMap<u64, (Rc<Shaped>, u32)>,
    /// Number of the last layout: a line is marked with it when it is used.
    frame: u32,
    /// Table cells styled in the last frame.
    cells: grid::Cache,
    ac_index: usize,
    /// Scroll of the completion's choices, and the choice it last followed (a moved choice is kept in view).
    ac_scroll: gpui::ScrollHandle,
    ac_followed: std::cell::Cell<Option<usize>>,
    ac_dismissed: Option<usize>,
    /// Language picker open on a folded code block, and its scroll.
    lang: Option<LangPick>,
    lang_scroll: gpui::ScrollHandle,
    /// Table picker open under the cursor: chosen columns and rows.
    grid: Option<(usize, usize)>,
    /// Size typed while it is open (`12x5`): it goes beyond the grid.
    grid_typed: String,
    /// Its area: the pointer turns into a hand there.
    grid_hitbox: Option<Hitbox>,
    /// Extent and frame of each table in the last frame, then the areas of
    /// their "+" buttons, two per table.
    tables: Vec<(Range<usize>, Bounds<Pixels>)>,
    table_hitboxes: Vec<Hitbox>,
    /// Hovered table (its start), and which of its buttons is.
    table_hover: Option<(usize, Option<usize>)>,
    /// Where the lines of each displayed table are, in the last frame.
    geos: Vec<Geo>,
    /// The commented parts of each table, for one version of the text and one cursor.
    marks: Option<Marks>,
    /// A comparison (`shell/versions.rs`): its text is shown, and its caret, selection, copy, find
    /// and scrolling work, but no change is made (`touches_pending` refuses every edit).
    readonly: bool,
    /// The handle under the pointer: (table start, handle).
    part_hover: Option<(usize, Part)>,
    /// Where the pointer was at its last move.
    pointer: Point<Pixels>,
    /// The pointer shape over what can be clicked in the text (handle, checkbox, link under `Ctrl`), and the
    /// area of the note where it applies.
    hand: Option<CursorStyle>,
    view_hitbox: Option<Hitbox>,
    /// Block handles: the note's blocks for one version of the text, the block under the pointer
    /// (at its version), the one being dragged, the one the handle menu targets, and the areas of the
    /// handle and of the "+".
    blocks: Option<(u64, Rc<Vec<Range<usize>>>)>,
    handles: BlockHandles,
    /// Where dragged files would land: a line between two lines.
    drop_mark: Option<usize>,
    pick: Option<Pick>,
    moving: Option<Moving>,
    /// Horizontal scroll of tables and code blocks wider than the page, by block start.
    table_x: HashMap<usize, Pixels>,
    /// Scrollbar of each too-wide table or code block, with its frame, in the last frame.
    thumbs: Vec<ScrollBar>,
    /// The thumb of a bar under a table or a code block being dragged: the block's key and where the press
    /// took the thumb, from its left.
    bar_drag: Option<(usize, Pixels)>,
    /// Code blocks of the last frame, as tables are: their bytes, rows and widest line.
    code_boxes: Vec<(Range<usize>, Bounds<Pixels>)>,
    /// Word-wrap switch of a table (fit to the page) or a code block (lines wrap), by the start
    /// of its first line (a code block: its opening fence). Absent: a table fits, a block scrolls.
    wraps: HashMap<usize, bool>,
    theme: Theme,
    // Layout of the last frame.
    rows: Vec<Row>,
    /// Changes on every edit of the text or of what is used to lay it out
    /// (theme, images): as long as it and the rest of `LayoutKey` do not move, the
    /// layout is reused as is, for a plain scroll.
    version: u64,
    /// The lines of the text, for the file line numbers of the gutter: rebuilt when `version` moves (see `place`).
    lines: (u64, FileLines),
    /// Counts text changes, and only them: an image that loads or a theme that changes does not move it.
    revision: u64,
    /// The `revision` the lines in `rows` were laid out for: pointer events between an edit and the next
    /// paint must not slice the text with their offsets.
    rows_revision: u64,
    /// Number of corner buttons the window draws over the note (the assistant, the comments
    /// bubble); the formatting bar keeps clear of them.
    pub corner: usize,
    /// The formatting bar: what it offers, where it sits, folded or open.
    bar: BarState,
    /// The note is the active pane's: a single formatting bar for the whole window.
    pub bar_here: bool,
    /// The selection toolbar is hidden: by typing or scrolling, until the selection is made again.
    pub(super) toolbar_off: bool,
    /// Text ▾ of the selection toolbar is open.
    pub(super) toolbar_text: bool,
    /// Left edge (in the window) of the window buttons floating over the top right corner, where the app draws them:
    /// a first line reaching under it starts lower (`place`).
    pub pill: Option<Pixels>,
    /// Top room kept free for the shell's window handle: the text never starts above it.
    pub strip: Pixels,
    /// Top margin of the text in the last `place`: `TOP`, or `PILL_CLEAR`.
    top: Pixels,
    /// Changes when everything must be redone (other note, theme, images): nothing is reused.
    epoch: u64,
    dmg: Option<Damage>,
    laid: Option<Laid>,
    /// Tests redo the whole layout every time, to compare it with the reused one.
    force_full: bool,
    /// Test: compare each reused layout with a full layout.
    #[cfg(any(test, feature = "test-support"))]
    compare: bool,
    /// Test: full layouts and reused layouts.
    #[cfg(any(test, feature = "test-support"))]
    counts: (usize, usize, usize),
    laid_out: Option<LayoutKey>,
    /// An image or a diagram is still loading: the layout will be redone.
    loading: bool,
    /// Total height of the lines, and indices of the lines that carry a copy button.
    total_y: Pixels,
    opening: Vec<usize>,
    /// Each table of the note: its extent, its rows and its width.
    table_meta: Vec<TableMeta>,
    /// The code blocks of the layout (see `table_meta`).
    code_meta: Vec<TableMeta>,
    big: Vec<BigBlock>,
    /// Hash of the theme and fonts of the last layout.
    big_style: u64,
    origin: Point<Pixels>,
    width: Pixels,
    /// Width offered to a table: the text's, or more if the settings let it overflow.
    room: Pixels,
    viewport: Bounds<Pixels>,
    scroll_y: Pixels,
    reveal: bool,
    /// With `reveal`: the cursor's line goes to the top of the view (jump to a heading).
    reveal_top: bool,
    /// The text at the top of the view before the last layout, and how far it was below the view's top:
    /// after it, the view stays on that text, so a fold opening or closing under the caret moves the
    /// lines, not the view (see `place`).
    view_anchor: Option<(usize, Pixels)>,
    find: Option<Finder>,
    /// The find bar once closed: Ctrl+F opens it again on the same search.
    found: Option<Finder>,
    /// Pictures of a drop waiting for their names (`images::Naming`).
    naming: Option<images::Naming>,
    /// The note takes the keys back at the next frame (the naming bar has closed).
    refocus: bool,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            markers: Markers::Clicked,
            content: String::new(),
            sel: 0..0,
            reversed: false,
            more: Vec::new(),
            held: false,
            marked: None,
            selecting: false,
            anchor: None,
            goal_x: None,
            undo: History::default(),
            redo: History::default(),
            last_edit: None,
            edited_at: usize::MAX,
            revealed: None,
            feet: Vec::new(),
            pending: Rc::from([]),
            author: crate::logic::revision::default_author(|key| std::env::var(key).ok()),
            feet_rev: u64::MAX,
            foot_jump: None,
            notes: Rc::from([]),
            targets: Rc::from([]),
            dirs: Vec::new(),
            attach: None,
            images: HashMap::new(),
            pages: Vec::new(),
            copied: None,
            hover: None,
            view_hover: None,
            big_hover: None,
            copy_hitboxes: Vec::new(),
            view_hitboxes: Vec::new(),
            big_hitboxes: Vec::new(),
            figures: FastMap::default(),
            preview_caption: std::cell::RefCell::new(None),
            waiting: Vec::new(),
            shaped: FastMap::default(),
            frame: 0,
            cells: grid::Cache::default(),
            ac_index: 0,
            ac_scroll: gpui::ScrollHandle::new(),
            ac_followed: Default::default(),
            ac_dismissed: None,
            lang: None,
            lang_scroll: gpui::ScrollHandle::new(),
            grid: None,
            grid_typed: String::new(),
            grid_hitbox: None,
            tables: Vec::new(),
            table_hitboxes: Vec::new(),
            table_hover: None,
            geos: Vec::new(),
            marks: None,
            readonly: false,
            part_hover: None,
            pointer: Point::default(),
            hand: None,
            view_hitbox: None,
            blocks: None,
            handles: BlockHandles::default(),
            drop_mark: None,
            pick: None,
            moving: None,
            table_x: HashMap::new(),
            thumbs: Vec::new(),
            bar_drag: None,
            code_boxes: Vec::new(),
            wraps: HashMap::new(),
            theme,
            rows: Vec::new(),
            version: 0,
            lines: (u64::MAX, FileLines::default()),
            revision: 0,
            rows_revision: 0,
            corner: 1,
            bar: BarState::default(),
            bar_here: true,
            toolbar_off: false,
            toolbar_text: false,
            pill: None,
            strip: px(0.),
            top: TOP,
            epoch: 0,
            dmg: None,
            laid: None,
            force_full: false,
            #[cfg(any(test, feature = "test-support"))]
            compare: std::env::var("INKUNO_NO_COMPARE").is_err(),
            #[cfg(any(test, feature = "test-support"))]
            counts: (0, 0, 0),
            laid_out: None,
            loading: false,
            total_y: px(0.),
            opening: Vec::new(),
            table_meta: Vec::new(),
            code_meta: Vec::new(),
            big: Vec::new(),
            big_style: 0,
            origin: Point::default(),
            width: MAX_WIDTH,
            room: MAX_WIDTH,
            viewport: Bounds::default(),
            scroll_y: px(0.),
            reveal: false,
            reveal_top: false,
            view_anchor: None,
            find: None,
            found: None,
            naming: None,
            refocus: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// Changes each time the text changes (typing, undo, a load, the pending changes included): a save
    /// compares it to tell whether the text it wrote is still the text shown.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Who the comments written here are by (`set_author`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Makes the note read-only (a comparison) or editable again. A read-only note refuses every change.
    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    /// Whether the note is read-only: a comparison, which is never changed.
    pub fn is_readonly(&self) -> bool {
        self.readonly
    }

    /// Which lines show their markers: the clicked one (the editor), none or all (a read-only view).
    /// Everything is laid out again.
    pub fn set_markers(&mut self, markers: Markers, cx: &mut Context<Self>) {
        if self.markers == markers {
            return;
        }
        self.markers = markers;
        self.version += 1;
        self.epoch += 1;
        cx.notify();
    }

    /// Which lines show their markers (`set_markers`).
    pub fn markers(&self) -> Markers {
        self.markers
    }

    /// The line starting at `offset` shows its markers.
    fn shows_markers(&self, offset: usize) -> bool {
        match self.markers {
            Markers::None => false,
            Markers::Clicked => self.revealed == Some(offset),
            Markers::All => true,
        }
    }

    /// Replaces the whole content (note change); cursor at byte `cursor`. The text is editable after
    /// it: a comparison sets its read-only flag again once it is loaded.
    pub fn load(&mut self, text: String, cursor: usize, cx: &mut Context<Self>) {
        let cursor = cursor.min(text.len());
        self.readonly = false;
        self.version += 1;
        self.revision += 1;
        self.epoch += 1;
        self.content = text;
        // Pictures waiting for their names belonged to the note shown before: none is added.
        self.naming = None;
        self.pending = crate::logic::pending::areas(&self.content).into();
        self.sel = cursor..cursor;
        self.reversed = false;
        self.more.clear();
        self.marked = None;
        self.undo = History::default();
        self.redo = History::default();
        self.last_edit = None;
        self.edited_at = usize::MAX;
        // The cursor's line starts out showing its source; clicks and edits move it from there.
        self.revealed = Some(self.line_range(self.clamp(cursor)).start);
        self.scroll_y = px(0.);
        self.table_x.clear();
        self.wraps.clear();
        self.lang = None;
        self.selecting = false;
        self.reveal = true;
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.version += 1;
        self.epoch += 1;
        self.theme = theme;
        cx.notify();
    }

    /// The note goes out of sight (a tab that is not shown): what was laid out for the screen is let
    /// go, and is redone in full when it shows again. The text, the cursor and the undo stay.
    pub fn rest(&mut self) {
        self.shaped = FastMap::default();
        self.rows = Vec::new();
        self.geos = Vec::new();
        self.figures = FastMap::default();
        self.laid = None;
        self.laid_out = None;
        self.epoch += 1;
    }

    /// Names of the vault's notes, to complete `[[wikilinks]]`.
    /// Shared by every editor of the window: one list, however many tabs are open.
    pub fn set_notes(&mut self, notes: Rc<[String]>) {
        self.notes = notes;
    }

    /// The notes' names and aliases with their files, so that a picker writes a link to the right one.
    pub fn set_targets(&mut self, targets: Rc<[(String, PathBuf)]>) {
        self.targets = targets;
    }

    pub fn set_images(&mut self, images: &[PathBuf]) {
        let named = images
            .iter()
            .map(|p| (vault::image_name(p).to_lowercase(), p.clone()));
        self.images = named.collect();
        self.version += 1;
        self.epoch += 1;
    }

    /// The vault's HTML pages, offered by the `[[` picker (the backlink) besides notes and pictures.
    /// Nothing is drawn from them, so nothing is laid out again.
    pub fn set_pages(&mut self, pages: &[PathBuf]) {
        self.pages = pages.to_vec();
    }

    pub fn set_dirs(&mut self, dirs: Vec<PathBuf>) {
        self.version += 1;
        self.epoch += 1;
        self.dirs = dirs;
    }

    /// The vault and the note's vault-relative path (`Notes/Career.md`), for a note of a vault: a
    /// dropped file goes to `Attachments/` (see `drop_paths`). None for any other note.
    pub fn set_attach(&mut self, attach: Option<(PathBuf, String)>) {
        self.attach = attach;
    }

    /// Content of the code block the cursor is in.
    pub fn code_at_cursor(&self) -> Option<&str> {
        md::code_block(&self.content, self.cursor()).map(|r| &self.content[r])
    }

    /// Center of the first "Copy" button shown.
    #[cfg(any(test, feature = "test-support"))]
    pub fn copy_button(&self) -> Option<Point<Pixels>> {
        Some(
            self.copy_bounds(self.rows.iter().find(|r| r.opens)?)
                .center(),
        )
    }

    /// Number of characters and size of the image shown on the line starting with `prefix`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn decorations(&self, prefix: &str) -> (usize, Option<(f32, f32)>) {
        let row = self
            .rows
            .iter()
            .find(|r| self.content[r.start..].starts_with(prefix))
            .unwrap();
        // A figure drawn under the line, or the first inline formula of it.
        let image = row
            .image
            .as_ref()
            .map(|(_, s)| *s)
            .or_else(|| row.inline.first().map(|i| i.size))
            .map(|s| (s.width.into(), s.height.into()));
        (row.shaped.subs.len(), image)
    }

    /// Center of the "full size" button of the Mermaid block starting with `prefix`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn view_button(&self, prefix: &str) -> Option<Point<Pixels>> {
        let row = self
            .rows
            .iter()
            .find(|r| self.views(r) && self.content[r.start..].starts_with(prefix))?;
        Some(self.view_bounds(row).center())
    }

    /// Every picture, formula or figure that can be enlarged: its line's start, its bounds in the
    /// window, its button's, and whether the button is shown.
    #[cfg(any(test, feature = "test-support"))]
    pub fn enlargeable(&self) -> Vec<(usize, Bounds<Pixels>, Bounds<Pixels>, bool)> {
        let rows = self.rows.iter();
        rows.filter_map(|r| {
            Some((
                r.start,
                self.image_bounds(r)?,
                self.big_bounds(r)?,
                self.big_hover == Some(r.start),
            ))
        })
        .collect()
    }

    /// Kept figures, and figures being drawn.
    #[cfg(any(test, feature = "test-support"))]
    pub fn figure_count(&self) -> (usize, usize) {
        (self.figures.len(), self.waiting.len())
    }

    /// Type of the line holding byte `i`, in the last layout.
    #[cfg(any(test, feature = "test-support"))]
    pub fn kind_at(&self, i: usize) -> Option<Kind> {
        Some(self.rows[self.row_at(i)?].kind)
    }

    /// What the lines say about a figure or a picture they cannot read, in the last layout.
    #[cfg(any(test, feature = "test-support"))]
    pub fn unreadable(&self) -> Vec<&'static str> {
        self.rows.iter().filter_map(|r| r.broken).collect()
    }

    /// Top of the text in its pane, in the last layout.
    #[cfg(any(test, feature = "test-support"))]
    pub fn top_margin(&self) -> Pixels {
        self.top
    }

    /// Cursor position in the text.
    pub fn position(&self) -> usize {
        self.cursor()
    }

    /// Where we are in the note: the cursor and the scroll, to come back to it.
    pub fn view(&self) -> (usize, f32) {
        (self.cursor(), self.scroll_y.into())
    }

    /// Goes back to where we were: the scroll is restored as is, not recomputed from the
    /// cursor.
    pub fn set_view(&mut self, at: usize, scroll: f32, cx: &mut Context<Self>) {
        self.more.clear();
        self.move_to(self.clamp(at), cx);
        self.scroll_y = px(scroll);
        self.reveal = false;
    }

    /// The lines of code blocks, callouts and quotes: `(start, head, foot, room above, room under)`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn block_lines(&self) -> Vec<(usize, bool, bool, f32, f32)> {
        let lines = self
            .rows
            .iter()
            .filter(|r| matches!(r.kind, Kind::Code | Kind::Fence | Kind::Quote));
        lines
            .map(|r| (r.start, r.head, r.foot, f32::from(r.pad), f32::from(r.gap)))
            .collect()
    }

    /// The headings: `(start, level, room above, line height)`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn heading_rows(&self) -> Vec<(usize, u8, f32, f32)> {
        let found = self.rows.iter().filter_map(|r| {
            if let Kind::Heading(n) = r.kind {
                Some((r.start, n, f32::from(r.pad), f32::from(r.lh)))
            } else {
                None
            }
        });
        found.collect()
    }

    /// Table dash lines that are not shown.
    #[cfg(any(test, feature = "test-support"))]
    pub fn hidden_rows(&self) -> usize {
        self.rows.iter().filter(|r| r.hidden()).count()
    }

    /// The selection, as a byte range; the caret as an empty range when nothing is selected.
    pub fn span(&self) -> Range<usize> {
        self.sel.clone()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn selected(&self) -> &str {
        &self.content[self.sel.clone()]
    }

    /// Footnote definitions of the text, recomputed when it changed.
    pub(super) fn feet(&mut self) -> &[md::FootDef] {
        if self.feet_rev != self.revision {
            self.feet = if md::count_footnotes(&self.content) == 0 {
                Vec::new()
            } else {
                md::footnotes(&self.content)
            };
            self.feet_rev = self.revision;
        }
        &self.feet
    }

    /// Version of the footnote definitions: their labels, case-insensitively, in order, and their numbers.
    /// Adding, removing or renaming a definition restyles every reference, so the layout
    /// redoes everything when it changes (positions are left out: typing above a definition
    /// must not reshuffle the whole note).
    pub(super) fn foot_hash(&self) -> u64 {
        let mut hasher = Fast::default();
        // ponytail: linear in the definitions; notes hold a handful of them.
        for def in &self.feet {
            def.label.to_lowercase().hash(&mut hasher);
            // The numbers of the references (see `Shaped::foots`) move with the order they first appear in.
            def.display.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Whether `label` names a footnote definition of the text (case-insensitive).
    pub(super) fn foot_defined(&self, label: &str) -> bool {
        let key = label.to_lowercase();
        self.feet.iter().any(|d| d.label.to_lowercase() == key)
    }

    /// The labels with a footnote definition, lowercased, for `md::footnote_flags`.
    pub(super) fn foot_keys(&self) -> Vec<String> {
        self.feet.iter().map(|d| d.label.to_lowercase()).collect()
    }

    /// The opener of the code block the line at `line_start` is in, if any. A fence without a
    /// closing one does not open a block, as in `layout`.
    fn open_fence(&self, line_start: usize) -> Option<md::Fence> {
        md::open_at(&md::blocks(&self.content), line_start)
    }

    /// Whether the line at `line_start` is inside a code block.
    fn in_code(&self, line_start: usize) -> bool {
        self.open_fence(line_start).is_some()
    }

    // ----- Search in the note -----

    // ----- Multiple cursors -----

    // ----- Moves -----

    // ----- Markdown editing -----

    // ----- Tables -----

    // ----- Block handles -----

    // ----- Completion: wikilinks and `/` commands -----

    // ----- Mouse -----

    // ----- Clipboard -----

    // ----- UTF-16 (input methods) -----

    // ----- Layout and rendering -----
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vault image is reached through `..` (sibling folder); nothing leaves the vault.
    #[test]
    fn images_stay_inside_the_vault() {
        let base = std::env::temp_dir().join(format!("inkuno-inside-{}", std::process::id()));
        let (vault, outside) = (base.join("vault"), base.join("outside.png"));
        fs::create_dir_all(vault.join("notes")).unwrap();
        fs::create_dir_all(vault.join("assets")).unwrap();
        fs::write(vault.join("assets/p.png"), "").unwrap();
        fs::write(&outside, "").unwrap();
        let notes = vault.join("notes");
        assert!(inside(&vault, &notes.join("../assets/p.png")));
        assert!(inside(&vault, &vault.join("assets/p.png")));
        assert!(!inside(&vault, &notes.join("../../outside.png")));
        assert!(!inside(&vault, &outside));
        assert!(!inside(&vault, &vault.join("absent.png")));
        // A symbolic link from the vault to the outside is not followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, vault.join("lien.png")).unwrap();
            assert!(!inside(&vault, &vault.join("lien.png")));
        }
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn history_returns_each_state() {
        let states = ["", "é", "éa", "éa\nligne", "a\nligne", "a\nligné"];
        let mut history = History::default();
        for (i, state) in states.iter().enumerate() {
            history.push(state.to_string(), i..i);
        }
        // Only the last state is kept in full.
        assert!(history.earlier.iter().all(|(_, _, own, _)| own.len() <= 2));
        for (i, state) in states.iter().enumerate().rev() {
            assert_eq!(history.pop(), Some((state.to_string(), i..i)));
        }
        assert_eq!(history.pop(), None);
    }
}
