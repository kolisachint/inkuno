//! Several windows, each on its own folder, and the session that brings them back: Ctrl+Shift+N opens a
//! window, a folder already open is brought to the front instead of opened twice, closing one leaves the
//! others, and a launch reopens every window with its tabs (`windows.rs`).

use super::*;
use crate::logic::{prefs::Launch, session};

/// The windows open now.
fn count(cx: &mut gpui::VisualTestContext) -> usize {
    cx.update(|_, app| app.windows().len())
}

/// The shells of the windows open now, in the order they opened.
fn shells(cx: &mut gpui::VisualTestContext) -> Vec<Entity<Shell>> {
    cx.update(|_, app| windows::shells(app))
}

/// Does `act` in the window of another shell than the one the context drives.
fn in_other<R>(
    shell: &Entity<Shell>,
    cx: &mut gpui::VisualTestContext,
    act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) -> R,
) -> R {
    let id = shell.read_with(cx, |s, _| s.wid);
    cx.update(|_, app| {
        let handle = app
            .windows()
            .into_iter()
            .find(|window| window.window_id() == id)
            .unwrap();
        handle
            .update(app, |_, window, app| {
                shell.update(app, |s, cx| act(s, window, cx))
            })
            .unwrap()
    })
}

fn folder_of(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Option<PathBuf> {
    shell.read_with(cx, |s, _| s.vault.clone())
}

/// The session as saved: the folder of each window, in order.
fn saved_folders() -> Vec<Option<PathBuf>> {
    session::read(&vault::load_session())
        .into_iter()
        .map(|window| window.folder)
        .collect()
}

#[gpui::test]
fn a_new_window_opens_beside_and_a_folder_is_never_open_twice(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "windows-new");
    // The app's own hook: a closed window leaves the list, the last one quits.
    cx.update(|_, app| app.on_window_closed(windows::closed).detach());
    let other = root.join("Autre");
    fs::create_dir_all(&other).unwrap();
    assert_eq!(count(cx), 1);
    assert_eq!(saved_folders(), vec![Some(root.clone())]);

    // Ctrl+Shift+N: a window with no folder, the first one untouched.
    cx.simulate_keystrokes("secondary-shift-n");
    cx.run_until_parked();
    assert_eq!(count(cx), 2);
    let all = shells(cx);
    assert_eq!(folder_of(&all[0], cx), Some(root.clone()));
    assert_eq!(folder_of(&all[1], cx), None);
    assert_eq!(saved_folders(), vec![Some(root.clone()), None]);

    // A folder is opened in a window of its own once: asking again brings that window forward.
    for _ in 0..2 {
        shell.update_in(cx, |s, window, cx| {
            s.open_folder(other.clone(), true, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(count(cx), 3);
    }
    // The folder the window shows already: nothing opens either.
    shell.update_in(cx, |s, window, cx| {
        s.open_folder(root.clone(), true, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(count(cx), 3);
    assert_eq!(
        saved_folders(),
        vec![Some(root.clone()), None, Some(other.clone())]
    );

    // The setting "In new window": a folder chosen in a window that has one opens beside it.
    let third = root.join("Troisieme");
    fs::create_dir_all(&third).unwrap();
    shell.update_in(cx, |s, window, cx| {
        s.prefs.open_folder = "new".into();
        s.open_folder(third.clone(), false, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(count(cx), 4);
    // Left alone ("In this window"), the window takes the folder in place.
    let fourth = root.join("Quatrieme");
    fs::create_dir_all(&fourth).unwrap();
    let blank = shells(cx).remove(1);
    in_other(&blank, cx, |s, window, cx| {
        s.prefs.open_folder = String::new();
        s.open_folder(fourth.clone(), false, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(count(cx), 4);
    assert_eq!(folder_of(&blank, cx), Some(fourth.clone()));

    // Closing a window leaves the others and the session forgets it.
    in_other(&blank, cx, |_, window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(count(cx), 3);
    assert_eq!(
        saved_folders(),
        vec![Some(root.clone()), Some(other), Some(third)]
    );
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn every_window_comes_back_with_its_folder_and_tabs(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "windows-restore");
    let other = root.join("Autre");
    fs::create_dir_all(&other).unwrap();
    let (a, b, c) = (root.join("A.md"), root.join("B.md"), other.join("C.md"));
    for (path, text) in [(&a, "# A\n"), (&b, "# B\n"), (&c, "# C\n")] {
        fs::write(path, text).unwrap();
    }
    shell.update_in(cx, |s, window, cx| {
        s.open_from_nav(&a, window, cx);
        s.open_from_nav(&b, window, cx);
    });
    cx.run_until_parked();
    cx.update(|_, app| windows::open_folder(other.clone(), app));
    cx.run_until_parked();
    let second = shells(cx).remove(1);
    in_other(&second, cx, |s, window, cx| s.open_from_nav(&c, window, cx));
    // The layout is saved as the windows draw.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let saved = session::read(&vault::load_session());
    assert_eq!(saved.len(), 2);
    assert!(
        saved[0].panes.contains(&a.display().to_string())
            && saved[0].panes.contains(&b.display().to_string())
    );
    assert!(saved[1].panes.contains(&c.display().to_string()));
    assert!(saved[0].bounds.is_some());

    // A launch (all windows): the session's windows open again, each as it was.
    let before = count(cx);
    cx.update(|_, app| {
        for window in session::launch(saved.clone(), Some(other.clone()), Launch::All) {
            windows::open(window, app);
        }
    });
    cx.run_until_parked();
    assert_eq!(count(cx), before + 2);
    let again = shells(cx).split_off(before);
    assert_eq!(folder_of(&again[0], cx), Some(root.clone()));
    assert_eq!(folder_of(&again[1], cx), Some(other.clone()));
    let tabs = |shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| {
            s.panes
                .iter()
                .filter_map(|pane| pane.path.clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(tabs(&again[0], cx), vec![a.clone(), b.clone()]);
    assert_eq!(tabs(&again[1], cx), vec![c]);
    // Each window opens on Home; closing it shows the tab that was shown.
    leave_home(&again[0], cx);
    assert_eq!(tabs(&again[0], cx), vec![a.clone(), b.clone()]);
    assert_eq!(
        again[0].read_with(cx, |s, _| s.pane().path.clone()),
        Some(b)
    );

    // "Last folder only": one window, the last folder's. "Blank note": that folder, no tab.
    let last = session::launch(saved.clone(), Some(root.clone()), Launch::Last);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].panes, saved[0].panes);
    let blank = session::launch(saved, Some(root.clone()), Launch::Blank);
    assert!(blank[0].panes.is_empty() && blank[0].folder == Some(root.clone()));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn the_one_window_session_of_an_older_version_still_opens(cx: &mut TestAppContext) {
    let (root, _shell, cx, _config) = start(cx, "windows-migrate");
    let note = root.join("Ancienne.md");
    fs::write(&note, "# Ancienne\n").unwrap();
    // What the version that kept one window left: the vault in the config, the tabs in `panes`, no session.
    vault::save_config(&root, &[]);
    vault::save_file("panes", &format!("v3 0\n*{}\n", note.display()));
    vault::save_session("");
    let before = count(cx);
    cx.update(|_, app| windows::launch(app));
    cx.run_until_parked();
    assert_eq!(count(cx), before + 1);
    let opened = shells(cx).pop().unwrap();
    assert_eq!(folder_of(&opened, cx), Some(root.clone()));
    leave_home(&opened, cx);
    assert_eq!(
        opened.read_with(cx, |s, _| s.pane().path.clone()),
        Some(note)
    );
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn the_windows_settings_write_the_launch_and_the_folder_choice(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "windows-settings");
    cx.simulate_keystrokes("secondary-,");
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| {
        s.set_section(Section::Windows, window, cx)
    });
    cx.run_until_parked();
    // Defaults: all windows come back, a folder opens in this window.
    assert_eq!(shell.read_with(cx, |s, _| s.prefs.on_launch()), Launch::All);
    for (id, check) in [
        ("launch-1", "launch=last\n"),
        ("launch-2", "launch=blank\n"),
    ] {
        let at = cx.debug_bounds(id).expect("a launch choice").center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(vault::load_settings().contains(check), "{check}");
    }
    // The blank note is also the tabs switched off, which the Files page reads.
    assert!(vault::load_settings().contains("restore=off\n"));
    let at = cx.debug_bounds("launch-0").expect("all windows").center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.prefs.on_launch()), Launch::All);
    let at = cx.debug_bounds("folder-1").expect("in new window").center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.prefs.folder_in_new_window()));
    assert!(vault::load_settings().contains("open_folder=new\n"));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn the_palette_offers_the_window_commands(cx: &mut TestAppContext) {
    let (root, _shell, cx, _config) = start(cx, "windows-palette");
    cx.simulate_keystrokes("f10");
    cx.simulate_input("new window");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(count(cx), 2);
    let _ = fs::remove_dir_all(root);
}
