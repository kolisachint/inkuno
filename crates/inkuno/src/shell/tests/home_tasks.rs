//! Home and the Tasks tab: the journeys of the day's page and of the task filter. A task is ticked
//! on Home and its note is written; a note that is open takes the tick in its buffer; the Tasks
//! filter picks the tasks it names; a click on a task opens its note with the caret on its line; a
//! filter is saved as a chip.

use super::*;
use crate::actions::{ShowHome, ShowTasks};
use crate::logic::{
    task_view,
    tasks::{DEFAULT_FILTER, parse_filter},
};

/// A vault with a daily note of today (a p1 task due today, a task due today with no priority) and
/// a Work folder with an overdue task, a p1 task with no date, and a done p1 task. Nothing is open.
fn make_vault(root: &Path) {
    let today = date_name(today());
    fs::write(
        root.join(format!("{today}.md")),
        format!(
            "# {today}\n\n- [ ] Pack the charger due:{today} p1 #travel\n- [ ] Water the plants due:{today}\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(root.join("Work")).unwrap();
    fs::write(
        root.join("Work").join("Plan.md"),
        "# Plan\n\n- [ ] Late report due:2020-01-02\n- [ ] Call the bank p1\n- [x] Done already p1\n",
    )
    .unwrap();
}

/// The titles of the rows a filter picks from the vault's tasks, in order, for the first list.
fn titles(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext, query: &str) -> Vec<String> {
    shell.read_with(cx, |s, _| {
        let filter = parse_filter(query).unwrap();
        let notes = s.tasks.notes.as_slice().to_vec();
        task_view::run(&filter, &notes, today())[0]
            .rows
            .iter()
            .map(|r| r.task.title.clone())
            .collect()
    })
}

#[gpui::test]
fn home_opens_in_the_empty_tab_and_a_tick_on_home_writes_the_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "home-tick");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    // Nothing is open: an empty note, with no Home over it.
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), None);
    assert!(cx.debug_bounds("home-page").is_none());

    // Home opens in that tab, named Home (the sidebar is hidden in tests: its action serves).
    cx.dispatch_action(ShowHome);
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-page").is_some());
    assert!(shell.read_with(cx, |s, _| s.pane().home.is_some()));
    assert_eq!(
        shell.read_with(cx, |s, cx| s.tab_name(s.active, cx)),
        "Home"
    );

    // Today and overdue, overdue first: the late report, then the two of today (p1 before none).
    assert_eq!(
        titles(&shell, cx, DEFAULT_FILTER),
        ["Late report", "Pack the charger", "Water the plants"]
    );
    assert_eq!(shell.read_with(cx, |s, _| s.open_task_count()), 4);

    // The box of Pack the charger (the second row) ticks it: the daily note on disk changes.
    let daily = root.join(format!("{}.md", date_name(today())));
    let at = cx
        .debug_bounds("task-box-1001")
        .expect("the box of the second task")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    let on_disk = fs::read_to_string(&daily).unwrap();
    assert!(on_disk.contains("- [x] Pack the charger"), "{on_disk}");
    assert!(on_disk.contains("- [ ] Water the plants"), "{on_disk}");
    // The task is done: it leaves the list, and the count goes down.
    assert_eq!(
        titles(&shell, cx, DEFAULT_FILTER),
        ["Late report", "Water the plants"]
    );
    assert_eq!(shell.read_with(cx, |s, _| s.open_task_count()), 3);
}

#[gpui::test]
fn a_tick_on_a_note_that_is_open_goes_through_its_buffer(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "home-tick-open");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    let daily = root.join(format!("{}.md", date_name(today())));
    shell.update(cx, |s, cx| s.open_note(&daily, cx));
    cx.run_until_parked();
    // Home in a tab of its own: the daily note stays open in the tab before it.
    cx.dispatch_action(ShowHome);
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().home.is_some()));

    let at = cx
        .debug_bounds("task-box-1001")
        .expect("the box of Pack the charger")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    // The open buffer shows the tick, and so does the file on disk.
    let shown = shell
        .read_with(cx, |s, cx| {
            s.panes
                .iter()
                .find(|p| p.path.as_deref() == Some(daily.as_path()))
                .map(|p| p.editor.read(cx).text().to_string())
        })
        .expect("the daily note is still open");
    assert!(shown.contains("- [x] Pack the charger"), "{shown}");
    assert!(
        fs::read_to_string(&daily)
            .unwrap()
            .contains("- [x] Pack the charger")
    );
}

#[gpui::test]
fn the_tasks_tab_filter_p1_lists_its_tasks_and_a_click_opens_the_note_at_the_line(
    cx: &mut TestAppContext,
) {
    let (root, shell, cx, _config) = start(cx, "tasks-tab");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    cx.dispatch_action(ShowTasks);
    cx.run_until_parked();
    assert_eq!(
        shell.read_with(cx, |s, cx| s.tab_name(s.active, cx)),
        "Tasks"
    );
    shell.update_in(cx, |s, window, cx| s.open_tasks(Some("p1"), window, cx));
    cx.run_until_parked();

    // p1 picks the open p1 tasks: the packed charger of today, then the call of Work (no date, so
    // last). The done one is not picked.
    assert_eq!(
        titles(&shell, cx, "p1"),
        ["Pack the charger", "Call the bank"]
    );
    assert!(cx.debug_bounds("task-title-10000").is_some());
    assert!(cx.debug_bounds("task-title-10001").is_some());
    assert!(cx.debug_bounds("task-title-10002").is_none());

    // A click on the title of the call opens Work/Plan.md, the caret at the start of its line.
    let at = cx
        .debug_bounds("task-title-10001")
        .expect("the title of the call")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    let plan = root.join("Work").join("Plan.md");
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().path.clone()),
        Some(plan)
    );
    let (text, caret) = shell.read_with(cx, |s, cx| {
        let editor = s.pane().editor.read(cx);
        (editor.text().to_string(), editor.caret())
    });
    assert_eq!(text.lines().nth(3), Some("- [ ] Call the bank p1"));
    let line_start: usize = text.split('\n').take(3).map(|l| l.len() + 1).sum();
    assert_eq!(caret, line_start);
}

#[gpui::test]
fn a_filter_is_saved_as_a_chip_and_the_syntax_table_opens(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tasks-saved");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| s.open_tasks(Some("#Work"), window, cx));
    cx.run_until_parked();

    // The syntax table opens on its button.
    let at = cx
        .debug_bounds("tasks-syntax")
        .expect("the Syntax button")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().tasks.as_ref().unwrap().help));

    // Save filter keeps the query as a chip, in the preferences file.
    let at = cx
        .debug_bounds("tasks-save")
        .expect("Save filter shows for a new query")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.filters.clone()),
        [("#Work".to_string(), "#Work".to_string())]
    );
    assert!(vault::load_settings().contains("filter=#Work\t#Work\n"));
    assert!(cx.debug_bounds("tasks-saved-0").is_some());
    // Saved, the query is not offered to save again.
    assert!(cx.debug_bounds("tasks-save").is_none());
}

/// Home does not take the tab of a previewed note: it opens in a tab of its own, and opening the note again
/// shows its editor, not Home.
#[gpui::test]
fn home_does_not_take_a_preview_tab_and_the_note_opens_again(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "home-preview");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    let daily = root.join(format!("{}.md", date_name(today())));
    // A preview stays one while the editor does not have the focus (browsing from the sidebar).
    shell.update_in(cx, |s, window, cx| {
        window.blur(cx);
        s.preview_note(&daily, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(
        shell.read_with(cx, |s, _| (s.pane().path.clone(), s.pane().preview)),
        (Some(daily.clone()), true)
    );

    cx.dispatch_action(ShowHome);
    cx.run_until_parked();
    let (home, note) = shell.read_with(cx, |s, _| {
        (
            s.panes.iter().position(|p| p.home.is_some()),
            s.panes
                .iter()
                .position(|p| p.path.as_deref() == Some(daily.as_path())),
        )
    });
    assert!(home.is_some(), "Home has a tab");
    assert!(note.is_some(), "the preview keeps its note");
    assert_ne!(home, note, "Home is not over the preview");
    assert!(cx.debug_bounds("home-page").is_some());

    shell.update_in(cx, |s, window, cx| s.open(&daily, window, cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().home.is_none()));
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().path.clone()),
        Some(daily)
    );
    assert!(cx.debug_bounds("home-page").is_none());
}

/// A tick or a click on a task of an open note with unsaved edits above it: the index's line is old, so the
/// task is found again in the text shown, by its title. The tick lands on that task and on no other line.
#[gpui::test]
fn a_task_whose_note_has_unsaved_lines_above_it_is_found_by_its_title(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "home-tick-moved");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    let plan = root.join("Work").join("Plan.md");
    shell.update(cx, |s, cx| s.open_note(&plan, cx));
    cx.run_until_parked();
    // Two lines typed above the tasks, not saved: the index still has the call on line 3.
    shell.update(cx, |s, cx| {
        let tab = s
            .panes
            .iter()
            .position(|p| p.path.as_deref() == Some(plan.as_path()));
        s.panes[tab.unwrap()].editor.update(cx, |e, cx| {
            let at = crate::logic::tasks::line_start(e.text(), 2);
            e.absorb(&[(at..at, "Intro\n\n".to_string())], cx)
        })
    });
    cx.run_until_parked();
    let text_of_plan = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            let tab = s
                .panes
                .iter()
                .find(|p| p.path.as_deref() == Some(plan.as_path()));
            let editor = tab.expect("Plan.md is open").editor.read(cx);
            (editor.text().to_string(), editor.caret())
        })
    };

    // A click on the title opens the call's line in the text shown: line 5, not the indexed line 3.
    shell.update_in(cx, |s, window, cx| s.open_tasks(Some("p1"), window, cx));
    cx.run_until_parked();
    let at = cx
        .debug_bounds("task-title-10001")
        .expect("the title of the call")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    let (text, caret) = text_of_plan(cx);
    assert_eq!(caret, crate::logic::tasks::line_start(&text, 5));

    // The box of the call ticks that line, and no other.
    shell.update_in(cx, |s, window, cx| s.open_tasks(Some("p1"), window, cx));
    cx.run_until_parked();
    let at = cx
        .debug_bounds("task-box-10001")
        .expect("the box of the call")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    let (text, _) = text_of_plan(cx);
    assert_eq!(
        text,
        "# Plan\n\nIntro\n\n- [ ] Late report due:2020-01-02\n- [x] Call the bank p1\n- [x] Done already p1\n",
        "only the call is ticked"
    );
}
