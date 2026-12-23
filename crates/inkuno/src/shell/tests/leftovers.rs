//! New notes left without being written in, and the daily note: what stays in the vault.

use super::*;

fn text(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string())
}

fn today_note(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.open_today(window, cx));
    cx.run_until_parked();
}

fn close(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    shell.update_in(cx, |s, window, cx| s.close_pane(window, cx));
    cx.run_until_parked();
}

fn save(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    shell.update(cx, |s, cx| s.flush(cx));
    cx.run_until_parked();
}

/// Everything in the vault that is not hidden, from its root.
fn files(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if name.starts_with('.') || name == "config" {
                continue;
            }
            if path.is_dir() {
                dirs.push(path);
            }
            found.push(name);
        }
    }
    found.sort();
    found
}

/// Today starts a note under its date and writes nothing: left, it leaves nothing. Typed in, it is filed in
/// `Journal/`, and Today opens it again.
#[gpui::test]
fn today_leaves_nothing_until_it_is_written_in(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-today");
    let before = files(&root);
    today_note(&shell, cx);
    assert_eq!(text(&shell, cx), daily::draft(today()));
    save(&shell, cx);
    assert_eq!(files(&root), before, "opening it writes nothing");
    // Asked again, it is the same tab.
    let tabs = shell.read_with(cx, |s, _| s.panes.len());
    today_note(&shell, cx);
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), tabs);
    close(&shell, cx);
    assert_eq!(files(&root), before, "nor does leaving it");

    today_note(&shell, cx);
    cx.simulate_input("Milk");
    save(&shell, cx);
    let note = root.join(daily::path(today()));
    assert_eq!(
        fs::read_to_string(&note).unwrap(),
        format!("{}Milk", daily::draft(today()))
    );
    // Its heading changes: the file keeps the name of its day.
    shell.update(cx, |s, cx| {
        s.pane()
            .editor
            .update(cx, |e, cx| e.load("# A good day\n\nMilk".into(), 0, cx));
        s.pane_mut().dirty = true;
    });
    save(&shell, cx);
    assert!(
        fs::read_to_string(&note)
            .unwrap()
            .starts_with("# A good day")
    );
    close(&shell, cx);
    today_note(&shell, cx);
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().path.clone()),
        Some(note)
    );
    let _ = fs::remove_dir_all(&root);
}

/// Typed in, then taken back to its heading: the file goes, and the folders made for it, but no folder that
/// holds anything else.
#[gpui::test]
fn a_daily_note_taken_back_leaves_no_folder(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-back");
    let before = files(&root);
    let retract = |cx: &mut gpui::VisualTestContext| {
        today_note(&shell, cx);
        cx.simulate_input("x");
        save(&shell, cx);
        assert!(root.join(daily::path(today())).is_file());
        cx.simulate_keystrokes("backspace");
        save(&shell, cx);
        close(&shell, cx);
    };
    retract(cx);
    assert_eq!(files(&root), before);

    fs::create_dir_all(root.join("Journal")).unwrap();
    fs::write(root.join("Journal/Index.md"), "# Index\n\nhi\n").unwrap();
    let before = files(&root);
    retract(cx);
    assert_eq!(files(&root), before);
    let _ = fs::remove_dir_all(&root);
}

/// The note of the day written before under its older name is the one Today opens, and it keeps that name.
#[gpui::test]
fn today_finds_the_note_that_is_there(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-there");
    let older = root.join(format!("{}.md", date_name(today())));
    fs::write(&older, "# Old\n\nhi\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    today_note(&shell, cx);
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().path.clone()),
        Some(older.clone())
    );
    close(&shell, cx);
    assert!(older.is_file(), "a note that was there stays");

    // Its heading changes: it is still the note of its day.
    today_note(&shell, cx);
    shell.update(cx, |s, cx| {
        let editor = s.pane().editor.clone();
        editor.update(cx, |e, cx| e.load("# Tuesday\n\nhi\n".into(), 0, cx));
        s.pane_mut().dirty = true;
    });
    save(&shell, cx);
    assert!(fs::read_to_string(&older).unwrap().starts_with("# Tuesday"));
    close(&shell, cx);
    let _ = fs::remove_dir_all(&root);
}

/// Another device writes the day's note while this one is started and not written yet: one note of the day, with
/// the text of both. Both under the heading, the other text is kept beside it, as with any clash.
#[gpui::test]
fn todays_note_from_another_device_is_the_same_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-both");
    let note = root.join(daily::path(today()));
    for (theirs, copies) in [
        (format!("- Phone\n\n{}", daily::draft(today())), 0),
        (format!("{}Phone\n", daily::draft(today())), 1),
    ] {
        let _ = fs::remove_dir_all(root.join("Journal"));
        shell.update(cx, |s, cx| s.rescan(&root, cx));
        cx.run_until_parked();
        today_note(&shell, cx);
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(&note, &theirs).unwrap();
        cx.simulate_input("Milk");
        save(&shell, cx);
        let all: Vec<String> = fs::read_dir(note.parent().unwrap())
            .unwrap()
            .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert_eq!(all.len(), 1 + copies, "{all:?}");
        assert!(fs::read_to_string(&note).unwrap().contains("Milk"));
        assert!(all.iter().any(|text| text.contains("Phone")), "{all:?}");
        close(&shell, cx);
        assert!(note.is_file());
    }
    let _ = fs::remove_dir_all(&root);
}

/// What another device wrote in a new note is not this pane's to take away, whether the tab is still open (the
/// note is read again) or closes before anyone noticed. Nor does a rename while it is open drop it.
#[gpui::test]
fn a_heading_from_another_device_stays(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-theirs");
    let new = |typed: &str, cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.new_note_in(None, window, cx));
        cx.run_until_parked();
        cx.simulate_input(typed);
        save(&shell, cx);
    };
    let trashed = || root.join(".inkuno/trash").exists();
    new("# Groceries", cx);
    let note = root.join("Groceries.md");
    fs::write(&note, "# Groceries Sat").unwrap();
    shell.update(cx, |s, cx| s.reload(cx));
    cx.run_until_parked();
    assert_eq!(text(&shell, cx), "# Groceries Sat");
    close(&shell, cx);
    assert!(note.is_file() && !trashed());

    new("# Plan", cx);
    let note = root.join("Plan.md");
    fs::write(&note, "# Plan for Goa").unwrap();
    close(&shell, cx);
    assert_eq!(fs::read_to_string(&note).unwrap(), "# Plan for Goa");
    assert!(!trashed());

    // Merged with what is typed here, and that text taken back: the heading is the other one's.
    new("# Trip\n\na", cx);
    let note = root.join("Trip.md");
    fs::write(&note, "# Trip to Goa\n\na").unwrap();
    cx.simulate_input("b");
    save(&shell, cx);
    assert_eq!(text(&shell, cx), "# Trip to Goa\n\nab");
    cx.simulate_keystrokes("backspace backspace");
    save(&shell, cx);
    close(&shell, cx);
    assert!(!trashed());
    let _ = fs::remove_dir_all(&root);
}

/// The folder of an open daily note goes with the note another device dropped: what is typed next makes both again.
#[gpui::test]
fn a_daily_note_whose_folder_went_is_still_saved(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-folder");
    today_note(&shell, cx);
    cx.simulate_input("x");
    save(&shell, cx);
    fs::remove_dir_all(root.join("Journal")).unwrap();
    cx.simulate_input("y");
    save(&shell, cx);
    let note = root.join(daily::path(today()));
    assert!(fs::read_to_string(&note).unwrap().ends_with("xy"));
    let _ = fs::remove_dir_all(&root);
}

/// A link typed at once in a new daily note is written from the folder the note will be in; and Today comes back to
/// a note started in a tab that Home, or a picture, took since.
#[gpui::test]
fn a_started_day_knows_its_place(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-place");
    fs::write(root.join("Plan.md"), "# Plan\n\nx\n").unwrap();
    fs::write(
        root.join("dot.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg'/>",
    )
    .unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    today_note(&shell, cx);
    cx.simulate_input("[[Pla");
    cx.simulate_keystrokes("enter");
    assert!(
        text(&shell, cx).ends_with("[Plan](../../Plan.md)"),
        "{}",
        text(&shell, cx)
    );
    for _ in 0..30 {
        cx.simulate_keystrokes("backspace");
    }
    save(&shell, cx);
    close(&shell, cx);

    let started = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| {
            let pane = s.pane();
            pane.day == Some(today()) && pane.home.is_none() && pane.file.is_none()
        })
    };
    today_note(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_home(window, cx));
    cx.run_until_parked();
    today_note(&shell, cx);
    assert!(started(cx), "after Home");
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("dot.svg"), window, cx)
    });
    cx.run_until_parked();
    today_note(&shell, cx);
    assert!(started(cx), "after a picture");
    let _ = fs::remove_dir_all(&root);
}

/// A new note with only the heading someone typed goes to the Trash when it is left, and can be taken back; one
/// with text stays; and a note that was there before is never touched, whatever it holds.
#[gpui::test]
fn a_heading_alone_goes_to_the_trash(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-heading");
    let new = |typed: &str, cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.new_note_in(None, window, cx));
        cx.run_until_parked();
        cx.simulate_input(typed);
        save(&shell, cx);
        close(&shell, cx);
    };
    new("# Heading only", cx);
    assert!(!root.join("Heading only.md").exists());
    assert!(root.join(".inkuno/trash/Heading only.md").is_file());
    assert!(shell.read_with(cx, |s, _| s.toasts.iter().any(|t| t.undo.is_some())));
    new("Some words", cx);
    assert!(root.join("Some words.md").is_file());

    let bare = root.join("Bare.md");
    fs::write(&bare, "# Bare\n").unwrap();
    let blank = root.join("Blank.md");
    fs::write(&blank, "").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    for note in [&bare, &blank] {
        shell.update_in(cx, |s, window, cx| s.open(note, window, cx));
        cx.run_until_parked();
        close(&shell, cx);
        assert!(note.is_file(), "{note:?} was there before");
    }
    let _ = fs::remove_dir_all(&root);
}

/// Links to a day that is not written yet open it as Today does.
#[gpui::test]
fn a_link_to_a_day_starts_its_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "leftovers-link");
    let before = files(&root);
    for name in ["2026-11-02", "20261102"] {
        shell.update_in(cx, |s, window, cx| s.open_wiki(name, window, cx));
        cx.run_until_parked();
        assert_eq!(text(&shell, cx), "# 20261102\n\n");
        close(&shell, cx);
    }
    assert_eq!(files(&root), before);
    let _ = fs::remove_dir_all(&root);
}
