//! The Tasks tab: a filter over the vault's tasks, in the language of the core (`logic::tasks`), with
//! its presets, the filters the user saved (kept in the preferences), its syntax help, and the lists
//! the filter picks, each task drawn as on Home. Nothing typed here reaches a note.

use super::*;
use crate::logic::{
    task_view,
    tasks::{DEFAULT_FILTER, FILTER_HELP, PRESETS, parse_filter},
};
use crate::views::field::{Field, FieldEvent};
use gpui::FontWeight;

/// The Tasks tab of a pane: the filter field, whether the syntax help shows, and its focus.
pub(super) struct TasksTab {
    pub(super) focus: FocusHandle,
    pub(super) field: Entity<Field>,
    pub(super) help: bool,
    pub(super) scroll: gpui::ScrollHandle,
}

impl Shell {
    /// Shows the Tasks tab with `query` in its filter (the default filter when `None`). The one tab of
    /// the window comes to the front, or a new tab opens right of the shown one. Input goes to the field.
    pub(super) fn open_tasks(
        &mut self,
        query: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = query.unwrap_or(DEFAULT_FILTER);
        let tab = match self.panes.iter().position(|pane| pane.tasks.is_some()) {
            Some(tab) => tab,
            None => {
                self.add_tab(window, cx);
                let tab = self.active;
                let theme = self.theme;
                let field = cx.new(|cx| Field::new(query, theme, cx).scrolling());
                cx.subscribe_in(&field, window, |_, _, event: &FieldEvent, _, cx| {
                    if let FieldEvent::Changed = event {
                        cx.notify();
                    }
                })
                .detach();
                self.panes[tab].tasks = Some(TasksTab {
                    focus: cx.focus_handle(),
                    field,
                    help: false,
                    scroll: Default::default(),
                });
                // Its own editor is never shown, and read-only: no text can reach it.
                self.panes[tab]
                    .editor
                    .update(cx, |editor, _| editor.set_readonly(true));
                tab
            }
        };
        self.refresh_tasks(cx);
        if let Some(page) = self.panes[tab].tasks.as_ref() {
            let field = page.field.clone();
            field.update(cx, |field, cx| field.set(query, cx));
        }
        self.active = tab;
        self.focus_pane(tab, window, cx);
        cx.notify();
    }

    /// The filter text of the active Tasks tab.
    fn tasks_query(&self, cx: &App) -> Option<String> {
        self.pane()
            .tasks
            .as_ref()
            .map(|page| page.field.read(cx).line.text.clone())
    }

    /// Puts `query` in the active Tasks tab's filter (a preset or a saved filter was picked).
    fn set_tasks_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if let Some(page) = self.pane().tasks.as_ref() {
            let field = page.field.clone();
            field.update(cx, |field, cx| field.set(query, cx));
        }
        cx.notify();
    }

    /// Saves the active filter under its own text: it becomes a chip, and is kept in the preferences.
    fn save_tasks_filter(&mut self, cx: &mut Context<Self>) {
        let Some(query) = self.tasks_query(cx).map(|q| q.trim().to_string()) else {
            return;
        };
        // A name and a query are one line each: no break, no tab in them.
        let query = query.replace(['\n', '\t', '\r'], " ");
        if self.prefs.filters.iter().any(|(_, q)| *q == query) {
            return;
        }
        self.prefs.filters.push((query.clone(), query));
        self.save_prefs();
        cx.notify();
    }

    /// Shows or hides the syntax help of the active Tasks tab.
    fn toggle_tasks_help(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.pane_mut().tasks.as_mut() {
            page.help = !page.help;
        }
        cx.notify();
    }

    /// The Tasks tab of the active pane, drawn in place of its note.
    pub(super) fn render_tasks_tab(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let Some(page) = self.pane().tasks.as_ref() else {
            return div().into_any_element();
        };
        let query = page.field.read(cx).line.text.clone();
        let parsed = parse_filter(&query);
        let today = today();
        let saved_here = self.prefs.filters.iter().any(|(_, q)| *q == query.trim());

        let field = div()
            .flex()
            .items_center()
            .gap(t.px(10.))
            .h(t.px(44.))
            .px(t.px(14.))
            .rounded(t.sheet())
            .border_1()
            .border_color(t.line)
            .bg(t.panel)
            .child(
                svg()
                    .path("search.svg")
                    .size(t.px(17.))
                    .flex_none()
                    .text_color(t.dim),
            )
            .child(div().flex_1().min_w_0().child(page.field.clone()));

        // The line under the field: the count, or the fault of the filter in faint text.
        let (count, status) = match &parsed {
            Ok(filter) => {
                let groups = task_view::run(filter, self.tasks.notes.as_slice(), today);
                let n: usize = groups.iter().map(|g| g.rows.len()).sum();
                (
                    Some(groups),
                    format!("{n} {}", tr("open tasks", "tâches ouvertes")),
                )
            }
            Err(e) => (None, e.message.clone()),
        };
        let syntax = div()
            .id("tasks-syntax")
            .debug_selector(|| "tasks-syntax".into())
            .flex_none()
            .flex()
            .items_center()
            .gap(t.px(4.))
            .text_size(t.px(12.))
            .text_color(t.accent)
            .cursor_pointer()
            .child(svg().path("info.svg").size(t.px(14.)).text_color(t.accent))
            .child(if page.help {
                tr("Hide syntax", "Masquer la syntaxe")
            } else {
                tr("Syntax", "Syntaxe")
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_tasks_help(cx)));
        let hint = div()
            .flex()
            .items_center()
            .justify_between()
            .mt(t.px(6.))
            .mb(t.px(14.))
            .text_size(t.px(12.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(if parsed.is_ok() { t.soft } else { t.dim })
                    .child(status),
            )
            .child(syntax);

        let help = page.help.then(|| {
            let mut table = div()
                .flex()
                .flex_col()
                .mb(t.px(14.))
                .rounded(t.card())
                .border_1()
                .border_color(t.line)
                .bg(t.panel)
                .text_size(t.px(12.))
                .text_color(t.soft);
            table = table.child(
                div()
                    .flex()
                    .px(t.px(10.))
                    .py(t.px(6.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().w(t.px(300.)).child(tr("Write", "Écrire")))
                    .child(div().flex_1().child(tr("Shows", "Affiche"))),
            );
            for (write, shows) in FILTER_HELP {
                table = table.child(
                    div()
                        .flex()
                        .items_center()
                        .px(t.px(10.))
                        .py(t.px(5.))
                        .border_t_1()
                        .border_color(t.line)
                        .child(
                            div().w(t.px(300.)).flex_none().child(
                                div()
                                    .px(t.px(4.))
                                    .rounded(t.small())
                                    .bg(t.chip.unwrap_or(t.hover))
                                    .text_color(t.text)
                                    .child(write),
                            ),
                        )
                        .child(div().flex_1().child(shows)),
                );
            }
            table
        });

        // The presets, then the saved filters, then the one to save when the query is new.
        let chip_of = |id: String, label: String, value: String, cx: &mut Context<Self>| {
            let on = value == query.trim();
            let picked = value.clone();
            let selector = id.clone();
            div()
                .id(gpui::SharedString::from(id))
                .debug_selector(move || selector.clone())
                .flex_none()
                .h(t.px(26.))
                .px(t.px(10.))
                .flex()
                .items_center()
                .rounded(t.small())
                .border_1()
                .border_color(if on { t.accent } else { t.line })
                .bg(if on { t.accent.opacity(0.12) } else { t.panel })
                .text_size(t.px(12.))
                .text_color(if on { t.accent } else { t.text })
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.set_tasks_query(&picked, cx)))
        };
        let mut chips: Vec<gpui::AnyElement> = PRESETS
            .iter()
            .enumerate()
            .map(|(i, (name, q))| {
                chip_of(
                    format!("tasks-preset-{i}"),
                    name.to_string(),
                    q.to_string(),
                    cx,
                )
                .into_any_element()
            })
            .collect();
        for (i, (name, q)) in self.prefs.filters.iter().enumerate() {
            chips.push(
                chip_of(format!("tasks-saved-{i}"), name.clone(), q.clone(), cx).into_any_element(),
            );
        }
        if !saved_here && !query.trim().is_empty() && parsed.is_ok() {
            chips.push(
                div()
                    .id("tasks-save")
                    .debug_selector(|| "tasks-save".into())
                    .flex_none()
                    .h(t.px(26.))
                    .px(t.px(10.))
                    .flex()
                    .items_center()
                    .gap(t.px(4.))
                    .rounded(t.small())
                    .border_1()
                    .border_color(t.line)
                    .text_size(t.px(12.))
                    .text_color(t.accent)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(svg().path("plus.svg").size(t.px(14.)).text_color(t.accent))
                    .child(tr("Save filter", "Enregistrer le filtre"))
                    .on_click(cx.listener(|this, _, _, cx| this.save_tasks_filter(cx)))
                    .into_any_element(),
            );
        }
        let chip_row = div()
            .flex()
            .flex_wrap()
            .gap(t.px(6.))
            .mb(t.px(18.))
            .children(chips);

        // The lists: a heading each when there are several, then their tasks, or "No tasks match.".
        let mut results = div().flex().flex_col().gap(t.px(14.));
        if let Some(groups) = count {
            let many = groups.len() > 1;
            for (gi, group) in groups.iter().enumerate() {
                let mut list = div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .rounded(t.card())
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .overflow_hidden();
                if many {
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(t.px(14.))
                            .py(t.px(9.))
                            .child(
                                div()
                                    .font_family(crate::ui::assets::mono())
                                    .text_size(t.px(12.))
                                    .text_color(t.text)
                                    .child(group.query.clone()),
                            )
                            .child(
                                div()
                                    .text_size(t.px(12.))
                                    .text_color(t.dim)
                                    .child(group.rows.len().to_string()),
                            ),
                    );
                }
                if group.rows.is_empty() {
                    list = list.child(
                        div()
                            .px(t.px(14.))
                            .py(t.px(12.))
                            .border_t_1()
                            .border_color(t.line)
                            .text_size(t.px(13.))
                            .text_color(t.soft)
                            .child(tr("No tasks match.", "Aucune tâche ne correspond.")),
                    );
                }
                for (ri, row) in group.rows.iter().enumerate() {
                    let note = &self.tasks.notes[row.note];
                    list = list.child(self.task_row(
                        (gi + 1) * 10_000 + ri,
                        note,
                        &row.task,
                        true,
                        cx,
                    ));
                }
                results = results.child(list);
            }
        }

        let page_column = div()
            .w_full()
            .max_w(t.px(780.))
            .mx_auto()
            .px(t.px(48.))
            .pt(t.px(40.))
            .pb(t.px(80.))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(t.px(16.))
                    .text_size(t.px(36.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(t.px(40.))
                    .text_color(t.text)
                    .child(tr("Tasks", "Tâches")),
            )
            .child(field)
            .child(hint)
            .children(help)
            .child(chip_row)
            .child(results);
        div()
            .id("tasks-page")
            .debug_selector(|| "tasks-page".into())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&page.scroll)
            .child(page_column)
            .into_any_element()
    }
}
