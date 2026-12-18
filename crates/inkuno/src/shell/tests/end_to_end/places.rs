//! The v6.2 places, in the running session: Search or go to (Ctrl+L), Back and Forward, the Notes page and
//! focus mode. The details are in `tests/navigation.rs`; this chapter checks that they work together.

use super::*;
use crate::actions::ShowNotes;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let frames = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    };
    let on_tasks =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().tasks.is_some());
    let on_notes =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().folder.is_some());
    frames(cx);

    // Ctrl+L: Search or go to, with the places first; "tas" and Enter open Tasks.
    cx.simulate_keystrokes("secondary-l");
    frames(cx);
    assert!(
        shell.read_with(cx, |s, _| s.palette.is_some()),
        "Search opens"
    );
    cx.simulate_input("tas");
    cx.simulate_keystrokes("enter");
    frames(cx);
    assert!(on_tasks(cx), "Tasks opens from Search");

    // Back returns to what that pane showed before (each pane has its own history), Forward to Tasks.
    cx.simulate_keystrokes("secondary-[");
    frames(cx);
    assert!(!on_tasks(cx), "Back leaves Tasks");
    cx.simulate_keystrokes("secondary-]");
    frames(cx);
    assert!(on_tasks(cx), "Forward comes back to Tasks");

    // The Notes page lists the vault's folders, then Back goes to Tasks again.
    cx.dispatch_action(ShowNotes);
    frames(cx);
    assert!(on_notes(cx), "the Notes page opens");
    let dir = shell.read_with(cx, |s, _| s.pane().folder.as_ref().map(|f| f.dir.clone()));
    assert_eq!(
        dir.as_deref(),
        Some(j.root.as_path()),
        "the Notes page is the vault's root"
    );
    cx.simulate_keystrokes("secondary-[");
    frames(cx);
    assert!(on_tasks(cx) && !on_notes(cx), "Back from the Notes page");

    // Focus mode hides the band; the same key brings it back.
    cx.simulate_keystrokes("secondary-.");
    frames(cx);
    assert!(shell.read_with(cx, |s, _| s.focus_mode && !s.band_shown()));
    cx.simulate_keystrokes("secondary-.");
    frames(cx);
    assert!(shell.read_with(cx, |s, _| !s.focus_mode));

    // Leave the session as it came: back to the note.
    cx.simulate_keystrokes("secondary-[");
    frames(cx);
    assert!(!on_tasks(cx));
}
