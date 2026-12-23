//! Navigation of prototype v6.2: the address tab and its path menu, Back and Forward, the Notes page,
//! focus mode with the band that slides in, the places first in Search, and the Tasks count.

use super::*;
use crate::actions::{GoBack, GoForward, GoTo, ShowNotes, ShowTasks, ToggleFocus};
use crate::shell::history::{AddrItem, Up};
use crate::ui::theme::BAND;

fn frames(cx: &mut gpui::VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// A vault with a folder in a folder: Projects/Inkuno/Plan.md and Projects/Inkuno/Ideas.md, and Notes.md at the root.
fn make_vault(root: &Path) {
    fs::create_dir_all(root.join("Projects/Inkuno")).unwrap();
    fs::write(
        root.join("Projects/Inkuno/Plan.md"),
        "# Plan\n\n- [ ] Ship p1\n",
    )
    .unwrap();
    fs::write(root.join("Projects/Inkuno/Ideas.md"), "# Ideas\n").unwrap();
    fs::write(
        root.join("Notes.md"),
        "# Notes\n\n- [ ] Read due:2020-01-02\n",
    )
    .unwrap();
}

fn shown_path(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Option<PathBuf> {
    shell.read_with(cx, |s, _| s.pane().path.clone())
}

#[gpui::test]
fn back_and_forward_walk_the_pages_the_pane_showed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-history");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let (plan, notes) = (root.join("Projects/Inkuno/Plan.md"), root.join("Notes.md"));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&plan, window, cx));
    frames(cx);
    shell.update_in(cx, |s, window, cx| s.open(&notes, window, cx));
    frames(cx);
    cx.dispatch_action(ShowTasks);
    frames(cx);
    assert!(shell.read_with(cx, |s, _| s.pane().tasks.is_some()));
    // The buttons are at the left of the band; Back can move, Forward cannot yet.
    assert!(cx.debug_bounds("hist-back-0").is_some(), "Back is drawn");
    assert!(
        cx.debug_bounds("hist-forward-0").is_some(),
        "Forward is drawn"
    );

    cx.dispatch_action(GoBack);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(notes.clone()));
    cx.dispatch_action(GoBack);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(plan.clone()));
    cx.dispatch_action(GoForward);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(notes.clone()));
    // The keys do the same: Forward again comes back to Tasks.
    cx.simulate_keystrokes("secondary-]");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.pane().tasks.is_some()),
        "Tasks again"
    );
    // At the end, Forward says so and stays.
    cx.dispatch_action(GoForward);
    frames(cx);
    assert!(shell.read_with(cx, |s, _| s.pane().tasks.is_some()));
    // A click on Back.
    let back = cx.debug_bounds("hist-back-0").unwrap();
    cx.simulate_click(back.center(), gpui::Modifiers::none());
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(notes));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn back_remembers_the_pages_seen_with_the_title_bar_hidden(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-history-hidden");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let (plan, notes) = (root.join("Projects/Inkuno/Plan.md"), root.join("Notes.md"));
    // No band drawn: the history still notes each page the pane shows.
    shell.update(cx, |s, _| s.nav.title_bar = false);
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&plan, window, cx));
    frames(cx);
    shell.update_in(cx, |s, window, cx| s.open(&notes, window, cx));
    frames(cx);
    cx.dispatch_action(ShowTasks);
    frames(cx);
    cx.dispatch_action(GoBack);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(notes.clone()));
    cx.dispatch_action(GoBack);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(plan));
}

#[gpui::test]
fn the_address_names_the_folder_and_its_menu_goes_up_the_path(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-address");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let plan = root.join("Projects/Inkuno/Plan.md");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&plan, window, cx));
    frames(cx);
    let tab = shell.read_with(cx, |s, _| s.groups[0].shown);
    let addr = shell
        .read_with(cx, |s, cx| s.addr_of(tab, cx))
        .expect("a note has an address");
    assert!(
        matches!(addr.up, Some((Up::Folder(ref d), ref label)) if *d == root.join("Projects/Inkuno") && label == "Inkuno")
    );
    assert_eq!(addr.here, "Plan");
    // The shown tab is the address: its folder segment and the page's name are drawn.
    assert!(cx.debug_bounds(leak(format!("addr-here-{tab}"))).is_some());
    let seg = cx
        .debug_bounds(leak(format!("addr-seg-{tab}")))
        .expect("the folder segment is drawn");
    // The menu: the path from the vault's root, the folder's notes, and Show in the sidebar.
    let items = shell.read_with(cx, |s, cx| s.addr_items(tab, cx));
    let folders: Vec<PathBuf> = items
        .iter()
        .filter_map(|i| match i {
            AddrItem::Folder(d, _, _) => Some(d.clone()),
            _ => None,
        })
        .collect();
    assert!(folders.contains(&root.join("Projects")), "{folders:?}");
    assert!(
        folders.contains(&root.join("Projects/Inkuno")),
        "{folders:?}"
    );
    assert!(
        items
            .iter()
            .any(|i| matches!(i, AddrItem::Note(p, _, true) if *p == plan)),
        "the page is marked"
    );
    assert!(
        items
            .iter()
            .any(|i| matches!(i, AddrItem::Note(p, _, false) if p.ends_with("Ideas.md")))
    );
    assert!(matches!(items.last(), Some(AddrItem::Reveal(_))));

    cx.simulate_mouse_down(
        seg.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.simulate_mouse_up(
        seg.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    frames(cx);
    let menu = cx.debug_bounds("addr-menu").expect("the menu opens");
    // Right under the address tab (v6.2 change 14), not where the pointer was.
    assert!(
        menu.top() <= px(BAND) + px(2.) && menu.top() >= px(BAND) - px(12.),
        "{menu:?}"
    );
    // Its first folder entry, Projects, opens the Notes page of that folder in the pane.
    let at = items
        .iter()
        .position(|i| matches!(i, AddrItem::Folder(d, _, _) if *d == root.join("Projects")))
        .unwrap();
    let row = cx
        .debug_bounds(leak(format!("addr-item-{at}")))
        .expect("its row is drawn");
    cx.simulate_click(row.center(), gpui::Modifiers::none());
    frames(cx);
    assert!(cx.debug_bounds("addr-menu").is_none(), "the menu closes");
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().folder.as_ref().map(|f| f.dir.clone())),
        Some(root.join("Projects"))
    );
    // A folder page's address names the folder above it.
    let tab = shell.read_with(cx, |s, _| s.groups[0].shown);
    let addr = shell.read_with(cx, |s, cx| s.addr_of(tab, cx)).unwrap();
    assert_eq!(addr.here, "Projects");
    assert!(matches!(addr.up, Some((Up::Folder(ref d), _)) if *d == root));
    // Back goes to the note.
    cx.dispatch_action(GoBack);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(plan));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn back_stays_in_its_pane_and_the_path_menu_gives_the_keyboard_back(cx: &mut TestAppContext) {
    use crate::shell::history::Spot;
    let (root, shell, cx, _config) = start(cx, "nav-panes");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let (plan, ideas) = (
        root.join("Projects/Inkuno/Plan.md"),
        root.join("Projects/Inkuno/Ideas.md"),
    );
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&plan, window, cx));
    frames(cx);
    // Ideas opens in a second pane: its tab is that pane's, so the first pane cannot go to it.
    shell.update_in(cx, |s, window, cx| s.open_aside(&ideas, window, cx));
    frames(cx);
    let (one, two) = shell.read_with(cx, |s, _| {
        let id = s.pane().editor.entity_id();
        (
            s.spot_ok(0, &Spot::Tab(id, Some(ideas.clone()))),
            s.spot_ok(1, &Spot::Tab(id, Some(ideas.clone()))),
        )
    });
    assert!(!one, "a tab of the other pane is not a place to go back to");
    assert!(two, "the pane that has the tab can go to it");

    // Esc on the path menu gives the keyboard back to the note.
    shell.update_in(cx, |s, window, cx| {
        let tab = s.groups[s.group()].shown;
        s.open_addr_menu(tab, gpui::point(px(100.), px(40.)), window, cx)
    });
    frames(cx);
    assert!(shell.read_with(cx, |s, _| s.addr_menu.is_some()));
    cx.simulate_keystrokes("escape");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.addr_menu.is_none()),
        "the menu closes"
    );
    assert!(
        shell.update_in(cx, |s, window, cx| s
            .pane()
            .editor
            .focus_handle(cx)
            .is_focused(window)),
        "the note has the keyboard again"
    );
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn a_note_named_as_typed_comes_before_the_places(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-exact");
    make_vault(&root);
    fs::write(root.join("Tasks.md"), "# Tasks\n\nMy list.\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let notes = root.join("Notes.md");
    shell.update_in(cx, |s, window, cx| s.open(&notes, window, cx));
    frames(cx);
    // "tasks" names the note Tasks exactly: Enter opens it, not the Tasks page.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("tasks");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(root.join("Tasks.md")));
    assert!(shell.read_with(cx, |s, _| s.pane().tasks.is_none()));
    // With nothing typed, Enter opens a recent note, not Home.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.pane().home.is_none()),
        "not Home"
    );
    assert!(shown_path(&shell, cx).is_some(), "a note");
    // The Notes page is in the palette too, by its command.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("notes: every");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.pane().folder.is_some()),
        "the Notes page opens"
    );
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn back_goes_through_the_notes_browsed_in_the_preview_tab(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-preview");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let (plan, ideas) = (
        root.join("Projects/Inkuno/Plan.md"),
        root.join("Projects/Inkuno/Ideas.md"),
    );
    let notes = root.join("Notes.md");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&notes, window, cx));
    frames(cx);
    // Browsed from the tree, which keeps the keyboard: the notes share the preview tab.
    shell.update_in(cx, |s, window, cx| window.focus(&s.nav.focus, cx));
    shell.update_in(cx, |s, window, cx| s.preview_note(&plan, window, cx));
    frames(cx);
    shell.update_in(cx, |s, window, cx| s.preview_note(&ideas, window, cx));
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(ideas.clone()));
    assert_eq!(
        shell.read_with(cx, |s, _| s.groups[0]
            .tabs
            .iter()
            .filter(|&&t| s.panes[t].preview)
            .count()),
        1,
        "one preview tab took both notes"
    );
    // What Ctrl+[ and the band's arrow run (the tree is hidden here, so a key would reach nothing).
    shell.update_in(cx, |s, window, cx| s.go_history(false, window, cx));
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(plan));
    shell.update_in(cx, |s, window, cx| s.go_history(true, window, cx));
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(ideas));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn back_follows_a_renamed_note_and_a_first_save_is_one_page(cx: &mut TestAppContext) {
    use crate::shell::history::{History, Spot};
    let (root, shell, cx, _config) = start(cx, "nav-rename");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    let (plan, notes) = (root.join("Projects/Inkuno/Plan.md"), root.join("Notes.md"));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&plan, window, cx));
    frames(cx);
    shell.update_in(cx, |s, window, cx| s.open(&notes, window, cx));
    frames(cx);
    // Plan is renamed Roadmap while Notes is in front: Back still goes to it, under its new name.
    let roadmap = root.join("Projects/Inkuno/Roadmap.md");
    fs::rename(&plan, &roadmap).unwrap();
    shell.update(cx, |s, cx| s.relocate(&plan, &roadmap, false, cx));
    frames(cx);
    cx.dispatch_action(GoBack);
    frames(cx);
    assert_eq!(shown_path(&shell, cx), Some(roadmap));

    // A note saved for the first time is the page it was: no step back to it without its file.
    let id = shell.read_with(cx, |s, _| s.pane().editor.entity_id());
    let mut hist = History::default();
    hist.record(Spot::Folder(root.clone()));
    hist.record(Spot::Tab(id, None));
    hist.record(Spot::Tab(id, Some(notes.clone())));
    assert_eq!(hist.back, vec![Spot::Folder(root.clone())]);
    assert_eq!(hist.here, Some(Spot::Tab(id, Some(notes))));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn the_notes_page_lists_folders_notes_and_scratch_and_makes_a_note_there(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-notes-page");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    cx.dispatch_action(ShowNotes);
    frames(cx);
    assert!(cx.debug_bounds("folder-page").is_some());
    assert!(cx.debug_bounds("folder-dir-0").is_some(), "Projects");
    assert!(cx.debug_bounds("folder-note-0").is_some(), "Notes.md");
    // At the root, the scratch notes that are not filed yet have a card of their own.
    assert!(cx.debug_bounds("folder-scratch").is_some());
    // One Notes tab per pane: opening it again does not add a tab.
    let tabs = shell.read_with(cx, |s, _| s.panes.len());
    cx.dispatch_action(ShowNotes);
    frames(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), tabs);
    // Into Projects, then Inkuno: the same tab, and New note makes a note in Inkuno.
    for _ in 0..2 {
        let row = cx.debug_bounds("folder-dir-0").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        frames(cx);
    }
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane().folder.as_ref().map(|f| f.dir.clone())),
        Some(root.join("Projects/Inkuno"))
    );
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), tabs);
    let new = cx
        .debug_bounds("folder-new-note")
        .expect("New note is drawn");
    cx.simulate_click(new.center(), gpui::Modifiers::none());
    frames(cx);
    // A new empty note, in a tab of its own, saved in Inkuno once it is typed in.
    let (dir, path) = shell.read_with(cx, |s, _| (s.pane().new_dir.clone(), s.pane().path.clone()));
    assert_eq!(dir, Some(root.join("Projects/Inkuno")));
    assert_eq!(path, None);
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn focus_mode_hides_the_band_and_the_top_edge_slides_it_in(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-focus");
    // The pointer away from the top edge, where the test window puts it.
    cx.simulate_mouse_move(
        gpui::point(px(400.), px(300.)),
        None,
        gpui::Modifiers::none(),
    );
    frames(cx);
    assert!(
        cx.debug_bounds("band-focus").is_some(),
        "the focus button is in the band"
    );
    cx.simulate_keystrokes("secondary-.");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.focus_mode && !s.band_shown()),
        "no band"
    );
    let strip = cx
        .debug_bounds("band-strip-0")
        .expect("a strip at the top edge");
    cx.simulate_mouse_move(strip.center(), None, gpui::Modifiers::none());
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.band_peek),
        "the band slides in"
    );
    assert!(
        cx.debug_bounds("band-peek-0").is_some(),
        "the band is drawn over the note"
    );
    // The same key leaves; F9 still works too.
    cx.dispatch_action(ToggleFocus);
    frames(cx);
    assert!(!shell.read_with(cx, |s, _| s.focus_mode));
    cx.simulate_keystrokes("f9");
    frames(cx);
    assert!(shell.read_with(cx, |s, _| s.focus_mode));
    let _ = fs::remove_dir_all(root);
}

#[gpui::test]
fn search_lists_the_places_first_and_goes_there(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "nav-places");
    make_vault(&root);
    shell.update(cx, |s, cx| s.rescan(&root, cx));
    frames(cx);
    // Go to (Ctrl+L) opens Search, with the places under their heading, first.
    cx.dispatch_action(GoTo);
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.palette.is_some()),
        "Search opens"
    );
    let heading = cx
        .debug_bounds("palette-heading-0")
        .expect("the Go to heading");
    let first = cx.debug_bounds("palette-item-0").expect("Home");
    assert!(heading.bottom() <= first.top() + px(0.5));
    assert!(
        cx.debug_bounds("palette-heading-4").is_some(),
        "the notes have their heading after the 4 places"
    );
    cx.simulate_input("tas");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.pane().tasks.is_some()),
        "Tasks opens"
    );
    // The count under the filter: what it shows out of every open task (2 here).
    assert_eq!(shell.read_with(cx, |s, _| s.open_task_count()), 2);
    assert!(cx.debug_bounds("tasks-hint").is_some());
    // "Today" finds the daily note.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("today");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert_eq!(shown_path(&shell, cx), None, "it has no file yet");
    assert_eq!(
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()),
        daily::draft(today())
    );
    let _ = fs::remove_dir_all(root);
}
