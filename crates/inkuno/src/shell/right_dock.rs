//! The right dock as the shell draws it: the stacked tools (outline, comments, versions, assistant), their
//! switcher and toggle, and the dock itself. Split from `sidebar.rs`, which keeps the left panel.

use crate::{
    lang::tr, platform::vault, ui::components::icon_button::band_button, ui::widgets::tip,
};
use gpui::{
    Action, Context, CursorStyle, Div, Focusable, MouseButton, MouseDownEvent, ScrollStrategy,
    Stateful, Window, div, prelude::*, px, svg, uniform_list,
};

use super::render::PILL_ROOM;
use super::*;
use crate::ui::theme::{BAND, BAND_HIDDEN};
use crate::views::nav::*;

impl Shell {
    /// The right dock, if it is open and the window leaves the note its room.
    pub(super) fn render_right_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let t = self.theme;
        if !self.right_open() || self.right_width() <= px(0.) {
            return None;
        }
        let content = self.render_stack(true, window, cx);
        // The hairline (DIVIDER) keeps the place between the note and the dock; its handle is laid over
        // both sides and carries the listeners (gpui hits the handle, not the 1 px box).
        let divider = div().flex_none().relative().w(DIVIDER).h_full().child(
            div()
                .id("dock-divider")
                .debug_selector(|| "dock-divider".into())
                .group("dock-divider")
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
                        .bg(t.border)
                        .when(self.nav.right_dragging, |d| d.bg(t.accent))
                        .group_hover("dock-divider", |s| s.bg(t.accent)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        if e.click_count >= 2 {
                            this.nav.right_w = PANEL_W;
                            this.settle_nav(window, cx);
                        } else {
                            this.nav.right_dragging = true;
                        }
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if this.nav.right_dragging {
                            this.settle_nav(window, cx)
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if this.nav.right_dragging {
                            this.settle_nav(window, cx)
                        }
                    }),
                ),
        );
        Some(
            div()
                .h_full()
                .flex()
                .flex_none()
                .child(divider)
                .child(crate::ui::widgets::fade_in(content, "dock-in", &t))
                .into_any_element(),
        )
    }

    /// The tool is drawn in a dock this frame.
    pub(super) fn docked_now(&self, mode: Mode) -> bool {
        if mode == Mode::Scratch {
            return self.left_open();
        }
        self.left_open() && self.dock_tools(false).contains(&mode)
            || self.right_open()
                && self.right_width() > px(0.)
                && self.dock_tools(true).contains(&mode)
    }

    /// A dock: its tools one above the other, each under its header, the folded ones reduced to it.
    pub(super) fn render_stack(
        &mut self,
        right: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let tools = self.dock_tools(right);
        let stacked = tools.len() > 1;
        let active = self.nav.mode;
        let full = !right && self.nav.panel == Panel::Full;
        let width = if right {
            self.right_width()
        } else {
            self.split_width()
        };
        let mut sections: Vec<gpui::AnyElement> = Vec::new();
        for mode in tools.into_iter() {
            self.nav.activate(mode);
            let section = self.render_dock(right, stacked, mode == active, window, cx);
            sections.push(section.into_any_element());
        }
        self.nav.activate(active);
        // The scratch section closes the left dock, under the tree: it takes its own height, the tree the rest.
        if !right {
            sections.push(self.render_scratch(window, cx));
        }
        // Flat, edge to edge: no card and no shadow. Its one hairline is on the left panel's side (the left
        // panel) or none (the right dock, whose divider with the note is the line).
        div()
            .bg(if right { t.bg } else { t.ground })
            // The right band hidden (title bar off): what is left of it is its padding.
            .when(right && !self.band_shown(), |d| d.pt(t.px(BAND_HIDDEN)))
            .overflow_hidden()
            .debug_selector(move || {
                if right {
                    "dock-right".into()
                } else {
                    "nav-panel".into()
                }
            })
            .id(if right { "dock-right" } else { "nav-panel" })
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .map(|d| {
                if full {
                    d.flex_1()
                } else {
                    d.flex_none().w(width)
                }
            })
            .children(sections)
    }

    /// A view's name under the switcher: 12 px semibold, soft. The Review view says how many items it has
    /// open (`Review · N open`).
    fn view_head(&self, mode: Mode) -> Div {
        let t = self.theme;
        let title = match mode {
            Mode::Review => self.review_title(),
            _ => self.tool_title(mode),
        };
        div()
            .debug_selector(move || format!("view-head-{}", mode.name()))
            .flex_none()
            .h(t.px(32.))
            .px(t.px(14.))
            .flex()
            .items_center()
            .gap(t.px(6.))
            .text_size(t.px(12.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.soft)
            .child(title)
    }

    /// The Versions view's button: a version of the note saved now, as Ctrl+Alt+S does (its name asked for).
    fn save_version_row(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let button = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .h(t.px(28.))
                .px(t.px(10.))
                .flex()
                .items_center()
                .rounded(t.small())
                .border_1()
                .border_color(t.border)
                .text_size(t.px(13.))
                .text_color(t.text)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
        };
        div()
            .flex_none()
            .px(t.px(16.))
            .pb(t.px(8.))
            .flex()
            .gap(t.px(8.))
            .child(
                button("version-save")
                    .tooltip(tip(
                        tr(
                            "Save a version of the note",
                            "Enregistrer une version de la note",
                        ),
                        crate::ui::keys::of(cx, &crate::actions::SaveRevision),
                        t,
                    ))
                    .child(tr("Save version", "Enregistrer une version"))
                    .on_click(cx.listener(|this, _, window, cx| this.save_revision(window, cx))),
            )
            .child(
                button("version-clear")
                    .tooltip(tip(
                        tr(
                            "Delete every saved version of the note, after a confirmation",
                            "Supprimer toutes les versions enregistrées de la note, après confirmation",
                        ),
                        crate::ui::keys::of(cx, &crate::actions::ClearHistory),
                        t,
                    ))
                    .child(tr("Clear history", "Effacer l'historique"))
                    .on_click(cx.listener(|this, _, window, cx| this.clear_history(window, cx))),
            )
    }

    /// The name a tool's header and its switcher button show.
    pub(super) fn tool_title(&self, mode: Mode) -> String {
        match (mode, &self.vault) {
            (Mode::Tree, Some(root)) => vault::stem(root),
            (Mode::Search, _) => tr("Search", "Recherche").to_string(),
            (Mode::Outline, _) => tr("Outline", "Plan").to_string(),
            (Mode::Review, _) => tr("Review", "Relecture").to_string(),
            (Mode::Scratch, _) => tr("Scratch", "Brouillons").to_string(),
            (Mode::Versions, _) => tr("Versions", "Versions").to_string(),
            (Mode::Assistant, _) => tr("Assistant", "Assistant").to_string(),
            _ => tr("Recent", "Récents").to_string(),
        }
    }

    /// The right panel's switcher: one icon button per view (`VIEWS`), the shown one on the selection. The
    /// Review button counts the open items of the note; the Assistant's shows a dot while it needs the person.
    pub(super) fn switcher(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let shown = self.dock_tools(true);
        let count = self.review_total;
        let needs = self.assistant.status == crate::shell::assistant::Status::NeedsYou;
        div()
            .flex()
            .items_center()
            .gap(t.px(2.))
            .flex_none()
            .children(VIEWS.into_iter().map(|m| {
                let on = shown.contains(&m);
                let (icon, action): (&'static str, &dyn Action) = match m {
                    Mode::Outline => ("c-outline.svg", &ShowOutlineView),
                    Mode::Review => ("comment.svg", &ShowReviewView),
                    Mode::Versions => ("clock.svg", &crate::actions::ShowVersions),
                    _ => ("assistant.svg", &ShowAssistantView),
                };
                let keys = crate::ui::keys::of(cx, action);
                let badge = match m {
                    Mode::Review if count > 0 => Some(
                        div()
                            .debug_selector(|| "switch-badge".into())
                            // v2 `.badge`: inside the button's corner, 15 px high, 4 px at the sides.
                            .absolute()
                            .top(t.px(2.))
                            .right(t.px(0.))
                            .min_w(t.px(15.))
                            .h(t.px(15.))
                            .px(t.px(4.))
                            .rounded(t.large())
                            .bg(t.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(t.px(10.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.bg)
                            .child(crate::shell::render::badge_label(count)),
                    ),
                    Mode::Assistant if needs => Some(
                        div()
                            .debug_selector(|| "switch-dot".into())
                            .absolute()
                            .top(t.px(2.))
                            .right(t.px(2.))
                            .size(t.px(7.))
                            .rounded_full()
                            .bg(t.accent),
                    ),
                    _ => None,
                };
                div()
                    .id(("switch", m as usize))
                    .debug_selector(move || format!("switch-{}", m.name()))
                    .w(t.px(34.))
                    .h(t.px(30.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .relative()
                    .rounded(t.large())
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .when(on, |d| d.bg(t.pill))
                    .tooltip(tip(self.tool_title(m), keys, t))
                    .child(
                        svg()
                            .path(icon)
                            .size(t.px(18.))
                            .flex_none()
                            .text_color(if on { t.text } else { t.soft }),
                    )
                    .children(badge)
                    .on_click(cx.listener(move |this, _, window, cx| match m {
                        Mode::Review => this.show_review(window, cx),
                        _ => this.show_view(m, window, cx),
                    }))
            }))
    }

    /// The band's right end, beside the window buttons: shows or hides the right panel.
    pub(super) fn render_right_toggle(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let dock = self.right_dock_drawn();
        let shown = self.right_open();
        // An answer waiting for the person shows here too, while the panel is hidden (`switch-dot` in it).
        let needs = self.assistant.status == super::assistant::Status::NeedsYou;
        // The band's 30 px button (v2 `.ib`) centred in the band. Open, the panel's top row holds the window
        // buttons and its view switcher, so the toggle sits in the band just left of the panel. Shut, it sits at
        // the band's right end: beside the window buttons when the app draws them, at 8 px with the system's.
        let right = if dock {
            self.right_width() + DIVIDER + px(8.)
        } else if self.nav.native_bar {
            t.px(8.)
        } else {
            t.px(crate::shell::render::PILL_ROOM)
        };
        div()
            .absolute()
            .top(t.px((BAND - 30.) / 2.))
            .right(right)
            .child(
                ui::components::icon_button::band_button("right-panel", "c-rpanel.svg", shown, t)
                    .debug_selector(|| "right-panel-toggle".into())
                    // It lies over the band's drag area: a press on it is not a move of the window.
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .tooltip(tip(
                        tr(
                            "Right panel: show or hide it",
                            "Panneau de droite : afficher ou masquer",
                        ),
                        crate::ui::keys::of(cx, &ToggleRightPanel),
                        t,
                    ))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.toggle_right_panel(window, cx)),
                    )
                    .children(needs.then(|| {
                        div()
                            .debug_selector(|| "switch-dot".into())
                            .absolute()
                            .top(t.px(2.))
                            .right(t.px(2.))
                            .size(t.px(7.))
                            .rounded_full()
                            .bg(t.accent)
                    })),
            )
            .into_any_element()
    }

    /// Header and content of the tool whose view is in `Nav`, in the right dock or the left one;
    /// `stacked` with others, `keys`: the one that takes the keys of the panel.
    pub(super) fn render_dock(
        &mut self,
        right: bool,
        stacked: bool,
        keys_here: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let (mode, panel) = (self.nav.mode, self.nav.panel);
        let shut = stacked && self.nav.folded.contains(&mode);
        let keys = |action: &dyn Action| crate::ui::keys::of(cx, action);
        // The versions are read here, when their panel is drawn and the note or a save changed them.
        if mode == Mode::Versions {
            self.sync_versions(cx);
        }
        let source = self.rows_source();
        if source != self.nav.rows_from {
            self.nav.rows = self.nav_rows();
            self.nav.rows_from = source;
        }
        if std::mem::take(&mut self.nav.reveal)
            && let Some(ix) = self.selected_row()
        {
            self.nav.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        }
        let full = !right && panel == Panel::Full;
        // Under the window buttons: the top tool of the right dock, or of the left one on the whole window.
        let first = self.dock_tools(right).first() == Some(&mode);
        let folded = self.all_folded();
        let title = self.tool_title(mode);
        // The first tool of the right dock: its header is the band, the view switcher in it. Beside the window
        // buttons and the panel's toggle (both at the band's right end) when the panel has the room for the four
        // views before them; narrower, the switcher is a row under the band.
        let switch = right && first;
        let switcher = switch.then(|| self.switcher(cx));
        // Beside the window buttons when the switcher (142 px, after the 8 px pad) and the room the header keeps
        // free at its right end (PILL_ROOM) fit: from 274 px, so the default 280 px panel holds it in the band. Both
        // sides are scaled (`Theme::px`) and the width is the one the panel is drawn at (`right_width`).
        let beside = self.right_width() >= t.px(8.) + t.px(142.) + t.px(PILL_ROOM);
        let (inline, under) = match beside {
            true => (switcher, None),
            false => (None, switcher),
        };
        let header = div()
            .flex_none()
            .h(t.px(if switch && self.band_shown() {
                BAND
            } else {
                32.
            }))
            .pl(t.px(8.))
            // Over the whole window, the window buttons float over the right end of the header.
            .pr(if (full || right) && first && !self.nav.native_bar {
                t.px(PILL_ROOM)
            } else {
                t.px(4.)
            })
            // A narrow panel at a large scale: its buttons are cut at its edge, never drawn over the note
            // (they are in the palette too).
            .overflow_hidden()
            .flex()
            .items_center()
            .when_some(inline, |d, switcher| d.child(switcher))
            // Zed-style tree header: the panel shows no vault name (it moved to the window's
            // title bar), so the tree's action icons sit at the header's left end, ahead of the
            // title handle — which stays, empty for the tree, as the drag handle and the
            // dock-drag source.
            .when(mode == Mode::Tree, |d| {
                // A note at the vault root, whatever the selection.
                d.child(
                    band_button("nav-file", "file-plus.svg", false, t)
                        .debug_selector(|| "nav-file".into())
                        .tooltip(tip(
                            tr("New note at the root", "Nouvelle note à la racine"),
                            String::new(),
                            t,
                        ))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.new_note_in(None, window, cx)),
                        ),
                )
                .child(
                    band_button("nav-folder", "folder-plus.svg", false, t)
                        .debug_selector(|| "nav-folder".into())
                        .tooltip(tip(
                            tr("New folder", "Nouveau dossier"),
                            keys(&NewFolder),
                            t,
                        ))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.menu_do(Do::NewFolder, this.nav.sel.clone(), window, cx)
                        })),
                )
                // Collapse all; if all already is, expand all.
                .child(
                    band_button(
                        "nav-fold",
                        if folded { "unfold.svg" } else { "fold.svg" },
                        false,
                        t,
                    )
                    .debug_selector(|| "nav-fold".into())
                    .tooltip(tip(
                        if folded {
                            tr("Unfold every folder", "Déplier tous les dossiers")
                        } else {
                            tr("Fold every folder", "Replier tous les dossiers")
                        },
                        String::new(),
                        t,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.fold_all();
                        cx.notify();
                    })),
                )
            })
            // The title is the handle: dragged, the tool goes to the other dock or another place in
            // its stack. The empty part of the header (and the title, on the whole window) moves the
            // window, as a title bar does.
            .child(
                div()
                    .debug_selector(move || format!("tool-head-{}", mode.name()))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .when(!self.nav.native_bar && !switch, |d| {
                        d.map(crate::ui::widgets::drag_window)
                    })
                    .child(
                        div()
                            .id(("tool-title", mode as usize))
                            .debug_selector(move || format!("tool-title-{}", mode.name()))
                            .min_w_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .truncate()
                            // The tree shows no name, so its title handle takes the header's free
                            // space: it stays a dock-drag source (and a window handle through its
                            // parent) even with nothing written in it.
                            .when(mode == Mode::Tree, |d| d.flex_1())
                            // Quiet sans-semibold title (13 px) for a 32 px header: no serif at this size.
                            // The tree shows none: its vault name moved to the window's title bar.
                            .when(mode != Mode::Tree && !switch, |d| {
                                d.font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_size(t.px(13.))
                                    .text_color(t.text)
                                    .child(title.clone())
                            }),
                    )
                    // The band's free part: the handle that moves the window. The switcher is its own row below
                    // the band (below), clear of the window buttons at any panel width.
                    .when(switch, |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .when(!self.nav.native_bar, |d| {
                                    d.map(crate::ui::widgets::drag_window)
                                }),
                        )
                    }),
            )
            // No hide button in the header: the sidebar stays shown; hiding is on the keys
            // and the palette (`hide_tool` unchanged, bring the button back below to restore it).
            .when(!right && first, |d| {
                d.child(
                    band_button(
                        "nav-full",
                        if full { "shrink.svg" } else { "expand.svg" },
                        false,
                        t,
                    )
                    .debug_selector(|| "nav-full".into())
                    .tooltip(tip(
                        if full {
                            tr("Back beside the note", "Revenir à côté de la note")
                        } else {
                            tr("Panel on the whole window", "Panneau en pleine fenêtre")
                        },
                        keys(&ToggleFull),
                        t,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_full(window, cx))),
                )
            });
        // A vault that cannot be read is not an empty one: the tree says so, why and where, and offers
        // another vault rather than a note that could not be written.
        // Scratch notes are no vault's: the scratch section never says the vault cannot be read.
        let unreadable = self
            .vault
            .as_ref()
            .filter(|_| mode != Mode::Scratch)
            .and_then(|root| {
                self.unreadable
                    .iter()
                    .find(|(dir, _)| dir == root)
                    .map(|(_, why)| (root.clone(), *why))
            });
        let nothing = self.nav.rows.is_empty().then(|| {
            if let Some((root, why)) = &unreadable {
                return div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px_4()
                    .text_center()
                    .text_size(t.px(13.))
                    .text_color(t.soft)
                    .child(
                        div()
                            .debug_selector(|| "nav-unreadable".into())
                            .max_w_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child(format!(
                                "{} {}\n« {} »",
                                tr(
                                    "This vault cannot be read:",
                                    "Ce coffre ne peut pas être lu :"
                                ),
                                crate::lang::io_reason(&std::io::Error::from(*why)),
                                vault::shown(root)
                            ))
                            .child(
                                div()
                                    .id("nav-other-vault")
                                    .debug_selector(|| "nav-other-vault".into())
                                    .px_2()
                                    .py_1()
                                    .rounded(t.small())
                                    .cursor_pointer()
                                    .text_color(t.accent)
                                    .hover(|s| s.bg(t.hover))
                                    .child(tr("Open another vault…", "Ouvrir un autre coffre…"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.choose_vault(window, cx)
                                    })),
                            ),
                    );
            }
            let said = match mode {
                Mode::Tree => match keys(&crate::actions::NewNote) {
                    key if key.is_empty() => {
                        tr("Nothing here yet", "Rien ici pour l'instant").to_string()
                    }
                    key => format!(
                        "{}\n{} {key}",
                        tr("Nothing here yet", "Rien ici pour l'instant"),
                        tr("New note:", "Nouvelle note :")
                    ),
                },
                // One line in the 240 px sidebar (C17): the shortcut and what it makes.
                Mode::Scratch => match keys(&crate::actions::NewScratch) {
                    key if key.is_empty() => tr("No scratch note", "Aucun brouillon").to_string(),
                    key => format!("{key}: {}", tr("new scratch note", "nouveau brouillon")),
                },
                Mode::Versions => self.versions_said(),
                _ => tr("No recent note", "Aucune note récente").to_string(),
            };
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .px_4()
                .text_center()
                .text_size(t.px(13.))
                .text_color(t.soft)
                .child(
                    div()
                        // The scratch section has its own: the tree's test finds the tree's message.
                        .debug_selector(move || match mode {
                            Mode::Scratch => "nav-empty-scratch".into(),
                            _ => "nav-empty".into(),
                        })
                        .max_w_full()
                        .child(said),
                )
        });
        // Set again by the selected row if it is drawn.
        self.nav.sel_at.set(None);
        // The rows are drawn later, at layout: they bring their dock's view back for that time.
        let rows = cx.processor(move |this, range, window, cx| {
            let was = this.nav.mode;
            this.nav.activate(mode);
            let rows = this.render_rows(range, window, cx);
            this.nav.activate(was);
            rows
        });
        let list = uniform_list(("nav-rows", mode as usize), self.nav.rows.len(), rows)
            .track_scroll(&self.nav.scroll)
            .flex_1()
            .min_h_0()
            // Outside any row: a drop goes to the root, right-click targets the vault.
            .when(mode == Mode::Tree, |d| {
                d.on_drop(cx.listener(|this, dragged: &Dragged, _, cx| {
                    if let Some(root) = this.vault.clone() {
                        this.move_all(&dragged.paths, &root, cx)
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        this.show_menu(
                            Menu {
                                at: e.position,
                                ..Default::default()
                            },
                            window,
                            cx,
                        );
                    }),
                )
            });
        div()
            .id(("tool", mode as usize))
            .debug_selector(move || format!("tool-{}", mode.name()))
            .relative()
            .w_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            // Its share of the dock's height, or its header alone when folded.
            .map(|d| {
                if shut {
                    d.flex_none()
                } else {
                    d.flex_1().flex_basis(px(0.))
                }
            })
            // A press in a tool brings its view into `Nav` before any of its gestures read it.
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                if this.nav.mode != mode {
                    this.nav.activate(mode);
                    cx.notify();
                }
            }))
            .key_context("Nav")
            .when(keys_here, |d| d.track_focus(&self.nav.focus))
            .on_action(cx.listener(|this, _: &Prev, window, cx| this.nav_step(false, window, cx)))
            .on_action(cx.listener(|this, _: &Next, window, cx| this.nav_step(true, window, cx)))
            .on_action(cx.listener(|this, _: &Fold, window, cx| this.nav_fold(false, window, cx)))
            .on_action(cx.listener(|this, _: &Unfold, window, cx| this.nav_fold(true, window, cx)))
            .on_action(cx.listener(|this, _: &Open, window, cx| {
                if let Some(ix) = this.selected_row() {
                    this.nav_activate(ix, window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                this.menu_do(Do::Rename, this.nav.sel.clone(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &Duplicate, window, cx| {
                this.menu_do(Do::Duplicate, this.nav.sel.clone(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &Trash, window, cx| {
                this.menu_do(Do::Trash, this.nav.sel.clone(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &Close, window, cx| {
                if this.menu.is_some() {
                    return this.close_menu(window, cx);
                }
                if this.icon_pick.is_some() {
                    return this.close_icons(window, cx);
                }
                if this.nav.panel == Panel::Full {
                    this.nav.panel = Panel::Split;
                }
                window.focus(&this.pane().editor.focus_handle(cx), cx);
                this.settle_nav(window, cx);
            }))
            .when(mode != Mode::Tree, |d| {
                d.child(match mode == Mode::Scratch {
                    true => self.quiet_section(mode, shut, cx).into_any_element(),
                    false => header.into_any_element(),
                })
            })
            // Narrower than the switcher and the window buttons: the switcher's own row, under the band.
            .when_some(under, |d, switcher| {
                d.child(
                    div()
                        .debug_selector(|| "switch-row".into())
                        .flex_none()
                        .h(t.px(36.))
                        .pl(t.px(8.))
                        .flex()
                        .items_center()
                        .child(switcher),
                )
            })
            .when(right, |d| d.child(self.view_head(mode)))
            .map(|d| match mode {
                _ if shut => d,
                Mode::Outline => d.child(self.render_outline(cx)),
                Mode::Assistant => d.child(self.render_assistant(window, cx)),
                Mode::Review => d.child(self.render_review(cx)),
                _ => d
                    .when(mode == Mode::Versions, |d| {
                        d.child(self.save_version_row(cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .flex()
                            .flex_col()
                            .child(list)
                            .children(nothing),
                    ),
            })
    }
}
