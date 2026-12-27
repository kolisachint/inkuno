//! Tasks: the `- [ ]` lines of the notes, their chips, the toggle of a box, and the filters that
//! pick them across the vault, from `inkuno_logic::tasks`.

use inkuno_logic::{lang, tasks as logic};

use crate::text::{offset_utf16, utf16_len};

/// A task of a note. `line` is its 0-based line; `due` is `2026-11-23` as a note writes it.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct TaskItem {
    pub line: u32,
    pub done: bool,
    /// The text after the box, metadata included.
    pub text: String,
    /// The text without its metadata.
    pub title: String,
    pub due: Option<String>,
    /// 1 to 4. 4 when the line has no priority.
    pub priority: u8,
    pub tags: Vec<String>,
    /// How often the task comes back, as its chip says it (`Every Friday`), when it repeats.
    pub repeats: Option<String>,
}

/// A chip of a task line, in UTF-16 units (what UITextView counts). `kind` is `due`, `p1`, `p2`,
/// `p3`, `tag` or `repeat`.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct TaskChip {
    pub start_utf16: u32,
    pub len_utf16: u32,
    pub kind: String,
}

/// A note to search for tasks: its path in the vault and its text.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct NoteTasksInput {
    pub path: String,
    pub text: String,
}

/// A task found by a filter, with the path of its note.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FoundTask {
    pub path: String,
    pub task: TaskItem,
}

/// The tasks one list of a filter picks, in order.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct TaskGroup {
    /// The list as typed, trimmed.
    pub label: String,
    pub tasks: Vec<FoundTask>,
}

/// The result of a filter: the lists, or the error of the query (then no list).
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FilterResult {
    pub error: Option<String>,
    pub groups: Vec<TaskGroup>,
}

/// A named filter (a preset), or a line of the filter help: `name` and `query`.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct FilterPreset {
    pub name: String,
    pub query: String,
}

fn item(task: logic::Task) -> TaskItem {
    TaskItem {
        line: task.line as u32,
        done: task.done,
        text: task.text,
        title: task.title,
        due: task.due.map(lang::date_name),
        priority: task.priority,
        tags: task.tags,
        repeats: task.repeat.map(|r| r.label()),
    }
}

/// The tasks of a note, in line order. Fenced code is skipped.
#[uniffi::export]
pub fn tasks_in_note(text: String) -> Vec<TaskItem> {
    logic::tasks_in(&text).into_iter().map(item).collect()
}

/// The chips of a task line (empty for a line that is not a task), with UTF-16 offsets.
#[uniffi::export]
pub fn task_chips(line: String) -> Vec<TaskChip> {
    logic::chips(&line)
        .into_iter()
        .map(|chip| TaskChip {
            start_utf16: offset_utf16(&line, chip.start) as u32,
            len_utf16: utf16_len(&line[chip.start..chip.end]) as u32,
            kind: match chip.kind {
                logic::ChipKind::Due => "due".to_string(),
                logic::ChipKind::Priority(n) => format!("p{n}"),
                logic::ChipKind::Tag => "tag".to_string(),
                logic::ChipKind::Repeat => "repeat".to_string(),
            },
        })
        .collect()
}

/// `task_chips` read on `today_iso` (`2026-11-23`), for the editor's pills: a due date's kind is
/// `due-today` when it is today and `due-late` when it is past, else `due`; the other kinds are
/// those of `task_chips`.
#[uniffi::export]
pub fn task_chips_on(line: String, today_iso: String) -> Vec<TaskChip> {
    let today = logic::parse_iso(&today_iso);
    let mut chips = task_chips(line.clone());
    for (chip, logic_chip) in chips.iter_mut().zip(logic::chips(&line)) {
        if chip.kind != "due" {
            continue;
        }
        let text = &line[logic_chip.start..logic_chip.end];
        let day = (0..text.len().saturating_sub(9))
            .find_map(|at| text.get(at..at + 10).and_then(logic::parse_iso));
        if let (Some(day), Some(today)) = (day, today) {
            if day < today {
                chip.kind = "due-late".into();
            } else if day == today {
                chip.kind = "due-today".into();
            }
        }
    }
    chips
}

/// The note `text` with the task `entry`, as typed in the quick entry, added at its end. A day named as
/// `due:tomorrow` or `@friday` becomes its date; an entry with no day and no repeat is due `today_iso`.
/// `None` for an entry that names no task, or a day it cannot read.
#[uniffi::export]
pub fn add_task_to_note(text: String, entry: String, today_iso: String) -> Option<String> {
    logic::add_task(&text, &entry, logic::parse_iso(&today_iso)?)
}

/// The note with the box of its task on `line` flipped, or `None` when that line is not a task.
#[uniffi::export]
pub fn toggle_task_line(text: String, line: u32) -> Option<String> {
    logic::toggle_task(&text, line as usize)
}

/// `toggle_task_line` for the task whose text is `expected_text`: `None` when the line no longer holds
/// that task (the note changed since the task was read), so that nothing else is flipped.
#[uniffi::export]
pub fn toggle_task_line_expecting(
    text: String,
    line: u32,
    expected_text: String,
) -> Option<String> {
    logic::toggle_task_expecting(&text, line as usize, &expected_text)
}

/// The note after a tick on the task on `line` on `today_iso` (`2026-11-23`): an open repeating task
/// moves its due date to the next day and stays open; any other flips its box. `None` when that line
/// is not a task. With a day it cannot read, the box flips.
#[uniffi::export]
pub fn complete_task_line(text: String, line: u32, today_iso: String) -> Option<String> {
    match logic::parse_iso(&today_iso) {
        Some(today) => logic::complete_task(&text, line as usize, today),
        None => logic::toggle_task(&text, line as usize),
    }
}

/// `complete_task_line` for the task whose text is `expected_text`: `None` when the line no longer
/// holds that task.
#[uniffi::export]
pub fn complete_task_line_expecting(
    text: String,
    line: u32,
    expected_text: String,
    today_iso: String,
) -> Option<String> {
    match logic::parse_iso(&today_iso) {
        Some(today) => logic::complete_task_expecting(&text, line as usize, &expected_text, today),
        None => logic::toggle_task_expecting(&text, line as usize, &expected_text),
    }
}

/// The tasks of `notes` that the query picks, one group per list of the query. `today_iso` is
/// the day the query's relative words (`today`, `overdue`, `7 days`) are read from.
#[uniffi::export]
pub fn filter_tasks(query: String, notes: Vec<NoteTasksInput>, today_iso: String) -> FilterResult {
    let failed = |message: String| FilterResult {
        error: Some(message),
        groups: Vec::new(),
    };
    let filter = match logic::parse_filter(&query) {
        Ok(filter) => filter,
        Err(e) => return failed(e.to_string()),
    };
    let Some(today) = logic::parse_iso(&today_iso) else {
        return failed(format!("Invalid day: {today_iso}"));
    };
    let found: Vec<(String, logic::Task)> = notes
        .into_iter()
        .flat_map(|note| {
            logic::tasks_in(&note.text)
                .into_iter()
                .map(move |mut task| {
                    // A repeating task with no date written shows on its next day.
                    task.due = task.due_on(today);
                    (note.path.clone(), task)
                })
        })
        .collect();
    let groups = filter
        .groups
        .iter()
        .map(|(label, expr)| {
            let mut picked: Vec<(String, logic::Task)> = found
                .iter()
                .filter(|(path, task)| logic::matches(expr, task, path, today))
                .cloned()
                .collect();
            logic::sort_tasks(&mut picked);
            TaskGroup {
                label: label.clone(),
                tasks: picked
                    .into_iter()
                    .map(|(path, task)| FoundTask {
                        path,
                        task: item(task),
                    })
                    .collect(),
            }
        })
        .collect();
    FilterResult {
        error: None,
        groups,
    }
}

/// The presets of the filter language.
#[uniffi::export]
pub fn filter_presets() -> Vec<FilterPreset> {
    logic::PRESETS
        .iter()
        .map(|&(name, query)| FilterPreset {
            name: name.to_string(),
            query: query.to_string(),
        })
        .collect()
}

/// The lines of the filter help: `name` is what to type, `query` what it picks.
#[uniffi::export]
pub fn filter_help() -> Vec<FilterPreset> {
    logic::FILTER_HELP
        .iter()
        .map(|&(syntax, meaning)| FilterPreset {
            name: syntax.to_string(),
            query: meaning.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str, text: &str) -> NoteTasksInput {
        NoteTasksInput {
            path: path.into(),
            text: text.into(),
        }
    }

    #[test]
    fn chips_are_utf16_offsets() {
        // "- [ ] " is 6 units, "café " 5 more, "🙂 " (an emoji is two units) 3 more: #travel at 14.
        let chips = task_chips("- [ ] café 🙂 #travel due:2026-12-10".into());
        assert_eq!(
            chips,
            [
                TaskChip {
                    start_utf16: 14,
                    len_utf16: 7,
                    kind: "tag".into(),
                },
                TaskChip {
                    start_utf16: 22,
                    len_utf16: 14,
                    kind: "due".into(),
                },
            ]
        );
    }

    #[test]
    fn chips_on_a_day_tell_today_and_late_apart() {
        let kinds = |line: &str| -> Vec<String> {
            task_chips_on(line.into(), "2026-12-12".into())
                .into_iter()
                .map(|c| c.kind)
                .collect()
        };
        assert_eq!(kinds("- [ ] a due:2026-12-11 p1"), ["due-late", "p1"]);
        assert_eq!(kinds("- [ ] a due: 2026-12-12"), ["due-today"]);
        assert_eq!(kinds("- [ ] a every day due:2026-12-13"), ["repeat", "due"]);
    }

    #[test]
    fn chips_of_a_plain_line_are_empty() {
        assert!(task_chips("plain #tag".into()).is_empty());
    }

    #[test]
    fn a_note_lists_and_toggles_its_tasks() {
        let text = "```\n- [ ] code\n```\n- [ ] Write p1 due:2026-12-10 #work".to_string();
        let tasks = tasks_in_note(text.clone());
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].line, 3);
        assert_eq!(tasks[0].due.as_deref(), Some("2026-12-10"));
        assert_eq!(tasks[0].priority, 1);
        assert_eq!(tasks[0].title, "Write");
        assert_eq!(tasks[0].tags, ["work"]);
        let toggled = toggle_task_line(text.clone(), 3).unwrap();
        assert!(toggled.ends_with("- [x] Write p1 due:2026-12-10 #work"));
        assert_eq!(toggle_task_line(text.clone(), 0), None);
        // The checked toggle flips the task only while its text is still the one shown.
        let expected = tasks[0].text.clone();
        assert_eq!(
            toggle_task_line_expecting(text.clone(), 3, expected.clone()),
            Some(toggled.clone())
        );
        assert_eq!(
            toggle_task_line_expecting(text.clone(), 3, "Other".into()),
            None
        );
        // Checked, the task keeps its text: the same toggle flips it back.
        assert_eq!(toggle_task_line_expecting(toggled, 3, expected), Some(text));
    }

    #[test]
    fn a_quick_entry_becomes_a_task_of_the_note() {
        let add = |entry: &str| {
            add_task_to_note("# 20261210\n\n".into(), entry.into(), "2026-12-10".into())
        };
        assert_eq!(
            add("Buy milk").as_deref(),
            Some("# 20261210\n\n- [ ] Buy milk due:2026-12-10\n")
        );
        assert_eq!(add(" "), None);
    }

    #[test]
    fn a_repeating_task_rolls_on_and_shows_without_a_date() {
        let text = "- [ ] Walk — repeats every Friday, due:2026-12-11 p1".to_string();
        let tasks = tasks_in_note(text.clone());
        assert_eq!(tasks[0].repeats.as_deref(), Some("Every Fri"));
        assert_eq!(tasks[0].title, "Walk");
        assert_eq!(
            complete_task_line(text.clone(), 0, "2026-12-11".into()).as_deref(),
            Some("- [ ] Walk — repeats every Friday, due:2026-12-18 p1")
        );
        assert_eq!(
            complete_task_line_expecting(text.clone(), 0, "Other".into(), "2026-12-11".into()),
            None
        );
        // A repeat with no date is due on its next day in the lists.
        let found = filter_tasks(
            "7 days".into(),
            vec![note("a.md", "- [ ] Stretch every monday")],
            "2026-12-12".into(),
        );
        assert_eq!(
            found.groups[0].tasks[0].task.due.as_deref(),
            Some("2026-12-14")
        );
    }

    #[test]
    fn filter_groups_the_tasks_of_each_list() {
        let notes = vec![
            note(
                "Projects/a.md",
                "- [ ] late due:2026-12-01\n- [ ] p1 due:2026-12-10",
            ),
            note("Inbox.md", "- [x] done due:2026-12-10\n- [ ] no date"),
        ];
        let result = filter_tasks("overdue, no date".into(), notes, "2026-12-10".into());
        assert_eq!(result.error, None);
        assert_eq!(result.groups.len(), 2);
        assert_eq!(result.groups[0].label, "overdue");
        assert_eq!(result.groups[0].tasks.len(), 1);
        assert_eq!(result.groups[0].tasks[0].path, "Projects/a.md");
        assert_eq!(result.groups[1].label, "no date");
        assert_eq!(result.groups[1].tasks[0].path, "Inbox.md");
        assert_eq!(result.groups[1].tasks[0].task.title, "no date");
    }

    #[test]
    fn a_query_error_comes_back_as_text() {
        let result = filter_tasks("(p1".into(), Vec::new(), "2026-12-10".into());
        assert_eq!(result.error.as_deref(), Some("Unbalanced parenthesis"));
        assert!(result.groups.is_empty());
        let result = filter_tasks("p1".into(), Vec::new(), "2026-02-30".into());
        assert_eq!(result.error.as_deref(), Some("Invalid day: 2026-02-30"));
    }

    #[test]
    fn presets_and_help_come_in_order() {
        let presets = filter_presets();
        assert_eq!(presets.len(), 7);
        assert_eq!(presets[0].name, "Today & overdue");
        assert_eq!(presets[0].query, logic::DEFAULT_FILTER);
        let help = filter_help();
        assert_eq!(help.len(), 12);
        assert_eq!(help[11].name, "today, overdue");
    }
}
