//! What the Home and Tasks views list of the vault's tasks (pure functions): the rows a filter
//! picks from the notes, in order, and the labels of their due dates. The notes come in with their
//! tasks, and the day is passed in: nothing here reads the clock.

use std::cmp::Ordering;
use std::path::PathBuf;

use crate::lang::tr;
use crate::markdown::{DAYS, Date, MONTHS, day_number};
use crate::tasks::{Filter, Task, matches};

/// The tasks of one note.
#[derive(Clone, Debug)]
pub struct NoteTasks {
    /// The note's file.
    pub path: PathBuf,
    /// Its path in the vault, folders separated by `/`: what `#Folder` filters compare.
    pub rel: String,
    /// Its file name without `.md`.
    pub name: String,
    /// Its tasks, in line order.
    pub tasks: Vec<Task>,
}

/// A task a filter picks: the note it is in (an index into the notes `run` was given) and the task.
#[derive(Clone, Debug)]
pub struct Row {
    pub note: usize,
    pub task: Task,
}

/// The rows of one list of a filter, under the list's source text.
#[derive(Clone, Debug)]
pub struct Group {
    pub query: String,
    pub rows: Vec<Row>,
}

/// The rows each list of `filter` picks from `notes`, every list in the order it was written. Within
/// a list: the earlier due date first (overdue first), then the tasks with no date, by priority, by
/// note path and by line (`tasks::sort_tasks`).
pub fn run(filter: &Filter, notes: &[NoteTasks], today: Date) -> Vec<Group> {
    filter
        .groups
        .iter()
        .map(|(query, expr)| {
            let mut rows: Vec<Row> = notes
                .iter()
                .enumerate()
                .flat_map(|(note, n)| {
                    n.tasks
                        .iter()
                        .filter(|task| matches(expr, task, &n.rel, today))
                        .map(move |task| {
                            // A repeating task with no date written shows on its next day.
                            let mut task = task.clone();
                            task.due = task.due_on(today);
                            Row { note, task }
                        })
                })
                .collect();
            rows.sort_by(|a, b| order(a, b, notes));
            Group {
                query: query.clone(),
                rows,
            }
        })
        .collect()
}

/// Open tasks in all of `notes`: the count the sidebar shows.
pub fn open_count(notes: &[NoteTasks]) -> usize {
    notes
        .iter()
        .map(|n| n.tasks.iter().filter(|t| !t.done).count())
        .sum()
}

fn order(a: &Row, b: &Row, notes: &[NoteTasks]) -> Ordering {
    let (x, y) = (&a.task, &b.task);
    (
        x.due.is_none(),
        x.due,
        x.priority,
        &notes[a.note].rel,
        x.line,
    )
        .cmp(&(
            y.due.is_none(),
            y.due,
            y.priority,
            &notes[b.note].rel,
            y.line,
        ))
}

/// The due date of a task as its chip says it: `Today`, `Tomorrow`, `Yesterday`, else `23 Nov`.
pub fn due_label(due: Date, today: Date) -> String {
    match day_number(due) - day_number(today) {
        0 => tr("Today", "Aujourd'hui").to_string(),
        1 => tr("Tomorrow", "Demain").to_string(),
        -1 => tr("Yesterday", "Hier").to_string(),
        _ => {
            let (_, month, day) = due;
            let (en, fr) = MONTHS[month as usize - 1];
            let short: String = tr(en, fr).chars().take(3).collect();
            format!("{day} {short}")
        }
    }
}

/// `due_label` for days as a note writes them (`2026-11-23`). A `due` that is no day is returned as
/// written; so is any `due` when `today` is no day, but for `today` itself (`Today`).
pub fn due_label_iso(due: &str, today: &str) -> String {
    match (crate::tasks::parse_iso(due), crate::tasks::parse_iso(today)) {
        (Some(due), Some(today)) => due_label(due, today),
        _ if due == today => tr("Today", "Aujourd'hui").to_string(),
        _ => due.to_string(),
    }
}

/// `overdue` for days as a note writes them: false when either is no day.
pub fn overdue_iso(due: &str, today: &str) -> bool {
    match (crate::tasks::parse_iso(due), crate::tasks::parse_iso(today)) {
        (Some(due), Some(today)) => overdue(due, today),
        _ => false,
    }
}

/// Whether a due date is before `today`: the chip is then red.
pub fn overdue(due: Date, today: Date) -> bool {
    due < today
}

/// The day of the week of `day`, in words, capitalised: `Thursday`.
pub fn weekday(day: Date) -> String {
    let (en, fr) = DAYS[3 + (day_number(day) + 3).rem_euclid(7) as usize];
    let mut chars = tr(en, fr).chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The day of the month and its month in words: `10 December`.
pub fn day_month(day: Date) -> String {
    let (_, month, date) = day;
    let (en, fr) = MONTHS[month as usize - 1];
    format!("{date} {}", tr(en, fr))
}

/// The day in words, as a card names it: `Thursday 10 December`.
pub fn long_date(day: Date) -> String {
    format!("{} {}", weekday(day), day_month(day))
}

/// The day as the Home eyebrow writes it: `Thursday, 10 December`.
pub fn full_date(day: Date) -> String {
    format!("{}, {}", weekday(day), day_month(day))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::{parse_filter, tasks_in};

    fn note(rel: &str, text: &str) -> NoteTasks {
        NoteTasks {
            path: PathBuf::from(rel),
            rel: rel.to_string(),
            name: rel.trim_end_matches(".md").to_string(),
            tasks: tasks_in(text),
        }
    }

    #[test]
    fn due_labels_name_the_days_around_today() {
        let today = (2026, 11, 22);
        assert_eq!(due_label(today, today), "Today");
        assert_eq!(due_label((2026, 11, 23), today), "Tomorrow");
        assert_eq!(due_label((2026, 11, 21), today), "Yesterday");
        assert_eq!(due_label_iso("2026-11-23", "2026-11-22"), "Tomorrow");
        assert_eq!(due_label_iso("2026-12-01", "2026-11-22"), "1 Dec");
        assert_eq!(due_label_iso("someday", "2026-11-22"), "someday");
        assert!(overdue_iso("2026-11-21", "2026-11-22"));
        assert!(!overdue_iso("2026-11-22", "2026-11-22"));
        assert!(!overdue_iso("someday", "2026-11-22"));
        assert_eq!(due_label((2026, 11, 20), today), "20 Nov");
        assert!(overdue((2026, 11, 21), today));
        assert!(!overdue(today, today));
    }

    #[test]
    fn weekdays_follow_the_calendar() {
        // 10 October 2026 is a Saturday, 1 January 1970 a Thursday.
        assert_eq!(weekday((2026, 10, 10)), "Saturday");
        assert_eq!(weekday((1970, 1, 1)), "Thursday");
        assert_eq!(weekday((2026, 12, 7)), "Monday");
        assert_eq!(long_date((2026, 12, 10)), "Thursday 10 December");
        assert_eq!(full_date((2026, 12, 10)), "Thursday, 10 December");
    }

    #[test]
    fn a_filter_picks_its_rows_in_order_per_list() {
        let notes = [
            note(
                "Work/Plan.md",
                "- [ ] late due:2026-11-20 p2\n- [ ] no date p1\n- [x] done due:2026-11-22\n",
            ),
            note(
                "Home.md",
                "- [ ] today due:2026-11-22 p3\n- [ ] today too due:2026-11-22 p1\n",
            ),
        ];
        let filter = parse_filter("today | overdue, p1").unwrap();
        let groups = run(&filter, &notes, (2026, 11, 22));
        assert_eq!(groups.len(), 2);
        fn titles(g: &Group) -> Vec<&str> {
            g.rows.iter().map(|r| r.task.title.as_str()).collect()
        }
        // Overdue first, then today's by priority; the done task is never picked.
        assert_eq!(titles(&groups[0]), ["late", "today too", "today"]);
        assert_eq!(groups[1].query, "p1");
        assert_eq!(titles(&groups[1]), ["today too", "no date"]);
        assert_eq!(groups[0].rows[0].note, 0);
        assert_eq!(open_count(&notes), 4);
    }
}
