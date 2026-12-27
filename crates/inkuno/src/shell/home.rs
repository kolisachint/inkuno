//! The Home view: the day at a glance, drawn in a tab of its own (the sidebar's Home row, the palette)
//! and on an empty pane. It has the date, the two actions (New note, Scratch note), today's daily
//! note with its progress, the tasks due today or overdue (ticked and opened from here, `tasks.rs`),
//! and the five notes opened last. Nothing typed here reaches a note: the tab's own editor is never
//! shown, as on the Settings tab.

use std::time::SystemTime;

use super::*;
use crate::logic::{
    recall, task_view,
    tasks::{self as task, DEFAULT_FILTER, parse_filter},
};
use gpui::{FontWeight, PathBuilder, canvas, point, px, relative};

/// How many tasks of today the Home view lists before it says how many more there are.
const DUE_SHOWN: usize = 12;

/// The Home tab of a pane: its focus. It has no file.
pub(super) struct HomeTab {
    pub(super) focus: FocusHandle,
    /// The tab Home was opened over at launch (its editor): closing Home shows it again.
    pub(super) back: Option<gpui::EntityId>,
}

/// Below this width the two columns of Home stack.
const ONE_COLUMN: f32 = 720.;

/// Below this width the actions of Home drop their shortcut hints (`New note  Ctrl+N`).
const HINTS_FROM: f32 = 560.;

/// A card of Home and of the Tasks page: the sheet with its faint border, as v4.2's `.hcard` (1 px
/// `--line`, 14 px radius).
pub(super) fn card(t: Theme) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(t.home_card())
        .bg(t.panel)
        .border_1()
        .border_color(t.hairline())
        .overflow_hidden()
}

/// A line of a card under its heading or its previous row, with a hairline above it: an empty note
/// ("Nothing due today."), or a count of more rows. v4.2's `.empty-t`: 12 px above, 14 px under, 13 px soft.
pub(super) fn card_note(t: Theme, text: String) -> Div {
    div()
        .px(t.px(14.))
        .pt(t.px(12.))
        .pb(t.px(14.))
        .border_t_1()
        .border_color(t.hairline())
        .text_size(t.px(13.))
        .text_color(t.soft)
        .child(text)
}

/// A card's heading: its title, its count (when it has one), and what sits at its right. The title
/// gives way first: it truncates, and the count and the right side keep their room.
pub(super) fn card_head(
    t: Theme,
    title: &str,
    count: Option<usize>,
    right: Option<gpui::AnyElement>,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.px(12.))
        .px(t.px(14.))
        .pt(t.px(12.))
        .pb(t.px(10.))
        .text_size(t.px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text)
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(t.px(6.))
                .child(div().min_w_0().truncate().child(title.to_string()))
                .children(count.map(|count| {
                    div()
                        .flex_none()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.dim)
                        .child(count.to_string())
                })),
        )
        .children(right.map(|right| div().flex_none().whitespace_nowrap().child(right)))
}

/// The progress ring of the daily note: a track, the done share in accent, and `done/total` in its middle.
fn ring(done: usize, total: usize, t: Theme) -> impl IntoElement {
    let share = if total == 0 {
        0.
    } else {
        done as f32 / total as f32
    };
    // The track is the faint `--line` of the prototype, under the accent arc.
    let (track, accent) = (t.hairline(), t.accent);
    div()
        .flex_none()
        .relative()
        .size(t.px(46.))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let center = bounds.center();
                    let radius = px(19.);
                    let at = |angle: f32| {
                        point(
                            center.x + radius * angle.cos(),
                            center.y + radius * angle.sin(),
                        )
                    };
                    // The track: a whole circle, drawn as a closed ring of short strokes.
                    let mut ring = PathBuilder::stroke(px(4.));
                    let steps = 48;
                    for i in 0..=steps {
                        let angle = -std::f32::consts::FRAC_PI_2
                            + std::f32::consts::TAU * i as f32 / steps as f32;
                        if i == 0 {
                            ring.move_to(at(angle));
                        } else {
                            ring.line_to(at(angle));
                        }
                    }
                    if let Ok(path) = ring.build() {
                        window.paint_path(path, track);
                    }
                    if share > 0. {
                        let mut arc = PathBuilder::stroke(px(4.));
                        let steps = ((steps as f32 * share).ceil() as usize).max(1);
                        for i in 0..=steps {
                            let angle = -std::f32::consts::FRAC_PI_2
                                + std::f32::consts::TAU * share * i as f32 / steps as f32;
                            if i == 0 {
                                arc.move_to(at(angle));
                            } else {
                                arc.line_to(at(angle));
                            }
                        }
                        if let Ok(path) = arc.build() {
                            window.paint_path(path, accent);
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(t.px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(format!("{done}/{total}")),
        )
}

/// The shortcut hint of an action button, or nothing when the pane is too narrow for hints.
fn shortcut(hints: bool, cx: &Context<Shell>, action: &dyn gpui::Action) -> String {
    if hints {
        keys::of(cx, action)
    } else {
        String::new()
    }
}

/// A button of the actions row: an icon, its name, and its shortcut. A click runs `action`.
pub(super) fn action_button(
    id: &'static str,
    icon: &'static str,
    label: &str,
    keys: String,
    action: fn() -> Box<dyn gpui::Action>,
    t: Theme,
    cx: &mut Context<Shell>,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .h(t.px(34.))
        .px(t.px(12.))
        .flex()
        .flex_none()
        .items_center()
        .gap(t.px(8.))
        .rounded(t.tab())
        .border_1()
        .border_color(t.hairline())
        .bg(t.panel)
        .text_size(t.px(13.))
        .text_color(t.text)
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .child(
            svg()
                .path(icon)
                .size(t.px(16.))
                .flex_none()
                .text_color(t.accent),
        )
        .child(label.to_string())
        .children((!keys.is_empty()).then(|| {
            div()
                .ml(t.px(2.))
                .text_size(t.px(11.))
                .text_color(t.dim)
                .whitespace_nowrap()
                .child(keys)
        }))
        .on_click(cx.listener(move |_, _, window, cx| {
            window.dispatch_action(action(), cx);
        }))
}

impl Shell {
    /// Shows the Home tab: the one tab of the window comes to the front, or opens in a tab of its own.
    /// Input goes to the page.
    pub(super) fn open_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = match self.panes.iter().position(|pane| pane.home.is_some()) {
            Some(tab) => tab,
            None => {
                // An empty new note takes the Home tab. A preview or a note with a path keeps its tab: Home
                // would otherwise sit over that path, and opening the file again would show Home.
                let spare =
                    self.pane().path.is_none() && !self.pane().preview && self.spare_tab(cx);
                if !spare {
                    self.add_tab(window, cx);
                }
                self.make_home(cx);
                self.active
            }
        };
        self.refresh_tasks(cx);
        self.active = tab;
        self.focus_pane(tab, window, cx);
        cx.notify();
    }

    /// The window opens on Home: the Home tab comes first in the first pane and is shown, the tabs
    /// of last time stay open beside it.
    pub(super) fn open_home_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.iter().any(|pane| pane.home.is_some()) {
            return self.open_home(window, cx);
        }
        let group = self.layout.panes().first().copied().unwrap_or(0);
        let Some(&first) = self.groups.get(group).and_then(|g| g.tabs.first()) else {
            return self.open_home(window, cx);
        };
        let shown = self.groups[group].shown;
        let back = self.panes.get(shown).map(|pane| pane.editor.entity_id());
        self.active = first;
        // An empty new note (nothing restored) becomes Home itself.
        let spare = self.pane().path.is_none() && !self.pane().preview && self.spare_tab(cx);
        if !spare {
            self.add_tab(window, cx);
            let tab = self.active;
            let tabs = &mut self.groups[group].tabs;
            if let Some(at) = tabs.iter().position(|t| *t == tab) {
                tabs.remove(at);
                tabs.insert(0, tab);
            }
        }
        self.make_home(cx);
        if !spare && let Some(home) = self.pane_mut().home.as_mut() {
            home.back = back;
        }
        self.refresh_tasks(cx);
        self.focus_pane(self.active, window, cx);
        cx.notify();
    }

    /// The active tab becomes the Home tab: no file, a read-only editor that is never shown.
    pub(super) fn make_home(&mut self, cx: &mut Context<Self>) {
        let tab = self.active;
        let pane = self.pane_mut();
        (pane.path, pane.preview, pane.fresh) = (None, false, false);
        (pane.day, pane.draft) = (None, String::new());
        self.panes[tab].home = Some(HomeTab {
            focus: cx.focus_handle(),
            back: None,
        });
        // Its own editor is never shown, and read-only: no text can reach it.
        self.panes[tab]
            .editor
            .update(cx, |editor, _| editor.set_readonly(true));
    }

    /// The Home tab of pane `group`, drawn in place of its note.
    pub(super) fn render_home_tab(&self, group: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let page = self.home_page(self.group_width(group), cx);
        // Its focus is the tab's: input (and the shortcuts) reach the window through the page.
        match self.pane().home.as_ref() {
            Some(home) => page.track_focus(&home.focus).into_any_element(),
            None => page.into_any_element(),
        }
    }

    /// The width of pane `group` on screen: its share of the panes' area (the whole area when it is
    /// shown alone). Measured while drawing, so it is one frame behind; 0 until it is measured.
    pub(super) fn group_width(&self, group: usize) -> Pixels {
        let area = self.pane_box.get().size.width;
        if self.alone() == Some(group) {
            return area;
        }
        self.layout
            .rects()
            .into_iter()
            .find(|(g, _)| *g == group)
            .map_or(area, |(_, rect)| area * rect.w)
    }

    /// The Home page: the view of the day, in the Home tab. Never drawn over a note. Scrolls when it
    /// is taller than the pane. `width` is the pane's width: under `ONE_COLUMN` the cards stack.
    pub(super) fn home_page(&self, width: Pixels, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let today = today();
        let narrow = width > px(0.) && width < px(ONE_COLUMN);
        let hints = width <= px(0.) || width >= px(HINTS_FROM);
        let pad = if narrow { 22. } else { 48. };

        let eyebrow = div()
            .text_size(t.px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.accent)
            .child(task_view::full_date(today));
        // The title is the bundled serif, as the prototype's `.home h1` (40 px, SemiBold, 1.1).
        let title = div()
            .mt(t.px(2.))
            .mb(t.px(18.))
            .font_family(crate::ui::assets::serif())
            .text_size(t.px(40.))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(t.px(44.))
            .text_color(t.text)
            .child(tr("Home", "Accueil"));
        let actions = div()
            .mb(t.px(24.))
            .flex()
            .flex_wrap()
            .gap(t.px(8.))
            .child(action_button(
                "home-new",
                "plus.svg",
                tr("New note", "Nouvelle note"),
                shortcut(hints, cx, &NewNote),
                || Box::new(NewNote),
                t,
                cx,
            ))
            .child(action_button(
                "home-scratch",
                "pencil.svg",
                tr("Scratch note", "Brouillon"),
                shortcut(hints, cx, &NewScratch),
                || Box::new(NewScratch),
                t,
                cx,
            ));

        let left = div()
            .flex()
            .flex_col()
            .gap(t.px(16.))
            .min_w_0()
            .child(self.daily_card(today, cx))
            .child(self.due_card(today, cx));
        let right = div()
            .flex()
            .flex_col()
            .gap(t.px(16.))
            .min_w_0()
            .child(self.recent_card(cx));
        let grid = if narrow {
            div()
                .flex()
                .flex_col()
                .gap(t.px(16.))
                .child(left)
                .child(right)
        } else {
            div()
                .flex()
                .items_start()
                .gap(t.px(16.))
                .child(div().w(relative(0.535)).min_w_0().child(left))
                .child(div().w(relative(0.465)).min_w_0().child(right))
        };

        div()
            .id("home-page")
            .debug_selector(|| "home-page".into())
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(t.px(820.))
                    .mx_auto()
                    .px(t.px(pad))
                    .pt(t.px(if narrow { 28. } else { 40. }))
                    .pb(t.px(80.))
                    .flex()
                    .flex_col()
                    .child(eyebrow)
                    .child(title)
                    .child(actions)
                    .child(grid),
            )
    }

    /// Today's daily note: its progress ring, the count of its tasks, and the start of its text. A
    /// click opens it (creating it, as the Today row of the sidebar does).
    fn daily_card(&self, today: markdown::Date, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let note = self
            .daily_note(today)
            .and_then(|path| self.notes.iter().find(|n| n.path == path));
        let (done, total) = note.map_or((0, 0), |n| task::task_counts(&n.body));
        let excerpt = note.map_or(String::new(), |n| recall::first_line(&n.body));
        let summary = if total > 0 {
            format!(
                "{done} {} {total} {}",
                tr("of", "sur"),
                tr("tasks done", "tâches faites")
            )
        } else {
            tr("No tasks yet", "Aucune tâche pour l'instant").to_string()
        };
        div()
            .id("home-today")
            .debug_selector(|| "empty-today".into())
            .w_full()
            .min_w_0()
            .p(t.px(16.))
            .rounded(t.home_card())
            .bg(t.panel)
            .border_1()
            .border_color(t.hairline())
            .shadow(t.menu())
            .cursor_pointer()
            .hover(|s| s.border_color(t.accent.opacity(0.35)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t.px(13.))
                    .child(ring(done, total, t))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(t.px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(tr("Daily note", "Note du jour")),
                            )
                            .child(
                                div()
                                    .mt(t.px(1.))
                                    .text_size(t.px(12.))
                                    .text_color(t.soft)
                                    .child(summary),
                            )
                            .child(
                                div()
                                    .mt(t.px(1.))
                                    .text_size(t.px(12.))
                                    .text_color(t.dim)
                                    .child(task_view::long_date(today)),
                            ),
                    ),
            )
            // The start of the note's text, when it has some: no empty rule otherwise.
            .children((!excerpt.is_empty()).then(|| {
                div()
                    .mt(t.px(12.))
                    .pt(t.px(11.))
                    .border_t_1()
                    .border_color(t.hairline())
                    .text_size(t.px(14.))
                    .line_height(t.px(21.))
                    .text_color(t.soft)
                    .line_clamp(3)
                    .child(excerpt)
            }))
            .on_click(cx.listener(|this, _, window, cx| this.open_today(window, cx)))
    }

    /// The tasks due today or overdue, in the order the Tasks view gives them, with a link to the
    /// Tasks view and its filters.
    fn due_card(&self, today: markdown::Date, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let notes = self.tasks.notes.as_slice();
        let rows: Vec<task_view::Row> = parse_filter(DEFAULT_FILTER)
            .ok()
            .and_then(|filter| task_view::run(&filter, notes, today).into_iter().next())
            .map(|group| group.rows)
            .unwrap_or_default();
        let total = rows.len();
        let all_tasks = div()
            .id("home-all-tasks")
            .text_size(t.px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.accent)
            .cursor_pointer()
            .child(tr("Open Tasks", "Ouvrir les tâches"))
            .on_click(cx.listener(|this, _, window, cx| this.open_tasks(None, window, cx)));
        let add = div()
            .id("home-add-task")
            .debug_selector(|| "home-add-task".into())
            .flex_none()
            .cursor_pointer()
            .child(svg().path("plus.svg").size(t.px(15.)).text_color(t.accent))
            .on_click(cx.listener(|this, _, window, cx| this.open_quick_task(window, cx)));
        let head_right = div()
            .flex()
            .items_center()
            .gap(t.px(10.))
            .child(add)
            .child(all_tasks);
        let mut body = card(t).child(card_head(
            t,
            tr("Today and overdue", "Aujourd'hui et en retard"),
            Some(total),
            Some(head_right.into_any_element()),
        ));
        if rows.is_empty() {
            body = body.child(card_note(
                t,
                tr("Nothing due today.", "Rien à faire aujourd'hui.").to_string(),
            ));
        }
        for (i, row) in rows.iter().take(DUE_SHOWN).enumerate() {
            body = body.child(self.task_row(1000 + i, &notes[row.note], &row.task, true, true, cx));
        }
        if total > DUE_SHOWN {
            body = body.child(card_note(
                t,
                format!(
                    "{} {}",
                    total - DUE_SHOWN,
                    tr("more in Tasks", "de plus dans Tâches")
                ),
            ));
        }
        body
    }

    /// The five notes and HTML pages opened last, most recent first: each with its age, its folder
    /// and the start of its text (a page reads "HTML page"). A click opens it.
    fn recent_card(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let now = SystemTime::now();
        let items: Vec<RecentItem> = self
            .recent
            .iter()
            .filter_map(|path| recent_item(path, &self.notes, self.vault.as_deref()))
            .take(5)
            .collect();
        let mut body = card(t).child(card_head(t, tr("Recent", "Récentes"), None, None));
        if items.is_empty() {
            body = body.child(card_note(
                t,
                tr("No recent note yet.", "Aucune note récente.").to_string(),
            ));
        }
        for (i, note) in items.into_iter().enumerate() {
            // A page shows no age: the file's date says when it was written, not when it was opened.
            let age = note.mtime.map_or_else(String::new, |mtime| {
                let days = now.duration_since(mtime).unwrap_or_default().as_secs() / 86_400;
                recall::ago(days as i64).to_string()
            });
            let folder = note
                .path
                .parent()
                .filter(|dir| Some(*dir) != self.vault.as_deref())
                .and_then(|dir| dir.file_name())
                .map_or_else(
                    || tr("Notes", "Notes").to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
            let path = note.path.clone();
            let target = note.path.clone();
            let in_vault = !note.page
                && self
                    .vault
                    .as_deref()
                    .is_some_and(|root| note.path.starts_with(root));
            // A page has a small globe before its name, in the faint grey of the age.
            let globe = note.page.then(|| {
                svg()
                    .path("i-globe.svg")
                    .size(t.px(13.))
                    .flex_none()
                    .self_center()
                    .text_color(t.dim)
            });
            body = body.child(
                div()
                    .id(gpui::SharedString::from(format!("home-recent-{i}")))
                    .debug_selector(move || format!("empty-recall-{i}"))
                    .w_full()
                    .min_w_0()
                    .px(t.px(14.))
                    .py(t.px(10.))
                    .border_t_1()
                    .border_color(t.hairline())
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(t.px(8.))
                            .children(globe)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(t.px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text)
                                    .child(vault::stem(&note.path)),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(t.px(12.))
                                    .text_color(t.dim)
                                    .child(age),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .mt(t.px(1.))
                            .text_size(t.px(12.))
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.accent)
                                    .child(folder),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(t.soft)
                                    .child(format!(" · {}", note.line)),
                            ),
                    )
                    .when(in_vault, |row| {
                        // Right-click: the menu of the note, as in the tree (rename, move, trash…).
                        row.on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                                this.nav.marked.clear();
                                this.nav.sel = Some(target.clone());
                                this.show_menu(
                                    nav::Menu {
                                        at: e.position,
                                        target: Some(target.clone()),
                                        ..Default::default()
                                    },
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| this.open(&path, window, cx))),
            );
        }
        body
    }
}

/// A row of Home's Recent card: a note of the vault, or an HTML page opened in the app.
pub(super) struct RecentItem {
    pub(super) path: PathBuf,
    /// When the note was changed; none for a page, whose file date is not when it was opened.
    mtime: Option<SystemTime>,
    /// The start of the note's text, or "HTML page" for a page.
    line: String,
    /// An HTML page: its row has a globe before its name, as on the iPhone.
    pub(super) page: bool,
}

/// The Recent row for `path` from the recent list: the note it names, or the HTML page when it is
/// one of the vault (`root`) still on disk. None for anything else (a note since removed, a picture,
/// a page outside the vault).
pub(super) fn recent_item(path: &Path, notes: &[Note], root: Option<&Path>) -> Option<RecentItem> {
    if let Some(note) = notes.iter().find(|n| n.path == path) {
        return Some(RecentItem {
            path: note.path.clone(),
            mtime: Some(note.mtime),
            line: recall::first_line(&note.body),
            page: false,
        });
    }
    if !platform::viewer::is_html(path) || !root.is_some_and(|root| path.starts_with(root)) {
        return None;
    }
    if !path.is_file() {
        return None;
    }
    Some(RecentItem {
        path: path.to_path_buf(),
        mtime: None,
        line: tr("HTML page", "Page HTML").to_string(),
        page: true,
    })
}
