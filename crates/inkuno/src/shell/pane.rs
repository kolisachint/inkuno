//! Panes and tabs: what each part of the window shows, which one is active, splitting and closing.
//!
//! A `Pane` is what one tab holds (a note, or a file in its place). `Shell::panes` lists every
//! tab of the window, shown or not, so what must reach every open note (saving, renames, the
//! watcher, the theme) loops over it. A `Group` is a pane as the user sees it: its tabs, in
//! order, and the one it shows.

use super::notes::html_page_root;
use super::*;

/// Width below which two panes do not fit next to the panel: it folds. No pane is made narrower.
pub(super) const MIN_PANE: Pixels = px(300.);

/// No pane is made lower: room for its tab bar and five lines of text.
pub(super) const MIN_PANE_H: Pixels = px(200.);

/// A saved tab that comes back: a file still in the vault, or a scratch note. A token an older
/// version wrote for a tool tab (`@graph`, `@calendar`) is no file and is ignored.
///
/// An HTML page comes back only where a page is a tab (`html_tabs`: macOS with the viewer). There it
/// is served from its own folder by the webview laid over the window: no process starts and the CSP
/// closes the network, so restoring it is safe. Its script cannot drive the app either: each page's
/// messages carry a secret token that only that page's script knows (`inkuno_view::embed::new_token`),
/// so a page's own scripts cannot send a shortcut or a focus request. Elsewhere opening a page starts
/// the viewer or hands the file to the system, which only a user's action may do: such a page is not
/// restored.
fn restorable(path: &Path, root: Option<&Path>, html_tabs: bool) -> bool {
    let inside = root.is_some_and(|root| path.starts_with(root));
    let page = !platform::viewer::is_html(path) || (html_tabs && html_page_root(path).is_some());
    path.is_file() && page && (platform::scratch::holds(path) || inside)
}

/// Where a tab goes: at a place in the bar of a pane, or into a new pane split off a side of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    Bar(usize, usize),
    Split(usize, Side),
}

/// Whether `many` panes at `rects` (shares of `area`) leave one less than half its minimum size;
/// not measured yet (at startup), they are not.
pub(super) fn crowded(many: bool, rects: &[layout::Rect], area: Size<Pixels>) -> bool {
    many && area.width > px(0.)
        && rects
            .iter()
            .any(|r| area.width * r.w < MIN_PANE / 2. || area.height * r.h < MIN_PANE_H / 2.)
}

/// Share of the width the left pane can take.
pub(super) const PANE_RATIO: std::ops::RangeInclusive<f32> = 0.2..=0.8;

/// What one tab holds: a note and its editor, what is shown in its place (image, diagram,
/// list page).
pub(super) struct Pane {
    /// Holds the focus as soon as one of the pane's views has it: that is what makes it active. It
    /// holds it itself when the pane only shows an image.
    pub(super) zone: FocusHandle,
    pub(super) editor: Entity<Editor>,
    /// File shown in place of the note, picked in the tree or the graph (`Shell::set_file`).
    pub(super) file: Option<FileView>,
    /// Mermaid diagram of the note, viewed large in its place.
    pub(super) figure: Option<Entity<viewer::Viewer>>,
    /// File of the open note; `None` as long as a new note is not saved.
    pub(super) path: Option<PathBuf>,
    /// The file name follows the note's title (first line).
    pub(super) synced: bool,
    /// `# …` title of the note when it was loaded: if it changes, or if it
    /// appears, the file takes its name.
    pub(super) h1: Option<String>,
    /// Name of the note when it was loaded; `None` for a new note.
    /// If its title changes, links to that name follow when it is left.
    pub(super) origin: Option<String>,
    /// The note shown is only a preview: it counts as open only
    /// once you enter it (focus or keystroke).
    pub(super) preview: bool,
    /// Folder to save the new note in; the vault by default.
    pub(super) new_dir: Option<PathBuf>,
    /// The note was created in this pane: left empty or with only a heading, its file does not stay in
    /// the vault (`Shell::drop_if_empty`).
    pub(super) fresh: bool,
    /// What the app started the new note with (the heading of a daily note, of a `[[link]]`): it is not
    /// written until something is typed, and does not count as text when the note is left.
    pub(super) draft: String,
    /// The day of a new daily note: its first save files it at that day's place (`logic::daily::path`).
    pub(super) day: Option<markdown::Date>,
    /// The folders the first save of a new daily note made: they go with it when it is dropped.
    pub(super) made: Vec<PathBuf>,
    pub(super) dirty: bool,
    /// A debounced save of the note running off the UI thread (`Shell::start_quiet_save`), if any.
    pub(super) saving: Option<super::autosave::Saving>,
    /// The changes of the note that its file text does not place (`Shell::count_unplaced_changes`),
    /// counted when the note is loaded, saved or discarded: the pill reads this, not the disk.
    pub(super) orphans: usize,
    /// The pending changes saved beside the note (`sidecar::read`), read with `orphans`: they carry the
    /// time each change was proposed, which the Review feed orders by.
    pub(super) pending_saved: Vec<inkuno_logic::pending::Entry>,
    /// Counts up each time `pending_saved` is read again: the Review feed is kept while it holds.
    pub(super) saved_version: u64,
    /// The note's file as last read or written here: what another program changed since is
    /// merged into what is typed (`Shell::take_outside`), not overwritten.
    pub(super) base: String,
    /// List page shown in place of the note.
    pub(super) listing: Option<nav::Listing>,
    /// What is shown is only a preview (arrows in the tree, graph): the history
    /// ignores it until it is opened for good.
    pub(super) peek: bool,
    /// A scratch note (Ctrl+N): its file is in the scratch folder, never in the vault, and it is
    /// written as it is typed, vault or not. Its file is made at its first text.
    pub(super) scratch: bool,
    /// A comparison tab (`versions.rs`): a read-only text of a version against the note now. It has no
    /// file: it is never saved, restored, kept in the recent notes, nor asked about when closed.
    pub(super) compare: Option<super::versions::Compare>,
    /// The Settings tab (`settings_tab.rs`): its pages in place of the note. It has no file, and no
    /// note is ever typed into it.
    pub(super) settings: Option<super::settings_tab::SettingsTab>,
    /// The Home tab (`home.rs`): the day at a glance, in place of the note. No file, no note typed in it.
    pub(super) home: Option<super::home::HomeTab>,
    /// The Tasks tab (`tasks_tab.rs`): a filter over the vault's tasks, in place of the note.
    pub(super) tasks: Option<super::tasks_tab::TasksTab>,
    /// The folder page this tab shows (v6.2), the Notes page at the vault's root.
    pub(super) folder: Option<super::folder_tab::FolderTab>,
}

/// A pane of the window: its tabs, left to right (indices in `Shell::panes`), and the one it shows.
pub(super) struct Group {
    pub(super) tabs: Vec<usize>,
    pub(super) shown: usize,
    /// The tab bar, scrolled sideways when its tabs do not fit; `seen` is the tab last brought
    /// into view, so that it is scrolled to once and the wheel stays free afterwards.
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) seen: Option<usize>,
    /// Where Back and Forward go in this pane (v6.2): the pages it showed, as they were shown.
    pub(super) hist: super::history::History,
}

impl Group {
    pub(super) fn of(tab: usize) -> Self {
        Group {
            tabs: vec![tab],
            shown: tab,
            scroll: Default::default(),
            seen: None,
            hist: Default::default(),
        }
    }
}

/// Tabs closed, most recent last, that « reopen » brings back; the oldest are forgotten.
pub(super) const CLOSED_KEPT: usize = 20;

/// A file of the vault shown in place of the note's text, which stays loaded underneath.
pub(super) struct FileView {
    pub(super) path: PathBuf,
    pub(super) kind: FileKind,
}

/// What shows the file.
#[derive(Clone)]
pub(super) enum FileKind {
    /// A picture of the vault, in its own read-only tab (`views/image_tab.rs`).
    Image(Entity<crate::views::image_tab::ImageTab>),
    /// An SVG file, in the zoomable viewer.
    Svg(Entity<viewer::Viewer>),
    /// An HTML page, in a webview laid over the tab (macOS). Restored at startup there, where it is a
    /// tab: see `restorable`.
    #[cfg(all(target_os = "macos", feature = "viewer"))]
    Html(Entity<crate::views::html_page::HtmlPage>),
}

/// The saved layout (file `panes`): the left pane's share, then each pane's tabs and the position
/// of the one it shows. Reads the two older formats too: a share then the second pane's file
/// (empty: one pane), where the first pane showed the most recent note.
pub(super) fn read_panes(text: &str) -> (Option<Node>, Vec<(Vec<PathBuf>, usize)>) {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    let ratio = |s: &str| {
        s.trim()
            .parse::<f32>()
            .ok()
            .filter(|ratio| PANE_RATIO.contains(ratio))
            .unwrap_or(0.5)
    };
    let (tree, v2) = match (first.strip_prefix("v3 "), first.strip_prefix("v2 ")) {
        (Some(tree), _) => (Some(tree), None),
        (None, Some(share)) => (None, Some(ratio(share))),
        (None, None) => {
            // Older: the first pane is left to the recent notes, the second is the line after.
            let aside = lines.next().map(str::trim).filter(|line| !line.is_empty());
            let groups: Vec<_> = aside
                .map(|path| vec![(Vec::new(), 0), (vec![PathBuf::from(path)], 0)])
                .unwrap_or_default();
            return (Some(Node::row(groups.len(), ratio(first))), groups);
        }
    };
    let groups: Vec<(Vec<PathBuf>, usize)> = lines
        .map(|line| {
            let tabs: Vec<&str> = line.split('\t').filter(|tab| !tab.is_empty()).collect();
            let shown = tabs
                .iter()
                .position(|tab| tab.starts_with('*'))
                .unwrap_or(0);
            (
                tabs.iter()
                    .map(|tab| PathBuf::from(tab.trim_start_matches('*')))
                    .collect(),
                shown,
            )
        })
        .collect();
    let node = match (tree, v2) {
        (Some(tree), _) => Node::read(tree, groups.len()),
        (None, share) => Some(Node::row(groups.len(), share.unwrap_or(0.5))),
    };
    (node, groups)
}

impl Pane {
    /// The displayed document; a file view takes precedence over the note kept underneath.
    /// Note operations and backlinks still use `path`.
    pub(super) fn displayed_path(&self) -> Option<&PathBuf> {
        self.file_path().or(self.path.as_ref())
    }

    /// Path of the file shown in place of the note.
    pub(super) fn file_path(&self) -> Option<&PathBuf> {
        self.file.as_ref().map(|file| &file.path)
    }

    #[cfg(test)]
    pub(super) fn viewer(&self) -> Option<&Entity<viewer::Viewer>> {
        match &self.file {
            Some(FileView {
                kind: FileKind::Svg(viewer),
                ..
            }) => Some(viewer),
            _ => None,
        }
    }
}

impl Shell {
    /// An empty pane: a new note in its editor.
    /// `author` is who the comments written in the pane are by: every pane gets the revisions' author.
    pub(super) fn new_pane(
        theme: Theme,
        author: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Pane {
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(theme, cx);
            editor.set_author(author);
            editor
        });
        cx.subscribe_in(&editor, window, Self::on_editor_event)
            .detach();
        Pane {
            zone: cx.focus_handle(),
            editor,
            file: None,
            figure: None,
            path: None,
            synced: true,
            h1: None,
            origin: None,
            preview: false,
            new_dir: None,
            fresh: false,
            draft: String::new(),
            day: None,
            made: Vec::new(),
            dirty: false,
            saving: None,
            orphans: 0,
            pending_saved: Vec::new(),
            saved_version: 0,
            base: String::new(),
            listing: None,
            peek: false,
            scratch: false,
            compare: None,
            settings: None,
            home: None,
            tasks: None,
            folder: None,
        }
    }

    /// The pane already showing this file, as a note (even hidden by an image) or in its place.
    pub(super) fn pane_showing(&self, path: &Path) -> Option<usize> {
        self.panes.iter().position(|pane| {
            pane.path.as_deref() == Some(path)
                || pane.file_path().map(PathBuf::as_path) == Some(path)
        })
    }

    /// Gives input to the pane: to its grid, to its list, to its note, otherwise to the pane itself.
    pub(super) fn focus_pane(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = pane.min(self.panes.len() - 1);
        self.show_active(cx);
        if let Some(figure) = &self.pane().figure {
            window.focus(&figure.focus_handle(cx), cx);
            return cx.notify();
        }
        if let Some(focus) = self.settings_focus(cx) {
            window.focus(&focus, cx);
            return cx.notify();
        }
        match (
            &self.pane().listing,
            self.pane().file.as_ref().map(|file| &file.kind),
        ) {
            (Some(listing), _) => window.focus(&listing.filter.focus_handle(cx), cx),
            (None, Some(FileKind::Svg(viewer))) => window.focus(&viewer.focus_handle(cx), cx),
            (None, Some(FileKind::Image(image))) => window.focus(&image.focus_handle(cx), cx),
            #[cfg(all(target_os = "macos", feature = "viewer"))]
            (None, Some(FileKind::Html(_))) => window.focus(&self.pane().zone, cx),
            (None, None) => window.focus(&self.pane().editor.focus_handle(cx), cx),
        }
        cx.notify();
    }

    /// The active tab has a note under what it shows (a file opened alone in its tab has none).
    pub(super) fn has_note(&self, cx: &App) -> bool {
        self.pane().path.is_some() || !self.pane().editor.read(cx).text().is_empty()
    }

    /// Input is somewhere in tab `tab`: its note, its file, its list or its figure.
    pub(super) fn tab_has_focus(&self, tab: usize, window: &Window, cx: &App) -> bool {
        let pane = &self.panes[tab];
        let file = match pane.file.as_ref().map(|file| &file.kind) {
            Some(FileKind::Svg(viewer)) => viewer.focus_handle(cx).is_focused(window),
            Some(FileKind::Image(image)) => image.focus_handle(cx).is_focused(window),
            _ => false,
        };
        file || pane.zone.is_focused(window)
            || pane.editor.focus_handle(cx).is_focused(window)
            || pane
                .settings
                .as_ref()
                .is_some_and(|page| page.focus.is_focused(window))
            || pane
                .home
                .as_ref()
                .is_some_and(|page| page.focus.is_focused(window))
            || pane
                .tasks
                .as_ref()
                .is_some_and(|page| page.focus.is_focused(window))
            || pane
                .folder
                .as_ref()
                .is_some_and(|page| page.focus.is_focused(window))
            || pane
                .figure
                .as_ref()
                .is_some_and(|figure| figure.focus_handle(cx).is_focused(window))
            || pane
                .listing
                .as_ref()
                .is_some_and(|listing| listing.filter.focus_handle(cx).is_focused(window))
    }

    /// The active tab becomes the one its pane shows (code that sets `active` itself, as the
    /// note already open elsewhere does, is followed at the next render).
    pub(super) fn show_active(&mut self, cx: &mut Context<Self>) {
        let group = self.group();
        self.show_tab(group, self.active, cx);
    }

    /// `group` shows `tab`; the tab it showed before lets go of what it laid out for the screen
    /// (`Editor::rest`), so that hidden tabs hold their text and little else. Its note is left: a
    /// title changed there renames the links to it now.
    pub(super) fn show_tab(&mut self, group: usize, tab: usize, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.groups[group].shown, tab);
        if was != tab && was < self.panes.len() {
            self.panes[was].editor.update(cx, |editor, _| editor.rest());
            self.in_pane(was, |this| this.follow_title(cx));
        }
    }

    /// The group the tab belongs to.
    pub(super) fn group_of(&self, tab: usize) -> usize {
        self.groups
            .iter()
            .position(|group| group.tabs.contains(&tab))
            .unwrap_or(0)
    }

    /// The group of the active tab.
    pub(super) fn group(&self) -> usize {
        self.group_of(self.active)
    }

    /// Gives input to the tab group `group` shows.
    pub(super) fn focus_group(
        &mut self,
        group: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(shown) = self.groups.get(group).map(|group| group.shown) {
            self.focus_pane(shown, window, cx);
        }
    }

    /// Splits the active pane on `side`: a new pane, on a new note, gets input. Refused, with a
    /// message, when one of the two would be narrower than `MIN_PANE` or lower than `MIN_PANE_H`.
    pub(super) fn add_pane(
        &mut self,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.room_beside(self.group(), side, cx) {
            return false;
        }
        if self.nav.panel == Panel::Full {
            self.nav.panel = Panel::Split;
        }
        let (group, pane) = (
            self.group(),
            Self::new_pane(self.theme, self.revision_author(), window, cx),
        );
        self.panes.push(pane);
        let tab = self.panes.len() - 1;
        self.split_off(group, side, tab);
        self.push_names_to(tab..tab + 1, cx);
        self.push_dirs(cx);
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        cx.notify();
        true
    }

    /// A new pane on `side` of `group`, holding `tab` (already in `panes`, in no group).
    fn split_off(&mut self, group: usize, side: Side, tab: usize) {
        self.layout.split(group, side, self.groups.len());
        self.groups.push(Group::of(tab));
        self.zoomed = None;
        self.active = tab;
    }

    /// Whether `group` split on `side` keeps both halves at their minimum size.
    fn fits(&self, group: usize, side: Side) -> bool {
        let area = self.pane_box.get().size;
        // Not drawn yet (at startup): nothing to measure.
        if area.width <= px(0.) {
            return true;
        }
        let rect = self
            .layout
            .rects()
            .into_iter()
            .find(|(g, _)| *g == group)
            .map_or_else(Default::default, |(_, r)| r);
        match side.axis() {
            layout::Axis::Row => area.width * rect.w / 2. >= MIN_PANE,
            layout::Axis::Column => area.height * rect.h / 2. >= MIN_PANE_H,
        }
    }

    /// The sidebar can hide to make room for the first split.
    fn may_fold(&self, side: Side) -> bool {
        side.axis() == layout::Axis::Row && self.groups.len() == 1 && self.nav.panel == Panel::Split
    }

    /// Whether `group` can be split on `side`, both halves keeping their minimum; if not, the
    /// message says why. The first split hides the sidebar when only that makes room.
    fn room_beside(&mut self, group: usize, side: Side, cx: &mut Context<Self>) -> bool {
        let fits = self.fits(group, side);
        if !fits && self.may_fold(side) {
            self.nav.panel = Panel::Hidden;
            self.nav.save();
            return true;
        }
        if !fits {
            self.say(Tone::Info, tr("No room for another pane there: make the window bigger, or close a pane", "Pas de place pour un volet de plus ici : agrandissez la fenêtre, ou fermez un volet"), cx);
        }
        fits
    }

    /// Input goes to the pane on `side` of the active one, if there is one.
    pub(super) fn focus_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.zoomed.is_none()
            && let Some(group) = self.layout.neighbour(self.group(), side)
        {
            self.focus_group(group, window, cx);
        }
    }

    /// The active tab goes to the pane on `side`, which is split off when there is none; a pane
    /// left without tabs goes.
    pub(super) fn tab_to_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let (from, tab) = (self.group(), self.active);
        let to = match self
            .layout
            .neighbour(from, side)
            .filter(|_| self.zoomed.is_none())
        {
            // Right of the tab it shows.
            Some(to) => Place::Bar(
                to,
                self.groups[to]
                    .tabs
                    .iter()
                    .position(|t| *t == self.groups[to].shown)
                    .map_or(0, |at| at + 1),
            ),
            None => Place::Split(from, side),
        };
        self.place_tab(tab, to, window, cx);
    }

    /// Whether `tab` can go to `to`: not into a pane split off its own when it is alone there (the
    /// pane would be left empty), nor into a split without room (`quiet`: without saying so).
    pub(super) fn can_place(
        &mut self,
        tab: usize,
        to: Place,
        quiet: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        match to {
            Place::Bar(group, _) => group < self.groups.len(),
            Place::Split(group, side) => {
                (group != self.group_of(tab) || self.groups[group].tabs.len() > 1)
                    && match quiet {
                        true => self.fits(group, side) || self.may_fold(side),
                        false => self.room_beside(group, side, cx),
                    }
            }
        }
    }

    /// A tab dropped on `group`: in its middle, it joins it (right of the tab shown; on its own
    /// pane, nothing changes); near an edge, a new pane split off there takes it.
    pub(super) fn drop_tab_on_pane(
        &mut self,
        tab: usize,
        group: usize,
        zone: Zone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to = match zone {
            Zone::Center if self.group_of(tab) == group => return,
            Zone::Center => Place::Bar(
                group,
                self.groups[group]
                    .tabs
                    .iter()
                    .position(|t| *t == self.groups[group].shown)
                    .map_or(0, |at| at + 1),
            ),
            Zone::Edge(side) => Place::Split(group, side),
        };
        self.place_tab(tab, to, window, cx);
    }

    /// Follows a drag over `group` (`tab` dragged, or a file from the tree): the zone under the
    /// pointer, none where the drop would be refused; redrawn only when it changes.
    pub(super) fn aim_pane(
        &mut self,
        group: usize,
        tab: Option<usize>,
        bounds: Bounds<Pixels>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let inside = bounds.contains(&at);
        let zone = inside.then(|| {
            let p = at - bounds.origin;
            layout::zone(
                f32::from(p.x),
                f32::from(p.y),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
                80.,
            )
        });
        let aim = zone
            .filter(|zone| match (*zone, tab) {
                (Zone::Center, Some(tab)) => self.group_of(tab) != group,
                (Zone::Center, None) => true,
                (Zone::Edge(side), Some(tab)) => {
                    self.can_place(tab, Place::Split(group, side), true, cx)
                }
                (Zone::Edge(side), None) => self.fits(group, side) || self.may_fold(side),
            })
            .map(|zone| (group, zone));
        // Over this pane, or leaving it: other panes keep their own aim.
        if (inside || self.pane_aim.is_some_and(|(over, _)| over == group)) && aim != self.pane_aim
        {
            self.pane_aim = aim;
            cx.notify();
        }
    }

    /// Moves `tab` to `to`, by a drag or the keys: along a bar, into another pane, or into a new
    /// pane split off a side. A pane left without tabs goes; the tab moved gets input.
    pub(super) fn place_tab(
        &mut self,
        tab: usize,
        to: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_place(tab, to, false, cx) {
            return;
        }
        // Out of its pane, which shows its neighbour.
        let from = self.group_of(tab);
        let group = &mut self.groups[from];
        let was = group.tabs.iter().position(|t| *t == tab).unwrap_or(0);
        group.tabs.remove(was);
        if let Some(&next) = group.tabs.get(was.min(group.tabs.len().saturating_sub(1))) {
            group.shown = next;
        }
        match to {
            Place::Bar(into, at) => {
                // Along its own bar, the places after it moved down by one.
                let at = if into == from && at > was { at - 1 } else { at };
                let tabs = &mut self.groups[into].tabs;
                tabs.insert(at.min(tabs.len()), tab);
                self.show_tab(into, tab, cx);
            }
            Place::Split(group, side) => self.split_off(group, side, tab),
        }
        if self.groups[from].tabs.is_empty() {
            self.groups.remove(from);
            self.layout.remove(from);
            self.zoomed = None;
        }
        self.focus_pane(tab, window, cx);
        cx.notify();
    }

    /// The active pane on the whole window, or back to all the panes.
    pub(super) fn toggle_zoom(&mut self, cx: &mut Context<Self>) {
        self.zoomed = match self.zoomed {
            None if self.groups.len() > 1 => Some(self.group()),
            _ => None,
        };
        cx.notify();
    }

    /// The pane drawn alone: the one put on the whole window, or the active one when the window
    /// leaves a pane less than half its minimum size (the layout stays for a bigger window).
    pub(super) fn alone(&self) -> Option<usize> {
        self.zoomed.or_else(|| {
            self.crowded_in(self.pane_box.get().size)
                .then(|| self.group())
        })
    }

    /// Whether the panes, laid out in `area`, leave one of them less than half its minimum size.
    pub(super) fn crowded_in(&self, area: Size<Pixels>) -> bool {
        let rects: Vec<_> = self.layout.rects().into_iter().map(|(_, r)| r).collect();
        crowded(self.groups.len() > 1, &rects, area)
    }

    /// The pane at the top right, under the window buttons (none when the right dock is there).
    pub(super) fn corner_group(&self) -> usize {
        if self.right_open() && self.right_width() > px(0.) {
            return usize::MAX;
        }
        match self.alone() {
            Some(group) => group,
            None => self
                .layout
                .rects()
                .into_iter()
                .filter(|(_, r)| r.y < 1e-3)
                .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
                .map_or(0, |(g, _)| g),
        }
    }

    /// A new tab in the active pane, right of the one shown, on a new note; it gets input.
    pub(super) fn add_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let group = self.group();
        let pane = Self::new_pane(self.theme, self.revision_author(), window, cx);
        self.panes.push(pane);
        let tab = self.panes.len() - 1;
        let at = self.groups[group]
            .tabs
            .iter()
            .position(|t| *t == self.active)
            .map_or(0, |at| at + 1);
        self.groups[group].tabs.insert(at, tab);
        self.show_tab(group, tab, cx);
        self.active = tab;
        self.push_names_to(self.active..self.active + 1, cx);
        self.push_dirs(cx);
        cx.notify();
    }

    /// The active tab holds nothing worth keeping (a preview, or a new note left or made empty):
    /// what opens next takes its place instead of a tab of its own, and an emptied note's file goes.
    pub(super) fn spare_tab(&self, cx: &App) -> bool {
        let pane = self.pane();
        // A comparison is a tab of its own: what opens next never takes its place.
        if pane.compare.is_some()
            || pane.settings.is_some()
            || pane.home.is_some()
            || pane.tasks.is_some()
            || pane.folder.is_some()
        {
            return false;
        }
        pane.preview
            || (pane.path.is_none() || pane.fresh)
                && pane.file.is_none()
                && pane.listing.is_none()
                && self.untouched(cx)
    }

    /// Whether the active tab's note is blank, or holds only what the app started it with.
    pub(super) fn untouched(&self, cx: &App) -> bool {
        let pane = self.pane();
        logic::leftover::of(pane.editor.read(cx).text(), &pane.draft)
            == logic::leftover::Leftover::Delete
    }

    /// A tab for what is about to open: the active one if it is spare, otherwise a new one.
    pub(super) fn fresh_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.spare_tab(cx) {
            self.add_tab(window, cx);
        }
    }

    /// Opens a file the way an editor does: the tab that already shows it comes to the front,
    /// otherwise it opens in a tab of its own, right of the shown one; input goes there.
    pub(super) fn open(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match self.pane_showing(path) {
            Some(tab) => {
                self.active = tab;
                // The note under a picture or a list page comes back to the front.
                if self.pane().path.as_deref() == Some(path) {
                    self.set_file(None, cx);
                    self.pane_mut().listing = None;
                }
                // Coming back to it counts as an opening: the recent notes say so.
                (self.pane_mut().peek, self.pane_mut().preview) = (false, false);
                self.touch(path);
            }
            None => {
                let spare = self.spare_tab(cx);
                if !spare {
                    self.add_tab(window, cx);
                }
                self.open_note(path, cx);
                // Nothing to show (an attachment, opened by the system; an unreadable file): the
                // new tab goes away.
                if !spare && self.pane().path.is_none() && self.pane().file.is_none() {
                    return self.close_tab(self.active, window, cx);
                }
            }
        }
        self.focus_pane(self.active, window, cx);
    }

    /// The next (or previous) tab of the active pane, round the end.
    pub(super) fn cycle_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = &self.groups[self.group()].tabs;
        let Some(at) = tabs.iter().position(|t| *t == self.active) else {
            return;
        };
        let next = if forward {
            (at + 1) % tabs.len()
        } else {
            (at + tabs.len() - 1) % tabs.len()
        };
        let tab = tabs[next];
        self.focus_pane(tab, window, cx);
    }

    /// Moves the active tab one place left or right in its bar.
    pub(super) fn move_tab(&mut self, right: bool, cx: &mut Context<Self>) {
        let group = self.group();
        let tabs = &mut self.groups[group].tabs;
        let Some(at) = tabs.iter().position(|t| *t == self.active) else {
            return;
        };
        let to = if right { at + 1 } else { at.wrapping_sub(1) };
        if to < tabs.len() {
            tabs.swap(at, to);
            cx.notify();
        }
    }

    /// Takes the tab out of the window: the indices after it shift down, a group left without a
    /// tab goes away, and a group that showed it shows its neighbour (the next one, else the last).
    pub(super) fn remove_tab(&mut self, tab: usize) {
        let (group, was_active) = (self.group_of(tab), self.active == tab);
        // Its last tab gone, the pane goes: the neighbour that takes its room gets input.
        let mut group = group;
        if self.groups[group].tabs.len() == 1 && self.groups.len() > 1 {
            let heir = [Side::Left, Side::Right, Side::Up, Side::Down]
                .into_iter()
                .find_map(|side| self.layout.neighbour(group, side));
            self.layout.remove(group);
            self.zoomed = None;
            group = heir.map_or(0, |heir| if heir > group { heir - 1 } else { heir });
        }
        // Home opened over the tabs of last time: closing it shows the one that was shown.
        let back = self.panes[tab].home.as_ref().and_then(|home| home.back);
        self.panes.remove(tab);
        let back = back.and_then(|id| self.panes.iter().position(|p| p.editor.entity_id() == id));
        let back = back.map(|t| if t >= tab { t + 1 } else { t });
        let fix = |t: usize| if t > tab { t - 1 } else { t };
        for each in &mut self.groups {
            if let Some(at) = each.tabs.iter().position(|t| *t == tab) {
                each.tabs.remove(at);
                if each.shown == tab && !each.tabs.is_empty() {
                    each.shown = match back {
                        Some(back) if each.tabs.contains(&back) => back,
                        _ => each.tabs[at.min(each.tabs.len() - 1)],
                    };
                }
            }
            each.tabs.iter_mut().for_each(|t| *t = fix(*t));
            each.shown = fix(each.shown);
            each.seen = None;
        }
        self.groups.retain(|each| !each.tabs.is_empty());
        self.active = match was_active {
            // Its group shows the neighbour now; gone with it, the pane that took its room does.
            true => self.groups[group.min(self.groups.len() - 1)].shown,
            false => fix(self.active),
        };
    }

    /// Ctrl+\: a second pane, opened on the palette to choose what goes there. A note is not
    /// shown twice, so it cannot take the one being left.
    pub(super) fn split(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_some() && self.add_pane(side, window, cx) {
            self.open_palette("", window, cx);
        }
    }

    /// Opens the file beside the active pane: in the pane on its right or its left, split off
    /// if there is none; already open, its tab receives input.
    pub(super) fn open_aside(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pane) = self.pane_showing(path) {
            return self.focus_pane(pane, window, cx);
        }
        self.zoomed = None;
        let group = self.group();
        // A pane beside (right, then left) before a new one: splitting is the last resort.
        match self
            .layout
            .neighbour(group, Side::Right)
            .or_else(|| self.layout.neighbour(group, Side::Left))
        {
            Some(beside) => self.active = self.groups[beside].shown,
            None => _ = self.add_pane(Side::Right, window, cx),
        }
        self.open_from_nav(path, window, cx);
    }

    /// A file from the tree dropped on a pane: it opens there (a folder: its list page), or
    /// in a second pane if it is dropped on the right half of the only pane.
    pub(super) fn drop_on_pane(
        &mut self,
        group: usize,
        zone: Zone,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.groups.get(group).map(|group| group.shown) else {
            return;
        };
        // Already open: its tab gets input, wherever it is (a note is open once).
        if !path.is_dir()
            && let Some(tab) = self.pane_showing(path)
        {
            return self.focus_pane(tab, window, cx);
        }
        self.active = shown;
        if let Zone::Edge(side) = zone {
            self.add_pane(side, window, cx);
        }
        match path.is_dir() {
            true => self.open_listing(path.to_path_buf(), window, cx),
            false => self.open_from_nav(path, window, cx),
        }
    }

    /// Ctrl+W: closes the tab that has input, what it holds saved first; the pane goes with
    /// its last tab, and the other takes the whole width. The last tab of the window gives way to
    /// Home; Home alone stays. A scratch note with text asks first what becomes of it (`ask_scratch`).
    pub(super) fn close_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.pane().scratch && !logic::scratch::is_blank(self.pane().editor.read(cx).text()) {
            self.ask_scratch(window, cx);
            return false;
        }
        if self.panes.len() < 2 && self.pane().home.is_some() {
            return false;
        }
        self.close_now(window, cx)
    }

    /// Saves the active tab and takes it out; a scratch note left blank is deleted with it.
    pub(super) fn close_now(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.leave(cx) {
            self.focus_pane(self.active, window, cx);
            return false;
        }
        self.drop_blank_scratch(cx);
        let last = self.panes.len() < 2;
        if last {
            // The window keeps a tab: Home takes the place of the last one.
            let tab = self.active;
            self.add_tab(window, cx);
            self.active = tab;
        }
        self.forget_active();
        // Without a folder there is no Home: the new empty note stays.
        if last && self.vault.is_some() {
            self.make_home(cx);
            self.refresh_tasks(cx);
        }
        self.focus_pane(self.active, window, cx);
        true
    }

    /// Takes the active tab out, once saved, and remembers its file for Ctrl+Alt+T.
    fn forget_active(&mut self) {
        if let Some(path) = self.pane().displayed_path().cloned() {
            self.closed.retain(|p| *p != path);
            self.closed.push(path);
            if self.closed.len() > CLOSED_KEPT {
                self.closed.remove(0);
            }
        }
        self.remove_tab(self.active);
    }

    /// Closes `tabs` one by one, as Ctrl+W does: a tab whose save fails stays open with its edits
    /// and the others close all the same. Input goes to `keep`, or to the first tab that could not
    /// close. The window keeps one tab: the last one closed gives way to Home. A
    /// closed file is never deleted (only an empty new note leaves nothing behind, as with Ctrl+W).
    pub(super) fn close_tabs(
        &mut self,
        tabs: &[usize],
        keep: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Indices shift as tabs go: each one is followed by its editor.
        let id = |this: &Self, tab: usize| this.panes.get(tab).map(|pane| pane.editor.entity_id());
        let find = |this: &Self, id| {
            this.panes
                .iter()
                .position(|pane: &Pane| pane.editor.entity_id() == id)
        };
        let targets: Vec<_> = tabs.iter().filter_map(|&tab| id(self, tab)).collect();
        let keep = keep.and_then(|tab| id(self, tab));
        let mut failed = None;
        for target in targets {
            let Some(tab) = find(self, target) else {
                continue;
            };
            self.active = tab;
            // Already Home, alone in the window: nothing to close.
            if self.panes.len() == 1 && self.pane().home.is_some() {
                continue;
            }
            if !self.leave(cx) {
                failed.get_or_insert(target);
                continue;
            }
            self.drop_blank_scratch(cx);
            let last = self.panes.len() == 1;
            if last {
                self.add_tab(window, cx);
                self.active = find(self, target).unwrap_or(tab);
            }
            self.forget_active();
            if last && self.vault.is_some() {
                // The window keeps a tab: Home takes the place of the last one.
                self.make_home(cx);
                self.refresh_tasks(cx);
            }
        }
        let to = failed
            .or(keep)
            .and_then(|id| find(self, id))
            .unwrap_or(self.active);
        self.focus_pane(to, window, cx);
    }

    /// A window owns every tab: no view may be discarded until all writes have succeeded.
    pub(super) fn may_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        for tab in 0..self.panes.len() {
            if !self.in_pane(tab, |this| this.flush_one(cx)) {
                self.focus_pane(tab, window, cx);
                return false;
            }
        }
        self.each_pane(|this| {
            this.follow_title(cx);
            this.drop_if_empty(cx);
            this.drop_blank_scratch(cx);
        });
        self.publish(cx);
        true
    }

    /// Ctrl+Alt+T: the last closed tab comes back, in a new tab of the active pane; what was
    /// deleted or moved since is skipped.
    pub(super) fn reopen_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(path) = self.closed.pop() {
            if path.exists() {
                return self.open_from_nav(&path, window, cx);
            }
        }
    }

    /// Opens the tabs saved last time (`read_panes`), those whose file is still in the vault; a
    /// first pane left without any shows the most recent note, as before tabs, unless the window
    /// was saved (`current`, the format of now) with all its files closed: a new empty note then.
    pub(super) fn restore_panes(
        &mut self,
        tree: Option<Node>,
        saved: Vec<(Vec<PathBuf>, usize)>,
        current: bool,
        root: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut seen = std::collections::HashSet::new();
        // Where a page is a tab: the same condition that makes `open_html_tab` open one (the tests
        // record the viewer's request instead, so their pages are not restored).
        let html_tabs = cfg!(all(target_os = "macos", feature = "viewer", not(test)));
        let mut groups: Vec<(Vec<PathBuf>, usize)> = saved
            .into_iter()
            .map(|(tabs, shown)| {
                let want = tabs.get(shown).cloned();
                // A file open twice (edited by hand) keeps its first tab: a note is open once.
                let tabs: Vec<PathBuf> = tabs
                    .into_iter()
                    .filter(|p| restorable(p, root, html_tabs) && seen.insert(p.clone()))
                    .collect();
                let shown = want
                    .and_then(|want| tabs.iter().position(|p| *p == want))
                    .unwrap_or(0);
                (tabs, shown)
            })
            .collect();
        if groups.is_empty() {
            groups.push((Vec::new(), 0));
        }
        if groups[0].0.is_empty() && !current {
            groups[0]
                .0
                // The same rule as a tab: a recent HTML page must not start the viewer at launch.
                .extend(
                    self.recent
                        .iter()
                        .find(|p| !seen.contains(*p) && restorable(p, root, html_tabs))
                        .cloned(),
                );
        }
        // A tree that does not match the panes (edited by hand) gives way to a row of them.
        let mut tree = tree
            .filter(|tree| tree.panes().len() == groups.len())
            .unwrap_or_else(|| Node::row(groups.len(), 0.5));
        let mut kept = 0;
        for (n, (tabs, shown)) in groups.into_iter().enumerate() {
            if n > 0 {
                // Nothing left to show: the pane goes, its neighbours take its room.
                if tabs.is_empty() {
                    tree.remove(kept);
                    continue;
                }
                let pane = Self::new_pane(self.theme, self.revision_author(), window, cx);
                self.panes.push(pane);
                self.active = self.panes.len() - 1;
                self.groups.push(Group::of(self.active));
                self.push_names_to(self.active..self.active + 1, cx);
            }
            kept += 1;
            let mut opened = Vec::new();
            for (i, path) in tabs.iter().enumerate() {
                if i > 0 {
                    self.add_tab(window, cx);
                }
                // An HTML page opens as a tab of its own, as a user's open does. `restorable` ran the
                // same test as `open_html_tab` (`html_page_root`), so the open cannot fail here.
                if html_tabs && platform::viewer::is_html(path) {
                    self.open_html_tab(path, cx);
                } else {
                    self.open_note(path, cx);
                }
                opened.push(self.active);
            }
            if let Some(&tab) = opened.get(shown) {
                self.active = tab;
                self.show_active(cx);
            }
        }
        self.layout = tree;
        self.focus_group(0, window, cx);
    }

    /// The pane layout, as it is saved: a version line with the tree (`Node::write`), then one
    /// line per pane, its tabs separated by tabulations, the shown one marked with `*`. New notes
    /// not saved yet have no file and are left out.
    pub(super) fn panes_state(&self) -> String {
        let mut state = format!("v3 {}\n", self.layout.write());
        for group in &self.groups {
            let marked = self.saved_shown(group);
            let tabs: Vec<String> = group
                .tabs
                .iter()
                .filter_map(|&tab| {
                    let pane = &self.panes[tab];
                    let path = pane.displayed_path()?.display().to_string();
                    Some(format!(
                        "{}{path}",
                        if Some(tab) == marked { "*" } else { "" }
                    ))
                })
                .collect();
            state.push_str(&tabs.join("\t"));
            state.push('\n');
        }
        state
    }

    /// The tab of `group` that the saved layout marks as shown (`*`). A comparison has no note, so it
    /// is not saved: while one is shown, the note it compares is marked if it is a tab of the group,
    /// else the nearest tab that holds a note (the left one on a tie). Home is not saved either: the
    /// tab it came over is marked, else the nearest one. `None` when no tab is saved.
    fn saved_shown(&self, group: &Group) -> Option<usize> {
        let shown = group.shown;
        let saved = |tab: &usize| self.panes[*tab].displayed_path().is_some();
        if let Some(home) = self.panes[shown].home.as_ref() {
            // Home is not saved (it always opens first): the tab it came over is marked instead.
            let back = home.back.and_then(|id| {
                group
                    .tabs
                    .iter()
                    .copied()
                    .find(|tab| self.panes[*tab].editor.entity_id() == id && saved(tab))
            });
            if back.is_some() {
                return back;
            }
        } else {
            let Some(compare) = self.panes[shown].compare.as_ref() else {
                return Some(shown);
            };
            if let Some(tab) = group
                .tabs
                .iter()
                .copied()
                .find(|tab| self.panes[*tab].path.as_ref() == Some(&compare.note) && saved(tab))
            {
                return Some(tab);
            }
        }
        let at = group.tabs.iter().position(|tab| *tab == shown)?;
        group
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| saved(tab))
            .min_by_key(|(i, _)| (i.abs_diff(at), *i > at))
            .map(|(_, tab)| *tab)
    }

    /// Does `act` in pane `pane`, as if it were the active one, then goes back to the active one.
    pub(super) fn in_pane<R>(&mut self, pane: usize, act: impl FnOnce(&mut Self) -> R) -> R {
        let active = std::mem::replace(&mut self.active, pane);
        let done = act(self);
        // The pane may have been closed in the meantime.
        self.active = active.min(self.panes.len() - 1);
        done
    }

    /// Does `act` in each pane, in turn.
    pub(super) fn each_pane(&mut self, mut act: impl FnMut(&mut Self)) {
        for pane in 0..self.panes.len() {
            self.in_pane(pane, &mut act);
        }
    }

    /// Shows `file` in the active pane in place of its note, or the note again (`None`).
    pub(super) fn set_file(&mut self, file: Option<FileView>, _cx: &mut Context<Self>) -> bool {
        // A file that takes the note's place takes the input too: left in the editor, `render` would
        // hand the pane back to the note (its focus means "the note is back"). A preview keeps the input.
        if file
            .as_ref()
            .is_some_and(|new| self.pane().file_path() != Some(&new.path))
            && !self.pane().peek
        {
            self.grab = true;
        }
        self.pane_mut().file = file;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_tool_tokens_read_but_do_not_restore() {
        // A layout of an older version with a tool tab (`@graph`): it still reads, and
        // restoring ignores the token (only files come back).
        let (_, groups) = read_panes("v3 0\n@graph\n");
        assert_eq!(groups, vec![(vec![PathBuf::from("@graph")], 0)]);
        let root = std::env::temp_dir().join(format!("inkuno-panes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let note = root.join("Note.md");
        std::fs::write(&note, "# Note\n").unwrap();
        assert!(restorable(&note, Some(&root), false));
        assert!(!restorable(&note, None, false));
        assert!(!restorable(&root.join("@graph"), Some(&root), false));
        assert!(!restorable(Path::new("@calendar"), Some(&root), false));
        assert!(!restorable(&root.join("Missing.md"), Some(&root), false));
        // Where pages are not tabs, an HTML page is not restored: no viewer window, no system application.
        let page = root.join("page.html");
        std::fs::write(&page, "<h1>Page</h1>").unwrap();
        assert!(!restorable(&page, Some(&root), false));
        assert!(!restorable(&page, None, false));
        // Where pages are tabs, a page of the folder comes back, and only one under a root.
        assert!(restorable(&page, Some(&root), true));
        assert!(!restorable(&page, None, true));
        assert!(!restorable(&root.join("Missing.html"), Some(&root), true));
        assert!(restorable(&note, Some(&root), true));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn saved_panes_read_in_every_format() {
        let read = |text: &str| {
            let (tree, groups) = read_panes(text);
            (tree.map(|tree| tree.write()), groups)
        };
        let one = |path: &str| (vec![PathBuf::from(path)], 0);
        assert_eq!(read(""), (Some("0".into()), vec![]));
        // Before tabs: a share, then the second pane's note.
        assert_eq!(read("0.4\n\n"), (Some("0".into()), vec![]));
        assert_eq!(
            read("0.4\n/v/B.md\n"),
            (
                Some("row(0.4 0, 0.6 1)".into()),
                vec![(vec![], 0), one("/v/B.md")]
            )
        );
        // Tabs in a row of panes: a share out of range gives way to halves, the tabs stay.
        assert_eq!(
            read("v2 7\n/v/A.md\t*/v/B c.md\n*/v/D.md\n"),
            (
                Some("row(0.5 0, 0.5 1)".into()),
                vec![
                    (
                        vec![PathBuf::from("/v/A.md"), PathBuf::from("/v/B c.md")],
                        1
                    ),
                    one("/v/D.md")
                ]
            )
        );
        // No mark: the first tab is shown; an empty line is a pane whose notes were all new.
        assert_eq!(
            read("v2 0.5\n/v/A.md\n\n"),
            (
                Some("row(0.5 0, 0.5 1)".into()),
                vec![one("/v/A.md"), (vec![], 0)]
            )
        );
        // The tree: read as written; one that does not match the panes, or does not read, is none.
        let three = "/v/A.md\n/v/B.md\n/v/C.md\n";
        assert_eq!(
            read(&format!("v3 row(0.5 0, 0.5 col(0.3 1, 0.7 2))\n{three}")).0,
            Some("row(0.5 0, 0.5 col(0.3 1, 0.7 2))".into())
        );
        assert_eq!(read(&format!("v3 row(0.5 0, 0.5 1)\n{three}")).0, None);
        assert_eq!(
            read(&format!("v3 grid(0.5 0, 0.5 1, 2)\n{three}")),
            (None, vec![one("/v/A.md"), one("/v/B.md"), one("/v/C.md")])
        );
        // Shares that do not sum to one are brought back.
        assert_eq!(
            read("v3 row(0.3 0, 0.1 1)\n/v/A.md\n/v/B.md\n").0,
            Some("row(0.75 0, 0.25 1)".into())
        );
    }
}
