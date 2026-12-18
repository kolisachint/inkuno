//! The left sidebar (P2, files only): it never enters Versions, Assistant or Outline, which live in
//! the right dock; its Search row opens the palette as Ctrl+P does; its Scratch section lists the
//! scratch notes; one click opens an HTML page from the tree. No process is started.

use super::*;

/// Lets the window draw what changed (bounds are read from the last frame), then the tasks run.
fn settle(cx: &mut gpui::VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// The tools of the left dock, in order.
fn left(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Vec<Mode> {
    shell.read_with(cx, |s, _| s.nav.left_shown.clone())
}

/// The tools shown in the right dock, in order.
fn right(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Vec<Mode> {
    shell.read_with(cx, |s, _| s.nav.right_shown.clone())
}

#[gpui::test]
fn the_left_sidebar_never_enters_versions_assistant_or_outline(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "sidebar-left-banned");
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Tree, false, window, cx)
    });
    settle(cx);
    assert_eq!(left(&shell, cx), [Mode::Tree]);
    // Asked for by the keys or the palette, each one shows in the right dock, never on the left.
    for mode in [Mode::Versions, Mode::Assistant, Mode::Outline] {
        shell.update_in(cx, |s, window, cx| s.show_nav(mode, false, window, cx));
        settle(cx);
        assert!(!left(&shell, cx).contains(&mode), "{mode:?} on the left");
        assert!(
            right(&shell, cx).contains(&mode),
            "{mode:?} not in the right dock"
        );
    }
    cx.dispatch_action(ShowVersions);
    settle(cx);
    assert_eq!(left(&shell, cx), [Mode::Tree]);
    assert!(right(&shell, cx).contains(&Mode::Versions));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn the_search_row_opens_the_palette_as_ctrl_p_does(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "sidebar-search-row");
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Tree, false, window, cx)
    });
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.palette.is_none()));
    let at = cx
        .debug_bounds("nav-search")
        .expect("the search row is drawn")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn the_scratch_section_lists_a_new_scratch_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "sidebar-scratch-section");
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Tree, false, window, cx)
    });
    cx.simulate_resize(size(px(1000.), px(720.)));
    settle(cx);
    // Ctrl+N makes a scratch note; its text is written as it is typed.
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("# Brouillon barre");
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    // The section is a part of the left sidebar, and it lists the note.
    assert!(shell.read_with(cx, |s, _| s.docked(Mode::Scratch)));
    let names: Vec<String> = shell.read_with(cx, |s, _| {
        s.scratch_rows().into_iter().map(|r| r.name).collect()
    });
    assert_eq!(names.len(), 1, "{names:?}");
    settle(cx);
    assert!(
        cx.debug_bounds(leak(format!("nav-row-{}", names[0])))
            .is_some(),
        "the scratch note is drawn in the sidebar"
    );
    // Folded, the section keeps its header and is no longer open. (GPUI's debug bounds keep the last
    // drawn rows of a frame, so an element that stops being drawn cannot be read as absent: the fold
    // state is what is checked.)
    shell.update_in(cx, |s, window, cx| s.hide_tool(Mode::Scratch, window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.nav.folded.contains(&Mode::Scratch)));
    assert!(
        cx.debug_bounds("tool-fold-scratch").is_some(),
        "the header stays"
    );
    assert!(shell.read_with(cx, |s, _| s.docked(Mode::Scratch)));
    let _ = fs::remove_dir_all(root);
}

/// The sidebar in Quiet, the tree open, a note in the vault and the window of a usual size.
fn quiet_sidebar<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (
    PathBuf,
    Entity<Shell>,
    &'a mut gpui::VisualTestContext,
    std::sync::MutexGuard<'static, ()>,
) {
    let (root, shell, cx, config) = start(cx, name);
    fs::write(root.join("Note.md"), "# Note\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    shell.update_in(cx, |s, window, cx| {
        s.prefs.theme = "Light".into();
        s.restyle(window, cx);
        s.show_nav(Mode::Tree, false, window, cx);
    });
    cx.simulate_resize(size(px(1000.), px(720.)));
    settle(cx);
    (root, shell, cx, config)
}

#[gpui::test]
fn quiet_lists_places_folders_tree_scratch_and_settings_from_the_top(cx: &mut TestAppContext) {
    let (root, _shell, cx, _config) = quiet_sidebar(cx, "sidebar-quiet-order");
    let top = |cx: &mut gpui::VisualTestContext, id: &'static str| {
        cx.debug_bounds(id)
            .unwrap_or_else(|| panic!("{id} is drawn"))
    };
    // v6.2: the four places of the iPhone tab bar, in its order, then the Folders heading and the tree.
    let ids = [
        "nav-home",
        "nav-notes-page",
        "nav-tasks",
        "nav-search",
        "nav-notes",
        "nav-row-Note",
        "tool-fold-scratch",
        "nav-settings",
    ];
    let rows: Vec<_> = ids.iter().map(|id| top(cx, id)).collect();
    assert!(
        rows.windows(2).all(|w| w[0].origin.y < w[1].origin.y),
        "the sidebar's order from the top: {rows:?}"
    );
    // The rows of the sidebar are 30 px high; the places are some of them.
    for (n, row) in rows[..4].iter().enumerate() {
        assert_eq!(row.size.height, px(30.), "{}", ids[n]);
    }
    assert_eq!(rows[7].size.height, px(30.));
    // The Today row went in v6.2: the daily note is on Home and in Search.
    assert!(cx.debug_bounds("nav-today").is_none());
    // No task is due, so Tasks has no badge.
    assert!(cx.debug_bounds("nav-tasks-due").is_none());
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn quiet_scratch_header_folds_its_section(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = quiet_sidebar(cx, "sidebar-quiet-fold");
    let at = cx
        .debug_bounds("tool-fold-scratch")
        .expect("the scratch header is drawn")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.nav.folded.contains(&Mode::Scratch)));
    // Folded, the section is shorter: its header has moved down, so it is found again.
    let at = cx
        .debug_bounds("tool-fold-scratch")
        .expect("the scratch header is still drawn")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    assert!(shell.read_with(cx, |s, _| !s.nav.folded.contains(&Mode::Scratch)));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn quiet_notes_row_opens_the_notes_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = quiet_sidebar(cx, "sidebar-quiet-notes");
    fs::create_dir_all(root.join("Projects")).unwrap();
    fs::write(root.join("Projects/Plan.md"), "# Plan\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    settle(cx);
    let at = cx
        .debug_bounds("nav-notes-page")
        .expect("the Notes row is drawn")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    // A Notes page of the vault's root, in a tab: its folder, then its note.
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().folder.as_ref().map(|f| f.dir.clone())),
        Some(root.clone())
    );
    assert!(
        cx.debug_bounds("folder-page").is_some(),
        "the page is drawn"
    );
    let folder = cx
        .debug_bounds("folder-dir-0")
        .expect("the Projects folder is listed");
    assert!(cx.debug_bounds("folder-note-0").is_some(), "Note is listed");
    // The row of the page in front is the selected one.
    assert!(cx.debug_bounds("nav-current-place").is_some());
    // A click on the folder shows it on the same page, in the same tab.
    let tabs = shell.read_with(cx, |s, _| s.panes.len());
    cx.simulate_click(folder.center(), gpui::Modifiers::none());
    settle(cx);
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().folder.as_ref().map(|f| f.dir.clone())),
        Some(root.join("Projects"))
    );
    assert_eq!(
        shell.read_with(cx, |s, _| s.panes.len()),
        tabs,
        "the same tab"
    );
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn quiet_tasks_row_counts_the_tasks_due(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = quiet_sidebar(cx, "sidebar-quiet-tasks");
    fs::write(
        root.join("Errands.md"),
        "# Errands\n\n- [ ] Pay the bill due:2020-01-02\n- [ ] Call the bank due:2020-01-03\n- [ ] Some day\n- [x] Done due:2020-01-01\n",
    )
    .unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    settle(cx);
    assert_eq!(
        shell.read_with(cx, |s, _| s.due_task_count()),
        2,
        "two are overdue"
    );
    let badge = cx
        .debug_bounds("nav-tasks-due")
        .expect("Tasks shows how many are due");
    let row = cx.debug_bounds("nav-tasks").unwrap();
    assert!(row.contains(&badge.center()), "the badge sits in its row");
    cx.simulate_click(row.center(), gpui::Modifiers::none());
    settle(cx);
    assert!(
        shell.read_with(cx, |s, _| s.pane().tasks.is_some()),
        "Tasks opens"
    );
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn quiet_settings_row_opens_the_settings_tab(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = quiet_sidebar(cx, "sidebar-quiet-settings");
    let at = cx
        .debug_bounds("nav-settings")
        .expect("the settings row is drawn")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    // The Settings tab opens (or is found again), as the settings chord does.
    assert!(shell.read_with(cx, |s, _| {
        s.panes.iter().any(|pane| pane.settings.is_some())
    }));
    let _ = fs::remove_dir_all(root);
}

/// One click on an HTML page in the tree opens it in the viewer, as a double click did: a page has no
/// preview, and the second click of a double click does not open it again. A note still only previews on
/// one click.
#[gpui::test]
fn a_single_click_opens_an_html_page_from_the_tree(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "html-single-click");
    fs::write(root.join("Note.md"), "# Note\n").unwrap();
    fs::write(root.join("page.html"), "<h1>Page</h1>").unwrap();
    fs::write(root.join("old.htm"), "<h1>Old</h1>").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Tree, false, window, cx)
    });
    cx.run_until_parked();
    let click = |cx: &mut gpui::VisualTestContext, name: &str| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let row = cx
            .debug_bounds(leak(format!("nav-row-{name}")))
            .unwrap_or_else(|| panic!("{name} is listed in the tree"))
            .center();
        cx.simulate_click(row, gpui::Modifiers::none());
        cx.run_until_parked();
    };

    click(cx, "page.html");
    assert_eq!(
        shell.read_with(cx, |s, _| s.viewed.last().cloned()),
        Some(root.join("page.html")),
        "one click opens the page"
    );
    click(cx, "old.htm");
    assert_eq!(
        shell.read_with(cx, |s, _| s.viewed.last().cloned()),
        Some(root.join("old.htm"))
    );
    // The second click of a double click does not open the page again.
    let viewed = shell.read_with(cx, |s, _| s.viewed.len());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds("nav-row-old.htm").unwrap().center();
    for count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: at,
            modifiers: gpui::Modifiers::none(),
            click_count: count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: at,
            modifiers: gpui::Modifiers::none(),
            click_count: count,
        });
        cx.run_until_parked();
    }
    assert_eq!(
        shell.read_with(cx, |s, _| s.viewed.len()),
        viewed + 1,
        "a double click opens the page once"
    );
    let viewed = viewed + 1;
    click(cx, "Note");
    shell.read_with(cx, |s, _| {
        assert_eq!(s.viewed.len(), viewed, "a note is not a page");
        assert_eq!(
            s.pane().path.as_ref(),
            Some(&root.join("Note.md")),
            "one click previews the note"
        );
    });
    let _ = fs::remove_dir_all(&root);
}
