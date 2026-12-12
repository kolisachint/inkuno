//! When the keyboard leaves an HTML page for the app (macOS). A page is a native webview laid over
//! the window: a click in it gives it the keyboard (AppKit makes it the first responder), and nothing
//! of AppKit gives the keyboard back, since the app's own view takes it only when asked. Left to
//! itself, the keyboard stays with a page whose tab is hidden, and a note shown again takes no key:
//! it looks frozen. So the shell gives the keyboard back to the app (`Shell::release_page_keys`) on
//! a click anywhere in the app, and at the frame where `PageKeys::frame` says so.

/// What the frame before saw: the pages drawn and where the app's focus was.
pub(super) struct PageKeys<Page, Focus> {
    drawn: Vec<Page>,
    focus: Option<Focus>,
}

impl<Page, Focus> Default for PageKeys<Page, Focus> {
    fn default() -> Self {
        PageKeys {
            drawn: Vec::new(),
            focus: None,
        }
    }
}

impl<Page: PartialEq, Focus: PartialEq> PageKeys<Page, Focus> {
    /// One frame: the pages drawn now, what the app has focused, and whether that focus is on the
    /// pane of a page drawn now. True when the keyboard goes back to the app: a page drawn the frame
    /// before is no longer drawn (its tab left the screen, or the palette or a menu covers it), or the
    /// app's focus moved to anything but the pane of a page. A click in a page moves no focus of the
    /// app, so it keeps the keyboard it took.
    pub(super) fn frame(&mut self, drawn: Vec<Page>, focus: Option<Focus>, on_page: bool) -> bool {
        let left = self.drawn.iter().any(|page| !drawn.contains(page));
        let moved = focus != self.focus && !on_page;
        self.drawn = drawn;
        self.focus = focus;
        left || moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_comes_back_when_a_page_leaves_or_the_focus_moves_away() {
        let mut keys = PageKeys::<u32, &str>::default();
        // A note, then an HTML page opened in its tab: the focus moves to the page's pane, which
        // keeps the keyboard where the user puts it.
        assert!(keys.frame(vec![], Some("note"), false));
        assert!(!keys.frame(vec![], Some("note"), false));
        assert!(!keys.frame(vec![7], Some("page pane"), true));
        // Frames while the page shows (a click in it, typing in it): nothing moves.
        assert!(!keys.frame(vec![7], Some("page pane"), true));
        // Back to the note in the same tab: the page is no longer drawn.
        assert!(keys.frame(vec![], Some("page pane"), false));
        // A page beside a note in a split: focus moved to the note takes the keyboard back,
        // though the page is still drawn.
        assert!(!keys.frame(vec![7], Some("page pane"), true));
        assert!(keys.frame(vec![7], Some("other note"), false));
        // The palette over the page: the page is hidden, the keyboard goes to the palette.
        assert!(!keys.frame(vec![7], Some("page pane"), true));
        assert!(keys.frame(vec![], Some("palette"), false));
    }
}
