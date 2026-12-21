//! Figures: the caret travels through a Mermaid block and an inline formula without jumping,
//! and the view does not leap while it does.

use super::*;

/// The note travelled through, line by line: 0 intro, 1 blank, 2 fence, 3..5 body, 6 fence,
/// 7 blank, 8 the formula line, 9 blank, 10 outro.
const NOTE: &str = "intro line\n\
\n\
```mermaid\n\
graph TD\n\
A-->B\n\
C-->D\n\
```\n\
\n\
Euler $e^{i\\pi}+1=0$ done\n\
\n\
outro line\n";

#[gpui::test]
fn the_caret_walks_through_a_diagram_and_a_formula(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "figures");
    let editor = shell.read_with(cx, |s, _| s.pane().editor.clone());
    shell.update_in(cx, |s, window, cx| {
        window.focus(&s.pane().editor.focus_handle(cx), cx)
    });
    editor.update(cx, |e, cx| e.load(NOTE.to_string(), 0, cx));
    cx.run_until_parked();
    let draw = |cx: &mut gpui::VisualTestContext| {
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
    };
    draw(cx);
    let lines: Vec<usize> = NOTE
        .match_indices('\n')
        .map(|(i, _)| i + 1)
        .scan(0, |at, next| {
            let start = *at;
            *at = next;
            Some(start)
        })
        .collect();
    let at = |line: usize| lines[line];
    // (caret offset, its screen y) in the last layout.
    let state = |cx: &mut gpui::VisualTestContext| {
        editor.read_with(cx, |e, _| {
            (
                e.caret(),
                e.point_of(e.caret()).map(|p| f32::from(p.y)).unwrap_or(-1.),
            )
        })
    };
    let key = |cx: &mut gpui::VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        draw(cx);
        state(cx)
    };

    // Down, line by line, from the top to the outro: the caret never jumps back or over a line,
    // and its screen position moves by about a line at a time — opening the diagram (its lines
    // replacing the image) does not throw the view to the top.
    let (mut caret, mut y) = state(cx);
    assert_eq!(caret, 0);
    let mut visited = vec![0usize];
    for _ in 0..16 {
        let (next, next_y) = key(cx, "down");
        assert!(next >= caret, "caret jumped back: {caret} -> {next}");
        assert!(
            (next_y - y).abs() < 300.,
            "caret leapt on screen: {y} -> {next_y}"
        );
        if next != caret {
            visited.push(lines.iter().rposition(|l| *l <= next).unwrap());
        }
        (caret, y) = (next, next_y);
        if caret >= at(10) {
            break;
        }
    }
    assert!(caret >= at(10), "reached the outro: {caret}");
    // Every line was landed on except the fences jumped into (2) and out of (6): entry onto a
    // body line instead, which the walk shows by visiting 3 going down and 5 coming back up.
    assert!(visited.contains(&3), "first body line: {visited:?}");
    assert!(
        !visited.contains(&2),
        "the opening fence is not a stop: {visited:?}"
    );

    // Back up onto the formula line, then right across it: every character of $…$ is stepped
    // on, one byte at a time, the source showing while the caret is on the line.
    for _ in 0..12 {
        if caret >= at(8) && caret < at(9) {
            break;
        }
        let (next, _) = key(cx, "up");
        assert!(next <= caret, "caret jumped down: {caret} -> {next}");
        caret = next;
    }
    assert!(
        caret >= at(8) && caret < at(9),
        "on the formula line: {caret}"
    );
    let (mut caret, _) = key(cx, "home");
    assert_eq!(caret, at(8));
    for _ in 0.."Euler $e^{i\\pi}+1=0$".len() {
        let (next, _) = key(cx, "right");
        assert_eq!(next, caret + 1, "one byte at a time through the formula");
        caret = next;
    }

    // And up through the diagram the other way: its last body line first.
    let mut back = vec![];
    for _ in 0..10 {
        let (next, _) = key(cx, "up");
        assert!(next <= caret);
        if next != caret {
            back.push(lines.iter().rposition(|l| *l <= next).unwrap());
        }
        caret = next;
        if caret < at(3) {
            break;
        }
    }
    assert!(back.contains(&5), "last body line coming up: {back:?}");
}
