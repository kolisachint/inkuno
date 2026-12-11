//! Headings, then code blocks, callouts and quotes: where each one starts and ends, the room inside its fill, and the
//! caret and the clicks on its first and last lines.

use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let lines = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).block_lines())
    };
    let of = |lines: &[(usize, bool, bool, f32, f32)], at: usize| {
        *lines.iter().find(|l| l.0 == at).unwrap()
    };
    // Block alone, one line, two, a callout followed straight by a code block, two callouts in a row, a plain quote
    // (a bar, no room), a ``` with no closing one (a block of one line).
    let note = "```rust\nlet a = 1;\n```\n\n> [!NOTE]\n> une\n> deux\n```\nx\n```\n> [!TIP]\n> seule\n> [!WARNING]\n> autre\n\n> simple\n\n```\ndeux\n```\n\n```\n";
    j.load(cx, note, 0);
    let l = lines(cx);
    let at = |s: &str| note.find(s).unwrap();
    let room = l[0].3;
    assert!(room > 0., "{l:?}");
    // Each quote or callout line that is not the note's first one has a gap above it, as the body blocks do; a
    // callout's first line adds its room to that gap. Both scale with the text, as in the layout.
    let size = shell.read_with(cx, |s, _| s.theme.size);
    let gap = 9. * (size / crate::logic::prefs::Prefs::SIZE);
    // The room inside a fill: a code block has v2's 4 px above and 10 px below (`.src`); a callout has 10 px on both
    // sides (DECISIONS D01, layout.rs). Both scale with the text.
    let under = 10. * (size / crate::logic::prefs::Prefs::SIZE);
    let callout = 10. * (size / crate::logic::prefs::Prefs::SIZE);
    // Code: the room above the opening line and under the closing one only.
    assert_eq!(of(&l, 0), (0, true, false, room, 0.));
    assert_eq!(of(&l, at("let")), (at("let"), false, false, 0., 0.));
    assert_eq!(
        of(&l, at("```\n\n> [!NOTE]")),
        (at("```\n\n> [!NOTE]"), false, true, 0., under)
    );
    // Callout: from its `[!TYPE]` line to the line before the next block. After a blank line the gap is that line's
    // 9 px, so the callout adds only its own room.
    assert_eq!(
        of(&l, at("> [!NOTE]")),
        (at("> [!NOTE]"), true, false, callout, 0.)
    );
    // The body lines of a callout follow its label, and each other, with no gap (v2 `.al` and body lines).
    assert_eq!(of(&l, at("> une")), (at("> une"), false, false, 0., 0.));
    assert_eq!(
        of(&l, at("> deux")),
        (at("> deux"), false, true, 0., callout)
    );
    assert!(of(&l, at("```\nx")).1);
    // Two callouts in a row are two shapes; a callout of a single line has both ends.
    assert_eq!(
        of(&l, at("> seule")),
        (at("> seule"), false, true, 0., callout)
    );
    assert_eq!(
        of(&l, at("> [!WARNING]")),
        (at("> [!WARNING]"), true, false, callout + gap, 0.)
    );
    // A plain quote has the ends of its bar but no room. It follows a blank line, which gives its gap (the 9 px).
    assert_eq!(of(&l, at("> simple")), (at("> simple"), true, true, 0., 0.));
    // A ``` that closes nothing: one line.
    let orphan = note.rfind("```").unwrap();
    assert_eq!(of(&l, orphan), (orphan, true, true, room, under));
    // A block at the very top and a block at the very bottom of the note, and a single line block.
    for note in [
        "```\nx\n```",
        "```\n```\n",
        "> [!NOTE]",
        "> [!NOTE]\n> a",
        "> a\n> b\n> c",
    ] {
        j.load(cx, note, 0);
        let l = lines(cx);
        assert!(
            l.first().unwrap().1 && l.last().unwrap().2,
            "{note:?}: {l:?}"
        );
        assert_eq!(l.iter().filter(|l| l.1).count(), 1, "{note:?}: {l:?}");
        assert_eq!(l.iter().filter(|l| l.2).count(), 1, "{note:?}: {l:?}");
    }
    // The room moves the text down, not the clicks: the caret and a click land on the same byte on the first and last
    // lines of a fence and of a callout, whether the cursor is inside the block or not.
    // Only the cursor's line shows its markers (Typora-style): anywhere else the markers take no
    // room, so a click on one lands on the title's first letter instead of the marker byte.
    // The cursor is at 0, on `# un`: that line alone shows its markers from the start.
    let note = "avant\n\n```rust\nfin\n```\n\n> [!NOTE]\n> fin\n\napres\n";
    for inside in [false, true] {
        j.load(cx, note, if inside { note.find("fin").unwrap() } else { 0 });
        shell.update_in(cx, |s, window, cx| {
            window.focus(&s.pane().editor.focus_handle(cx), cx)
        });
        cx.run_until_parked();
        for target in [
            note.find("rust").unwrap(),
            note.find("```\n\n> ").unwrap(),
            note.find("NOTE").unwrap(),
            note.rfind("fin").unwrap(),
        ] {
            let p = shell.read_with(cx, |s, cx| {
                s.pane().editor.read(cx).point_of(target).unwrap()
            });
            cx.simulate_click(p + point(px(1.), px(0.)), gpui::Modifiers::none());
            let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
            // A hidden block prefix takes no room: a click on the line's first visible byte
            // lands on the line start (the keys can still put the caret under the prefix).
            // Here the `> ` of `> fin` is hidden in both passes: neither cursor is on its line.
            // The callout's `[!NOTE]` marker is hidden too, and its kind's name is drawn in its place,
            // so a click on the title lands at the end of that line.
            let expected = if target == note.rfind("fin").unwrap() {
                target - "> ".len()
            } else if target == note.find("NOTE").unwrap() {
                note.find("\n> fin").unwrap()
            } else {
                target
            };
            assert_eq!(caret, expected, "inside {inside}, click on byte {target}");
        }
    }
}

/// Nested quotes hide every `> ` marker off the live line: clicks on the hidden markers land on
/// the line, as with a plain quote (one bar per level is drawn beside it).
pub(super) fn quotes(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    // The caret sits on the first line: both quote lines below show their rendered form.
    let note = "titre\n\n> > profond\n\napres\n";
    j.load(cx, note, 0);
    shell.update_in(cx, |s, window, cx| {
        window.focus(&s.pane().editor.focus_handle(cx), cx)
    });
    cx.run_until_parked();
    // A click on a hidden marker lands on the line start: the markers take no room.
    let line = |s: &str| note.find(s).unwrap();
    let (target, expected) = (line("> >") + 2, line("> > profond"));
    {
        let p = shell.read_with(cx, |s, cx| {
            s.pane().editor.read(cx).point_of(target).unwrap()
        });
        cx.simulate_click(p + point(px(1.), px(0.)), gpui::Modifiers::none());
        let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
        assert_eq!(caret, expected, "click on byte {target}");
    }
    // A list in a quote draws as a list: its `- ` and `1. ` markers hide off the live line
    // with the quote's prefix.
    let list = "titre\n\n> - item\n\n> 1. deux\n\napres\n";
    j.load(cx, list, 0);
    shell.update_in(cx, |s, window, cx| {
        window.focus(&s.pane().editor.focus_handle(cx), cx)
    });
    cx.run_until_parked();
    let at = |s: &str| list.find(s).unwrap();
    for (target, expected) in [
        (at("> -") + 2, at("> - item")),
        (at("> 1.") + 2, at("> 1. deux")),
    ] {
        let p = shell.read_with(cx, |s, cx| {
            s.pane().editor.read(cx).point_of(target).unwrap()
        });
        cx.simulate_click(p + point(px(1.), px(0.)), gpui::Modifiers::none());
        let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
        assert_eq!(caret, expected, "click on byte {target}");
    }
}

/// The six heading levels: a scale, room above (none on the first line), `#` markers that are no title when there
/// are seven or no space, and a caret and clicks that agree on the marker and on the title.
pub(super) fn headings(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let note = "# un\n\n## deux\n### trois\n#### quatre\n##### cinq\n###### six\n####### sept\n#tag\n## \n# Éa\n";
    j.load(cx, note, 0);
    let rows = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).heading_rows());
    let at = |s: &str| note.find(s).unwrap();
    // `#######` and `#tag` are no title; an empty `## ` and a one letter title are.
    let found: Vec<(usize, u8)> = rows.iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(
        found,
        [
            (0, 1),
            (at("## deux"), 2),
            (at("### trois"), 3),
            (at("#### quatre"), 4),
            (at("##### cinq"), 5),
            (at("###### six"), 6),
            (at("## \n"), 2),
            (at("# Éa"), 1)
        ]
    );
    let lh = |n: u8| rows.iter().find(|r| r.1 == n).unwrap().3;
    // Line heights fall with the level down to H4. H5 and H6 are the body's size and leading (the prototype's
    // inherited line), so they are taller than H4. Room above: none on the first line, then the prototype's
    // 6 px for H1, 22 px for H2, 16 px for H3 and H4, and 22 px for H5 and H6 (`theme::type_scale`).
    assert!(
        lh(1) > lh(2) && lh(2) > lh(3) && lh(3) > lh(4) && lh(5) == lh(6) && lh(5) > lh(4),
        "{rows:?}"
    );
    let pad = |n: u8| rows.iter().rfind(|r| r.1 == n).unwrap().2;
    assert_eq!(rows[0].2, 0.);
    assert!(
        pad(1) > 0.
            && pad(2) > pad(1)
            && pad(2) > pad(3)
            && pad(3) == pad(4)
            && pad(5) == pad(6)
            && pad(6) > pad(3),
        "{rows:?}"
    );
    // Caret and click land on the same byte: on the marker and on the first letter of each title.
    shell.update_in(cx, |s, window, cx| {
        window.focus(&s.pane().editor.focus_handle(cx), cx)
    });
    cx.run_until_parked();
    for target in [
        "# un",
        "un",
        "## deux",
        "deux",
        "### trois",
        "trois",
        "#### quatre",
        "quatre",
        "##### cinq",
        "cinq",
        "###### six",
        "six",
        "Éa",
    ] {
        let start = if target.starts_with('#') {
            at(target)
        } else {
            note[..].rfind(target).unwrap()
        };
        let p = shell.read_with(cx, |s, cx| {
            s.pane().editor.read(cx).point_of(start).unwrap()
        });
        cx.simulate_click(p + point(px(1.), px(1.)), gpui::Modifiers::none());
        let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
        let hashes = target.bytes().take_while(|&b| b == b'#').count();
        // Markers shown (the cursor's line): the marker byte. Hidden: the title's first letter.
        let expected = match hashes == 0 || start == 0 {
            true => start,
            false => start + hashes + 1,
        };
        assert_eq!(caret, expected, "click on {target:?}");
    }
}

/// Tags are pills painted behind the text: a note with tags lays out exactly as the same note with the tags turned
/// into plain words, so the caret, the selection and the clicks stay where they were. A tag cut by a wrap (a long one,
/// one at the end of a wrapped line), one in a table cell, one in a callout and in a list are measured too.
pub(super) fn tags(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let long = format!("#{}", "mot".repeat(60));
    let note = format!(
        "Un #tag et #deux/trois, {long} puis la suite {} #fin\n\n- liste #item\n\n> [!TIP]\n> conseil #astuce\n\n| a | b #c |\n|---|---|\n| #d | e |\n\n`#code` et ##x\n",
        "assez longue pour passer à la ligne ".repeat(4)
    );
    // The same text, every tag's `#` replaced by a letter of the same width: no tag, so no pill.
    let plain = note
        .replace(" #", " x")
        .replace("| #", "| x")
        .replace("\n\n#", "\n\nx");
    assert_eq!(plain.len(), note.len());
    let geometry = |cx: &mut gpui::VisualTestContext, text: &str| {
        j.load(cx, text, 0);
        shell.update_in(cx, |s, window, cx| {
            window.focus(&s.pane().editor.focus_handle(cx), cx)
        });
        cx.run_until_parked();
        shell.read_with(cx, |s, cx| {
            let editor = s.pane().editor.read(cx);
            (0..=text.len())
                .filter(|i| text.is_char_boundary(*i))
                .map(|i| editor.point_of(i))
                .collect::<Vec<_>>()
        })
    };
    let (with, without) = (geometry(cx, &note), geometry(cx, &plain));
    // Rows are as tall and the text is where it was, down to the byte (no layout change, so none to redo either).
    let pairs = with.iter().zip(&without).filter(|(a, b)| a != b).count();
    assert_eq!(pairs, 0, "{pairs} byte positions moved because of tags");
    // The long tag wraps (its two halves are on two lines), and a click on it still lands on the byte.
    let at = note.find(&long).unwrap();
    let (first, last) = (with[at].unwrap(), with[at + long.len() - 1].unwrap());
    assert!(
        last.y > first.y,
        "the long tag is not wrapped: {first:?} {last:?}"
    );
    j.load(cx, &note, 0);
    shell.update_in(cx, |s, window, cx| {
        window.focus(&s.pane().editor.focus_handle(cx), cx)
    });
    cx.run_until_parked();
    for target in [
        note.find("#tag").unwrap(),
        note.find("#fin").unwrap() + 2,
        at + 90,
        note.find("#item").unwrap() + 1,
        note.find("#astuce").unwrap(),
    ] {
        let p = shell.read_with(cx, |s, cx| {
            s.pane().editor.read(cx).point_of(target).unwrap()
        });
        cx.simulate_click(p + point(px(1.), px(0.)), gpui::Modifiers::none());
        let caret = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position());
        assert_eq!(caret, target, "click on byte {target}");
    }
}

/// The language picker of a folded code block: its chip opens it, typing filters, Down and Enter choose, and one
/// undo takes the choice back. The caret stays where it was; Escape closes the picker without a change.
pub(super) fn language_picker(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    // Chips are a Quiet thing: the journey's own theme is set back at the end.
    let theme = shell.read_with(cx, |s, _| s.prefs.theme.clone());
    shell.update_in(cx, |s, window, cx| {
        s.prefs.theme = "Light".into();
        s.restyle(window, cx);
    });
    cx.run_until_parked();
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let position = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).position())
    };
    let filter = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).language_filter())
    };
    let note = "Intro\n\n```rust {.numberLines}\nlet a = 1;\n```\n\nEnd\n";
    let caret = note.find("End").unwrap() + 1;
    j.load(cx, note, caret);
    let fence = note.find("```").unwrap();
    let chip = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).chip_center(fence))
    };
    let spot = chip(cx).expect("a folded code block has its chip");
    cx.simulate_click(spot, gpui::Modifiers::none());
    assert_eq!(filter(cx), Some(String::new()));
    assert_eq!(position(cx), caret, "the chip does not move the caret");
    // Typed text filters the list, not the note; Escape closes it and changes nothing.
    cx.simulate_input("py");
    assert_eq!(filter(cx), Some("py".into()));
    assert_eq!(text(cx), note);
    cx.simulate_keystrokes("escape");
    assert_eq!(filter(cx), None);
    assert_eq!(text(cx), note);
    // Down twice from the top of the list is python (text, rust, python); Enter writes it, attributes kept.
    cx.simulate_click(spot, gpui::Modifiers::none());
    cx.simulate_keystrokes("down down enter");
    assert_eq!(text(cx), note.replace("```rust {", "```python {"));
    // The caret keeps its place in the text: the two bytes of `python` over `rust` come before it.
    assert_eq!(position(cx), caret + 2, "the caret stays with its text");
    assert_eq!(filter(cx), None);
    // The choice is one undo step.
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    // A click on a row chooses it; typing narrows the list first.
    cx.simulate_click(spot, gpui::Modifiers::none());
    cx.simulate_input("pyth");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), note.replace("```rust {", "```python {"));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), note);
    // A click outside the picker closes it.
    cx.simulate_click(spot, gpui::Modifiers::none());
    assert!(filter(cx).is_some());
    let outside = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(0).unwrap());
    cx.simulate_click(outside, gpui::Modifiers::none());
    assert_eq!(filter(cx), None);
    assert_eq!(text(cx), note);
    shell.update_in(cx, |s, window, cx| {
        s.prefs.theme = theme;
        s.restyle(window, cx);
    });
    cx.run_until_parked();
}

/// Setext headings: a line over `===` or `---` is a heading of level 1 or 2, its underline is markup, and a
/// `---` after a blank line stays a rule. An underline typed under a line already on screen restyles that line.
pub(super) fn setext(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let note = "Setext level one\n================\n\nSetext level two\n----------------\n\n---\n";
    j.load(cx, note, 0);
    let rows = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).heading_rows());
    let found: Vec<(usize, u8)> = rows.iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(
        found,
        [(0, 1), (note.find("Setext level two").unwrap(), 2)],
        "{rows:?}"
    );
    // The last line is the rule after a blank line (the first `---\n` is the tail of an underline).
    assert_eq!(
        j.kind(cx, note.rfind("---\n").unwrap()),
        Some(markdown::Kind::Rule)
    );
    // A plain line, then an underline typed under it: the line above takes the heading at once.
    j.load(cx, "Plain line\n", 0);
    assert!(
        shell
            .read_with(cx, |s, cx| s.pane().editor.read(cx).heading_rows())
            .is_empty()
    );
    shell.update(cx, |s, cx| {
        s.pane()
            .editor
            .update(cx, |e, cx| e.absorb(&[(11..11, "===".to_string())], cx))
    });
    cx.run_until_parked();
    let rows = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).heading_rows());
    assert_eq!(
        rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(),
        [(0, 1)],
        "{rows:?}"
    );
}
