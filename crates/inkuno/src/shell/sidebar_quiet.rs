//! The quiet sidebar of v6.2 as the shell draws it: its top (the places Home, Notes, Tasks and Search, then
//! the Folders header), its foot, its sections, and the band's sidebar and title-bar buttons. Split from
//! `sidebar.rs`, which keeps the panel and its tree.

use crate::{lang::tr, ui::components::icon_button::band_button, ui::widgets::tip};
use gpui::{Context, Div, Stateful, Window, div, prelude::*, svg};

use super::sidebar::on_sheet;
use super::*;
use crate::ui::components::nav_row::nav_row;
use crate::views::nav::*;

impl Shell {
    /// The sidebar's top (v6.2): the places Home, Notes, Tasks and Search, then the Folders header with its
    /// hover buttons (new folder, new note). The place shown in the active tab is selected.
    pub(super) fn quiet_top(&self, cx: &mut Context<Self>) -> Div {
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
    pub(super) fn quiet_foot(&self, band_shown: bool, cx: &mut Context<Self>) -> Stateful<Div> {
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
