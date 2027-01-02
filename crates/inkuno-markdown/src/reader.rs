//! A read-only view of a Markdown note, drawn by Inkuno's editor: the same layout, figures, tables
//! and pictures, with no change allowed. Another app (hoomate) shows documents with it.
//!
//! Three modes, which only change which lines show their Markdown markers:
//! - **Read**: none. The note reads as a page; a plain click opens a link.
//! - **Live**: the clicked line's, as in Inkuno's editor.
//! - **Source**: every line's, styled.

use std::path::PathBuf;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render,
    Subscription, Window,
};

use crate::editor::{Editor, EditorEvent, Markers};
use crate::logic::markdown::{self as md, Link};
use crate::logic::wiki::Target;
use crate::ui::theme::Theme;
use crate::viewer::Source;

/// How the note is shown: which lines show their Markdown markers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// No markers: the note reads as a page.
    #[default]
    Read,
    /// The clicked line shows its markers, as in Inkuno's editor.
    Live,
    /// Every line shows its markers.
    Source,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Read, Mode::Live, Mode::Source];

    fn markers(self) -> Markers {
        match self {
            Mode::Read => Markers::None,
            Mode::Live => Markers::Clicked,
            Mode::Source => Markers::All,
        }
    }
}

/// A heading of the note, for an outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// 1 to 6.
    pub level: u8,
    pub title: String,
    /// Start of its line, in bytes: give it to `Reader::go_to`.
    pub at: usize,
}

/// What the view asks of the app that holds it.
#[derive(Clone, Debug)]
pub enum ReaderEvent {
    /// A link was clicked: in Read with a plain click, otherwise with Ctrl or Cmd.
    Open(Link),
    /// The same, with Shift.
    OpenAside(Link),
    /// A link to a heading or a block of a note; true with Shift.
    OpenAt(Target, bool),
}

/// A diagram, formula or picture to show large, with `crate::viewer::Viewer`.
pub struct ViewLarge(pub Source);

pub struct Reader {
    editor: Entity<Editor>,
    mode: Mode,
    _events: Subscription,
}

impl EventEmitter<ReaderEvent> for Reader {}
impl EventEmitter<ViewLarge> for Reader {}

impl Focusable for Reader {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for Reader {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.editor.clone()
    }
}

impl Reader {
    /// An empty view in Read mode. The app loads the fonts first (`inkuno_ui::assets::init_fonts`).
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(theme, cx);
            editor.set_readonly(true);
            editor.set_markers(Mode::Read.markers(), cx);
            // The formatting bar belongs to an editor; a view has none.
            editor.bar_here = false;
            editor
        });
        let events = cx.subscribe(&editor, |_, _, event: &EditorEvent, cx| match event {
            EditorEvent::Open(link) => cx.emit(ReaderEvent::Open(link.clone())),
            EditorEvent::OpenAside(link) => cx.emit(ReaderEvent::OpenAside(link.clone())),
            EditorEvent::OpenAt(target, aside) => {
                cx.emit(ReaderEvent::OpenAt(target.clone(), *aside))
            }
            EditorEvent::View(source) => cx.emit(ViewLarge(source.clone())),
            // Edits, comments, menus and notices belong to an editor.
            _ => {}
        });
        Self {
            editor,
            mode: Mode::Read,
            _events: events,
        }
    }

    /// Shows `text` from its top. `dirs` are the folders a picture's path is looked up in, the
    /// note's own first; nothing outside the last one is shown.
    pub fn show(&mut self, text: String, dirs: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| {
            e.set_dirs(dirs);
            e.load(text, 0, cx);
            // `load` makes a note editable again.
            e.set_readonly(true);
        });
        cx.notify();
    }

    /// The text shown, to copy.
    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_string()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.editor
            .update(cx, |e, cx| e.set_markers(mode.markers(), cx));
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| e.set_theme(theme, cx));
    }

    /// The headings of the note, in order.
    pub fn outline(&self, cx: &App) -> Vec<Heading> {
        md::headings(self.editor.read(cx).text())
            .into_iter()
            .map(|(level, title, at)| Heading { level, title, at })
            .collect()
    }

    /// Scrolls to byte `at` (a heading's start), its line at the top of the view.
    pub fn go_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| e.jump(at, true, cx));
    }

    /// The editor that draws the note, for what this view does not cover. It stays read-only.
    pub fn editor(&self) -> &Entity<Editor> {
        &self.editor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Part;
    use crate::logic::prefs::Prefs;
    use gpui::{Modifiers, Pixels, Point, TestAppContext, VisualTestContext, WindowAppearance};

    fn reader(cx: &mut TestAppContext) -> (Entity<Reader>, &mut VisualTestContext) {
        cx.update(crate::ui::assets::init_fonts);
        let theme = Theme::of(&Prefs::parse(""), WindowAppearance::Light);
        cx.add_window_view(|_, cx| Reader::new(theme, cx))
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        let _ = cx.update(|window, cx| window.draw(cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_shown_note_is_read_only_and_starts_in_read(cx: &mut TestAppContext) {
        let (reader, cx) = reader(cx);
        let text = "# Title\n\nSome **bold** text.\n";
        reader.update(cx, |r, cx| r.show(text.into(), Vec::new(), cx));
        draw(cx);
        reader.read_with(cx, |r, cx| {
            assert_eq!(r.mode(), Mode::Read);
            assert_eq!(r.text(cx), text);
            let editor = r.editor().read(cx);
            assert!(editor.is_readonly());
            assert_eq!(editor.markers(), Markers::None);
            assert!(!editor.bar_here);
        });
    }

    /// A table of a shown note has nothing to add or move: no "+" bars, no handles.
    #[gpui::test]
    fn a_shown_table_has_nothing_to_press(cx: &mut TestAppContext) {
        let (reader, cx) = reader(cx);
        let text = "| a | b |\n|---|---|\n| 1 | 2 |\n\nAfter.\n";
        reader.update(cx, |r, cx| r.show(text.into(), Vec::new(), cx));
        draw(cx);
        let spots: Vec<Point<Pixels>> = reader.read_with(cx, |r, cx| {
            let editor = r.editor().read(cx);
            let handles = [Part::Col(0), Part::Row(1), Part::Corner].map(|p| editor.part_center(p));
            handles
                .into_iter()
                .flatten()
                .chain(editor.plus_centers())
                .collect()
        });
        assert_eq!(spots.len(), 5);
        for at in spots {
            cx.simulate_mouse_move(at, None, Modifiers::none());
            draw(cx);
            reader.read_with(cx, |r, cx| assert!(!r.editor().read(cx).table_press_at(at)));
            cx.simulate_click(at, Modifiers::none());
            draw(cx);
        }
        reader.read_with(cx, |r, cx| assert_eq!(r.text(cx), text));
    }

    #[gpui::test]
    fn each_mode_sets_which_lines_show_their_markers(cx: &mut TestAppContext) {
        let (reader, cx) = reader(cx);
        reader.update(cx, |r, cx| r.show("a **b**\n".into(), Vec::new(), cx));
        for (mode, markers) in [
            (Mode::Live, Markers::Clicked),
            (Mode::Source, Markers::All),
            (Mode::Read, Markers::None),
        ] {
            reader.update(cx, |r, cx| r.set_mode(mode, cx));
            draw(cx);
            reader.read_with(cx, |r, cx| {
                assert_eq!(r.mode(), mode);
                assert_eq!(r.editor().read(cx).markers(), markers);
                assert!(r.editor().read(cx).is_readonly());
            });
        }
    }

    #[gpui::test]
    fn the_outline_lists_the_headings_and_goes_to_one(cx: &mut TestAppContext) {
        let (reader, cx) = reader(cx);
        let text = "# One\n\ntext\n\n## Two\n\n```\n# not a heading\n```\n";
        reader.update(cx, |r, cx| r.show(text.into(), Vec::new(), cx));
        let outline = reader.read_with(cx, |r, cx| r.outline(cx));
        let two = text.find("## Two").unwrap();
        assert_eq!(
            outline,
            [
                Heading {
                    level: 1,
                    title: "One".into(),
                    at: 0
                },
                Heading {
                    level: 2,
                    title: "Two".into(),
                    at: two
                },
            ]
        );
        reader.update(cx, |r, cx| r.go_to(two, cx));
        draw(cx);
        assert_eq!(
            reader.read_with(cx, |r, cx| r.editor().read(cx).position()),
            two
        );
    }
}
