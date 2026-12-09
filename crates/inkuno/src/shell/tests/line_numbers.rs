//! The file line numbers of the editor's gutter (`app-ui.md` §23.7): the note's own lines, a wrapped line
//! numbered once, code blocks without their own numbers while these show, and a setting that hides them.

use super::*;
use crate::shell::settings_tab::Section;

#[gpui::test]
fn the_gutter_numbers_the_file_lines_and_a_setting_hides_them(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "line-numbers");
    // Line 6 is long enough to wrap onto several visual rows: it is numbered once.
    let long = "A paragraph long enough to wrap onto several visual rows at this width, so that its one \
                source line is numbered once and not once for each row it takes on the screen.";
    let text =
        format!("---\ntitle: Front\n---\n# Title\n\n{long}\n\n```rust\nfn main() {{}}\n```\n");
    fs::write(root.join("Note.md"), &text).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(&root, cx);
        s.open_note(&root.join("Note.md"), cx);
    });
    cx.run_until_parked();
    let numbers = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.panes[0].editor.read(cx).file_line_numbers())
    };
    // On by default: the lines that are drawn carry the file's numbers, the front matter included (it is shown).
    // The blank lines (5, 7 and the empty last line 11) are collapsed to a 9 px gap and carry none.
    assert_eq!(numbers(cx), [1, 2, 3, 4, 6, 8, 9, 10]);
    // While the numbers show, the code block draws none of its own.
    assert!(!shell.read_with(cx, |s, _| s.theme.numbered));

    // Switched off in the Editor page: no numbers, the code block's come back, and the file keeps it.
    cx.simulate_keystrokes("secondary-,");
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| {
        s.set_section(Section::Editor, window, cx)
    });
    cx.run_until_parked();
    let at = cx
        .debug_bounds("line_numbers")
        .expect("the Line numbers switch")
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        shell.read_with(cx, |s, _| s.prefs.line_numbers.clone()),
        "off"
    );
    assert!(vault::load_settings().contains("line_numbers=off\n"));
    assert!(numbers(cx).is_empty());
    assert!(shell.read_with(cx, |s, _| s.theme.numbered));
}

#[gpui::test]
fn a_folded_block_numbers_its_first_line_only(cx: &mut TestAppContext) {
    // A formula and a diagram off the caret are drawn alone: their source lines are zero-height rows at one y. Only
    // the first line of each carries the number, at the top of the figure, and no two numbers share a y.
    let (root, shell, cx, _config) = start(cx, "line-numbers-folded");
    let text = "# Title\n\nA paragraph.\n\n$$\nx^2 + y^2 = z^2\n$$\n\n```mermaid\nflowchart LR\n  a --> b\n```\n\nEnd.\n";
    fs::write(root.join("Note.md"), text).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(&root, cx);
        s.open_note(&root.join("Note.md"), cx);
    });
    cx.run_until_parked();
    let places = shell.read_with(cx, |s, cx| s.panes[0].editor.read(cx).file_line_places());
    let numbers: Vec<usize> = places.iter().map(|(n, _)| *n).collect();
    // The formula's first line (5) and the diagram's (9) are numbered; their other lines (6, 7, 10, 11, 12) are not.
    for hidden in [6, 7, 10, 11, 12] {
        assert!(
            !numbers.contains(&hidden),
            "line {hidden} is numbered: {numbers:?}"
        );
    }
    for shown in [1, 3, 5, 9, 14] {
        assert_eq!(
            numbers.iter().filter(|n| **n == shown).count(),
            1,
            "{numbers:?}"
        );
    }
    // Two numbers drawn at one y would sit on top of each other.
    for (i, (n, y)) in places.iter().enumerate() {
        for (m, z) in &places[i + 1..] {
            assert!(y != z, "lines {n} and {m} are drawn at the same y {y}");
        }
    }
}

#[gpui::test]
fn a_setext_underline_has_no_number_off_the_caret(cx: &mut TestAppContext) {
    // The underline of a setext heading is hidden markup off the caret: its row is one line high and draws nothing,
    // so it carries no number and no two numbers share a y. On the caret it shows its source and takes its number.
    let (root, shell, cx, _config) = start(cx, "line-numbers-setext");
    let text = "# Plan\n\nSetext level one\n================\n\nBody.\n";
    fs::write(root.join("Note.md"), text).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(&root, cx);
        s.open_note(&root.join("Note.md"), cx);
    });
    cx.run_until_parked();
    let places = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.panes[0].editor.read(cx).file_line_places())
    };
    // The text line is line 3, its underline line 4: off the caret only 3 is numbered.
    let numbers: Vec<usize> = places(cx).iter().map(|(n, _)| *n).collect();
    assert!(numbers.contains(&3), "{numbers:?}");
    assert!(
        !numbers.contains(&4),
        "the underline is numbered: {numbers:?}"
    );
    let shown = places(cx);
    for (i, (n, y)) in shown.iter().enumerate() {
        for (m, z) in &shown[i + 1..] {
            assert!(y != z, "lines {n} and {m} are drawn at the same y {y}");
        }
    }
    // The caret on the underline: it shows its source, and its number comes back.
    let at = text.find("====").unwrap();
    shell.update(cx, |s, cx| {
        s.panes[0]
            .editor
            .update(cx, |e, cx| e.load(text.to_string(), at, cx))
    });
    cx.run_until_parked();
    let numbers: Vec<usize> = places(cx).iter().map(|(n, _)| *n).collect();
    assert!(numbers.contains(&4), "{numbers:?}");
}
