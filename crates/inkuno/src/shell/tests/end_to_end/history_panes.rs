//! Shortcuts shown in menus, two panes.

use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    j.settle(cx);
    let shelf = root.join("Étagère");
    fs::create_dir_all(&shelf).unwrap();

    // Menus show, next to each action, the shortcut that does the same thing:
    // the one in force, and nothing for an action that has none.
    let keys = |cx: &mut gpui::VisualTestContext, what: nav::Do| cx.update(|_, cx| what.keys(cx));
    assert_eq!(keys(cx, nav::Do::Rename), "F2");
    assert_eq!(keys(cx, nav::Do::Duplicate), format!("{MOD}+D"));
    assert_eq!(keys(cx, nav::Do::Bold), format!("{MOD}+Alt+B"));
    assert_eq!(keys(cx, nav::Do::OpenLink), format!("{MOD}+click"));
    assert_eq!(keys(cx, nav::Do::Icon), "");
    shell.update(cx, |s, cx| s.key_set("nav::Rename", "f6".into(), &[], cx));
    assert_eq!(keys(cx, nav::Do::Rename), "F6");
    shell.update(cx, |s, cx| s.key_set("nav::Rename", String::new(), &[], cx));
    assert_eq!(keys(cx, nav::Do::Rename), "");
    shell.update(cx, |s, cx| s.key_reset(None, cx));
    assert_eq!(keys(cx, nav::Do::Rename), "F2");

    // Two panes side by side.
    let pane = |name: &str| root.join(format!("Pane {name}.md"));
    for name in ["A", "B", "D"] {
        fs::write(pane(name), format!("# Pane {name}\n\n")).unwrap();
    }
    fs::write(pane("C"), "# Pane C\n\n[[Pane A]]\n").unwrap();
    j.settle(cx);
    let open = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| {
            (
                s.active,
                s.panes
                    .iter()
                    .map(|pane| pane.path.clone())
                    .collect::<Vec<_>>(),
            )
        })
    };
    let both = |active: usize, left: &str, right: &str| {
        (active, vec![Some(pane(left)), Some(pane(right))])
    };
    let pane_text = |cx: &mut gpui::VisualTestContext, pane: usize| {
        shell.read_with(cx, |s, cx| s.panes[pane].editor.read(cx).text().to_string())
    };
    // Start this chapter with one empty tab, regardless of the tabs the earlier chapters left.
    shell.update_in(cx, |s, window, cx| s.close_all_files(window, cx));
    // Every tab closed leaves Home: the chapter goes on in an empty note.
    super::super::blank_note(shell, cx);
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&pane("A"), window, cx));
    assert_eq!(open(cx), (0, vec![Some(pane("A"))]));
    // From the keyboard: the second pane opens on the palette, to choose what goes there.
    cx.simulate_keystrokes("secondary-\\");
    assert_eq!(open(cx), (1, vec![Some(pane("A")), None]));
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    cx.simulate_input("pane b");
    cx.simulate_keystrokes("enter");
    assert_eq!(open(cx), both(1, "A", "B"));
    // Each pane is written and saved; Ctrl+1 and Ctrl+2 switch from one to the other.
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("droite");
    cx.simulate_keystrokes("secondary-1 secondary-end");
    assert_eq!(open(cx).0, 0);
    cx.simulate_input("gauche");
    assert_eq!(
        (pane_text(cx, 0), pane_text(cx, 1)),
        (
            "# Pane A\n\ngauche".to_string(),
            "# Pane B\n\ndroite".to_string()
        )
    );
    j.settle(cx);
    assert_eq!(fs::read_to_string(pane("A")).unwrap(), "# Pane A\n\ngauche");
    assert_eq!(fs::read_to_string(pane("B")).unwrap(), "# Pane B\n\ndroite");
    // A note already shown does not open twice: input goes to its pane.
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&pane("B"), window, cx));
    assert_eq!(open(cx), both(1, "A", "B"));
    cx.simulate_input("!");
    assert_eq!(pane_text(cx, 1), "# Pane B\n\ndroite!");
    // From here, what each pane shows: the pane with input, then the note shown on each side.
    let shown = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| {
            (
                s.group(),
                s.groups
                    .iter()
                    .map(|g| s.panes[g.shown].path.clone())
                    .collect::<Vec<_>>(),
            )
        })
    };
    let sides = |active: usize, names: &[&str]| {
        (
            active,
            names.iter().map(|n| Some(pane(n))).collect::<Vec<_>>(),
        )
    };
    // Ctrl+Enter in the palette: the chosen note opens in the other pane, in a tab of its own.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("pane c");
    cx.simulate_keystrokes("secondary-enter");
    assert_eq!(shown(cx), sides(0, &["C", "B"]));
    assert_eq!(shell.read_with(cx, |s, _| s.groups[0].tabs.len()), 2);
    // Ctrl+Shift+click on a link: the linked note opens beside.
    fs::write(pane("E"), "# Pane E\n\n").unwrap();
    fs::write(pane("C"), "# Pane C\n\n[[Pane E]]\n").unwrap();
    j.settle(cx);
    let link = shell.read_with(cx, |s, cx| {
        s.pane()
            .editor
            .read(cx)
            .point_of("# Pane C\n\n[[Pa".len())
            .unwrap()
    });
    let secondary = shell.read_with(cx, |_, cx| gpui::Modifiers::secondary_key(cx));
    cx.simulate_click(
        link,
        gpui::Modifiers {
            shift: true,
            ..secondary
        },
    );
    assert_eq!(shown(cx), sides(1, &["C", "E"]));
    // « Ouvrir à côté » in the tree menu.
    shell.update_in(cx, |s, window, cx| {
        s.menu_do(nav::Do::OpenAside, Some(pane("D")), window, cx)
    });
    assert_eq!(shown(cx), sides(0, &["D", "E"]));
    // Moving a note open in a tab out of sight: its tab follows.
    shell.update(cx, |s, cx| s.move_into(&pane("A"), &shelf, cx));
    assert!(shell.read_with(
        cx,
        |s, _| s.pane_showing(&shelf.join("Pane A.md")).is_some()
            && s.pane_showing(&pane("A")).is_none()
    ));
    // Dragging a note from the tree onto a pane opens it there; the targeted half is tinted.
    shell.update(cx, |s, cx| {
        s.nav.show_alone(nav::Mode::Tree);
        s.nav.panel = nav::Panel::Split;
        cx.notify();
    });
    cx.run_until_parked();
    let row = cx.debug_bounds("nav-row-Pane B").unwrap().center();
    let right = cx.debug_bounds("pane-1").unwrap().center();
    cx.simulate_mouse_down(row, MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(
        row + gpui::point(px(12.), px(4.)),
        Some(MouseButton::Left),
        gpui::Modifiers::none(),
    );
    cx.simulate_mouse_move(right, Some(MouseButton::Left), gpui::Modifiers::none());
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane_aim),
        Some((1, Zone::Center))
    );
    cx.simulate_mouse_up(right, MouseButton::Left, gpui::Modifiers::none());
    assert_eq!(shown(cx), sides(1, &["D", "B"]));
    assert_eq!(shell.read_with(cx, |s, _| s.pane_aim), None);
    // Ctrl+W closes the tab that has input, saved first; the pane goes with its last tab.
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("?");
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(shown(cx), sides(1, &["D", "E"]));
    assert_eq!(
        fs::read_to_string(pane("B")).unwrap(),
        "# Pane B\n\ndroite!?"
    );
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(shown(cx), sides(0, &["D"]));
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("seul");
    assert_eq!(text(cx), "# Pane D\n\nseul");
    // Down to one tab, the last one does not close.
    shell.update_in(cx, |s, window, cx| {
        while s.panes.len() > 1 {
            let other = s.groups[0]
                .tabs
                .iter()
                .copied()
                .find(|&t| t != s.active)
                .unwrap();
            s.close_tab(other, window, cx);
        }
    });
    // The last tab closes to Home; Home alone does not close, and Ctrl+Shift+T brings the note back.
    cx.simulate_keystrokes("secondary-w");
    assert!(shell.read_with(cx, |s, _| s.panes.len() == 1 && s.pane().home.is_some()));
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(
        shell.read_with(cx, |s, _| s.panes.len()),
        1,
        "Home alone does not close"
    );
    cx.simulate_keystrokes("secondary-shift-t");
    super::super::leave_home(shell, cx);
    assert_eq!(shown(cx), sides(0, &["D"]));
    // Dropped near the right edge of a pane, a note opens in a new pane split off there.
    let whole = cx.debug_bounds("pane-0").unwrap();
    let half = gpui::point(whole.right() - px(40.), whole.center().y);
    cx.simulate_mouse_down(row, MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(
        row + gpui::point(px(12.), px(4.)),
        Some(MouseButton::Left),
        gpui::Modifiers::none(),
    );
    cx.simulate_mouse_move(half, Some(MouseButton::Left), gpui::Modifiers::none());
    assert_eq!(
        shell.read_with(cx, |s, _| s.pane_aim),
        Some((0, Zone::Edge(Side::Right)))
    );
    cx.simulate_mouse_up(half, MouseButton::Left, gpui::Modifiers::none());
    assert_eq!(shown(cx), sides(1, &["D", "B"]));
    // The layout is remembered: the width, and what each pane shows.
    assert_eq!(
        saved_panes(),
        format!(
            "v3 row(0.5 0, 0.5 1)\n*{}\n*{}\n",
            pane("D").display(),
            pane("B").display()
        )
    );
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(saved_panes(), format!("v3 0\n*{}\n", pane("D").display()));
}
