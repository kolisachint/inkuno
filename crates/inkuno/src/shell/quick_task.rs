//! "Add a task": a small popup over the window with one field. Enter writes the task at the end of
//! today's daily note, through the tab that holds it when there is one, else on disk; the note is
//! made if it is not written yet. What a task line is, and its date, are the core's (`logic::tasks`).

use std::{io, sync::Arc};

use super::*;
use crate::logic::{note, tasks as task};
use crate::platform::vault::Quiet;
use crate::ui::components::{button::button, popover::floating};
use crate::views::field::{Field, FieldEvent};
use gpui::FontWeight;

/// The popup while it is open: its field, and where the input was before it.
pub(super) struct QuickTask {
    pub(super) field: Entity<Field>,
    back: Option<FocusHandle>,
    _subscription: Subscription,
}

impl Shell {
    /// Opens the popup with its field focused; open already, the field takes the input again.
    pub(super) fn open_quick_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            let msg = tr("Open a folder first.", "Ouvrez d'abord un dossier.");
            return self.say(Tone::Info, msg, cx);
        }
        if let Some(quick) = &self.quick_task {
            window.focus(&quick.field.focus_handle(cx), cx);
            return;
        }
        let back = window.focused(cx);
        let theme = self.theme;
        let field = cx.new(|cx| Field::new("", theme, cx).scrolling());
        let subscription = cx.subscribe_in(
            &field,
            window,
            |this, _, event: &FieldEvent, window, cx| match event {
                FieldEvent::Done => this.submit_quick_task(window, cx),
                FieldEvent::Cancel => this.close_quick_task(window, cx),
                FieldEvent::Changed => cx.notify(),
            },
        );
        window.focus(&field.focus_handle(cx), cx);
        self.quick_task = Some(QuickTask {
            field,
            back,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Closes the popup without writing; the input goes back where it was.
    fn close_quick_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(quick) = self.quick_task.take() else {
            return;
        };
        match quick.back {
            Some(back) => window.focus(&back, cx),
            None => self.focus_pane(self.active, window, cx),
        }
        cx.notify();
    }

    /// Enter or Add: the task is written and the popup closes. It stays open, its text kept, when the
    /// entry names no task or the note could not be written.
    fn submit_quick_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(quick) = self.quick_task.as_ref() else {
            return;
        };
        let entry = quick.field.read(cx).line.text.clone();
        if !self.add_task_today(&entry, cx) {
            return;
        }
        self.close_quick_task(window, cx);
        let msg = tr(
            "Task added to today's note.",
            "Tâche ajoutée à la note du jour.",
        );
        self.say(Tone::Done, msg, cx);
    }

    /// Writes the task `entry` at the end of today's daily note. False when nothing was added: the
    /// entry names no task (said nothing), or the note could not be written (said).
    fn add_task_today(&mut self, entry: &str, cx: &mut Context<Self>) -> bool {
        let Some(root) = self.vault.clone() else {
            return false;
        };
        let day = today();
        if task::add_task("", entry, day).is_none() {
            return false;
        }
        let listed = self.daily_note(day);
        let own = listed
            .clone()
            .unwrap_or_else(|| root.join(daily::path(day)));
        // The tab of the note, or the one of a note of the day started and not written yet: a second
        // file is never made beside it.
        let tab = self
            .panes
            .iter()
            .position(|p| p.path.as_ref() == Some(&own))
            .or_else(|| {
                let started = |p: &Pane| p.day == Some(day) && p.path.is_none();
                listed
                    .is_none()
                    .then(|| self.panes.iter().position(started))
                    .flatten()
            });
        let added = match (tab, listed) {
            (Some(tab), _) => self.add_in_tab(tab, entry, day, cx),
            (None, Some(path)) => self.add_on_disk(&root, &path, entry, day, cx),
            (None, None) => self.add_in_new_note(&root, &own, entry, day, cx),
        };
        if added {
            self.refresh_tasks(cx);
            cx.notify();
        }
        added
    }

    /// The task in the note of tab `tab`, as one undo step, then saved: unsaved text stays.
    fn add_in_tab(
        &mut self,
        tab: usize,
        entry: &str,
        day: markdown::Date,
        cx: &mut Context<Self>,
    ) -> bool {
        let editor = self.panes[tab].editor.clone();
        let text = editor.read(cx).text().to_string();
        let Some((range, with)) = task::add_edit(&text, entry, day) else {
            return false;
        };
        let removed = text[range.clone()].to_string();
        let added = range.start..range.start + with.len();
        let edit = (range, with.clone());
        editor.update(cx, |e, cx| e.absorb(&[edit], cx));
        self.panes[tab].dirty = true;
        let saved = self.in_pane(tab, |this| this.flush_one(cx));
        // Not saved: the line comes out of the text again, so that a second Enter does not double it.
        if !saved && editor.read(cx).text().get(added.clone()) == Some(with.as_str()) {
            editor.update(cx, |e, cx| e.absorb(&[(added, removed)], cx));
        }
        saved
    }

    /// The task in a note that is not open, written as a background save writes one. A note written
    /// elsewhere meanwhile is read again once.
    fn add_on_disk(
        &mut self,
        root: &Path,
        path: &Path,
        entry: &str,
        day: markdown::Date,
        cx: &mut Context<Self>,
    ) -> bool {
        let home = platform::revisions::home_of(path, Some(root));
        let author = self.revision_author();
        for _ in 0..2 {
            let raw = match fs::read_to_string(path) {
                Ok(raw) => raw,
                Err(e) => return self.task_not_added(path, &e, cx),
            };
            let base = platform::sidecar::display(home.as_ref(), path, &raw);
            let Some((range, with)) = task::add_edit(&base, entry, day) else {
                return false;
            };
            let mut shown = base.clone();
            shown.replace_range(range, &with);
            match vault::save_quiet(home.as_ref(), path, &shown, &base, &author) {
                Ok(Quiet::Saved { content }) => {
                    self.index_written(root, path, content, cx);
                    return true;
                }
                Ok(Quiet::Outside) => {}
                Err(e) => return self.task_not_added(path, &e, cx),
            }
        }
        let msg = tr(
            "The note changed elsewhere meanwhile: the task was not added.",
            "La note a changé ailleurs entre-temps : la tâche n'a pas été ajoutée.",
        );
        self.say(Tone::Failed, msg, cx);
        false
    }

    /// The day's note is not written yet: it is made with its heading and the task. A file that is
    /// there after all is never overwritten.
    fn add_in_new_note(
        &mut self,
        root: &Path,
        path: &Path,
        entry: &str,
        day: markdown::Date,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(content) = task::add_task(&daily::draft(day), entry, day) else {
            return false;
        };
        let written = {
            let _guard = vault::save_lock();
            if !root.is_dir() {
                Err(io::Error::from(io::ErrorKind::NotFound))
            } else if path.exists() {
                Err(io::Error::from(io::ErrorKind::AlreadyExists))
            } else {
                path.parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| vault::write(path, &content))
            }
        };
        match written {
            Ok(()) => {
                self.index_written(root, path, content, cx);
                true
            }
            Err(e) => self.task_not_added(path, &e, cx),
        }
    }

    /// The index of the notes follows a note written here with no tab: a new one is listed, with its
    /// folders.
    fn index_written(&mut self, root: &Path, path: &Path, body: String, cx: &mut Context<Self>) {
        if self.notes.iter().any(|n| n.path == path) {
            return self.set_note_text(path, body);
        }
        for dir in path.ancestors().skip(1).take_while(|dir| *dir != root) {
            if !self.dirs.iter().any(|d| d == dir) {
                self.dirs.push(dir.to_path_buf());
            }
        }
        let (tags, links) = markdown::index(&body);
        let body: Arc<str> = Arc::from(body);
        self.notes.insert(
            0,
            Note {
                name: vault::stem(path),
                tags: tags.into(),
                links: links.into(),
                aliases: markdown::aliases(&body).into(),
                mtime: SystemTime::now(),
                path: path.to_path_buf(),
                lower: note::lowered(&body),
                body,
            },
        );
        self.push_names(cx);
    }

    /// Says why the task was not written; false, for the caller to return.
    fn task_not_added(&mut self, path: &Path, e: &io::Error, cx: &mut Context<Self>) -> bool {
        let what = tr(
            "The task could not be added:",
            "La tâche n'a pas pu être ajoutée :",
        );
        let msg = format!("{what} {} : {}", path.display(), crate::lang::io_reason(e));
        self.say(Tone::Failed, msg, cx);
        false
    }

    /// The popup: a card near the top, over a scrim that takes the clicks. A click on the scrim
    /// closes it.
    pub(super) fn render_quick_task(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let quick = self.quick_task.as_ref()?;
        let t = self.theme;
        let field = div()
            .debug_selector(|| "add-task-field".into())
            .flex()
            .items_center()
            .h(t.px(38.))
            .px(t.px(12.))
            .rounded(t.large())
            .border_1()
            .border_color(t.border)
            .bg(t.panel)
            .text_size(t.px(14.))
            .child(quick.field.clone());
        let buttons = div()
            .flex()
            .justify_end()
            .gap(t.px(8.))
            .child(
                button("add-task-cancel", tr("Cancel", "Annuler"), t)
                    .on_click(cx.listener(|this, _, window, cx| this.close_quick_task(window, cx))),
            )
            .child(
                div()
                    .id("add-task-confirm")
                    .debug_selector(|| "add-task-confirm".into())
                    .flex_none()
                    .h(t.px(28.))
                    .px(t.px(12.))
                    .flex()
                    .items_center()
                    .rounded(t.large())
                    .bg(t.accent)
                    .text_size(t.px(13.))
                    .text_color(t.bg)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child(tr("Add", "Ajouter"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.submit_quick_task(window, cx)),
                    ),
            );
        let card = floating(t)
            .debug_selector(|| "add-task-popup".into())
            .mt(t.px(120.))
            .w(t.px(440.))
            .max_w_full()
            .p(t.px(16.))
            .flex()
            .flex_col()
            .gap(t.px(10.))
            // A click in the card keeps the input in the field, and does not reach the scrim.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            // Tab would walk out of the popup, to what is under it.
            .on_action(|_: &FocusNext, _, _| {})
            .on_action(|_: &FocusPrev, _, _| {})
            .child(
                div()
                    .text_size(t.px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Add a task", "Ajouter une tâche")),
            )
            .child(field)
            .child(div().text_size(t.px(12.)).text_color(t.dim).child(tr(
                "Goes to today's note. Try due:tomorrow, p1, #tag",
                "Va dans la note du jour. Essayez due:tomorrow, p1, #tag",
            )))
            .child(buttons);
        Some(
            div()
                .id("add-task-scrim")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .justify_center()
                .items_start()
                .px(t.px(16.))
                .bg(gpui::black().opacity(0.25))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.close_quick_task(window, cx);
                    }),
                )
                .child(card),
        )
    }
}
