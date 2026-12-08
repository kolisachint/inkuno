//! Quick copy, the help panel, editable shortcuts, themes, fonts and text size.

use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    // The note's editor, whatever tab shows it: the Settings tab takes the front while it is open.
    let editor = shell.read_with(cx, |s, _| s.pane().editor.clone());
    let note = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |_, cx| editor.read(cx).text().to_string())
    };
    let section =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.settings_section());
    let to_note = |cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| {
            if let Some(tab) = s.panes.iter().position(|pane| pane.settings.is_some()) {
                s.close_tab(tab, window, cx);
            }
        });
        cx.run_until_parked();
    };
    // Quick copy of the whole note.
    cx.simulate_keystrokes("secondary-shift-c");
    let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(clipboard.as_deref(), Some("# Idées\n\n"));

    // F1 opens the Settings tab on its shortcuts page.
    cx.simulate_keystrokes("f1");
    assert_eq!(section(cx), Some(Section::Shortcuts));
    // Typing goes to the search field, which filters the lines: keys or effect, ignoring
    // accents.
    let rows = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.help_rows(cx)
                .into_iter()
                .flat_map(|(_, rows)| rows)
                .collect::<Vec<_>>()
        })
    };
    let all = rows(cx).len();
    cx.simulate_input("comment");
    let found = rows(cx);
    assert!(!found.is_empty() && found.len() < all, "{found:?}");
    assert!(
        found
            .iter()
            .all(|row| crate::lang::fold(row.effect).contains("comment")),
        "{found:?}"
    );
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("shift+f");
    assert!(rows(cx).iter().any(|row| row.keys.contains("Shift+F3")));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("zzz");
    assert!(rows(cx).is_empty());
    assert_eq!(note(cx), "# Idées\n\n", "nothing is typed in the note");
    // Escape clears the field; the page stays. What is typed on it never reaches the note.
    cx.simulate_keystrokes("escape");
    assert_eq!(rows(cx).len(), all);
    assert_eq!(section(cx), Some(Section::Shortcuts));
    cx.simulate_input("ok");
    assert_eq!(
        note(cx),
        "# Idées\n\n",
        "the note gets nothing typed on the page"
    );
    cx.simulate_keystrokes("escape");
    to_note(cx);
    cx.simulate_input("ok");
    assert_eq!(text(cx), "# Idées\n\nok");

    // Editable shortcuts: Enter on a help line waits for keys, the
    // following ones become the shortcut, right away and in the `keys` file.
    let (mode, panel) = shell.read_with(cx, |s, _| (s.nav.mode, s.nav.panel));
    let keys_of = |cx: &mut gpui::VisualTestContext, action: &str| {
        let row = rows(cx)
            .into_iter()
            .find(|row| row.action == Some(action))
            .unwrap();
        (row.keys, row.changed)
    };
    let editing = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| {
            s.help
                .edit
                .as_ref()
                .map(|edit| (edit.action, edit.issue.clone()))
        })
    };
    let before = format!("{MOD}+R");
    cx.simulate_keystrokes("f1");
    cx.simulate_input("find and replace in the note");
    assert_eq!(keys_of(cx, "editor::FindReplace"), (before.clone(), false));
    cx.simulate_keystrokes("down enter");
    assert_eq!(editing(cx), Some(("editor::FindReplace", None)));
    // Refused, with the reason: a single key that types, a key reserved for text.
    cx.simulate_keystrokes("a");
    assert!(matches!(editing(cx), Some((_, Some(KeyIssue::Refused(_))))));
    assert_eq!(
        shell.read_with(cx, |s, cx| s
            .help
            .find
            .as_ref()
            .unwrap()
            .read(cx)
            .line
            .text
            .clone()),
        "find and replace in the note",
        "the key is not typed"
    );
    cx.simulate_keystrokes("enter");
    assert!(matches!(editing(cx), Some((_, Some(KeyIssue::Refused(_))))));
    cx.simulate_keystrokes("secondary-shift-y");
    assert_eq!(editing(cx), None);
    assert_eq!(
        keys_of(cx, "editor::FindReplace"),
        (format!("{MOD}+Shift+Y"), true)
    );
    assert_eq!(
        crate::ui::keys::user_lines(),
        "editor::FindReplace=secondary-shift-y\n"
    );
    cx.simulate_keystrokes("escape escape");
    assert_eq!(section(cx), Some(Section::Shortcuts));
    to_note(cx);
    // Without restarting: the old keys do nothing anymore, the new ones act.
    let finding = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.pane()
                .editor
                .read(cx)
                .finding(cx)
                .map(|(query, at, n)| (query.to_string(), at, n))
        })
    };
    cx.simulate_keystrokes("secondary-r");
    assert_eq!(finding(cx), None);
    cx.simulate_keystrokes("secondary-shift-y");
    assert!(finding(cx).is_some());
    cx.simulate_keystrokes("escape");
    assert_eq!(finding(cx), None);
    // Keys already taken: the line says by what, and nothing is taken without replacing.
    cx.simulate_keystrokes("f1");
    cx.simulate_input("find and replace in the note");
    cx.simulate_keystrokes("down enter secondary-p");
    assert_eq!(
        editing(cx),
        Some((
            "editor::FindReplace",
            Some(KeyIssue::Taken(vec!["app::OpenPalette"]))
        ))
    );
    assert!(shell.read_with(cx, |s, _| s.palette.is_none()));
    assert_eq!(
        keys_of(cx, "editor::FindReplace").0,
        format!("{MOD}+Shift+Y")
    );
    // Enter replaces: the other action loses its shortcut, and the list shows it.
    cx.simulate_keystrokes("enter");
    assert_eq!(editing(cx), None);
    assert_eq!(
        keys_of(cx, "editor::FindReplace"),
        (format!("{MOD}+P"), true)
    );
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("filter by #tag");
    assert_eq!(keys_of(cx, "app::OpenPalette"), (String::new(), true));
    cx.simulate_keystrokes("escape escape secondary-e secondary-p");
    assert_eq!(
        shell.read_with(cx, |s, _| (s.nav.mode, s.palette.is_none())),
        (nav::Mode::Tree, true)
    );
    // secondary-p now opens the find bar instead of the palette: close it, and the Settings tab with it.
    cx.simulate_keystrokes("escape");
    to_note(cx);
    assert_eq!(finding(cx), None);
    // Backspace: no shortcut. Escape during capture cancels only it.
    cx.simulate_keystrokes("f1");
    cx.simulate_input("find and replace in the note");
    cx.simulate_keystrokes("down enter backspace");
    assert_eq!(keys_of(cx, "editor::FindReplace"), (String::new(), true));
    cx.simulate_keystrokes("enter escape");
    assert_eq!((editing(cx), section(cx)), (None, Some(Section::Shortcuts)));
    assert_eq!(rows(cx).len(), 1, "the search did not move");
    // A click on the keys waits too; "default" restores the original ones.
    let at = cx.debug_bounds("key-editor::FindReplace").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(editing(cx), Some(("editor::FindReplace", None)));
    cx.simulate_keystrokes("escape");
    let at = cx
        .debug_bounds("key-reset-editor::FindReplace")
        .unwrap()
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(keys_of(cx, "editor::FindReplace"), (before, false));
    assert_eq!(crate::ui::keys::user_lines(), "app::OpenPalette=\n");
    // "Reset all": nothing changed anymore.
    let at = cx.debug_bounds("keys-reset").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert!(shell.read_with(cx, |s, _| s.changes.is_empty()));
    assert_eq!(crate::ui::keys::user_lines(), "");
    to_note(cx);
    cx.simulate_keystrokes("escape escape secondary-p");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    cx.simulate_keystrokes("escape");
    shell.update(cx, |s, cx| {
        s.nav.show_alone(mode);
        s.nav.panel = panel;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(text(cx), "# Idées\n\nok");

    // Theme: the theme list (rail icon, palette), the one being browsed applies as a
    // preview; Escape goes back to the previous one, Enter keeps the choice and remembers it.
    let look = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| (s.prefs.theme.clone(), s.theme.bg))
    };
    let system = look(cx);
    cx.dispatch_action(ChooseTheme);
    cx.simulate_input("drac");
    assert_eq!(
        look(cx),
        ("Dracula".to_string(), Hsla::from(gpui::rgb(0x282a36)))
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(look(cx), system);
    cx.dispatch_action(ChooseTheme);
    cx.simulate_input("inkuno light");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        look(cx),
        ("Inkuno Light".to_string(), Hsla::from(gpui::rgb(0xf5f5f2)))
    );
    // Code font, from the palette; text size from the keyboard.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("code font");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("systemui");
    cx.simulate_keystrokes("enter");
    assert_eq!(mono(), ".SystemUIFont");
    cx.simulate_keystrokes("secondary-= secondary-= secondary--");
    assert_eq!(shell.read_with(cx, |s, _| s.theme.size), 16.);
    assert_eq!(
        vault::load_settings(),
        "prefs=2\ntheme=Inkuno Light\nfont=\nmono=.SystemUIFont\nsize=16\n"
    );
    // Math font, from the palette. STIX Two Math is the default, so choosing it is stored as no
    // `math=` line; the bundled face is the only one guaranteed on every runner.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("math font");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("stix");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        crate::ui::figure::math_font(),
        "",
        "STIX Two Math is the default, stored as an empty choice"
    );
    assert_eq!(
        vault::load_settings(),
        "prefs=2\ntheme=Inkuno Light\nfont=\nmono=.SystemUIFont\nsize=16\n"
    );
    cx.simulate_keystrokes("secondary-0");
    assert_eq!(shell.read_with(cx, |s, _| s.theme.size), 15.);
    cx.simulate_input("!");
    assert_eq!(text(cx), "# Idées\n\nok!");
}
