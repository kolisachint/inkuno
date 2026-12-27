//! "Add a task": the popup's journeys. The task lands at the end of today's note, made, closed or
//! open with unsaved text; Escape and an empty entry write nothing.

use super::*;
use crate::logic::{
    task_view,
    tasks::{DEFAULT_FILTER, parse_filter},
};

/// Opens the popup by its shortcut, types `entry` and presses Enter.
fn add(cx: &mut gpui::VisualTestContext, entry: &str) {
    cx.simulate_keystrokes("secondary-shift-a");
    cx.run_until_parked();
    assert!(cx.debug_bounds("add-task-popup").is_some());
    cx.simulate_input(entry);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// The line the entry `title` writes: due today.
fn line(title: &str) -> String {
    format!("- [ ] {title} due:{}\n", date_name(today()))
}

fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_task_makes_todays_note_and_shows_in_the_default_filter(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "quick-new");
    add(cx, "Buy milk");
    assert!(cx.debug_bounds("add-task-popup").is_none());
    assert_eq!(
        fs::read_to_string(root.join(daily::path(today()))).unwrap(),
        format!("{}{}", daily::draft(today()), line("Buy milk"))
    );
    let titles: Vec<String> = shell.read_with(cx, |s, _| {
        let filter = parse_filter(DEFAULT_FILTER).unwrap();
        task_view::run(&filter, s.tasks.notes.as_slice(), today())[0]
            .rows
            .iter()
            .map(|r| r.task.title.clone())
            .collect()
    });
    assert_eq!(titles, ["Buy milk"]);
    // A second one joins the list.
    add(cx, "Buy eggs");
    assert_eq!(
        fs::read_to_string(root.join(daily::path(today()))).unwrap(),
        format!(
            "{}{}{}",
            daily::draft(today()),
            line("Buy milk"),
            line("Buy eggs")
        )
    );
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn a_closed_note_keeps_its_text(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "quick-closed");
    let note = root.join(daily::path(today()));
    fs::create_dir_all(note.parent().unwrap()).unwrap();
    let before = format!("{}Keep me\n", daily::draft(today()));
    fs::write(&note, &before).unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    add(cx, "Buy milk");
    assert_eq!(
        fs::read_to_string(&note).unwrap(),
        format!("{before}\n{}", line("Buy milk"))
    );
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn an_open_note_keeps_its_unsaved_typing(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "quick-open");
    let note = root.join(daily::path(today()));
    // Started and not written yet: the task goes into it, and makes its one file.
    shell.update_in(cx, |s, window, cx| s.open_today(window, cx));
    cx.run_until_parked();
    cx.simulate_input("Typed");
    assert!(!note.exists());
    add(cx, "Buy milk");
    let first = format!("{}Typed\n\n{}", daily::draft(today()), line("Buy milk"));
    assert_eq!(fs::read_to_string(&note).unwrap(), first);
    assert_eq!(fs::read_dir(note.parent().unwrap()).unwrap().count(), 1);

    // Written, open, with typing not saved yet: both stay. The input came back to the note.
    shell.update(cx, |s, cx| {
        let editor = s.pane().editor.clone();
        editor.update(cx, |e, cx| {
            let end = e.text().len();
            e.set_view(end, 0., cx);
        });
    });
    cx.simulate_input("More");
    assert_eq!(fs::read_to_string(&note).unwrap(), first);
    add(cx, "Buy eggs");
    let text = fs::read_to_string(&note).unwrap();
    assert_eq!(text, format!("{first}More\n\n{}", line("Buy eggs")));
    let shown = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    assert_eq!(shown, text);
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn escape_and_an_empty_entry_write_nothing(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "quick-nothing");
    let note = root.join(daily::path(today()));
    let text = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string())
    };

    cx.simulate_keystrokes("secondary-shift-a");
    cx.run_until_parked();
    cx.simulate_input("Buy milk");
    assert_eq!(text(cx), "", "the note beneath takes no key");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("add-task-popup").is_none());
    assert!(!note.exists());
    // The input is back in the note.
    cx.simulate_input("x");
    assert_eq!(text(cx), "x");

    cx.simulate_keystrokes("secondary-shift-a");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.debug_bounds("add-task-popup").is_some());
    click(cx, "add-task-cancel");
    assert!(cx.debug_bounds("add-task-popup").is_none());
    assert!(!note.exists());
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn a_note_that_cannot_be_written_keeps_the_popup_and_its_text(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "quick-fails");
    // A file where the folder of the daily notes goes.
    fs::write(root.join("Journal"), "not a folder").unwrap();
    add(cx, "Buy milk");
    assert!(cx.debug_bounds("add-task-popup").is_some());
    shell.read_with(cx, |s, cx| {
        assert!(s.told(Tone::Failed, "could not be added"));
        let quick = s.quick_task.as_ref().unwrap();
        assert_eq!(quick.field.read(cx).line.text, "Buy milk");
    });
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn the_buttons_of_tasks_and_home_open_the_popup(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "quick-buttons");
    shell.update_in(cx, |s, window, cx| s.open_tasks(None, window, cx));
    cx.run_until_parked();
    click(cx, "tasks-add");
    cx.simulate_input("Buy milk");
    click(cx, "add-task-confirm");
    assert!(cx.debug_bounds("add-task-popup").is_none());
    assert!(root.join(daily::path(today())).is_file());

    shell.update_in(cx, |s, window, cx| s.open_home(window, cx));
    cx.run_until_parked();
    click(cx, "home-add-task");
    assert!(cx.debug_bounds("add-task-popup").is_some());
    let _ = fs::remove_dir_all(&root);
}
