//! Empty Trash, Purge Revisions and Clear history: the only gestures that delete files. Each asks first,
//! naming how many items go; Escape or the default answer keeps everything. Driven with the palette's
//! keys, on disk. The scratch folder setting is tested here too.

use super::*;
use crate::platform::revisions::{self as history, Home};

/// Answers the confirmation that is up: `delete` picks the destructive choice, else the default (Cancel).
fn answer(cx: &mut gpui::VisualTestContext, delete: bool) {
    if delete {
        cx.simulate_keystrokes("up");
    }
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn asks(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> bool {
    shell.read_with(cx, |s, _| s.palette.is_some())
}

#[gpui::test]
fn empty_trash_asks_and_keeps_everything_unless_confirmed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "empty-trash");
    for name in ["A.md", "B.md"] {
        fs::write(root.join(name), "text\n").unwrap();
    }
    let (a, b) = (root.join("A.md"), root.join("B.md"));
    shell.update(cx, |s, cx| {
        s.trash(&root, &a, cx);
        s.trash(&root, &b, cx);
    });
    let bin = root.join(".inkuno/trash");
    assert!(bin.join("A.md").is_file() && bin.join("B.md").is_file());
    // A history waits in the bin of the trashed note.
    fs::create_dir_all(bin.join(".revisions/A.md")).unwrap();
    fs::write(
        bin.join(".revisions/A.md/0001.md"),
        "---\nrevision: 1\n---\nx",
    )
    .unwrap();

    // The palette command asks; the default answer (Cancel) deletes nothing.
    cx.dispatch_action(EmptyTrash);
    cx.run_until_parked();
    assert!(asks(&shell, cx));
    answer(cx, false);
    assert!(bin.join("A.md").is_file() && bin.join("B.md").is_file());
    assert!(!asks(&shell, cx));
    // Escape cancels too.
    cx.dispatch_action(EmptyTrash);
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert!(bin.join("A.md").is_file());

    // Confirmed: the items and their histories go, the trash folder and the notes elsewhere stay.
    cx.dispatch_action(EmptyTrash);
    cx.run_until_parked();
    answer(cx, true);
    assert!(!bin.join("A.md").exists() && !bin.join("B.md").exists());
    assert!(!bin.join(".revisions/A.md").exists());
    assert!(bin.join(".revisions").is_dir());
    assert!(shell.read_with(cx, |s, _| {
        s.told(Tone::Done, "2 items deleted from the trash")
    }));
    // An empty trash is said, and nothing is asked.
    cx.dispatch_action(EmptyTrash);
    cx.run_until_parked();
    assert!(!asks(&shell, cx));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "The trash is empty")));
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn the_first_row_of_the_trash_list_empties_it(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "trash-list-empty");
    let note = root.join("Gone.md");
    fs::write(&note, "gone\n").unwrap();
    shell.update(cx, |s, cx| s.trash(&root, &note, cx));
    shell.update_in(cx, |s, window, cx| s.open_trash(window, cx));
    cx.run_until_parked();
    // The list opens on its first row: Enter asks, and the question names the folder.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(asks(&shell, cx));
    answer(cx, true);
    assert!(!root.join(".inkuno/trash/Gone.md").exists());
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn purge_revisions_deletes_every_version_and_keeps_the_notes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "purge");
    let home = Home::Vault(root.clone());
    let plan = root.join("Plan.md");
    fs::write(&plan, "one\n").unwrap();
    history::save(&home, &plan, "ana", None, "one\n", 0).unwrap();
    history::save(&home, &plan, "ana", None, "two\n", 1).unwrap();
    cx.dispatch_action(PurgeRevisions);
    cx.run_until_parked();
    answer(cx, false);
    assert_eq!(history::all(&home, &plan).unwrap().len(), 2);
    cx.dispatch_action(PurgeRevisions);
    cx.run_until_parked();
    answer(cx, true);
    assert!(history::all(&home, &plan).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&plan).unwrap(), "one\n");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "2 versions deleted")));
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn clear_history_of_a_note_asks_and_leaves_the_other_notes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clear-history");
    let home = Home::Vault(root.clone());
    let (plan, other) = (root.join("Plan.md"), root.join("Other.md"));
    for note in [&plan, &other] {
        fs::write(note, "text\n").unwrap();
        history::save(&home, note, "ana", None, "text\n", 0).unwrap();
    }
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&plan, window, cx));
    cx.run_until_parked();
    // The panel has the button; a click asks.
    cx.simulate_resize(size(px(1400.), px(900.)));
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Versions, false, window, cx)
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx
        .debug_bounds("version-clear")
        .expect("the Versions panel offers Clear history")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(asks(&shell, cx));
    answer(cx, false);
    assert_eq!(history::all(&home, &plan).unwrap().len(), 1);
    cx.dispatch_action(ClearHistory);
    cx.run_until_parked();
    answer(cx, true);
    assert!(history::all(&home, &plan).unwrap().is_empty());
    assert_eq!(history::all(&home, &other).unwrap().len(), 1);
    assert_eq!(fs::read_to_string(&plan).unwrap(), "text\n");
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn the_scratch_folder_is_a_setting_with_a_reset(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "scratch-setting");
    let chosen = root.join("elsewhere");
    shell.update_in(cx, |s, window, cx| {
        s.set_scratch_folder(chosen.to_string_lossy().into_owned(), window, cx)
    });
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.scratch_dir().map(PathBuf::from)),
        Some(chosen.clone())
    );
    // It is read at the next start, and says so: the folder in use does not move under open tabs.
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "next time Inkuno starts")));
    assert_ne!(platform::scratch::dir(), chosen);
    assert!(platform::vault::load_settings().contains(&format!("scratch={}", chosen.display())));
    shell.update_in(cx, |s, window, cx| {
        s.set_scratch_folder(String::new(), window, cx)
    });
    assert!(shell.read_with(cx, |s, _| s.prefs.scratch_dir().is_none()));
    assert!(!platform::vault::load_settings().contains("scratch="));
    let _ = fs::remove_dir_all(&root);
}
