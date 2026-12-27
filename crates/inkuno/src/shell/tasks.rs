//! The vault's tasks as the Home and Tasks tabs see them: an index of the notes' tasks, rebuilt off
//! the UI thread when the notes change; the tick of a task's box, which writes its note; the way to
//! a task's line; and the row a task is drawn as.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::SystemTime;

use super::*;
use crate::logic::task_view::{self, NoteTasks};
use crate::logic::tasks::{self as task, Task};
use crate::platform::vault::Quiet;
use gpui::{Hsla, MouseButton};

/// The tasks of the vault: the notes that have any, in the order of the vault. Rebuilt by
/// `Shell::refresh_tasks` when the notes change; until a new scan lands, the last one is kept.
#[derive(Default)]
pub(super) struct TaskIndex {
    /// The fingerprint (paths and dates) of the notes the index was asked for.
    key: u64,
    pub(super) notes: Arc<Vec<NoteTasks>>,
    /// The sidebar's counts (open, due), worked out once per index and day: the index (its address),
    /// the day, and the two numbers. The sidebar is drawn often, the index changes seldom.
    counts: std::cell::Cell<Option<Counts>>,
}

/// The sidebar's counts as kept: the index's address, the day, the open tasks and those due.
type Counts = (usize, (i32, u32, u32), usize, usize);

/// The line of the task titled `title` in `text`, the live text of a note, nearest to `line`: where the
/// index saw it, which an unsaved edit above it may have moved. `None` when the text no longer has it.
fn live_line(text: &str, line: usize, title: &str) -> Option<usize> {
    task::tasks_in(text)
        .into_iter()
        .filter(|t| t.title == title)
        .map(|t| t.line)
        .min_by_key(|l| l.abs_diff(line))
}

/// Paths and dates of the notes: what changes when a note is saved or written elsewhere.
fn fingerprint(notes: &[Note]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for note in notes {
        note.path.hash(&mut hasher);
        note.mtime.hash(&mut hasher);
    }
    hasher.finish()
}

/// A vault path with `/` between its folders, as the filters compare it.
fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The notes with tasks among `notes`, scanned. Runs off the UI thread.
fn scan(root: &Path, notes: Vec<(PathBuf, Arc<str>)>) -> Vec<NoteTasks> {
    notes
        .into_iter()
        .filter_map(|(path, body)| {
            let tasks = task::tasks_in(&body);
            (!tasks.is_empty()).then(|| NoteTasks {
                rel: rel_of(root, &path),
                name: vault::stem(&path),
                path,
                tasks,
            })
        })
        .collect()
}

impl Shell {
    /// Brings the task index up to the notes. A change of the notes starts a scan off the UI thread;
    /// its result replaces the index when it lands, unless the notes changed again meanwhile.
    pub(super) fn refresh_tasks(&mut self, cx: &mut Context<Self>) {
        let key = fingerprint(&self.notes);
        if key == self.tasks.key {
            return;
        }
        self.tasks.key = key;
        let Some(root) = self.vault.clone() else {
            self.tasks.notes = Arc::default();
            self.tasks.counts.set(None);
            return;
        };
        let notes: Vec<(PathBuf, Arc<str>)> = self
            .notes
            .iter()
            .map(|n| (n.path.clone(), n.body.clone()))
            .collect();
        cx.spawn(async move |this, cx| {
            let scanned = cx
                .background_executor()
                .spawn(async move { scan(&root, notes) })
                .await;
            this.update(cx, |this, cx| {
                if this.tasks.key == key {
                    this.tasks.notes = Arc::new(scanned);
                    this.tasks.counts.set(None);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The open tasks of the vault (each one once), and those due today or overdue (the default
    /// filter's first list, as Home's card shows): the sidebar's counts, kept until the index or the
    /// day changes.
    fn task_counts(&self) -> (usize, usize) {
        let (at, day) = (Arc::as_ptr(&self.tasks.notes) as usize, today());
        if let Some((was, on, open, due)) = self.tasks.counts.get()
            && was == at
            && on == day
        {
            return (open, due);
        }
        let open = task_view::open_count(&self.tasks.notes);
        let due = crate::logic::tasks::parse_filter(crate::logic::tasks::DEFAULT_FILTER)
            .ok()
            .and_then(|filter| {
                task_view::run(&filter, self.tasks.notes.as_slice(), day)
                    .into_iter()
                    .next()
            })
            .map_or(0, |group| group.rows.len());
        self.tasks.counts.set(Some((at, day, open, due)));
        (open, due)
    }

    /// The open tasks of the vault, for the sidebar's count.
    pub(super) fn open_task_count(&self) -> usize {
        self.task_counts().0
    }

    /// The open tasks due today or overdue: the badge of the sidebar's Tasks row.
    pub(super) fn due_task_count(&self) -> usize {
        self.task_counts().1
    }

    /// Ticks (or unticks) the box of the task `title`, indexed at `line`, of the note at `path`. A note
    /// open in a tab takes the change as one undo step and is saved; any other note is written on disk,
    /// unless another program wrote it meanwhile (then nothing is written and the user is told).
    pub(super) fn toggle_task_at(
        &mut self,
        path: &Path,
        line: usize,
        title: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self
            .panes
            .iter()
            .position(|p| p.path.as_deref() == Some(path))
        {
            // The open text may have moved the task: its line is read from the text shown.
            let text = self.panes[tab].editor.read(cx).text().to_string();
            let Some((range, mark)) = live_line(&text, line, title)
                .and_then(|line| task::complete_edit(&text, line, today()))
            else {
                return;
            };
            self.panes[tab]
                .editor
                .update(cx, |e, cx| e.absorb(&[(range, mark)], cx));
            self.panes[tab].dirty = true;
            self.in_pane(tab, |this| {
                this.flush_one(cx);
            });
        } else {
            self.tick_on_disk(path, line, title, cx);
        }
        self.refresh_tasks(cx);
        cx.notify();
    }

    /// The box of a note that is not open, written as a background save writes one.
    fn tick_on_disk(&mut self, path: &Path, line: usize, title: &str, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        let home = platform::revisions::home_of(path, Some(&root));
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(e) => {
                let what = tr(
                    "The task could not be ticked:",
                    "La tâche n'a pas pu être cochée :",
                );
                let msg = format!("{what} {} : {}", path.display(), crate::lang::io_reason(&e));
                return self.say(Tone::Failed, msg, cx);
            }
        };
        let base = platform::sidecar::display(home.as_ref(), path, &raw);
        let Some((range, mark)) = live_line(&base, line, title)
            .and_then(|line| task::complete_edit(&base, line, today()))
        else {
            return;
        };
        let mut shown = base.clone();
        shown.replace_range(range, &mark);
        let author = self.revision_author();
        match vault::save_quiet(home.as_ref(), path, &shown, &base, &author) {
            Ok(Quiet::Saved { content }) => self.set_note_text(path, content),
            Ok(Quiet::Outside) => {
                let msg = tr(
                    "The note changed elsewhere meanwhile: the task was not ticked.",
                    "La note a changé ailleurs entre-temps : la tâche n'a pas été cochée.",
                );
                self.say(Tone::Info, msg, cx);
            }
            Err(e) => {
                let what = tr(
                    "The task could not be ticked:",
                    "La tâche n'a pas pu être cochée :",
                );
                let msg = format!("{what} {} : {}", path.display(), crate::lang::io_reason(&e));
                self.say(Tone::Failed, msg, cx);
            }
        }
    }

    /// The note at `path` in the index of the notes now reads `body`, as a save leaves it.
    pub(super) fn set_note_text(&mut self, path: &Path, body: String) {
        let Some(note) = self.notes.iter_mut().find(|n| n.path == path) else {
            return;
        };
        let (tags, links) = markdown::index(&body);
        let body: Arc<str> = Arc::from(body);
        note.tags = tags.into();
        note.links = links.into();
        note.aliases = markdown::aliases(&body).into();
        note.mtime = SystemTime::now();
        note.lower = logic::note::lowered(&body);
        note.body = body;
    }

    /// Opens the note at `path` with the caret at the start of the line of task `title`, indexed at
    /// `line` (0-based), in a tab of its own unless it is already open. The caret stays put when the
    /// text shown no longer has the task.
    pub(super) fn open_task(
        &mut self,
        path: &Path,
        line: usize,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(path, window, cx);
        if self.pane().path.as_deref() != Some(path) {
            return;
        }
        let text = self.pane().editor.read(cx).text().to_string();
        let Some(line) = live_line(&text, line, title) else {
            return;
        };
        let at = task::line_start(&text, line);
        self.pane().editor.update(cx, |e, cx| e.jump(at, true, cx));
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        cx.notify();
    }

    /// One task as the Home and Tasks views draw it, as v4.2's `.trow`: its box (17 px, its border
    /// coloured by priority; a click ticks it), its title (14 px; a click opens the note at its line),
    /// then a line of small text under it: its due and tag chips, and the name of its note when
    /// `with_note`. A hairline sits above the row when `top_rule` (every row but the first of a card
    /// with no heading). `key` tells the rows of one view apart.
    pub(super) fn task_row(
        &self,
        key: usize,
        note: &NoteTasks,
        task: &Task,
        with_note: bool,
        top_rule: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let today = today();
        // A priority draws the box's border 1.5 px in its colour; no priority, 1 px of the faint box grey.
        let (box_color, box_width) = match task.priority {
            1 => (t.caution, 1.5),
            2 => (t.alert("[!warning]").unwrap_or(t.accent), 1.5),
            3 => (t.alert("[!note]").unwrap_or(t.accent), 1.5),
            _ => (t.todo_box, 1.),
        };
        let (tick_path, open_path) = (note.path.clone(), note.path.clone());
        let (tick_line, open_line) = (task.line, task.line);
        let (tick_title, open_title) = (task.title.clone(), task.title.clone());
        let mut chips = Vec::new();
        if let Some(due) = task.due {
            let (fg, bg) = if task_view::overdue(due, today) {
                (t.caution, t.caution.opacity(0.11))
            } else if due == today {
                (t.accent, t.accent_soft)
            } else {
                (t.soft, t.chip.unwrap_or(t.hover))
            };
            chips.push(chip(task_view::due_label(due, today), fg, bg, t));
        }
        // A tag is accent text with no ground, as the prototype's `.tag`.
        for tag in &task.tags {
            chips.push(chip(format!("#{tag}"), t.accent, gpui::transparent_black(), t).px_0());
        }
        let note_name = with_note.then(|| {
            div()
                .min_w_0()
                .max_w(t.px(240.))
                .truncate()
                .text_size(t.px(12.))
                .text_color(t.soft)
                .child(note.name.clone())
        });
        let meta = (!chips.is_empty() || note_name.is_some()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(t.px(6.))
                .mt(t.px(1.))
                .children(chips)
                .children(note_name)
        });
        div()
            .id(gpui::SharedString::from(format!("task-row-{key}")))
            .debug_selector(move || format!("task-row-{key}"))
            .flex()
            .items_start()
            .gap(t.px(10.))
            .px(t.px(14.))
            .py(t.px(10.))
            .when(top_rule, |row| row.border_t_1().border_color(t.hairline()))
            .hover(|s| s.bg(t.hover))
            .child(
                div()
                    .id(gpui::SharedString::from(format!("task-box-{key}")))
                    .debug_selector(move || format!("task-box-{key}"))
                    .flex_none()
                    .mt(t.px(2.))
                    .size(t.px(17.))
                    .rounded(t.task_box())
                    .border(t.px(box_width))
                    .border_color(box_color)
                    .bg(t.panel)
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_task_at(&tick_path, tick_line, &tick_title, cx)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("task-title-{key}")))
                            .debug_selector(move || format!("task-title-{key}"))
                            .text_size(t.px(14.))
                            .line_height(t.px(20.))
                            .text_color(t.text)
                            .cursor_pointer()
                            .child(task.title.clone())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_task(&open_path, open_line, &open_title, window, cx)
                            })),
                    )
                    .children(meta),
            )
    }
}

/// A small label on a tinted ground: a due date, a tag. v4.2's `.due`: .78 of the 14 px row (11 px),
/// Medium, 1.55 high, 6 px each side, a 6 px radius.
pub(super) fn chip(label: String, fg: Hsla, bg: Hsla, t: Theme) -> Div {
    div()
        .flex_none()
        .px(t.px(6.))
        .rounded(t.small())
        .text_size(t.px(11.))
        .line_height(t.px(17.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .bg(bg)
        .whitespace_nowrap()
        .child(label)
}
