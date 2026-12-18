//! The side panel as the shell drives it: its band, tree, recent notes, outline, search and list
//! pages, context menu and file operations.

use crate::{
    lang::tr,
    logic::markdown::{self},
    platform::vault,
    ui::components::icon_button::band_button,
    ui::widgets::tip,
    views::palette::{Palette, PaletteEvent},
};
use gpui::{
    ClickEvent, Context, CursorStyle, Div, Focusable, MouseButton, MouseDownEvent, Pixels,
    ScrollStrategy, Stateful, Window, div, point, prelude::*, px, svg, uniform_list,
};
use std::{
    collections::HashSet,
    hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash, Hasher},
    ops::Range,
    path::{Path, PathBuf},
};

use super::render::PILL_ROOM;
use super::*;
use crate::ui::assets::ICON_SET;
use crate::ui::components::nav_row::nav_row;
use crate::ui::theme::{BAND, BAND_HIDDEN, LIGHTS_ROOM};
use crate::views::nav::*;

/// A view in sight is a small sheet laid under its button: the ground colour, lifted.
fn on_sheet(b: Stateful<Div>, on: bool, t: Theme) -> Stateful<Div> {
    b.rounded(t.large())
        .when(on, |d| d.bg(t.bg).shadow(t.lifted()))
}

impl Shell {
    /// Shows the tool where it lives (its dock, alone unless it is stacked there already)
    /// and gives it the keys. Asking again for a tool in sight hides it (from the keyboard:
    /// only if it already has the keys); the last one of the left dock folds the panel.
    pub(super) fn show_nav(
        &mut self,
        mode: Mode,
        toggle: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = self.nav.focus.contains_focused(window, cx) && self.nav.mode == mode;
        if self.docked(mode) && (toggle || keys) {
            return self.hide_tool(mode, window, cx);
        }
        self.put_tool(mode);
        // The versions are read again each time their panel is shown.
        if mode == Mode::Versions {
            self.versions_stale = true;
            self.sync_versions(cx);
        }
        self.nav.reveal = true;
        window.focus(&self.nav.focus, cx);
        self.settle_nav(window, cx);
    }

    /// `app::ToggleOutline` (chord and palette): shows the outline view of the right panel; a press while it
    /// is shown hides the panel.
    pub(super) fn toggle_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.docked(Mode::Outline) {
            return self.hide_tool(Mode::Outline, window, cx);
        }
        self.show_view(Mode::Outline, window, cx);
    }

    /// One view of the right panel, alone, and the panel open on it (`Ctrl+Alt+1..4`, the palette, the
    /// switcher). The other views are not closed, only not shown. The keys go to the view; the Assistant's
    /// field takes them.
    pub(super) fn show_view(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.nav.panel == Panel::Full {
            self.nav.panel = Panel::Split;
        }
        self.put_tool(mode);
        // The feed is current before its view's callers read it (a pick, a comment's card).
        self.refresh_review(cx);
        // The versions are read again each time their view is shown.
        if mode == Mode::Versions {
            self.versions_stale = true;
            self.sync_versions(cx);
        }
        self.nav.reveal = true;
        // After the settle: with the left panel hidden, it hands the keys to the note; a view keeps them.
        self.settle_nav(window, cx);
        match mode {
            Mode::Assistant => window.focus(&self.assistant.field.focus_handle(cx), cx),
            _ => window.focus(&self.nav.focus, cx),
        }
        cx.notify();
    }

    /// Opens `mode` in its dock without moving the keys: for a result that comes in while the person may be
    /// typing (the assistant's), so the note keeps the focus. `show_view` gives the keys to the view.
    pub(super) fn show_view_quiet(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.nav.panel == Panel::Full {
            self.nav.panel = Panel::Split;
        }
        self.put_tool(mode);
        self.refresh_review(cx);
        self.nav.reveal = true;
        self.nav.save();
        cx.notify();
    }

    /// The band's toggle and `ToggleRightPanel`: the panel shown on its view, or hidden (the view it showed
    /// is remembered for the next time).
    pub(super) fn toggle_right_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.right_open() {
            true => {
                let shown = self
                    .nav
                    .right_shown
                    .first()
                    .copied()
                    .unwrap_or(self.nav.right_view);
                self.hide_tool(shown, window, cx)
            }
            false => {
                let view = self.nav.right_view;
                self.show_view(view, window, cx)
            }
        }
    }

    /// The tools drawn in the left dock (or the right one), top to bottom: those shown there that
    /// live there.
    pub(super) fn dock_tools(&self, right: bool) -> Vec<Mode> {
        let shown = if right {
            &self.nav.right_shown
        } else {
            &self.nav.left_shown
        };
        shown
            .iter()
            .copied()
            .filter(|m| self.nav.right.contains(m) == right)
            .collect()
    }

    pub(super) fn left_open(&self) -> bool {
        self.nav.panel != Panel::Hidden && !self.dock_tools(false).is_empty()
    }

    pub(super) fn right_open(&self) -> bool {
        self.nav.panel != Panel::Full && !self.dock_tools(true).is_empty()
    }

    /// The tool is drawn in a dock that is open. The scratch section sits under the tree whenever
    /// the left panel is open.
    pub(super) fn docked(&self, mode: Mode) -> bool {
        if mode == Mode::Scratch {
            return self.left_open();
        }
        self.left_open() && self.dock_tools(false).contains(&mode)
            || self.right_open() && self.dock_tools(true).contains(&mode)
    }

    /// The tool's view comes into `Nav` and its dock opens on it: alone, as the panel always did,
    /// unless it is already shown there with others.
    pub(super) fn put_tool(&mut self, mode: Mode) {
        // The scratch notes are a section under the tree, not a tool of the stack: asking for them
        // opens the section.
        if mode == Mode::Scratch {
            if self.nav.panel == Panel::Hidden {
                self.nav.panel = Panel::Split;
            }
            self.nav.folded.remove(&mode);
            self.nav.activate(mode);
            return;
        }
        // The selection is shared by the panels: a version chosen in the Versions view is not a row of the
        // tree, and a tree row is not a version. Entering or leaving the view drops it (the rendering swaps
        // the views in and out, which must not).
        if self.nav.mode != mode && (self.nav.mode == Mode::Versions || mode == Mode::Versions) {
            self.nav.sel = None;
            self.nav.marked.clear();
        }
        let right = self.nav.right.contains(&mode);
        if !self.docked(mode) {
            match right {
                true => self.nav.right_shown = vec![mode],
                false => self.nav.left_shown = vec![mode],
            }
        }
        if right {
            self.nav.right_view = mode;
        }
        if !right && self.nav.panel == Panel::Hidden {
            self.nav.panel = Panel::Split;
        }
        self.nav.folded.remove(&mode);
        self.nav.activate(mode);
    }

    /// The tool leaves its dock's stack; the last one of the left dock hides the panel instead, so
    /// that it comes back the same.
    pub(super) fn hide_tool(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        // The scratch section is never taken out of the sidebar: hiding it folds it down to its header.
        if mode == Mode::Scratch {
            self.nav.folded.insert(mode);
            return self.settle_nav(window, cx);
        }
        let right = self.nav.right.contains(&mode);
        let had_focus = self.nav.focus.contains_focused(window, cx);
        match right {
            true => self.nav.right_shown.retain(|m| *m != mode),
            false if self.dock_tools(false) == [mode] => self.nav.panel = Panel::Hidden,
            false => self.nav.left_shown.retain(|m| *m != mode),
        }
        // The keys go to another tool in sight, or back to the note.
        match self
            .dock_tools(right)
            .first()
            .or(self.dock_tools(!right).first())
            .copied()
            .filter(|m| self.docked(*m))
        {
            Some(next) if had_focus => self.nav.activate(next),
            _ if had_focus => window.focus(&self.pane().editor.focus_handle(cx), cx),
            _ => {}
        }
        self.settle_nav(window, cx);
    }

    /// A tool stacked in a dock folds down to its header, or unfolds.
    pub(super) fn fold_tool(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if !self.nav.folded.remove(&mode) {
            self.nav.folded.insert(mode);
        }
        self.nav.save();
        cx.notify();
    }

    /// Width of the right dock: the one it was given, as long as the panes keep `MIN_PANE`; none
    /// (the dock hides) when even 160 px would take it from them.
    /// The right dock is on screen: open, and with the room its width needs (`render_right_dock`).
    pub(super) fn right_dock_drawn(&self) -> bool {
        self.right_open() && self.right_width() > px(0.)
    }

    pub(super) fn right_width(&self) -> Pixels {
        let left = if self.left_open() && self.nav.panel == Panel::Split {
            self.split_width() + DIVIDER
        } else {
            px(0.)
        };
        let room = self.nav.total - left - DIVIDER - pane::MIN_PANE;
        match room < px(160.) {
            true => px(0.),
            false => self.nav.right_w.clamp(px(160.), room),
        }
    }

    /// The right dock's border follows the pointer.
    pub(super) fn drag_right(&mut self, x: Pixels, cx: &mut Context<Self>) {
        self.nav.right_w = (self.nav.left + self.nav.total - x).max(px(160.));
        cx.notify();
    }

    /// The outline row at `at`: the cursor jumps there and the note takes the keys back.
    pub(super) fn outline_go(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.pane().editor.update(cx, |e, cx| e.jump(at, true, cx));
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn toggle_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.nav.panel = match self.nav.panel {
            Panel::Full => Panel::Split,
            _ => Panel::Full,
        };
        self.settle_nav(window, cx);
    }

    /// Ctrl+B: the left dock shown or hidden. Hidden, it is gone and the note takes its room (the
    /// same state as the last tool closed by hand, saved in the layout file); shown, it reopens on
    /// the tool it last showed, the tree if none. The keys stay where they are: the note keeps them.
    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.left_open() {
            true => self.nav.panel = Panel::Hidden,
            false => {
                if self.dock_tools(false).is_empty() {
                    self.put_tool(Mode::Tree);
                }
                self.nav.panel = Panel::Split;
            }
        }
        self.settle_nav(window, cx);
    }

    /// After a panel change: focus leaves what is no longer
    /// shown, and the layout is saved.
    pub(super) fn settle_nav(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.nav.dragging, self.nav.right_dragging) = (false, false);
        let editor = self.pane().editor.focus_handle(cx);
        match self.nav.panel {
            // The left panel hidden, the keys stay with the right dock if it shows a tool (versions, outline).
            Panel::Hidden if self.nav.focus.contains_focused(window, cx) && !self.right_open() => {
                window.focus(&editor, cx)
            }
            Panel::Full if editor.is_focused(window) => window.focus(&self.nav.focus, cx),
            _ => {}
        }
        self.nav.save();
        cx.notify();
    }

    /// Width of the panel open beside the note: the one it was given, as long as the note
    /// (`NOTE_MIN`) and what is reserved to its right keep their room.
    pub(super) fn split_width(&self) -> Pixels {
        let room = self.nav.total - DIVIDER;
        let floor = px(120.);
        match self.nav.list_w {
            w if w == px(0.) => room / 2.,
            // The width it starts at (Quiet: 240 px); a width the user dragged is kept.
            w if w == LIST_W => self.default_list_w().min(room - NOTE_MIN).max(floor),
            w => w.min(room - NOTE_MIN).max(floor),
        }
    }

    /// The width the sidebar starts at: 240 px.
    pub(super) fn default_list_w(&self) -> Pixels {
        px(240.)
    }

    /// The separator follows the pointer; at the ends, one side collapses.
    pub(super) fn drag_nav(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let x = x - self.nav.left;
        let room = self.nav.total;
        self.nav.panel = if x < px(100.) {
            Panel::Hidden
        } else if x > room - px(140.) {
            Panel::Full
        } else {
            self.nav.list_w = x;
            Panel::Split
        };
        cx.notify();
    }

    /// Hash of everything the panel's rows depend on: recomputing them
    /// costs ten times more than checking they are still right.
    pub(super) fn rows_source(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let open = self
            .nav
            .open
            .iter()
            .map(|dir| BuildHasherDefault::<DefaultHasher>::default().hash_one(dir))
            .fold(0u64, u64::wrapping_add);
        (
            self.nav.mode,
            self.nav.panel == Panel::Hidden,
            &self.vault,
            &self.dirs,
            &self.images,
            open,
        )
            .hash(&mut hasher);
        if self.nav.mode == Mode::Recent {
            self.recent.hash(&mut hasher);
        }
        if self.nav.mode == Mode::Scratch {
            self.scratch_rev.hash(&mut hasher);
        }
        if self.nav.mode == Mode::Versions {
            self.versions_rev.hash(&mut hasher);
        }
        for note in &self.notes {
            (&note.path, &note.name).hash(&mut hasher);
        }
        hasher.finish()
    }

    pub(super) fn nav_rows(&self) -> Vec<Row> {
        // Scratch notes are no vault's: their list needs none.
        if self.nav.mode == Mode::Scratch {
            return self.scratch_rows();
        }
        if self.nav.mode == Mode::Versions {
            return self.version_rows();
        }
        let Some(root) = &self.vault else {
            return Vec::new();
        };
        match self.nav.mode {
            Mode::Tree => tree_rows(root, &self.notes, &self.dirs, &self.images, &self.nav.open),
            Mode::Search
            | Mode::Outline
            | Mode::Scratch
            | Mode::Review
            | Mode::Versions
            | Mode::Assistant => Vec::new(),
            Mode::Recent => self
                .by_recency()
                .into_iter()
                .map(|n| Row {
                    path: n.path.clone(),
                    name: n.name.clone(),
                    depth: 0,
                    dir: None,
                })
                .collect(),
        }
    }

    pub(super) fn selected_row(&self) -> Option<usize> {
        let sel = self.nav.sel.as_ref()?;
        self.nav.rows.iter().position(|r| r.path == *sel)
    }

    /// Selects the row; a note shows as a preview if it has room.
    pub(super) fn nav_select(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.nav.rows.get(ix) else {
            return;
        };
        let (path, is_note) = (row.path.clone(), row.dir.is_none());
        self.nav.marked.clear();
        self.nav.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        // A version is not a note to preview: it is compared by Enter or a click. An attachment is
        // not either: a preview would open it (an HTML page in the viewer, others in the system's
        // application), so only an explicit open does.
        if is_note
            && !platform::vault::is_attachment(&path)
            && self.nav.panel == Panel::Split
            && self.nav.mode != Mode::Versions
        {
            self.preview_note(&path, window, cx);
        }
        self.nav.sel = Some(path);
        self.nav.reveal = false;
        cx.notify();
    }

    /// Ctrl+click adds the row to the selection or removes it; Shift+click
    /// selects everything since the last chosen row.
    pub(super) fn nav_mark(&mut self, ix: usize, extend: bool, cx: &mut Context<Self>) {
        let Some(path) = self.nav.rows.get(ix).map(|r| r.path.clone()) else {
            return;
        };
        let marked = &mut self.nav.marked;
        if extend {
            let from = self
                .nav
                .sel
                .as_ref()
                .and_then(|sel| self.nav.rows.iter().position(|r| r.path == *sel))
                .unwrap_or(ix);
            *marked = self.nav.rows[from.min(ix)..=from.max(ix)]
                .iter()
                .map(|r| r.path.clone())
                .collect();
            self.nav.sel.get_or_insert(path);
        } else {
            // The row already selected is part of the batch.
            if marked.is_empty() {
                marked.extend(self.nav.sel.take());
            }
            if !marked.remove(&path) {
                marked.insert(path.clone());
            }
            // Removed, it leaves its chosen-row place to another of the batch.
            let other = self
                .nav
                .rows
                .iter()
                .map(|r| &r.path)
                .find(|p| marked.contains(*p))
                .cloned();
            self.nav.sel = if marked.contains(&path) {
                Some(path)
            } else {
                other.or(Some(path))
            };
        }
        cx.notify();
    }

    /// What an action on `target` aims at: the whole multiple selection if it
    /// is part of it, in panel order, without what a targeted folder already contains.
    pub(super) fn targets(&self, target: &Path) -> Vec<PathBuf> {
        let marked = &self.nav.marked;
        if !marked.contains(target) {
            return vec![target.to_path_buf()];
        }
        let mut seen = HashSet::new();
        let rows = self.nav.rows.iter().map(|r| &r.path);
        rows.filter(|p| {
            marked.contains(*p)
                && !p.ancestors().skip(1).any(|a| marked.contains(a))
                && seen.insert(*p)
        })
        .cloned()
        .collect()
    }

    pub(super) fn nav_step(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.nav.rows.len().saturating_sub(1);
        let ix = match self.selected_row() {
            Some(ix) if down => (ix + 1).min(last),
            Some(ix) => ix.saturating_sub(1),
            None => 0,
        };
        self.nav_select(ix, window, cx);
    }

    /// Enter or double-click: opens the note for good, or toggles the folder.
    pub(super) fn nav_activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.nav.rows.get(ix) else {
            return;
        };
        let path = row.path.clone();
        if self.nav.mode == Mode::Versions {
            return self.compare_version(&path, window, cx);
        }
        self.nav.marked.clear();
        if row.dir.is_some() {
            if !self.nav.open.remove(&path) {
                self.nav.unfold(path.clone());
            }
            self.nav.sel = Some(path);
            cx.notify();
        } else {
            self.open_from_nav(&path, window, cx);
        }
    }

    /// Opens the note and puts focus in it; the note gets its place back if the
    /// panel took the whole window.
    pub(super) fn open_from_nav(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(path, window, cx);
        if self.nav.panel == Panel::Full {
            self.nav.panel = Panel::Split;
        }
        // An image shows in place of the note, and the panel keeps control.
        if self.pane().file.is_none() {
            window.focus(&self.pane().editor.focus_handle(cx), cx)
        }
        self.settle_nav(window, cx);
    }

    /// Left/right in the tree: collapse or expand, otherwise go up or down.
    pub(super) fn nav_fold(&mut self, unfold: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected_row() else {
            return self.nav_step(true, window, cx);
        };
        let row = self.nav.rows[ix].clone();
        match (row.dir, unfold) {
            (Some(false), true) => {
                self.nav.unfold(row.path);
            }
            (Some(true), false) => {
                self.nav.open.remove(&row.path);
            }
            (_, true) => return self.nav_step(true, window, cx),
            (_, false) => {
                let parent = row.path.parent();
                if let Some(up) = self
                    .nav
                    .rows
                    .iter()
                    .position(|r| Some(r.path.as_path()) == parent)
                {
                    return self.nav_select(up, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Collapses all the tree's folders; if they already are, expands them all.
    pub(super) fn fold_all(&mut self) {
        if self.all_folded() {
            self.nav.open = self.dirs.iter().cloned().collect();
        } else {
            self.nav.open.clear();
        }
    }

    /// No vault folder is expanded. `open` also keeps the parents of the
    /// vault itself, hence the folder-by-folder test.
    pub(super) fn all_folded(&self) -> bool {
        !self.dirs.iter().any(|d| self.nav.open.contains(d))
    }

    /// Asks for a name in an input field, then calls `then` with that name cleaned up.
    pub(crate) fn ask(
        &mut self,
        label: impl Into<String>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let theme = self.theme;
        // Focus goes back where it was, so F2 from the editor returns to the editor.
        let back = window.focused(cx);
        let prompt = cx.new(|cx| Palette::prompt(label, text, theme, cx));
        cx.subscribe_in(&prompt, window, move |this, _, event, window, cx| {
            this.palette = None;
            match &back {
                Some(back) => window.focus(back, cx),
                None => window.focus(&this.nav.focus, cx),
            }
            if let PaletteEvent::Submit(text) = event
                && let Some(name) = vault::clean_name(text)
            {
                then(this, name, window, cx);
            }
            cx.notify();
        })
        .detach();
        window.focus(&prompt.focus_handle(cx), cx);
        self.palette = Some(prompt);
        cx.notify();
    }

    /// Closes the icon grid, if it is open, and gives the focus back.
    pub(super) fn close_icons(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(back) = self.icon_pick.take().and_then(|pick| pick.back) {
            window.focus(&back, cx);
        }
        cx.notify();
    }

    /// Gives cell `i` of the grid (0: no icon) to the item, and closes the grid.
    fn pick_icon(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.icon_pick.as_ref().map(|pick| pick.path.clone()) else {
            return;
        };
        self.close_icons(window, cx);
        let name = i
            .checked_sub(1)
            .and_then(|i| ICON_SET.get(i))
            .map(|(file, _)| &file[2..file.len() - 4]);
        self.set_icon(path, name, cx)
    }

    /// Arrows (eight cells a row), Home, End, Enter and Space in the icon grid.
    fn icons_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let n = ICON_SET.len() + 1;
        let Some(pick) = self.icon_pick.as_mut() else {
            return false;
        };
        let at = pick.chosen;
        pick.chosen = match key {
            "right" => (at + 1) % n,
            "left" => (at + n - 1) % n,
            "down" => (at + 8).min(n - 1),
            "up" => at.saturating_sub(8),
            "home" => 0,
            "end" => n - 1,
            "enter" | "space" => {
                self.pick_icon(at, window, cx);
                return true;
            }
            _ => return false,
        };
        cx.notify();
        true
    }

    /// Icon grid, opened from the menu: a click or Enter gives the icon, the cross removes it,
    /// a click elsewhere or Esc closes it.
    pub(super) fn render_icons(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let IconPick {
            at, path, chosen, ..
        } = self.icon_pick.as_ref()?;
        let (at, chosen) = (*at, *chosen);
        let t = self.theme;
        let mine = self.icons.get(path).cloned();
        let pick =
            |i: usize, file: &'static str, name: Option<&'static str>, cx: &mut Context<Self>| {
                band_button(
                    ("icon", i),
                    file,
                    name.is_some() && name == mine.as_deref(),
                    t,
                )
                .when(i == chosen, |d| d.border_2().border_color(t.accent))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.pick_icon(i, window, cx)
                    }),
                )
            };
        let mut cells = vec![pick(0, "close.svg", None, cx)];
        cells.extend(
            ICON_SET
                .iter()
                .enumerate()
                .map(|(i, (file, _))| pick(i + 1, file, Some(&file[2..file.len() - 4]), cx)),
        );
        // Eight per row; the grid stays in the window, like the menu.
        let view = window.viewport_size();
        let (width, height) = (
            px(8. * 30. - 2. + 12.),
            px(cells.len().div_ceil(8) as f32 * 30. - 2. + 12.),
        );
        let at = point(
            (at.x - self.nav.left).min(view.width - self.nav.left * 2. - width - t.px(8.)),
            (at.y - self.nav.left).min(view.height - self.nav.left * 2. - height - t.px(8.)),
        );
        let close = cx.listener(|this: &mut Self, _: &MouseDownEvent, window, cx| {
            this.close_icons(window, cx)
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, close)
                .child(
                    div()
                        .debug_selector(|| "icons".into())
                        .track_focus(&self.menu_focus)
                        .key_context("Menu")
                        .on_action(cx.listener(|this, _: &CloseHelp, window, cx| {
                            this.close_icons(window, cx)
                        }))
                        .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, window, cx| {
                            if !e.keystroke.modifiers.modified()
                                && this.icons_key(&e.keystroke.key, window, cx)
                            {
                                cx.stop_propagation();
                            }
                        }))
                        .absolute()
                        .left(at.x)
                        .top(at.y)
                        .w(width)
                        .p(t.px(5.))
                        .bg(t.panel)
                        .border_1()
                        .border_color(t.border)
                        .rounded(t.large())
                        .shadow(t.floating())
                        .flex()
                        .flex_wrap()
                        .gap(t.px(2.))
                        .children(cells),
                ),
        )
    }

    /// The width the rows of the panel's list have: the dock it is in, the whole window when it is alone.
    fn list_room(&self) -> Pixels {
        let (right, alone) = (
            self.dock_tools(true).contains(&self.nav.mode),
            self.nav.panel == Panel::Full,
        );
        let width = match (right, alone) {
            (true, _) => self.right_width(),
            (_, true) => self.nav.total,
            _ => self.split_width(),
        };
        // The list's own margin (`px_2`) on both sides.
        width - px(16.)
    }

    /// The outline in the right dock: the note's headings, indented by level, the one of the
    /// cursor's section lit; parents fold. A click jumps the cursor there and gives the note the
    /// keys back; Escape in the list does the same (`nav::Close`).
    pub(super) fn render_outline(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let (text, pos) = match self.vault.is_some() && self.pane().file.is_none() {
            true => {
                let editor = self.pane().editor.read(cx);
                (editor.text().to_string(), editor.position())
            }
            // An image, a table, a diagram: no headings to list.
            false => (String::new(), 0),
        };
        let (rows, _) =
            outline_visible(&markdown::headings(&text), pos, &self.nav.outline_collapsed);
        if rows.is_empty() {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_start()
                .justify_center()
                .p_3()
                .child(
                    div()
                        .debug_selector(|| "outline-empty".into())
                        .text_size(t.px(13.))
                        .text_color(t.soft)
                        .child(tr(
                            "This note has no headings",
                            "Cette note n'a pas de titres",
                        )),
                )
                .into_any_element();
        }
        let count = rows.len();
        let rows = cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
            let (text, pos) = match this.vault.is_some() && this.pane().file.is_none() {
                true => {
                    let editor = this.pane().editor.read(cx);
                    (editor.text().to_string(), editor.position())
                }
                false => (String::new(), 0),
            };
            let (rows, active) =
                outline_visible(&markdown::headings(&text), pos, &this.nav.outline_collapsed);
            rows.into_iter()
                .enumerate()
                .skip(range.start)
                .take(range.end - range.start)
                .map(|(ix, row)| this.outline_item(ix, row, active == Some(ix), cx))
                .collect()
        });
        uniform_list(("nav-rows", Mode::Outline as usize), count, rows)
            .track_scroll(&self.nav.scroll)
            .flex_1()
            .min_h_0()
            .into_any_element()
    }

    /// One row of the outline: its fold chevron (when it parents deeper headings) and its label,
    /// indented by level. A click jumps there; the chevron folds without jumping.
    fn outline_item(
        &mut self,
        ix: usize,
        row: OutlineRow,
        active: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let t = self.theme;
        let at = row.at;
        let indent = t.px(INDENT * row.level.saturating_sub(1) as f32);
        let mut slot = div()
            .flex_none()
            .w(t.px(20.))
            .h_full()
            .flex()
            .items_center()
            .justify_center();
        if row.kids {
            let icon = match row.shut {
                true => "chevron-right.svg",
                false => "chevron-down.svg",
            };
            slot = slot.child(
                band_button(("outline-fold", ix), icon, false, t)
                    .debug_selector(move || format!("outline-fold-{ix}"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.nav.outline_collapsed.remove(&at) {
                            this.nav.outline_collapsed.insert(at);
                        }
                        cx.notify();
                    })),
            );
        }
        div()
            .id(("outline-row", ix))
            .debug_selector(move || format!("outline-row-{ix}"))
            .w_full()
            .h(t.px(ROW))
            .flex()
            .items_center()
            .pl(t.px(8.))
            .pr_2()
            .gap_1()
            .cursor_pointer()
            .text_size(t.px(13.))
            // v2 `.ol`: soft; the open heading is ink at weight 500, not accent.
            .text_color(match active {
                true => t.text,
                false => t.soft,
            })
            .when(active, |d| {
                d.bg(t.hover).font_weight(gpui::FontWeight::MEDIUM)
            })
            .hover(|s| s.bg(t.hover))
            .on_click(cx.listener(move |this, _, window, cx| this.outline_go(at, window, cx)))
            .child(slot)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .pl(indent)
                    .child(crate::logic::rank::plain_line(&row.label)),
            )
            .into_any_element()
    }

    pub(super) fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let t = self.theme;
        let tree = self.nav.mode == Mode::Tree;
        let marked = &self.nav.marked;
        // Dragging a row of the multiple selection carries the whole batch.
        let lot = marked
            .iter()
            .next()
            .map(|any| self.targets(any))
            .unwrap_or_default();
        let room = self.list_room();
        range
            .filter_map(|ix| {
                let row = self.nav.rows.get(ix)?;
                let selected = match marked.is_empty() {
                    true => self.nav.sel.as_ref() == Some(&row.path),
                    false => marked.contains(&row.path),
                };
                // In the Versions panel, the version the shown comparison compares is the current one.
                let current = match self.nav.mode {
                    Mode::Versions => self.version_current(&row.path),
                    _ => self.pane().displayed_path() == Some(&row.path),
                };
                // In the recent list, the note's folder serves as detail.
                let detail = match (&self.vault, row.path.parent()) {
                    // A version: the moment it was saved, to the minute.
                    _ if self.nav.mode == Mode::Versions => self.version_date(&row.path),
                    // A scratch note: the moment it was made.
                    _ if self.nav.mode == Mode::Scratch => {
                        logic::scratch::label(&vault::stem(&row.path)).unwrap_or_default()
                    }
                    (Some(root), Some(dir)) if !tree => dir
                        .strip_prefix(root)
                        .map(|d| d.display().to_string())
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                // A folder of the tree that cannot be read says so and why, instead of looking empty.
                let closed = self
                    .unreadable
                    .iter()
                    .find(|(dir, _)| tree && *dir == row.path);
                let detail = match closed {
                    Some((_, why)) => format!(
                        "{} {}",
                        tr("unreadable:", "illisible :"),
                        crate::lang::io_reason(&std::io::Error::from(*why))
                    ),
                    None => detail,
                };
                let wide = closed.is_some();
                let said = closed.map(|_| detail.clone());
                let foldable =
                    !matches!(self.nav.mode, Mode::Recent | Mode::Scratch | Mode::Versions);
                // An automatic version, and one that cannot be read, are drawn quieter than a person's.
                let quiet = self.nav.mode == Mode::Versions && self.version_quiet(&row.path);
                let chevron = match row.dir {
                    Some(true) => "chevron-down.svg",
                    Some(false) => "chevron-right.svg",
                    None => "",
                };
                // Name and detail share the row by measure: a text is cut with an ellipsis only when it
                // is given its width, so the shares are worked out here.
                let (stem, ext) = row.split();
                // The rows: an 18 px icon and a 9 px gap.
                let (icon_px, gap_px) = (18., 9.);
                let shown = {
                    let used = 8. + nav::INDENT * row.depth as f32 + 8. + 8.;
                    let has_icon = tree || self.icons.contains_key(&row.path);
                    // The row's gaps after the name (the spacer, the detail) take room too.
                    let after_name = if wide { 0. } else { 2. * gap_px };
                    let fixed = t.px(used
                        + if foldable { 21. } else { 0. }
                        + if has_icon { icon_px + gap_px } else { 0. }
                        + after_name);
                    let avail = f32::from(room - fixed);
                    let measure = |text: &str, size: f32| -> f32 {
                        if text.is_empty() {
                            return 0.;
                        }
                        let run = gpui::TextRun {
                            len: text.len(),
                            font: gpui::font(crate::ui::assets::sans()),
                            color: t.text,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = window.text_system().shape_line(
                            gpui::SharedString::from(text.to_string()),
                            t.px(size),
                            &[run],
                            None,
                        );
                        f32::from(line.width).ceil() + 1.
                    };
                    let (name_w, detail_w) = (measure(&row.name, 13.), measure(&detail, 11.5));
                    let (name_room, detail_room) = nav::share(
                        avail,
                        name_w,
                        detail_w,
                        f32::from(t.px(4.)),
                        f32::from(t.px(nav::DETAIL_MIN)),
                    );
                    // The ellipsis goes into the name; its extension stays whole.
                    let stem_room = if name_w <= name_room {
                        f32::MAX
                    } else {
                        name_room - measure(ext, 13.)
                    };
                    (
                        nav::ellipsize(stem, stem_room, |s| measure(s, 13.)),
                        nav::ellipsize(&detail, detail_room, |s| measure(s, 11.5)),
                    )
                };
                let line = div()
                    .when(current, |d| d.debug_selector(|| "nav-current".into()))
                    .size_full()
                    .pr_2()
                    .pl(px(8. + nav::INDENT * row.depth as f32))
                    .flex()
                    .items_center()
                    .gap(t.px(gap_px))
                    .rounded(t.large())
                    .text_size(t.px(13.))
                    .when(!selected, |d| d.hover(|s| s.bg(t.hover)))
                    // The selection is the accent tint: its icon and name take the accent and a medium weight.
                    .when(selected, |d| {
                        let at = self.nav.sel_at.clone();
                        d.bg(t.accent_soft).relative().child(
                            gpui::canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {})
                                .absolute()
                                .size_full(),
                        )
                    })
                    .when(foldable, |d| {
                        d.child(
                            div()
                                .size(t.px(14.))
                                .flex_none()
                                .when(row.dir.is_some(), |d| {
                                    d.child(
                                        svg()
                                            .path(chevron)
                                            .size(t.px(14.))
                                            .text_color(if selected { t.text } else { t.soft }),
                                    )
                                }),
                        )
                    })
                    // What the row is, in one 14 px column for every row so the names line up: the icon
                    // the user gave it (a star is the accent's), else, in the tree, the one of its kind.
                    .children({
                        let given = self.icons.get(&row.path).and_then(|name| {
                            ICON_SET
                                .iter()
                                .find(|(file, _)| file[2..file.len() - 4] == *name)
                        });
                        // The icons are the text's ink at 85 %, the accent on the selected row and for a user's star.
                        let ink = if selected {
                            t.accent
                        } else {
                            t.text.opacity(0.85)
                        };
                        let (file, tint) = match given {
                            Some((file, _)) => {
                                (*file, if *file == "i-star.svg" { t.accent } else { ink })
                            }
                            None => (row.icon(), ink),
                        };
                        let selector = format!("nav-icon-{}", row.name);
                        (given.is_some() || tree).then(|| {
                            svg()
                                .debug_selector(move || selector.clone())
                                .path(file)
                                .size(t.px(icon_px))
                                .flex_none()
                                .text_color(tint)
                        })
                    })
                    .child(
                        div()
                            .debug_selector({
                                let name = format!("nav-name-{}", row.name);
                                move || name.clone()
                            })
                            .overflow_hidden()
                            .flex()
                            // The name goes first, in full as long as it fits; the link's line, or the
                            // reason a folder cannot be read, takes what is left.
                            .map(|d| match (closed.is_some(), wide) {
                                // The reason a folder cannot be read is said in full; its name gives way.
                                (true, _) => d.flex_1().min_w(t.px(40.)),
                                (_, true) => d.flex_none().max_w(gpui::relative(0.7)),
                                _ => d.flex_none().whitespace_nowrap(),
                            })
                            // One line box for the stem and the extension: a fallback font (CJK, emoji)
                            // must not make one of them taller than the other.
                            .line_height(t.px(18.))
                            .text_color(if selected {
                                t.text
                            } else {
                                t.text.opacity(0.85)
                            })
                            .when(selected, |d| d.font_weight(gpui::FontWeight::MEDIUM))
                            .when(quiet && !current, |d| d.text_color(t.soft))
                            .child(div().when(wide, |d| d.min_w_0().truncate()).child(if wide {
                                stem.to_string()
                            } else {
                                shown.0.clone()
                            }))
                            .when(!ext.is_empty(), |d| {
                                let selector = format!("nav-ext-{}", row.name);
                                d.child(
                                    div()
                                        .debug_selector(move || selector.clone())
                                        .flex_none()
                                        .line_height(t.px(18.))
                                        .text_color(t.soft)
                                        .child(ext.to_string()),
                                )
                            }),
                    )
                    .when(!wide, |d| d.child(div().flex_1().min_w_0()))
                    .child(
                        div()
                            .debug_selector({
                                let why = format!("nav-why-{}", row.name);
                                move || why.clone()
                            })
                            .map(|d| match (closed.is_some(), wide) {
                                // ponytail: in a panel too narrow for it, the reason is cut last, in full in the row's tooltip.
                                (true, _) => d.flex_initial().min_w_0().truncate(),
                                (_, true) => d.flex_1().min_w_0().truncate(),
                                // At the right, in the width the name leaves it (none: hidden).
                                _ => d.flex_none().whitespace_nowrap(),
                            })
                            .text_size(t.px(11.5))
                            .text_color(if selected { t.text } else { t.soft })
                            .child(if wide {
                                detail.clone()
                            } else {
                                shown.1.clone()
                            }),
                    );
                let (path, name) = (row.path.clone(), row.name.clone());
                // Dropping on a note files into that note's folder.
                let into = match row.dir {
                    Some(_) => Some(path.clone()),
                    None => path.parent().map(Path::to_path_buf),
                };
                let target = path.clone();
                let (paths, name) = match marked.contains(&path) {
                    true => (
                        lot.clone(),
                        format!("{} {}", lot.len(), tr("items", "éléments")),
                    ),
                    false => (vec![path], name),
                };
                let selector = format!("nav-row-{}", row.name);
                Some(
                    div()
                        .id(ix)
                        .debug_selector(move || selector.clone())
                        .w_full()
                        .h(t.px(30.))
                        .px_2()
                        .cursor_pointer()
                        .child(
                            match self.nav.fading(&row.path).filter(|_| tree && t.motion) {
                                Some(seq) => crate::ui::widgets::fade_in(
                                    line,
                                    (gpui::SharedString::from(format!("row-in-{seq}")), ix),
                                    &t,
                                ),
                                None => line.into_any_element(),
                            },
                        )
                        .when_some(said, |d, said| d.tooltip(tip(said, String::new(), t)))
                        .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                            let held = e.modifiers();
                            if held.secondary(cx) || held.shift {
                                return this.nav_mark(ix, held.shift, cx);
                            }
                            // A single click on a note previews it in the italic tab, which the next single click
                            // replaces (v2 #3, as the arrows do); a second click, or Enter, opens it for good. An HTML
                            // page has no preview, so a single click opens it (the arrows still only select it).
                            // The second click of a double click on a page does nothing: the first opened it.
                            let single = matches!(e, ClickEvent::Mouse(_)) && e.click_count() == 1;
                            let page = this.nav.rows.get(ix).is_some_and(|r| {
                                r.dir.is_none() && crate::platform::viewer::is_html(&r.path)
                            });
                            if page && matches!(e, ClickEvent::Mouse(_)) && e.click_count() > 1 {
                                return;
                            }
                            let note =
                                this.nav.rows.get(ix).is_some_and(|r| r.dir.is_none()) && !page;
                            if single
                                && note
                                && this.nav.panel == Panel::Split
                                && this.nav.mode != Mode::Versions
                            {
                                return this.nav_select(ix, window, cx);
                            }
                            this.nav_activate(ix, window, cx)
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                                // Outside the multiple selection, right-click replaces it.
                                if !this.nav.marked.contains(&target) {
                                    this.nav.marked.clear();
                                    this.nav.sel = Some(target.clone());
                                }
                                window.focus(&this.nav.focus, cx);
                                // A version lives in the vault's hidden history: its menu is the panel's own.
                                let versions = this.nav.mode == Mode::Versions;
                                if versions
                                    || this
                                        .vault
                                        .as_ref()
                                        .is_some_and(|root| target.starts_with(root))
                                {
                                    this.show_menu(
                                        Menu {
                                            at: e.position,
                                            target: Some(target.clone()),
                                            ..Default::default()
                                        },
                                        window,
                                        cx,
                                    );
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .when(tree, |d| {
                            d.on_drag(
                                Dragged {
                                    paths,
                                    name,
                                    theme: t,
                                },
                                |dragged, _, _, cx| cx.new(|_| dragged.clone()),
                            )
                            .when(row.dir.is_some(), |d| {
                                d.drag_over::<Dragged>(move |style, _, _, _| style.bg(t.selection))
                            })
                            .on_drop(cx.listener(
                                move |this, dragged: &Dragged, _, cx| {
                                    if let Some(into) = &into {
                                        this.move_all(&dragged.paths, into, cx)
                                    }
                                },
                            ))
                        }),
                )
            })
            .collect()
    }

    /// The left dock and its separator, if it is open: its band, its tool, its foot row.
    pub(super) fn render_nav(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = self.theme;
        let current = self.pane().displayed_path().cloned();
        if current != self.nav.followed {
            if let Some(path) = &current {
                self.nav.reveal(path);
            }
            self.nav.followed = current.clone();
        }
        // The keys stay with a tool in sight: the active one hidden, the first one shown takes them.
        if !self.docked_now(self.nav.mode)
            && let Some(first) = self
                .dock_tools(false)
                .into_iter()
                .filter(|_| self.left_open())
                .chain(
                    self.dock_tools(true)
                        .into_iter()
                        .filter(|_| self.right_open()),
                )
                .next()
        {
            self.nav.activate(first);
        }
        let panel = self.nav.panel;
        let unfolded = self.left_open();
        let full = panel == Panel::Full;
        let width = self.split_width();
        // The band at the top of the panel is the window's top row: its buttons when the title bar is
        // shown; when it is hidden, nothing but its 12 px of padding (the buttons move to the foot).
        let band_shown = self.band_shown();
        let lights = self.nav.lights;
        let native = self.nav.native_bar;
        // The band: the lights' room at the left (macOS, where the system draws the bar), then the sidebar
        // toggle, search and new note, right-aligned. Narrow, the last ones are cut at the edge.
        let band = div()
            .id("sidebar-band")
            .debug_selector(|| "sidebar-band".into())
            .flex_none()
            .w_full()
            .h(t.px(if band_shown { BAND } else { BAND_HIDDEN }))
            .when(band_shown, |d| {
                d.flex()
                    .items_center()
                    .gap_1()
                    .overflow_hidden()
                    .pl(if lights { t.px(LIGHTS_ROOM) } else { t.px(8.) })
                    // Over the whole window, the window buttons float over the right end of the band.
                    .pr(if full && !native {
                        t.px(PILL_ROOM)
                    } else {
                        t.px(8.)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when(!native, |d| d.map(crate::ui::widgets::drag_window)),
                    )
                    .child(self.sidebar_toggle(true, cx))
            });
        // The foot: the actions that have no place in the band, one compact row at the
        // bottom of the sidebar. With the title bar hidden, the band is gone and its buttons join it.
        let foot = self.quiet_foot(band_shown, cx);
        let wrapper = div().h_full().flex().min_w_0();
        if !unfolded {
            return div().flex_none();
        }
        let top = self.quiet_top(cx);
        let content = self.render_stack(false, window, cx);
        // A 1 px hairline between the panel and the note; its handle (DIVIDER_HIT each side) is laid over
        // both. Double-click: original width.
        let divider = div().flex_none().relative().w(DIVIDER).h_full().child(
            div()
                .id("nav-divider")
                .debug_selector(|| "nav-divider".into())
                .group("nav-divider")
                .absolute()
                .occlude()
                .top_0()
                .bottom_0()
                .left(-nav::DIVIDER_HIT)
                .right(-nav::DIVIDER_HIT)
                .flex()
                .justify_center()
                .cursor(CursorStyle::ResizeLeftRight)
                .child(
                    div()
                        .w(DIVIDER)
                        .h_full()
                        // No line: the note's shadow is the edge.
                        .bg(gpui::transparent_black())
                        .when(self.nav.dragging, |d| d.bg(t.accent))
                        .group_hover("nav-divider", |s| s.bg(t.accent)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        if e.click_count >= 2 {
                            this.nav.list_w = this.default_list_w();
                            this.nav.panel = Panel::Split;
                            this.settle_nav(window, cx);
                        } else {
                            this.nav.dragging = true;
                        }
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if this.nav.dragging {
                            this.settle_nav(window, cx)
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if this.nav.dragging {
                            this.settle_nav(window, cx)
                        }
                    }),
                ),
        );
        let column = div()
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .min_w_0()
            // The band, the tools and the foot share the panel's background (the ground).
            .bg(t.ground)
            .map(|d| if full { d.flex_1() } else { d.w(width) })
            .child(band)
            .child(top)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(crate::ui::widgets::fade_in(content, "nav-in", &t)),
            )
            .child(foot);
        wrapper
            .map(|d| if full { d.flex_1() } else { d.flex_none() })
            .child(column)
            .child(divider)
    }

    /// The sidebar's top (v6.2): the places Home, Notes, Tasks and Search, then the Folders header with its
    /// hover buttons (new folder, new note). The place shown in the active tab is selected.
    fn quiet_top(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let pane = self.pane();
        let root = self.vault.clone();
        let at_root = pane
            .folder
            .as_ref()
            .is_some_and(|page| Some(&page.dir) == root.as_ref());
        let home = nav_row(
            "nav-home",
            "i-home.svg",
            tr("Home", "Accueil").to_string(),
            String::new(),
            pane.home.is_some(),
            t,
        )
        .on_click(cx.listener(|this, _, window, cx| this.open_home(window, cx)));
        let notes = nav_row(
            "nav-notes-page",
            "folder.svg",
            tr("Notes", "Notes").to_string(),
            String::new(),
            at_root,
            t,
        )
        .tooltip(tip(
            tr("All folders and notes", "Tous les dossiers et notes"),
            String::new(),
            t,
        ))
        .on_click(cx.listener(|this, _, window, cx| this.open_folder_page(None, window, cx)));
        // Tasks counts the open tasks due today or overdue, as an accent pill.
        let (due, open) = (self.due_task_count(), self.open_task_count());
        let tasks = nav_row(
            "nav-tasks",
            "tasks.svg",
            tr("Tasks", "Tâches").to_string(),
            String::new(),
            pane.tasks.is_some(),
            t,
        )
        .when(due > 0, |d| {
            d.child(
                crate::ui::components::nav_row::due_badge(due, t)
                    .debug_selector(|| "nav-tasks-due".into()),
            )
        })
        .tooltip(tip(
            format!(
                "{due} {} · {open} {}",
                tr("due today or overdue", "pour aujourd'hui ou en retard"),
                tr("open in all", "ouvertes en tout")
            ),
            String::new(),
            t,
        ))
        .on_click(cx.listener(|this, _, window, cx| this.open_tasks(None, window, cx)));
        let search = nav_row(
            "nav-search",
            "search.svg",
            tr("Search", "Rechercher").to_string(),
            crate::ui::keys::of(cx, &crate::actions::OpenPalette),
            false,
            t,
        )
        .tooltip(tip(
            tr(
                "Find a note, go to a place or run a command",
                "Trouver une note, aller à un endroit ou lancer une commande",
            ),
            String::new(),
            t,
        ))
        .on_click(cx.listener(|this, _, window, cx| this.open_palette("", window, cx)));
        let folders = div()
            .id("nav-notes")
            .debug_selector(|| "nav-notes".into())
            .group("nav-notes")
            .flex_none()
            .w_full()
            .h(t.px(30.))
            .mt(t.px(8.))
            .pl(t.px(8.))
            .pr(t.px(4.))
            .flex()
            .items_center()
            .text_size(t.px(12.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.soft)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(tr("Folders", "Dossiers")),
            )
            .child(
                div()
                    .flex_none()
                    .ml_auto()
                    .flex()
                    .items_center()
                    .child(
                        band_button("nav-new-folder", "folder-plus.svg", false, t)
                            .debug_selector(|| "nav-new-folder".into())
                            .opacity(0.)
                            .group_hover("nav-notes", |s| s.opacity(1.))
                            .tooltip(tip(
                                tr("New folder", "Nouveau dossier"),
                                crate::ui::keys::of(cx, &NewFolder),
                                t,
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.menu_do(Do::NewFolder, this.nav.sel.clone(), window, cx)
                            })),
                    )
                    .child(
                        band_button("nav-new", "plus.svg", false, t)
                            .debug_selector(|| "nav-new".into())
                            .opacity(0.)
                            .group_hover("nav-notes", |s| s.opacity(1.))
                            .tooltip(tip(
                                tr("New note", "Nouvelle note"),
                                crate::ui::keys::of(cx, &crate::actions::NewNote),
                                t,
                            ))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.new_note_here(window, cx)),
                            ),
                    ),
            );
        div()
            .flex_none()
            .w_full()
            .px(t.px(8.))
            .flex()
            .flex_col()
            .gap(t.px(1.))
            .child(home)
            .child(notes)
            .child(tasks)
            .child(search)
            .child(folders)
    }

    /// The Quiet sidebar's foot: the Settings row (the settings tab, `OpenSettings`) and the
    /// title bar's toggle, which stays here so that the bar always comes back.
    fn quiet_foot(&self, band_shown: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let settings = nav_row(
            "nav-settings",
            "gear.svg",
            tr("Settings", "Réglages").to_string(),
            crate::ui::keys::of(cx, &crate::actions::OpenSettings),
            false,
            t,
        )
        .flex_1()
        .min_w_0()
        .on_click(cx.listener(|_, _, window, cx| {
            window.dispatch_action(Box::new(crate::actions::OpenSettings), cx)
        }));
        div()
            .id("sidebar-foot")
            .debug_selector(|| "sidebar-foot".into())
            .flex_none()
            .w_full()
            // v2 `.foot`: 6 px of ground over a 30 px row.
            .h(t.px(36.))
            .pt(t.px(6.))
            .flex()
            .items_center()
            .gap_1()
            .px(t.px(8.))
            .overflow_hidden()
            .when(!band_shown, |d| d.child(self.sidebar_toggle(true, cx)))
            .child(settings)
            .child(self.titlebar_button(cx))
    }

    /// The scratch section under the tree: the scratch notes, newest first, under a header that folds
    /// it. Drawn whenever the left panel is open, as a view of its own (`Mode::Scratch`).
    pub(super) fn render_scratch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let t = self.theme;
        if !self.left_open() {
            return div().into_any_element();
        }
        let prev = self.nav.mode;
        let folded = self.nav.folded.contains(&Mode::Scratch);
        // Its rows are read here, to size the section: a folded one is its header alone.
        self.nav.activate(Mode::Scratch);
        let source = self.rows_source();
        if source != self.nav.rows_from {
            self.nav.rows = self.nav_rows();
            self.nav.rows_from = source;
        }
        // An empty section keeps two rows of height for its one-line-or-two message.
        let shown = match self.nav.rows.len() {
            0 => 2.,
            n => n.min(6) as f32,
        };
        let (head, row) = (42., 30.);
        let view = self.render_dock(false, true, false, window, cx);
        self.nav.activate(prev);
        div()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .when(!folded, |d| d.h(t.px(head + row * shown)))
            .child(view)
            .into_any_element()
    }

    /// The header of the Quiet scratch section: 12 px semibold in `soft`, its chevron at the right.
    pub(super) fn quiet_section(
        &self,
        mode: Mode,
        shut: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        div()
            .id(("tool-fold", mode as usize))
            .debug_selector(move || format!("tool-fold-{}", mode.name()))
            .h(t.px(30.))
            .flex_none()
            .flex()
            .items_center()
            .pl(t.px(8.))
            .pr(t.px(4.))
            .cursor_pointer()
            .text_size(t.px(12.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.soft)
            .child(self.tool_title(mode))
            // The scratch notes are not in a folder yet: the header says so, faint (v6.2 `.shint`).
            .when(mode == Mode::Scratch, |d| {
                d.child(
                    div()
                        .ml(t.px(8.))
                        .text_size(t.px(11.5))
                        .font_weight(gpui::FontWeight::NORMAL)
                        .text_color(t.dim)
                        .child(tr("not filed yet", "pas encore classés")),
                )
                .tooltip(tip(
                    tr(
                        "Quick notes that are not filed in a folder yet. Keep in vault… files one.",
                        "Notes rapides pas encore classées dans un dossier. Garder dans le coffre… en classe une.",
                    ),
                    String::new(),
                    t,
                ))
            })
            .child(
                div().ml_auto().flex_none().child(
                    svg()
                        .path(if shut {
                            "chevron-right.svg"
                        } else {
                            "chevron-down.svg"
                        })
                        .size(t.px(12.))
                        .text_color(t.soft),
                ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.fold_tool(mode, cx)))
    }

    /// The sidebar's toggle (Ctrl+B): in the band, in the foot row when the title bar is hidden, and in
    /// the top strip of the note while the sidebar is hidden.
    pub(super) fn sidebar_toggle(&self, active: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        band_button("nav-sidebar", "c-split.svg", active, t)
            .debug_selector(|| "nav-sidebar".into())
            .tooltip(tip(
                tr(
                    "Sidebar: show or hide the side panel",
                    "Barre latérale : afficher ou masquer le panneau",
                ),
                crate::ui::keys::of(cx, &ToggleSidebar),
                t,
            ))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx)))
    }

    /// The title bar's toggle (Ctrl+Shift+S), at the foot of the sidebar, so that the bar always comes back.
    pub(super) fn titlebar_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let on = self.nav.title_bar;
        on_sheet(
            band_button("nav-titlebar", "c-titlebar.svg", on, t)
                .debug_selector(|| "nav-titlebar".into())
                .tooltip(tip(
                    tr(
                        "Title bar: show or hide it",
                        "Barre de titre : afficher ou masquer",
                    ),
                    crate::ui::keys::of(cx, &ToggleTitleBar),
                    t,
                ))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_title_bar(cx))),
            on,
            t,
        )
    }

    /// Whether the top band of the window is drawn: the title bar is shown (`app::ToggleTitleBar`) and
    /// focus mode is off. Its height is `BAND`; hidden, the bands are `BAND_HIDDEN` of padding.
    pub(super) fn band_shown(&self) -> bool {
        self.nav.title_bar && !self.focus_mode
    }
}
