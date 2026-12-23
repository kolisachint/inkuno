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

/// The note of the day written before under its older name is the one Today opens; one that another device
/// writes while the new one is on screen is merged with what is typed, not doubled.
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

    fs::remove_file(&older).unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.run_until_parked();
    today_note(&shell, cx);
    let note = root.join(daily::path(today()));
    fs::create_dir_all(note.parent().unwrap()).unwrap();
    let theirs = format!("- From the phone\n\n{}", daily::draft(today()));
    fs::write(&note, &theirs).unwrap();
    cx.simulate_input("Milk");
    save(&shell, cx);
    assert_eq!(fs::read_to_string(&note).unwrap(), format!("{theirs}Milk"));
    assert_eq!(fs::read_dir(note.parent().unwrap()).unwrap().count(), 1);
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
