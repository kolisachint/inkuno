//! Where you are, and how to get back (v6.2). Each pane keeps its own history of the pages it showed: Back
//! (Ctrl+[) and Forward (Ctrl+]) walk it, from the keys or the band's arrows. The shown tab of a pane is its
//! address: the folder it is in, which opens a menu with the whole path and the folder's notes, then the page's
//! name. A click on the rest of the address (or Ctrl+L) opens Search.

use super::*;
use crate::ui::components::menu::{menu_row, menu_separator};
use crate::ui::components::popover::popover;
use gpui::{Action, Animation, AnimationExt, MouseDownEvent, SharedString, point};

/// The day of the note at `path` in the vault at `root`, when it is a daily note.
fn day_in(root: &Path, path: &Path) -> Option<markdown::Date> {
    daily::day_at(path.strip_prefix(root).ok()?)
}

/// How many pages a pane remembers each way.
const KEPT: usize = 60;

/// A page a pane showed: a tab (followed by its editor, which keeps its identity when tabs move) with the
/// note it showed, or a folder page (kept by its folder: the folder tab shows one at a time). The note
/// counts because one tab can show several in turn: the preview tab takes each note browsed.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Spot {
    Tab(gpui::EntityId, Option<PathBuf>),
    Folder(PathBuf),
}

/// The history of a pane: what it showed before (`back`, most recent last), what Back left (`fwd`), and
/// what it shows now.
#[derive(Default)]
pub(super) struct History {
    pub(super) back: Vec<Spot>,
    pub(super) fwd: Vec<Spot>,
    pub(super) here: Option<Spot>,
}

impl History {
    /// The pane now shows `spot`: what it showed before goes on the Back list, and Forward is forgotten.
    pub(super) fn record(&mut self, spot: Spot) {
        if self.here.as_ref() == Some(&spot) {
            return;
        }
        // A new note saved for the first time is the same page, now with its file.
        if let (Some(Spot::Tab(was, None)), Spot::Tab(id, Some(_))) = (&self.here, &spot)
            && was == id
        {
            self.here = Some(spot);
            return;
        }
        if let Some(was) = self.here.replace(spot) {
            self.back.push(was);
            if self.back.len() > KEPT {
                self.back.remove(0);
            }
            self.fwd.clear();
        }
    }

    /// One step back (`forward` false) or forward: the nearest page `ok` accepts, skipping those that are
    /// gone. What the pane showed goes on the other list. `None`: nothing to go to, and nothing moves.
    pub(super) fn step(&mut self, forward: bool, ok: impl Fn(&Spot) -> bool) -> Option<Spot> {
        let from = if forward {
            &mut self.fwd
        } else {
            &mut self.back
        };
        let at = from.iter().rposition(ok)?;
        let spot = from[at].clone();
        from.truncate(at);
        let to = if forward {
            &mut self.back
        } else {
            &mut self.fwd
        };
        if let Some(was) = self.here.replace(spot.clone()) {
            to.push(was);
        }
        Some(spot)
    }

    /// Whether a step that way has somewhere to go (the band's arrow is enabled). The nearest pages are
    /// looked at first: they are the ones a step takes, and the likeliest to be there still.
    pub(super) fn can(&self, forward: bool, ok: impl Fn(&Spot) -> bool) -> bool {
        let from = if forward { &self.fwd } else { &self.back };
        from.iter().rev().any(ok)
    }

    /// A note or folder moved or renamed (`shift` gives each old path its new one): the pages kept
    /// follow it, so Back still finds them.
    pub(super) fn follow(&mut self, shift: impl Fn(&PathBuf) -> PathBuf) {
        let moved = |spot: &mut Spot| match spot {
            Spot::Tab(_, Some(path)) | Spot::Folder(path) => *path = shift(path),
            Spot::Tab(_, None) => {}
        };
        self.back
            .iter_mut()
            .chain(self.fwd.iter_mut())
            .for_each(moved);
        if let Some(here) = &mut self.here {
            moved(here);
        }
    }
}

/// What the folder segment of an address stands for, and so what its menu lists.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Up {
    /// A folder of the vault (the root included): the path to it and what it holds.
    Folder(PathBuf),
    /// The daily notes.
    Daily,
    /// The scratch notes, not filed yet.
    Scratch,
}

/// The address of a tab: its folder segment (with its label), the page's name, and what follows it (the
/// Tasks filter, the Settings page).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Addr {
    pub(super) up: Option<(Up, String)>,
    pub(super) here: String,
    pub(super) sub: Option<String>,
}

/// An entry of the address menu.
#[derive(Clone)]
pub(super) enum AddrItem {
    /// A heading, faint, that does nothing ("Path", "In Projects").
    Head(String),
    Sep,
    /// A folder page to open, indented by its depth in the path.
    Folder(PathBuf, String, usize),
    /// A note to open; `on`: the one shown.
    Note(PathBuf, String, bool),
    /// Reveal this folder in the sidebar's tree.
    Reveal(PathBuf),
}

/// The open address menu: where it opens and what it lists.
pub(super) struct AddrMenu {
    pub(super) at: Point<Pixels>,
    pub(super) items: Vec<AddrItem>,
    /// What had the keyboard before the menu took it: it gets it back when the menu closes.
    pub(super) back: Option<FocusHandle>,
}

impl Shell {
    /// The page tab `tab` shows, for the history.
    pub(super) fn spot_of(&self, tab: usize) -> Spot {
        let pane = &self.panes[tab];
        match &pane.folder {
            Some(page) => Spot::Folder(page.dir.clone()),
            None => Spot::Tab(pane.editor.entity_id(), pane.path.clone()),
        }
    }

    /// The tab of pane `group` that shows `id`'s editor (not a folder page), if it is still there.
    fn tab_in_group(&self, group: usize, id: gpui::EntityId) -> Option<usize> {
        self.groups[group].tabs.iter().copied().find(|&tab| {
            self.panes
                .get(tab)
                .is_some_and(|pane| pane.folder.is_none() && pane.editor.entity_id() == id)
        })
    }

    /// Whether pane `group`'s history can still go to `spot`: its tab is open in that pane (a tab moved
    /// to another pane is that pane's now), or the tab went on to another note and its note is still in
    /// the vault (a note browsed in the preview tab), or its folder is in the vault.
    pub(super) fn spot_ok(&self, group: usize, spot: &Spot) -> bool {
        match spot {
            Spot::Tab(id, path) => match self.tab_in_group(group, *id) {
                Some(tab) => {
                    self.panes[tab].path == *path
                        || path.as_ref().is_some_and(|p| {
                            // A note shown in another pane is that pane's: this one does not take it.
                            let here = self
                                .pane_showing(p)
                                .is_none_or(|t| self.group_of(t) == group);
                            here && self.notes.iter().any(|n| n.path == *p)
                        })
                }
                None => false,
            },
            Spot::Folder(dir) => {
                self.vault.as_deref() == Some(dir.as_path()) || self.dirs.contains(dir)
            }
        }
    }

    /// Notes what pane `group` shows now in its history (each time its band is drawn).
    pub(super) fn record_spot(&mut self, group: usize) {
        let shown = self.groups[group].shown;
        if shown >= self.panes.len() {
            return;
        }
        let spot = self.spot_of(shown);
        self.groups[group].hist.record(spot);
    }

    /// Back (`forward` false) or Forward in the active pane. A tab still open comes to the front; a folder
    /// page shows in the pane's folder tab. With nothing to go to, a message says so.
    pub(super) fn go_history(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let group = self.group();
        self.record_spot(group);
        let mut hist = std::mem::take(&mut self.groups[group].hist);
        let spot = hist.step(forward, |spot| self.spot_ok(group, spot));
        self.groups[group].hist = hist;
        let Some(spot) = spot else {
            let text = match forward {
                true => tr("Nothing to go forward to", "Rien vers où avancer"),
                false => tr("Nothing to go back to", "Rien vers où revenir"),
            };
            return self.say(Tone::Info, text, cx);
        };
        match spot {
            Spot::Tab(id, path) => {
                if let Some(tab) = self.tab_in_group(group, id) {
                    self.focus_pane(tab, window, cx);
                    // The tab shows another note now (the preview tab): it shows that one again, in
                    // this pane (`spot_ok` let no other pane's note through).
                    if let Some(path) = path.filter(|p| self.panes[tab].path.as_ref() != Some(p)) {
                        match self.panes[tab].preview {
                            true => self.preview_note(&path, window, cx),
                            false => self.open(&path, window, cx),
                        }
                    }
                }
            }
            Spot::Folder(dir) => self.open_folder_page(Some(dir), window, cx),
        }
        // The step itself is not a new page: what the pane shows now is the history's `here`.
        let now = self.spot_of(self.groups[group].shown);
        self.groups[group].hist.here = Some(now);
        cx.notify();
    }

    /// The address of tab `tab`: `None` for Home, which shows Search in its place.
    pub(super) fn addr_of(&self, tab: usize, cx: &App) -> Option<Addr> {
        let pane = &self.panes[tab];
        let root = self.vault.as_deref();
        let bare = |here: String, sub: Option<String>| {
            Some(Addr {
                up: None,
                here,
                sub,
            })
        };
        if pane.home.is_some() {
            return None;
        }
        if let Some(page) = &pane.tasks {
            let query = page.field.read(cx).line.text.trim().to_string();
            let sub = self
                .prefs
                .filters
                .iter()
                .find(|(_, q)| *q == query)
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| match query.is_empty() {
                    true => tr("All open tasks", "Toutes les tâches ouvertes").to_string(),
                    false => query.clone(),
                });
            return bare(tr("Tasks", "Tâches").to_string(), Some(sub));
        }
        if let Some(page) = &pane.settings {
            return bare(
                tr("Settings", "Réglages").to_string(),
                Some(page.section.label().to_string()),
            );
        }
        if let Some(page) = &pane.folder {
            let label = folder_tab::folder_label(&page.dir, root);
            return match page
                .dir
                .parent()
                .filter(|_| root != Some(page.dir.as_path()))
            {
                Some(up) => Some(Addr {
                    up: Some((
                        Up::Folder(up.to_path_buf()),
                        folder_tab::folder_label(up, root),
                    )),
                    here: label,
                    sub: None,
                }),
                None => bare(label, None),
            };
        }
        let name = self.tab_name(tab, cx);
        if pane.compare.is_some() || pane.listing.is_some() {
            return bare(name, None);
        }
        if pane.scratch && pane.file.is_none() {
            return Some(Addr {
                up: Some((Up::Scratch, tr("Scratch", "Brouillons").to_string())),
                here: name,
                sub: None,
            });
        }
        let path = pane.file_path().or(pane.path.as_ref());
        let up = match (path, root) {
            (Some(path), Some(root)) if day_in(root, path).is_some() => {
                Some((Up::Daily, tr("Daily", "Journal").to_string()))
            }
            (Some(path), Some(root)) if path.starts_with(root) => path.parent().map(|dir| {
                (
                    Up::Folder(dir.to_path_buf()),
                    folder_tab::folder_label(dir, Some(root)),
                )
            }),
            _ => None,
        };
        Some(Addr {
            up,
            here: name,
            sub: None,
        })
    }

    /// What the address menu of tab `tab` lists (see `Up`).
    pub(super) fn addr_items(&self, tab: usize, cx: &App) -> Vec<AddrItem> {
        let Some(Addr {
            up: Some((up, _)), ..
        }) = self.addr_of(tab, cx)
        else {
            return Vec::new();
        };
        let shown = self.panes[tab]
            .file_path()
            .or(self.panes[tab].path.as_ref())
            .cloned();
        let mut items = Vec::new();
        match up {
            Up::Daily => {
                items.push(AddrItem::Head(
                    tr("Daily notes", "Notes du jour").to_string(),
                ));
                let mut days: Vec<(markdown::Date, &Note)> = self
                    .vault
                    .iter()
                    .flat_map(|root| {
                        self.notes
                            .iter()
                            .filter_map(|n| Some((day_in(root, &n.path)?, n)))
                    })
                    .collect();
                days.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
                for (_, note) in days.into_iter().take(7) {
                    let on = shown.as_ref() == Some(&note.path);
                    items.push(AddrItem::Note(
                        note.path.clone(),
                        vault::stem(&note.path),
                        on,
                    ));
                }
            }
            Up::Scratch => {
                items.push(AddrItem::Head(
                    tr("Scratch · not filed yet", "Brouillons · pas encore classés").to_string(),
                ));
                for path in platform::scratch::list().into_iter().take(10) {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    let on = shown.as_ref() == Some(&path);
                    items.push(AddrItem::Note(path, logic::scratch::title(&text), on));
                }
            }
            Up::Folder(dir) => {
                let root = self.vault.clone().unwrap_or_else(|| dir.clone());
                items.push(AddrItem::Head(tr("Path", "Chemin").to_string()));
                let mut chain: Vec<PathBuf> = dir
                    .ancestors()
                    .take_while(|d| d.starts_with(&root))
                    .map(Path::to_path_buf)
                    .collect();
                chain.reverse();
                for (depth, folder) in chain.into_iter().enumerate() {
                    let label = folder_tab::folder_label(&folder, Some(&root));
                    items.push(AddrItem::Folder(folder, label, depth + 1));
                }
                let view = folder_tab::folder_view(&dir, &self.notes, &self.dirs);
                if !view.folders.is_empty() || !view.notes.is_empty() {
                    items.push(AddrItem::Sep);
                    items.push(AddrItem::Head(format!(
                        "{} {}",
                        tr("In", "Dans"),
                        folder_tab::folder_label(&dir, Some(&root))
                    )));
                    for (sub, _) in view.folders {
                        let label = vault::stem(&sub);
                        items.push(AddrItem::Folder(sub, label, 0));
                    }
                    for (path, _, _) in view.notes.into_iter().take(20) {
                        let on = shown.as_ref() == Some(&path);
                        let label = vault::stem(&path);
                        items.push(AddrItem::Note(path, label, on));
                    }
                }
                items.push(AddrItem::Sep);
                items.push(AddrItem::Reveal(dir));
            }
        }
        items
    }

    /// Opens the address menu of the shown tab of the active pane, under `at`.
    pub(super) fn open_addr_menu(
        &mut self,
        tab: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.addr_items(tab, cx);
        if items.is_empty() {
            return;
        }
        let back = window.focused(cx);
        self.addr_menu = Some(AddrMenu { at, items, back });
        window.focus(&self.menu_focus, cx);
        cx.notify();
    }

    /// Closes the address menu without running an entry: the keyboard goes back where it was.
    pub(super) fn close_addr_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(back) = self.addr_menu.take().and_then(|menu| menu.back) {
            window.focus(&back, cx);
        }
        cx.notify();
    }

    /// Runs an entry of the address menu.
    fn addr_go(&mut self, item: AddrItem, window: &mut Window, cx: &mut Context<Self>) {
        // A heading or a separator does nothing: the menu stays open.
        if matches!(item, AddrItem::Head(_) | AddrItem::Sep) {
            return;
        }
        match &item {
            // The tree only shows the folder: the keyboard goes back where it was.
            AddrItem::Reveal(_) => self.close_addr_menu(window, cx),
            _ => self.addr_menu = None,
        }
        match item {
            AddrItem::Folder(dir, _, _) => self.open_folder_page(Some(dir), window, cx),
            AddrItem::Note(path, _, _) => self.open(&path, window, cx),
            AddrItem::Reveal(dir) => {
                // The folder is selected and open in the tree, which shows.
                self.nav.reveal(&dir.join("."));
                self.nav.sel = Some(dir.clone());
                self.nav.open.insert(dir);
                if self.nav.panel == Panel::Hidden {
                    self.toggle_sidebar(window, cx);
                }
                self.show_view_quiet(Mode::Tree, cx);
            }
            AddrItem::Head(_) | AddrItem::Sep => {}
        }
        cx.notify();
    }

    /// The address menu, over the window while it is open.
    pub(super) fn render_addr_menu(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let menu = self.addr_menu.as_ref()?;
        let t = self.theme;
        let rows: Vec<gpui::AnyElement> = menu
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let (icon, label, indent, on) = match item {
                    AddrItem::Sep => return menu_separator(t).into_any_element(),
                    AddrItem::Head(text) => {
                        return div()
                            .px(t.px(13.))
                            .pt(t.px(6.))
                            .pb(t.px(2.))
                            .text_size(t.px(11.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.dim)
                            .child(text.clone())
                            .into_any_element();
                    }
                    AddrItem::Folder(_, label, depth) => {
                        ("folder.svg", label.clone(), *depth, false)
                    }
                    AddrItem::Note(_, label, on) => ("note.svg", label.clone(), 0, *on),
                    AddrItem::Reveal(_) => (
                        "c-split.svg",
                        tr("Show in the sidebar", "Afficher dans la barre latérale").to_string(),
                        0,
                        false,
                    ),
                };
                let item = item.clone();
                menu_row(t)
                    .id(SharedString::from(format!("addr-item-{i}")))
                    .debug_selector(move || format!("addr-item-{i}"))
                    .flex()
                    .items_center()
                    .gap(t.px(8.))
                    .pl(t.px(8. + 12. * indent.saturating_sub(1) as f32))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .when(on, |d| {
                        d.text_color(t.accent).font_weight(gpui::FontWeight::MEDIUM)
                    })
                    .child(
                        svg()
                            .path(icon)
                            .size(t.px(15.))
                            .flex_none()
                            .text_color(if on { t.accent } else { t.soft }),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.addr_go(item.clone(), window, cx)
                        }),
                    )
                    .into_any_element()
            })
            .collect();
        let close = || {
            cx.listener(|this: &mut Self, _: &MouseDownEvent, window, cx| {
                this.close_addr_menu(window, cx)
            })
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, close())
                .on_mouse_down(MouseButton::Right, close())
                .child(
                    gpui::anchored()
                        .position(menu.at)
                        .snap_to_window_with_margin(t.px(8.))
                        .child(
                            popover(t)
                                .id("addr-menu")
                                .debug_selector(|| "addr-menu".into())
                                .track_focus(&self.menu_focus)
                                .on_action(cx.listener(|this, _: &CloseHelp, window, cx| {
                                    this.close_addr_menu(window, cx)
                                }))
                                .min_w(t.px(240.))
                                .max_w(t.px(360.))
                                .max_h(t.px(480.))
                                .overflow_y_scroll()
                                .py(t.px(5.))
                                .text_size(t.px(13.))
                                .text_color(t.text)
                                .children(rows)
                                .with_animation(
                                    "addr-in",
                                    Animation::new(Duration::from_millis(110)),
                                    |menu, delta| menu.opacity(delta),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The shown tab of a pane, drawn as its address (v6.2 `.tab.addr`): the folder segment with its menu,
    /// a chevron, the page's name, what follows it, and the cross. Home shows "Search or go to…" instead.
    /// A click anywhere but on the folder segment and the cross opens Search.
    pub(super) fn render_addr(
        &self,
        tab: usize,
        group: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let pane = &self.panes[tab];
        let base = div()
            .id(("tab", tab))
            .debug_selector(move || format!("tab-{tab}"))
            .relative()
            .flex_1()
            .min_w(t.px(match self.band_room(group) {
                r if r >= 480. => 160.,
                r if r >= 300. => 96.,
                _ => 80.,
            }))
            .max_w(t.px(440.))
            .h(t.px(30.))
            .rounded(t.large())
            .border_1()
            .border_color(t.hairline())
            .bg(t.ground)
            .flex()
            .items_center()
            .cursor_text()
            .hover(|s| s.border_color(t.accent.opacity(0.35)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.focus_pane(tab, window, cx)),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_palette("", window, cx)));
        let Some(addr) = self.addr_of(tab, cx) else {
            // Home: the address is the place to search.
            return base
                .px(t.px(10.))
                .gap(t.px(8.))
                .text_color(t.accent)
                .child(
                    svg()
                        .path("i-home.svg")
                        .size(t.px(16.))
                        .flex_none()
                        .text_color(t.accent),
                )
                .child(
                    div()
                        .debug_selector(|| "tab-home".into())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(t.dim)
                        .child(tr("Search or go to…", "Chercher ou aller à…")),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(t.px(11.))
                        .text_color(t.dim)
                        .child(keys::of(cx, &crate::actions::GoTo)),
                );
        };
        let band_foot = t.px(crate::ui::theme::BAND) - t.px(3.);
        let menu_open = self.addr_menu.is_some();
        let seg = addr.up.map(|(_, label)| {
            div()
                .id(("addr-seg", tab))
                .debug_selector(move || format!("addr-seg-{tab}"))
                .flex_shrink(1.)
                .min_w_0()
                .h(t.px(24.))
                .pl(t.px(7.))
                .pr(t.px(4.))
                .rounded(t.small())
                .flex()
                .items_center()
                .gap(t.px(1.))
                .text_color(t.soft)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover).text_color(t.text))
                // No tooltip while the menu is open: it would cover the menu's first rows.
                .when(!menu_open, |d| {
                    d.tooltip(ui::widgets::tip(
                        tr(
                            "Show the whole path and this folder's notes",
                            "Afficher le chemin entier et les notes de ce dossier",
                        ),
                        String::new(),
                        t,
                    ))
                })
                .child(div().min_w_0().truncate().child(label))
                .child(
                    svg()
                        .path("chevron-down.svg")
                        .size(t.px(12.))
                        .flex_none()
                        .text_color(t.dim),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.focus_pane(tab, window, cx);
                        // Right under the address tab (v6.2 change 14): the band's foot, not the pointer.
                        let at = point(e.position.x - px(40.), band_foot);
                        this.open_addr_menu(tab, at, window, cx);
                    }),
                )
                .on_click(|_, _, cx| cx.stop_propagation())
        });
        let has_seg = seg.is_some();
        let dirty = pane.dirty;
        base.pl(t.px(4.))
            .pr(t.px(4.))
            .gap(t.px(2.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(t.text)
            .when(self.tab_italic(tab), |d| d.italic())
            .children(seg)
            .when(has_seg, |d| {
                d.child(
                    svg()
                        .path("chevron-right.svg")
                        .size(t.px(11.))
                        .flex_none()
                        .text_color(t.dim),
                )
            })
            .child(
                div()
                    .debug_selector(move || format!("addr-here-{tab}"))
                    .pl(t.px(if has_seg { 4. } else { 8. }))
                    .min_w_0()
                    .flex_shrink(1.)
                    .truncate()
                    .child(addr.here),
            )
            .children(addr.sub.map(|sub| {
                div()
                    .debug_selector(move || format!("addr-sub-{tab}"))
                    .pl(t.px(8.))
                    .min_w_0()
                    .flex_shrink(1.)
                    .truncate()
                    .font_weight(gpui::FontWeight::NORMAL)
                    .text_color(t.dim)
                    .child(sub)
            }))
            .child(div().flex_1())
            .child(
                div()
                    .id(("tab-close", tab))
                    .debug_selector(move || format!("tab-close-{tab}"))
                    .size(t.px(18.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.small())
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .map(|d| match dirty {
                        true => d.child(div().size(t.px(6.)).rounded_full().bg(t.accent)),
                        false => d
                            .opacity(0.7)
                            .child(svg().path("close.svg").size(t.px(12.)).text_color(t.soft)),
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_tab(tab, window, cx)
                    })),
            )
    }

    /// Back and Forward at the start of a pane's band (v6.2 `.hnav`): dimmed with nowhere to go.
    pub(super) fn render_hnav(&self, group: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let hist = &self.groups[group].hist;
        let arrow = |forward: bool| {
            let can = hist.can(forward, |spot| self.spot_ok(group, spot));
            let (id, icon, label, action): (_, _, _, &dyn Action) = match forward {
                false => (
                    "hist-back",
                    "chevron-left.svg",
                    tr("Back", "Retour"),
                    &crate::actions::GoBack,
                ),
                true => (
                    "hist-forward",
                    "chevron-right.svg",
                    tr("Forward", "Avancer"),
                    &crate::actions::GoForward,
                ),
            };
            ui::components::icon_button::band_button((id, group), icon, false, t)
                .debug_selector(move || format!("{id}-{group}"))
                .size(t.px(28.))
                .when(!can, |d| d.opacity(0.3))
                .tooltip(ui::widgets::tip(label, keys::of(cx, action), t))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(&tab) = this.groups.get(group).map(|g| &g.shown) {
                        this.active = tab;
                    }
                    this.go_history(forward, window, cx)
                }))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(t.px(2.))
            .pl(t.px(6.))
            .pr(t.px(4.))
            .child(arrow(false))
            .child(arrow(true))
    }
}

#[cfg(test)]
mod tests {
    use super::{History, Spot};
    use std::path::PathBuf;

    fn f(name: &str) -> Spot {
        Spot::Folder(PathBuf::from(name))
    }

    #[test]
    fn back_and_forward_walk_what_was_shown() {
        let mut h = History::default();
        h.record(f("a"));
        h.record(f("b"));
        h.record(f("c"));
        assert_eq!(h.step(false, |_| true), Some(f("b")));
        assert_eq!(h.step(false, |_| true), Some(f("a")));
        assert_eq!(h.step(false, |_| true), None);
        assert_eq!(h.step(true, |_| true), Some(f("b")));
        // A new page forgets Forward.
        h.record(f("d"));
        assert!(!h.can(true, |_| true));
        assert_eq!(h.step(false, |_| true), Some(f("b")));
    }

    #[test]
    fn a_page_gone_is_skipped() {
        let mut h = History::default();
        h.record(f("a"));
        h.record(f("gone"));
        h.record(f("c"));
        assert_eq!(h.step(false, |s| *s != f("gone")), Some(f("a")));
    }

    #[test]
    fn the_history_keeps_sixty_pages() {
        let mut h = History::default();
        for i in 0..100 {
            h.record(f(&i.to_string()));
        }
        assert_eq!(h.back.len(), 60);
    }
}
