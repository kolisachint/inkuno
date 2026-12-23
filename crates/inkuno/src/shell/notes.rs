//! Notes: opening, previewing, creating, saving, renaming with their title, links and wikilinks.

use super::*;
#[cfg(all(target_os = "macos", feature = "viewer", not(test)))]
use crate::views::html_page::HtmlPageEvent;
#[cfg(all(target_os = "macos", feature = "viewer", not(test)))]
use gpui::{Keystroke, OperatingSystem};
use std::sync::Arc;

/// A note a rename may rewrite the links of: its path on disk now, its path after the rename, and
/// whether it links to the old name by `[[name]]`.
pub(super) struct LinkedNote {
    disk: PathBuf,
    post: PathBuf,
    wiki: bool,
}

/// What a rename does to the notes that link to it (see `Shell::link_scan`). Owned, so that it can run
/// off the UI thread.
#[derive(Default)]
pub(super) struct LinkScan {
    root: Option<PathBuf>,
    notes: Vec<LinkedNote>,
    old: String,
    new: String,
    moved: Option<(PathBuf, PathBuf)>,
    shown: Option<(PathBuf, String)>,
}

/// The result of a scan: whether a pending change refuses the rename, and the notes that hold a link to
/// rewrite (indexes into `scan.notes`). The rewrites are planned again when they are applied, from the
/// text each note holds then (see `Shell::apply_links`); the scan keeps what it needs for that.
#[derive(Default)]
pub(super) struct LinkPlan {
    pub(super) refused: bool,
    scan: LinkScan,
    notes: Vec<usize>,
}

impl LinkScan {
    /// The text `text` of a note (its file with its pending changes composed in, or the editor's text)
    /// with its links rewritten, or None when it holds none.
    fn rewrite(&self, note: &LinkedNote, text: &str) -> Option<String> {
        let moved = self
            .moved
            .as_ref()
            .map(|(from, to)| (from.as_path(), to.as_path()));
        logic::wiki::rewrite_links(
            text,
            self.root.as_deref(),
            note.post.as_path(),
            &self.old,
            &self.new,
            note.wiki,
            moved,
        )
    }

    /// Reads each note once and chooses the notes whose links the rename rewrites. The rename is refused
    /// when a rewrite would change a pending change.
    pub(super) fn run(self) -> LinkPlan {
        let mut plan = LinkPlan::default();
        for (index, note) in self.notes.iter().enumerate() {
            let Ok(disk) = fs::read_to_string(&note.disk) else {
                continue;
            };
            let current = match &self.shown {
                Some((path, text)) if *path == note.disk => text.clone(),
                _ => {
                    let home = platform::revisions::home_of(&note.disk, self.root.as_deref());
                    platform::sidecar::display(home.as_ref(), &note.disk, &disk)
                }
            };
            if let Some(fresh) = self.rewrite(note, &current) {
                if logic::pending::rewrite_refused(&current, &fresh) {
                    plan.refused = true;
                }
                plan.notes.push(index);
            }
        }
        plan.scan = self;
        plan
    }
}

impl Shell {
    /// Shows a Mermaid figure or a picture of the note large, in its place.
    pub(super) fn show_figure(
        &mut self,
        source: viewer::Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let theme = self.theme;
        let figure = cx.new(|cx| viewer::Viewer::new(source, theme, cx));
        window.focus(&figure.focus_handle(cx), cx);
        self.pane_mut().figure = Some(figure);
        cx.notify();
    }

    /// Shows an HTML page in a tab of its own: a webview laid over the tab's area (macOS only, the
    /// webview needs the window's native view). The page's root is its folder, as for the viewer.
    /// False when the page cannot be served from there; the caller then opens the viewer window.
    #[cfg(all(target_os = "macos", feature = "viewer", not(test)))]
    pub(super) fn open_html_tab(&mut self, file: &Path, cx: &mut Context<Self>) -> bool {
        let Some(root) = html_page_root(file) else {
            return false;
        };
        let page = cx.new(|_| crate::views::html_page::HtmlPage::new(file, root));
        // The keys of the page arrive as an event, while the window may be in the middle of an update:
        // they are run deferred, in the active window.
        cx.subscribe(&page, |_, page, event: &HtmlPageEvent, cx| {
            let HtmlPageEvent::Keys(message) = event.clone();
            let shell = cx.entity();
            cx.defer(move |cx| {
                let Some(handle) = cx.active_window() else {
                    return;
                };
                let _ = handle.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| {
                        shell.html_page_keys(&page, message, window, cx)
                    })
                });
            });
        })
        .detach();
        self.set_file(
            Some(FileView {
                path: file.to_path_buf(),
                kind: FileKind::Html(page),
            }),
            cx,
        );
        cx.notify();
        true
    }

    /// Runs the keys an HTML page's script sent (macOS): the pane of the page becomes the active one
    /// and takes the focus, the page gives the keyboard back to the app, and a key chord is dispatched
    /// to the window. Nothing when the page no longer has a tab.
    #[cfg(all(target_os = "macos", feature = "viewer", not(test)))]
    pub(super) fn html_page_keys(
        &mut self,
        page: &Entity<crate::views::html_page::HtmlPage>,
        message: inkuno_view::embed::Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = page.entity_id();
        let Some(tab) = self.panes.iter().position(|pane| {
            matches!(&pane.file, Some(FileView { kind: FileKind::Html(held), .. }) if held.entity_id() == id)
        }) else {
            return;
        };
        // The pane (and its group, which shows it) is focused as a click on it would focus it.
        self.focus_pane(tab, window, cx);
        page.read(cx).focus_parent();
        if let inkuno_view::embed::Message::Key(key) = message
            && let Ok(keystroke) = Keystroke::parse_with_os(&key, OperatingSystem::Mac)
        {
            window.dispatch_keystroke(keystroke, cx);
        }
    }

    /// No HTML tab in this build (or in the tests, which record the viewer's request instead).
    #[cfg(not(all(target_os = "macos", feature = "viewer", not(test))))]
    pub(super) fn open_html_tab(&mut self, _file: &Path, _cx: &mut Context<Self>) -> bool {
        false
    }

    /// Hides the webview of every HTML tab. The paint of a tab that is drawn shows its page again,
    /// so a page of a tab out of sight stays hidden.
    #[cfg(all(target_os = "macos", feature = "viewer"))]
    pub(super) fn hide_html_pages(&self, cx: &App) {
        for pane in &self.panes {
            if let Some(FileView {
                kind: FileKind::Html(page),
                ..
            }) = &pane.file
            {
                page.read(cx).hide();
            }
        }
    }

    /// No HTML tab in this build: nothing to hide.
    #[cfg(not(all(target_os = "macos", feature = "viewer")))]
    pub(super) fn hide_html_pages(&self, _cx: &App) {}

    /// Gives the keyboard back to the app from every HTML page that holds it (`page_keys.rs`): the
    /// app's own view becomes the first responder again. Nothing for a page without the keyboard.
    #[cfg(all(target_os = "macos", feature = "viewer"))]
    pub(super) fn release_page_keys(&self, cx: &App) {
        for pane in &self.panes {
            if let Some(FileView {
                kind: FileKind::Html(page),
                ..
            }) = &pane.file
            {
                page.read(cx).focus_parent();
            }
        }
    }

    /// No HTML tab in this build: no page holds the keyboard.
    #[cfg(not(all(target_os = "macos", feature = "viewer")))]
    pub(super) fn release_page_keys(&self, _cx: &App) {}

    /// The app's focus is on the pane of an HTML page drawn in this frame (`drawn`).
    #[cfg(all(target_os = "macos", feature = "viewer"))]
    fn focus_on_page(&self, drawn: &[gpui::EntityId], window: &Window, _cx: &App) -> bool {
        self.panes.iter().any(|pane| {
            matches!(&pane.file, Some(FileView { kind: FileKind::Html(page), .. })
                if drawn.contains(&page.entity_id()))
                && pane.zone.is_focused(window)
        })
    }

    /// No HTML tab in this build: the focus is never on a page.
    #[cfg(not(all(target_os = "macos", feature = "viewer")))]
    fn focus_on_page(&self, _drawn: &[gpui::EntityId], _window: &Window, _cx: &App) -> bool {
        false
    }

    /// The end of a frame's layout: the keyboard goes back from the HTML pages to the app when a page
    /// drawn the frame before no longer is, or the focus moved to anything but a page (`page_keys.rs`).
    pub(super) fn settle_page_keys(&mut self, window: &Window, cx: &App) {
        let drawn = std::mem::take(&mut self.pages_drawn);
        let on_page = self.focus_on_page(&drawn, window, cx);
        let focus = window.focused(cx).map(|focus| focus.downgrade());
        if self.page_keys.frame(drawn, focus, on_page) {
            self.release_page_keys(cx);
        }
    }

    /// Opens an HTML page in `inkuno view`, a window of its own. Its root is the page's own folder,
    /// so the viewer reads nothing outside it. The viewer is a process of its own, started and not
    /// waited for. False when this build has no viewer (Windows has none), the page cannot be
    /// served from its folder, or the process did not start: the caller then hands the page to the
    /// system.
    pub(super) fn open_html_in_viewer(&mut self, file: &Path) -> bool {
        let Some(root) = file.parent() else {
            return false;
        };
        if platform::web::url_for(root, file).is_none() {
            return false;
        }
        let Some(args) = platform::viewer::view_args(file, root) else {
            return false;
        };
        #[cfg(test)]
        {
            // The test process must not run itself as a viewer: the request is recorded instead.
            let _ = args;
            self.viewed.push(file.to_path_buf());
            true
        }
        #[cfg(all(not(test), feature = "viewer", not(windows)))]
        {
            std::env::current_exe()
                .and_then(|exe| {
                    platform::command(exe)
                        .args(&args)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .spawn()
                        .map(|mut child| {
                            std::thread::spawn(move || {
                                let _ = child.wait();
                            });
                        })
                })
                .is_ok()
        }
        #[cfg(all(not(test), not(all(feature = "viewer", not(windows)))))]
        {
            let _ = args;
            false
        }
    }

    /// Copies the whole note to the clipboard.
    /// Copies the note; with `block`, only the code block the cursor is in,
    /// if there is one.
    pub(super) fn copy_all(&mut self, block: bool, cx: &mut Context<Self>) {
        if self.pane().file.is_some()
            || self.pane().listing.is_some()
            || self.pane().figure.is_some()
        {
            return;
        }
        let editor = self.pane().editor.read(cx);
        let code = editor.code_at_cursor().filter(|_| block);
        // The note's text without its pending marks: what it will say once every change is accepted.
        let text = match code {
            Some(code) => code.to_string(),
            None => logic::pending::plain(editor.text()),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Loads the note into the editor; false if the file is unreadable.
    pub(super) fn load_note(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let shown = self.load_note_from_disk(path, cx);
        self.count_unplaced_changes();
        shown
    }

    fn load_note_from_disk(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        // Already in the other pane: two editors on the same file would overwrite each other.
        // Input moves there; a mere preview does not move it.
        if let Some(other) = self
            .pane_showing(path)
            .filter(|other| *other != self.active)
        {
            if !self.pane().peek {
                self.active = other;
                if self.pane().path.as_deref() == Some(path) {
                    self.set_file(None, cx);
                    self.pane_mut().listing = None;
                }
                self.grab = true;
                cx.notify();
            }
            return false;
        }
        self.pane_mut().listing = None;
        // An attachment (PDF, video, archive…) opens in the system's application; the note stays.
        // An HTML page opens in a tab (macOS), else in the viewer, when this build has one.
        if vault::is_attachment(path) {
            if platform::viewer::is_html(path)
                && (self.open_html_tab(path, cx) || self.open_html_in_viewer(path))
            {
                // A page of the vault opened in the app counts as opened: Home lists it among the
                // recent ones. A page outside the vault is not kept in the vault's list.
                if self
                    .vault
                    .as_deref()
                    .is_some_and(|root| path.starts_with(root))
                {
                    self.touch(path);
                }
                return false;
            }
            // The test platform opens nothing: it records what it would have been asked.
            #[cfg(test)]
            self.opened.push(path.to_path_buf());
            #[cfg(not(test))]
            cx.open_with_system(path);
            return false;
        }
        // A picture takes the note's place; the note stays loaded underneath.
        // A picture opens in its own tab (`views/image_tab.rs`); an SVG file in the viewer: zoom in, move around.
        if vault::is_image(path) {
            let svg = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            let open = self
                .pane()
                .file
                .as_ref()
                .filter(|file| file.path == path)
                .map(|file| file.kind.clone());
            let theme = self.theme;
            let kind = match open {
                Some(FileKind::Image(image)) if !svg => FileKind::Image(image),
                Some(FileKind::Svg(viewer)) if svg => FileKind::Svg(viewer),
                _ if !svg => FileKind::Image(
                    cx.new(|cx| crate::views::image_tab::ImageTab::new(path, theme, cx)),
                ),
                _ => {
                    let source = viewer::Source::File(path.to_path_buf(), None);
                    FileKind::Svg(cx.new(|cx| viewer::Viewer::new(source, theme, cx)))
                }
            };
            self.set_file(
                Some(FileView {
                    path: path.to_path_buf(),
                    kind,
                }),
                cx,
            );
            cx.notify();
            return false;
        }
        if !self.leave(cx) {
            return false;
        }
        self.set_file(None, cx);
        cx.notify();
        match fs::read_to_string(path) {
            Ok(disk) => {
                // The note's pending changes beside the file are shown as marked areas.
                let home = platform::revisions::home_of(path, self.vault.as_deref());
                let text = platform::sidecar::display(home.as_ref(), path, &disk);
                // Second line of defence: a note never loads into a comparison (the routes open a
                // tab of their own first). If one did, the tab becomes the note: editable, no comparison.
                self.pane_mut().compare = None;
                // A scratch note keeps its moment as its name: its title never renames it, and no
                // link points at it.
                let scratch = platform::scratch::holds(path);
                self.pane_mut().scratch = scratch;
                self.pane_mut().synced = !scratch
                    && inkuno_logic::title::follows_at_load(&vault::stem(path), &text, false);
                self.pane_mut().fresh = false;
                self.pane_mut().draft.clear();
                self.pane_mut().day = None;
                self.pane_mut().made.clear();
                self.pane_mut().h1 = vault::h1_of(&text);
                self.pane_mut().origin = (!scratch).then(|| vault::stem(path));
                self.pane_mut().path = Some(path.to_path_buf());
                self.pane_mut().base = text.clone();
                self.calm();
                let cursor = markdown::body_start(&text);
                self.pane()
                    .editor
                    .update(cx, |e, cx| e.load(text, cursor, cx));
                self.push_dirs(cx);
                self.nav.reveal(path);
                true
            }
            Err(e) => {
                let what = tr("Cannot open", "Impossible d'ouvrir");
                self.say(
                    Tone::Failed,
                    format!("{what} {} : {}", path.display(), crate::lang::io_reason(&e)),
                    cx,
                );
                false
            }
        }
    }

    pub(super) fn open_note(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.pane_mut().peek = false;
        if self.load_note(path, cx) {
            self.pane_mut().preview = false;
            self.touch(path);
        }
    }

    /// Shows the note without counting it as opened.
    pub(super) fn preview_note(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Already open: its tab is shown, input stays where it is, and the history does not count it.
        if let Some(tab) = self.pane_showing(path) {
            self.active = tab;
            self.show_active(cx);
            self.pane_mut().peek = true;
            return cx.notify();
        }
        // One preview tab per pane: each note browsed takes the place of the last one.
        let group = self.group();
        match self.groups[group]
            .tabs
            .iter()
            .copied()
            .find(|&tab| self.panes[tab].preview)
        {
            Some(tab) => {
                self.active = tab;
                self.show_active(cx);
            }
            None => self.fresh_tab(window, cx),
        }
        self.pane_mut().peek = true;
        // The note already loaded, hidden by a picture: removing the picture is enough.
        if self.pane().path.as_deref() == Some(path) {
            if self.pane().file.is_some() {
                self.set_file(None, cx);
                cx.notify();
            }
        } else if self.load_note(path, cx) {
            self.pane_mut().preview = true;
        }
    }

    /// The preview becomes an opened note.
    pub(super) fn keep_preview(&mut self) {
        self.pane_mut().peek = false;
        if std::mem::take(&mut self.pane_mut().preview)
            && let Some(path) = self.pane().path.clone()
        {
            self.touch(&path);
        }
    }

    /// New note, filed in the selected folder when the tree is shown.
    pub(super) fn new_note_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_note_in(self.nav.target_dir(), window, cx);
    }

    /// New note filed in `dir`; `None`: at the vault root.
    pub(super) fn new_note_in(
        &mut self,
        dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.vault.is_none() {
            return;
        }
        self.fresh_tab(window, cx);
        self.new_note(String::new(), cx);
        self.pane_mut().new_dir = dir;
        if self.nav.panel == Panel::Full {
            self.nav.panel = Panel::Split;
        }
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        self.settle_nav(window, cx);
    }

    /// The pane becomes a new note that starts with `text`. No file is made: the first change writes it.
    pub(super) fn new_note(&mut self, text: String, cx: &mut Context<Self>) {
        self.pane_mut().peek = false;
        if !self.leave(cx) {
            return;
        }
        self.pane_mut().listing = None;
        self.set_file(None, cx);
        self.pane_mut().path = None;
        self.pane_mut().origin = None;
        self.pane_mut().synced = true;
        self.pane_mut().preview = false;
        self.pane_mut().new_dir = None;
        self.pane_mut().scratch = false;
        self.pane_mut().compare = None;
        self.pane_mut().fresh = true;
        self.pane_mut().draft = text.clone();
        self.pane_mut().day = None;
        self.pane_mut().made.clear();
        self.pane_mut().dirty = false;
        let cursor = text.len();
        self.pane()
            .editor
            .update(cx, |e, cx| e.load(text, cursor, cx));
        self.push_dirs(cx);
        self.flush(cx);
        cx.notify();
    }

    /// Before leaving the shown note: it is saved and, if its title
    /// renamed it, links to its old name follow. Waiting for this moment
    /// avoids rewriting the links at every intermediate title while typing.
    /// False means the current view must stay alive, with its dirty state and undo history.
    pub(super) fn leave(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.flush_one(cx) {
            return false;
        }
        self.flush(cx);
        self.follow_title(cx);
        self.drop_if_empty(cx);
        true
    }

    /// The links to the note follow the name its title gave it since it was opened.
    pub(super) fn follow_title(&mut self, cx: &mut Context<Self>) {
        if let (Some(old), Some(path)) = (self.pane_mut().origin.take(), self.pane().path.clone()) {
            let new = vault::stem(&path);
            // Only a note that changed its name moved: opening a note never rewrites another.
            if old != new {
                let from = path.with_file_name(format!("{old}.md"));
                self.relink(&old, &new, Some((&from, &path)), cx);
            }
            // Still open in its tab: a later title follows from this name.
            self.pane_mut().origin = Some(new);
        }
    }

    /// A note created here and left without being written in leaves nothing in the vault, nor in the recent
    /// list: blank or as the app started it, its file is deleted; with only a heading someone typed, it goes
    /// to the Trash, with an undo (`logic::leftover`). The file must still hold what this pane last wrote:
    /// nothing another device or program wrote goes.
    pub(super) fn drop_if_empty(&mut self, cx: &mut Context<Self>) {
        use logic::leftover::{self, Leftover};
        if !std::mem::take(&mut self.pane_mut().fresh) {
            return;
        }
        let draft = std::mem::take(&mut self.pane_mut().draft);
        let made = std::mem::take(&mut self.pane_mut().made);
        let left = leftover::of(self.pane().editor.read(cx).text(), &draft);
        let (Some(root), Some(path)) = (self.vault.clone(), self.pane().path.clone()) else {
            return;
        };
        // Still shown in another tab: it is not being left.
        let open = |pane: &&Pane| pane.path.as_ref() == Some(&path);
        if left == Leftover::Keep || self.panes.iter().filter(open).count() > 1 {
            return;
        }
        let home = platform::revisions::home_of(&path, Some(root.as_path()));
        let own = fs::read_to_string(&path).is_ok_and(|disk| {
            platform::sidecar::display(home.as_ref(), &path, &disk) == self.pane().base
        });
        if !own {
            return;
        }
        match left {
            Leftover::Keep => return,
            Leftover::Delete => {
                if fs::remove_file(&path).is_err() {
                    return;
                }
                self.notes.retain(|n| n.path != path);
                self.recent.retain(|p| *p != path);
                vault::save_config(&root, &self.recent);
                self.pane_mut().path = None;
            }
            Leftover::Trash => {
                self.pane_mut().path = None;
                self.trash(&root, &path, cx);
            }
        }
        // The folders made for it, inner first; one that holds anything else by now is not empty and stays.
        for dir in made.iter().rev() {
            if fs::remove_dir(dir).is_ok() {
                self.dirs.retain(|d| d != dir);
            }
        }
        self.push_names(cx);
    }

    /// `[[links]]` to `old` now point to `new` in every note, and the relative links to a note
    /// moved from `moved.0` to `moved.1`; true if the shown note was rewritten. No effect on the
    /// `[[links]]` if another note is still called `old`: the links may be meant for it.
    // ponytail: synchronous rewrite, the `[[links]]` limited to the notes the index says link to
    // `old`; a note moved reads every note of the vault, as a relative link names its file. The
    // rename menu runs the same scan off the UI thread (see `link_scan`).
    pub(super) fn relink(
        &mut self,
        old: &str,
        new: &str,
        moved: Option<(&Path, &Path)>,
        cx: &mut Context<Self>,
    ) -> bool {
        let plan = self.link_scan(old, new, moved, None).run();
        self.apply_links(plan, cx)
    }

    /// The scan of the notes that a rename of `old` to `new` rewrites links in, to run off the UI
    /// thread (see `LinkScan::run`). `moved`: a note file that moves from its path to the other, whose
    /// relative addresses any note may hold, so every note is read; otherwise only the notes the index
    /// says link to `old`. `shown`: the text an editor holds for a note, read in place of its file.
    /// Note that the moved note may still bear its old name here (a rename not done yet).
    pub(super) fn link_scan(
        &self,
        old: &str,
        new: &str,
        moved: Option<(&Path, &Path)>,
        shown: Option<(&Path, &str)>,
    ) -> LinkScan {
        let moved = moved.filter(|(from, to)| from != to);
        let key = old.to_lowercase();
        // As `logic::wiki::relink_set`: nothing is rewritten when the names match ignoring case, or
        // when another note is still called `old`.
        let kept = key == new.to_lowercase()
            || self.notes.iter().any(|n| {
                n.name.to_lowercase() == key && moved.is_none_or(|(from, _)| n.path != from)
            });
        let wiki = |n: &Note| !kept && n.links.contains(&key);
        let notes = self
            .notes
            .iter()
            .filter(|n| moved.is_some() || wiki(n))
            .map(|n| LinkedNote {
                post: match moved {
                    Some((from, to)) if n.path == from => to.to_path_buf(),
                    _ => n.path.clone(),
                },
                wiki: wiki(n),
                disk: n.path.clone(),
            })
            .collect();
        LinkScan {
            root: self.vault.clone(),
            notes,
            old: old.to_string(),
            new: new.to_string(),
            moved: moved.map(|(from, to)| (from.to_path_buf(), to.to_path_buf())),
            shown: shown.map(|(path, text)| (path.to_path_buf(), text.to_string())),
        }
    }

    /// Writes the rewrites of a scan and reloads the other pane when it shows a rewritten note. True
    /// when the shown note was rewritten: the caller decides what its editor does (it may be leaving).
    /// The scan ran off the UI thread, so each note is read again here, at its path after the rename,
    /// and its rewrite is planned from the text it holds now: an edit made since (an autosave, an
    /// agent's write) is kept. A note whose link is gone, or whose rewrite would change a pending
    /// change, is left as it is and reported.
    pub(super) fn apply_links(&mut self, plan: LinkPlan, cx: &mut Context<Self>) -> bool {
        let mut changed = Vec::new();
        let mut missed = false;
        let posts: Vec<PathBuf> = plan
            .notes
            .iter()
            .map(|&index| plan.scan.notes[index].post.clone())
            .collect();
        self.flush_panes_showing(&posts, cx);
        for index in plan.notes {
            let note = &plan.scan.notes[index];
            let path = &note.post;
            let Ok(raw) = fs::read_to_string(path) else {
                continue;
            };
            let home = platform::revisions::home_of(path, self.vault.as_deref());
            let current = platform::sidecar::display(home.as_ref(), path, &raw);
            let fresh = plan.scan.rewrite(note, &current);
            let refused = fresh
                .as_ref()
                .is_some_and(|fresh| logic::pending::rewrite_refused(&current, fresh));
            let Some(text) = fresh.filter(|_| !refused) else {
                missed = true;
                continue;
            };
            // The text as the editor shows it goes back as the file and its pending changes beside it.
            let written = {
                let _guard = platform::vault::save_lock();
                platform::sidecar::save(home.as_ref(), path, &text, "")
            };
            if written.is_ok() {
                if let Some(note) = self.notes.iter_mut().find(|n| n.path == *path) {
                    let disk = fs::read_to_string(path).unwrap_or_default();
                    (note.tags, note.links) = Note::index(&disk);
                }
                changed.push(path.clone());
            }
        }
        if missed {
            self.say(
                Tone::Failed,
                tr(
                    "A note that links here changed while the rename ran: its link was not rewritten.",
                    "Une note qui pointe ici a changé pendant le renommage : son lien n'a pas été réécrit.",
                ),
                cx,
            );
        }
        // The other pane's note is reloaded here; the active pane's is up to the caller
        // (it may be leaving it).
        let showing = |pane: &Pane| {
            pane.path
                .as_ref()
                .is_some_and(|path| changed.contains(path))
        };
        for pane in 0..self.panes.len() {
            if pane != self.active && showing(&self.panes[pane]) {
                self.in_pane(pane, |this| this.reload(cx));
            }
        }
        showing(&self.panes[self.active])
    }

    /// The check before the note (or image) at `moved` is renamed from `old` to `new`: when a link
    /// rewrite would change a pending change of a linking note, nothing may be renamed, and a notice
    /// says so. True then. `text` is the text `moved` is about to hold, when it is not on disk yet;
    /// a linking note is read from disk, as `relink` reads it.
    pub(super) fn links_pending(
        &mut self,
        moved: &Path,
        old: &str,
        new: &str,
        text: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        let renamed = moved.with_file_name(format!("{new}.md"));
        let scan = self.link_scan(
            old,
            new,
            Some((moved, renamed.as_path())),
            text.map(|t| (moved, t)),
        );
        self.links_refused(scan.run().refused, cx)
    }

    /// The notice of a refused rename: true when `refused`.
    pub(super) fn links_refused(&mut self, refused: bool, cx: &mut Context<Self>) -> bool {
        if refused {
            self.say(
                Tone::Failed,
                tr(
                    "A note that links here has a pending change on that link: accept or reject it first.",
                    "Une note qui pointe ici a un changement en attente sur ce lien : acceptez-le ou refusez-le d'abord.",
                ),
                cx,
            );
        }
        refused
    }

    /// Settles and saves the panes that show one of `paths`, before those notes are written on disk: a
    /// background save of one is settled and its typed text saved (`flush_one`), so that the rewrite
    /// reads the text the pane holds and the pane is reloaded without losing it. Never called with
    /// `save_lock` held: `flush_one` takes it.
    fn flush_panes_showing(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        for pane in 0..self.panes.len() {
            if self.panes[pane]
                .path
                .as_ref()
                .is_some_and(|path| paths.contains(path))
            {
                self.in_pane(pane, |this| {
                    this.flush_one(cx);
                });
            }
        }
    }

    /// A heading of the note was renamed (the same headings but one, which reads differently): the links
    /// of the other notes that point at it, `[[Note#old]]` and `![[Note#old]]`, now point at the new one.
    // ponytail: synchronous rewrite, limited to the notes the index says link to this one, like `relink`;
    // typing a heading rewrites them at each save, which is as often as the note is written.
    fn follow_heading(&mut self, path: &Path, before: &str, after: &str, cx: &mut Context<Self>) {
        let (old, new): (Vec<_>, Vec<_>) = (markdown::headings(before), markdown::headings(after));
        let changed: Vec<_> = old
            .iter()
            .zip(&new)
            .filter(|(a, b)| a.0 != b.0 || a.1 != b.1)
            .collect();
        let [(was, now)] = changed.as_slice() else {
            return;
        };
        if old.len() != new.len()
            || was.0 != now.0
            || now.1.trim().is_empty()
            || was.1.trim().is_empty()
        {
            return;
        }
        let (name, key) = (vault::stem(path), vault::stem(path).to_lowercase());
        let linking: Vec<PathBuf> = self
            .notes
            .iter()
            .filter(|n| n.path != path && n.links.contains(&key))
            .map(|n| n.path.clone())
            .collect();
        self.flush_panes_showing(&linking, cx);
        let mut rewritten = Vec::new();
        for note in self
            .notes
            .iter_mut()
            .filter(|n| n.path != path && n.links.contains(&key))
        {
            // Written as the editor shows the note, so its pending changes stay placed. A rewrite that
            // would change a pending change is left out, as `apply_links` leaves it.
            let home = platform::revisions::home_of(&note.path, self.vault.as_deref());
            let saved = {
                let _guard = platform::vault::save_lock();
                platform::sidecar::edit(home.as_ref(), &note.path, "", |shown| {
                    let (text, count) =
                        wiki::rename_heading(shown, &name, was.1.trim(), now.1.trim());
                    let refused = logic::pending::rewrite_refused(shown, &text)
                        || platform::sidecar::rewrite_unplaces(
                            home.as_ref(),
                            &note.path,
                            shown,
                            &text,
                        );
                    (count > 0 && !refused).then_some(text)
                })
            };
            if let Ok(true) = saved {
                let disk = fs::read_to_string(&note.path).unwrap_or_default();
                (note.tags, note.links) = Note::index(&disk);
                rewritten.push(note.path.clone());
            }
        }
        for pane in 0..self.panes.len() {
            if pane != self.active
                && self.panes[pane]
                    .path
                    .as_ref()
                    .is_some_and(|p| rewritten.contains(p))
            {
                self.in_pane(pane, |this| this.reload(cx));
            }
        }
    }

    /// Reloads the shown note from disk, rewritten outside the editor.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.pane().path.clone() {
            // Reloading is not opening: a preview stays a preview, the list page stays shown.
            // Nor does it move the reader: an agent writing at the end leaves cursor and scroll
            // where they were.
            let (preview, listing) = (self.pane_mut().preview, self.pane_mut().listing.take());
            let (at, scroll) = self.pane().editor.read(cx).view();
            // Nor is it leaving the note: a new one with only its heading is still open, and what another
            // program wrote in it is not this pane's to take away (`drop_if_empty`).
            self.pane_mut().fresh = false;
            if self.load_note(&path, cx) {
                self.pane()
                    .editor
                    .update(cx, |e, cx| e.set_view(at, scroll, cx));
            }
            (self.pane_mut().preview, self.pane_mut().listing) = (preview, listing);
        }
    }

    /// Brings the disk up to date: each pane writes what is waiting in it.
    pub(super) fn flush(&mut self, cx: &mut Context<Self>) {
        self.each_pane(|this| {
            this.flush_one(cx);
        });
    }

    /// Another program (an agent, a sync tool) wrote the note while it was typed in: its changes
    /// join the typed text as one undo step. When both changed the same lines, its version is
    /// written next to the note, as a sync conflict is. False if that copy could not be written:
    /// the note is then not saved, so that nothing is lost.
    pub(super) fn take_outside(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let Ok(raw) = fs::read_to_string(path) else {
            return true;
        };
        let home = platform::revisions::home_of(path, self.vault.as_deref());
        let disk = platform::sidecar::display(home.as_ref(), path, &raw);
        if disk == self.pane().base {
            return true;
        }
        // Someone else writes in the note too: left empty, it is not this pane's to take away.
        self.pane_mut().fresh = false;
        let ours = self.pane().editor.read(cx).text().to_string();
        if disk != ours {
            match logic::merge::onto(&self.pane().base, &ours, &disk) {
                Some(edits) => self.pane().editor.update(cx, |e, cx| e.absorb(&edits, cx)),
                None => {
                    let date = date_name(today());
                    let copy = free_conflict_path(path, &date);
                    // The copy is the other version: its own text, and its pending changes beside it.
                    let (text, entries) = platform::sidecar::split(home.as_ref(), path, &disk, "");
                    let written = vault::write(&copy, &text).and_then(|()| match &home {
                        Some(home) => platform::sidecar::store(home, &copy, &entries),
                        None => Ok(()),
                    });
                    if let Err(e) = written {
                        let what = tr(
                            "Changed here and elsewhere, and the other version could not be kept:",
                            "Modifiée ici et ailleurs, et l'autre version n'a pas pu être gardée :",
                        );
                        self.say(
                            Tone::Failed,
                            format!(
                                "{what} « {} » : {}",
                                path.display(),
                                crate::lang::io_reason(&e)
                            ),
                            cx,
                        );
                        return false;
                    }
                    let what = tr(
                        "Changed here and elsewhere on the same lines: the other version is in",
                        "Modifiée ici et ailleurs sur les mêmes lignes : l'autre version est dans",
                    );
                    self.say(Tone::Info, format!("{what} {}", vault::stem(&copy)), cx);
                }
            }
        }
        self.pane_mut().base = disk;
        true
    }

    /// The pane's text to save. A comment typed in the earlier form is written in the new one, and
    /// the editor takes the new form too (one undo step).
    pub(super) fn migrated_text(&mut self, cx: &mut Context<Self>) -> String {
        let shown = self.pane().editor.read(cx).text().to_string();
        // One edit per comment: the cursors keep their places around the ones that do not move.
        let edits = markdown::migration_edits(&shown);
        if edits.is_empty() {
            return shown;
        }
        self.pane().editor.update(cx, |e, cx| e.absorb(&edits, cx));
        markdown::apply_edits(&shown, &edits)
    }

    /// Writes the pane's note to disk if it changed, on the UI thread. Debounced saves of an existing
    /// note run in the background (`flush_debounced`); this path remains for close, switch, rename,
    /// new notes and conflicts.
    pub(super) fn flush_one(&mut self, cx: &mut Context<Self>) -> bool {
        let done = self.flush_one_text(cx);
        self.count_unplaced_changes();
        done
    }

    fn flush_one_text(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pane().scratch {
            return self.flush_scratch(cx);
        }
        // A background save of this note is settled first, so that the file read below is the one it left.
        self.settle_saving(cx);
        let Some(root) = self.vault.clone() else {
            return !self.pane().dirty;
        };
        if !self.pane().dirty {
            return true;
        }
        // A new note with nothing written in it yet has no file, and gets none.
        if self.pane().path.is_none() && self.untouched(cx) {
            self.pane_mut().dirty = false;
            return true;
        }
        // Held until the note is written: a background save of it waits for this one.
        let guard = vault::save_lock();
        // Another device or program wrote the day's note since this one was started: both are one note.
        if let Some(place) = self.pane().day.map(|day| root.join(daily::path(day)))
            && self.pane().path.is_none()
            && place.is_file()
        {
            let pane = self.pane_mut();
            pane.base = pane.draft.clone();
            pane.path = Some(place);
            pane.fresh = false;
        }
        if let Some(path) = self.pane().path.clone()
            && !self.take_outside(&path, cx)
        {
            return false;
        }
        let shown = self.migrated_text(cx);
        // The file's text, and the pending changes that go beside it (none in the file itself).
        let home = self
            .pane()
            .path
            .as_deref()
            .and_then(|path| platform::revisions::home_of(path, Some(root.as_path())));
        let old_path = self.pane().path.clone();
        let (content, entries) = match &old_path {
            Some(path) => {
                platform::sidecar::split(home.as_ref(), path, &shown, &self.revision_author())
            }
            None => (shown.clone(), Vec::new()),
        };
        // A `#` title added or changed at the top: the file now bears its name. A daily note keeps the name
        // of its day, whatever its heading becomes, so that Today finds it.
        let keeps = match &old_path {
            Some(path) => daily::keeps_name(path.strip_prefix(&root).unwrap_or(path)),
            None => self.pane().day.is_some(),
        };
        let synced = !keeps
            && inkuno_logic::title::follows(
                self.pane().synced,
                self.pane().h1.as_deref(),
                &content,
            );
        self.pane_mut().synced = synced;
        // A title that renames the file (as `vault::save` decides it) is refused, with nothing
        // written, when the links to the old name would change a pending change.
        if let Some(current) = self.pane().path.clone()
            && self.pane().synced
        {
            let title = vault::title_of(&content);
            let old = vault::stem(&current);
            let renamed = current.with_file_name(format!("{title}.md"));
            if old != title
                && !renamed.exists()
                && self.links_pending(&current, &old, &title, Some(&shown), cx)
            {
                return false;
            }
        }
        let dir = self.pane().new_dir.as_deref().unwrap_or(&root);
        let place = match (&old_path, self.pane().day) {
            (None, Some(day)) => Some(root.join(daily::path(day))),
            _ => None,
        };
        // A daily note's folder can be missing: it is made with its first note, and goes with it when another
        // device dropped the note open here. Made (again), outer first. Any other missing folder was moved or
        // deleted by someone: the save fails, and says so.
        let folder = place
            .as_deref()
            .or(old_path.as_deref().filter(|_| keeps))
            .and_then(Path::parent)
            .filter(|dir| root.is_dir() && !dir.exists());
        let made: Vec<PathBuf> = folder
            .iter()
            .flat_map(|dir| dir.ancestors())
            .take_while(|dir| dir.starts_with(&root) && !dir.exists())
            .map(Path::to_path_buf)
            .collect();
        let ready = folder.map_or(Ok(()), fs::create_dir_all);
        let written = ready.and_then(|()| match &place {
            Some(place) => vault::write(place, &content).map(|()| place.clone()),
            None => vault::save(
                dir,
                self.pane().path.as_deref(),
                self.pane().synced,
                &content,
            ),
        });
        self.pane_mut().made.extend(made.into_iter().rev());
        match written {
            Ok(path) => {
                // The changes follow the note to its name; the old list goes when the name changed.
                if let Some(home) = &home {
                    if old_path.as_ref().is_some_and(|old| *old != path) {
                        let _ = platform::sidecar::store(home, old_path.as_deref().unwrap(), &[]);
                    }
                    if let Err(e) = platform::sidecar::store(home, &path, &entries) {
                        self.say(
                            Tone::Failed,
                            format!("{}: {}", path.display(), crate::lang::io_reason(&e)),
                            cx,
                        );
                    }
                }
                self.pane_mut().dirty = false;
                drop(guard);
                self.saved(old_path, path, shown, content, cx);
            }
            Err(e) => {
                let name = self
                    .pane()
                    .path
                    .as_deref()
                    .map_or_else(|| vault::title_of(&content), vault::stem);
                self.say(
                    Tone::Failed,
                    format!(
                        "{} « {name} » : {}",
                        tr("Note not saved", "Note non enregistrée"),
                        crate::lang::io_reason(&e)
                    ),
                    cx,
                )
            }
        }
        cx.notify();
        !self.pane().dirty
    }

    /// After a note is written, its text as saved (`shown`, and `content` in the file): the list, the
    /// index and the links follow it. `old_path` is the file it had, which differs when it was renamed.
    pub(super) fn saved(
        &mut self,
        old_path: Option<PathBuf>,
        path: PathBuf,
        shown: String,
        content: String,
        cx: &mut Context<Self>,
    ) {
        let old = old_path;
        self.pane_mut().base = shown;
        self.calm();
        let (tags, links) = markdown::index(&content);
        // The text as it was last saved, to see which heading was renamed.
        let before = self
            .notes
            .iter()
            .find(|n| Some(&n.path) == old.as_ref())
            .map(|n| n.body.clone());
        self.notes
            .retain(|n| Some(&n.path) != old.as_ref() && n.path != path);
        let body: Arc<str> = Arc::from(content);
        self.notes.insert(
            0,
            Note {
                name: vault::stem(&path),
                tags: tags.into(),
                links: links.into(),
                aliases: markdown::aliases(&body).into(),
                mtime: SystemTime::now(),
                path: path.clone(),
                lower: logic::note::lowered(&body),
                body,
            },
        );
        if old.as_ref() != Some(&path) {
            // Renamed by its title, the note keeps its icon.
            if let Some(icon) = old.as_ref().and_then(|old| self.icons.remove(old)) {
                self.icons.insert(path.clone(), icon);
                self.save_icons(cx);
            }
            self.recent.retain(|p| Some(p) != old.as_ref());
            self.touch(&path);
            self.nav.reveal(&path);
            self.pane_mut().path = Some(path.clone());
            self.push_names(cx);
            self.push_dirs(cx);
        }
        if let Some(before) = before {
            self.follow_heading(&path, &before, &self.notes[0].body.clone(), cx);
        }
    }

    pub(super) fn on_editor_event(
        &mut self,
        editor: &Entity<Editor>,
        event: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pane) = self.panes.iter().position(|pane| pane.editor == *editor) else {
            return;
        };
        // A gesture made in a note (followed link, menu, replacement) applies to its pane;
        // typing, though, may come from elsewhere (a board card, a list cell).
        if !matches!(event, EditorEvent::Changed) {
            self.active = pane;
        }
        match event {
            EditorEvent::CommentAt(at) => self.comment_clicked(*at, window, cx),
            EditorEvent::CommentStarted { inside, noted } => {
                self.comment_started(editor, *inside, noted.clone(), window, cx)
            }
            EditorEvent::Changed => {
                self.in_pane(pane, |this| {
                    this.keep_preview();
                    this.pane_mut().dirty = true;
                });
                self.schedule_save(cx);
            }
            EditorEvent::Open(link) => self.follow(link, window, cx),
            EditorEvent::OpenAside(link) => match link {
                Link::Wiki(name) => match self.wiki_path(name) {
                    Some(path) => self.open_aside(&path, window, cx),
                    None => self.follow(link, window, cx),
                },
                _ => self.follow(link, window, cx),
            },
            EditorEvent::OpenAt(target, aside) => self.open_at(target, *aside, window, cx),
            EditorEvent::Menu(at, link, commented, keys, change) => {
                let chosen = keys.then_some(0);
                self.show_menu(
                    nav::Menu {
                        at: *at,
                        text: Some(link.clone()),
                        commented: *commented,
                        change: *change,
                        chosen,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            }
            EditorEvent::BlockMenu(at) => {
                self.show_menu(
                    nav::Menu {
                        at: *at,
                        text: Some(None),
                        block: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            }
            // The diagram, formula or picture takes the note's place; Escape returns to it.
            EditorEvent::View(source) => self.show_figure(source.clone(), window, cx),
            // A message of the note, shown once while it is not already on screen.
            EditorEvent::Notice(text) => {
                if !self.toasts.iter().any(|toast| toast.text == *text) {
                    self.say(Tone::Info, text.clone(), cx);
                }
            }
            // The comment's line is asked by a prompt of the shell, which then writes it in the note.
            EditorEvent::AskChangeComment(change) => {
                self.ask_change_comment(editor.clone(), change.clone(), window, cx)
            }
        }
    }

    /// Follows a link in the note: the address in the browser, the tag in the palette, the note.
    /// Footnotes navigate inside the note (see `Editor::footnote_target`) and never reach this.
    pub(super) fn follow(&mut self, link: &Link, window: &mut Window, cx: &mut Context<Self>) {
        match link {
            Link::Footnote(_) => {}
            Link::Url(url) => cx.open_url(url),
            Link::Tag(tag) => self.open_palette(&format!("#{tag}"), window, cx),
            // A folder reads as a list page, when no note bears its name.
            Link::Wiki(name)
                if self.wiki_path(name).is_none() && self.wiki_file(name).is_none() =>
            {
                match self.wiki_dir(name) {
                    Some(dir) => self.open_listing(dir, window, cx),
                    None => self.open_wiki(name, window, cx),
                }
            }
            Link::Wiki(name) => self.open_wiki(name, window, cx),
            Link::Note { path, anchor } => self.follow_note(path, anchor.as_deref(), window, cx),
            Link::Heading(anchor) => self.jump_to_heading(anchor, cx),
        }
    }

    /// Opens the note a relative link names, at its heading when it has one. Resolved from the note
    /// shown (the vault root for an unsaved one); a note that is not in the vault is not created.
    fn follow_note(
        &mut self,
        address: &str,
        anchor: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        let from = self.place().unwrap_or_else(|| root.join("New.md"));
        let target = logic::wiki::note_at(&root, &from, address);
        if !self.notes.iter().any(|n| n.path == target) {
            // Not a note of the vault: the file as written, when it is on disk. A PDF or a picture
            // opens the way the file list opens it; a note or a document outside the vault (a link
            // to `../../Cloud Documents/…`, beside the vault) too; a folder of the vault reads as its
            // list page, any other folder opens in the system's file manager.
            let file = logic::wiki::file_at(&root, &from, address);
            let note = file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"));
            if file.is_file()
                && (note
                    || vault::is_image(&file)
                    || vault::is_table(&file)
                    || vault::is_attachment(&file))
            {
                return self.open(&file, window, cx);
            }
            if file.is_dir() && file.starts_with(&root) {
                return self.open_listing(file, window, cx);
            }
            // Any other file (a Pages or Word document) or folder: the system's application.
            if file.exists() {
                #[cfg(test)]
                self.opened.push(file.clone());
                #[cfg(not(test))]
                cx.open_with_system(&file);
                return;
            }
            // The day of an `@` date whose note is not written yet.
            let day = target.strip_prefix(&root).ok().and_then(daily::day_at);
            if let Some(date) = day {
                return self.open_day(date, window, cx);
            }
            let shown = address.to_string();
            return self.say(
                Tone::Failed,
                format!(
                    "{} « {shown} »",
                    tr("Note not found:", "Note introuvable :")
                ),
                cx,
            );
        }
        self.open(&target, window, cx);
        if let Some(anchor) = anchor {
            self.jump_to_heading(anchor, cx);
        }
    }

    /// Scrolls the shown note to its heading `anchor` (GitHub's slug, see `markdown::heading_at`).
    fn jump_to_heading(&mut self, anchor: &str, cx: &mut Context<Self>) {
        let at = markdown::heading_at(self.pane().editor.read(cx).text(), anchor);
        if let Some(at) = at {
            self.pane().editor.update(cx, |e, cx| e.jump(at, true, cx));
        }
    }

    /// Opens the note of a link to a heading, scrolled to what it points at: the heading,
    /// the block (a note comes back from there with Alt+Left, like after any link).
    pub(super) fn open_at(
        &mut self,
        target: &wiki::Target,
        aside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (aside, self.wiki_path(&target.note)) {
            (true, Some(path)) => self.open_aside(&path, window, cx),
            _ => self.open_wiki(&target.note, window, cx),
        }
        let anchor = target.anchor.clone();
        let at = self.pane().editor.read(cx).text();
        let at = wiki::position(at, &anchor).filter(|_| anchor != wiki::Anchor::Whole);
        if let Some(at) = at {
            self.pane().editor.update(cx, |e, cx| e.jump(at, true, cx));
        }
    }

    /// The vault file (picture, table, attachment) that `[[name.ext]]` points to, case-insensitive.
    pub(super) fn wiki_file(&self, name: &str) -> Option<PathBuf> {
        let wanted = name.to_lowercase();
        self.images
            .iter()
            .find(|path| {
                path.file_name()
                    .is_some_and(|n| n.to_string_lossy().to_lowercase() == wanted)
            })
            .cloned()
    }

    /// The vault folder that `[[Name]]` points to, except the templates folder.
    pub(super) fn wiki_dir(&self, name: &str) -> Option<PathBuf> {
        let (root, wanted) = (self.vault.as_ref()?, name.to_lowercase());
        self.dirs
            .iter()
            .find(|dir| {
                !vault::in_templates(root, &dir.join("x"))
                    && dir
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().to_lowercase() == wanted)
            })
            .cloned()
    }

    /// Today's daily note (`open_day`).
    pub(super) fn open_today(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_day(today(), window, cx);
    }

    /// The daily note of `date`, when it is written (`logic::daily::find`). The disk is asked too: a note
    /// a sync tool just brought is not in the list yet.
    pub(super) fn daily_note(&self, date: markdown::Date) -> Option<PathBuf> {
        let root = self.vault.as_ref()?;
        let listed = self
            .notes
            .iter()
            .filter_map(|n| n.path.strip_prefix(root).ok());
        let listed = daily::find(listed, date).map(|path| root.join(path));
        let own = root.join(daily::path(date));
        match listed {
            // Named as the list names it: `journal/` is the same folder on a Mac, and a tab may show it.
            Some(path) if path.is_file() && (daily::is_place(&path, date) || !own.is_file()) => {
                Some(path)
            }
            _ => own.is_file().then_some(own),
        }
    }

    /// The file of the active tab's note, or the one its first save will make: a daily note's in `Journal/`, the
    /// one a `[[link]]` or the palette named. What is linked or dropped in the note is written from there. `None`
    /// for a new note with no name yet.
    pub(super) fn place(&self) -> Option<PathBuf> {
        let pane = self.pane();
        let root = self.vault.as_ref()?;
        pane.path.clone().or_else(|| match pane.day {
            Some(day) => Some(root.join(daily::path(day))),
            None if pane.scratch || pane.draft.trim().is_empty() => None,
            None => {
                let dir = pane.new_dir.as_ref().unwrap_or(root);
                Some(dir.join(format!("{}.md", vault::title_of(&pane.draft))))
            }
        })
    }

    /// Opens the daily note of `date`. One not written yet starts with its date as heading, and is filed in
    /// `Journal/` once something is typed in it.
    pub(super) fn open_day(
        &mut self,
        date: markdown::Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.vault.is_none() {
            return;
        }
        if let Some(path) = self.daily_note(date) {
            return self.open(&path, window, cx);
        }
        // Started in another tab, with nothing typed yet: that tab.
        let started = |pane: &Pane| pane.day == Some(date) && pane.path.is_none();
        if let Some(tab) = self.panes.iter().position(started) {
            // A picture or a list page may have been put over it.
            self.in_pane(tab, |this| {
                this.set_file(None, cx);
                this.pane_mut().listing = None;
            });
            return self.focus_pane(tab, window, cx);
        }
        self.fresh_tab(window, cx);
        self.new_note(daily::draft(date), cx);
        self.pane_mut().day = Some(date);
        self.push_dirs(cx);
        window.focus(&self.pane().editor.focus_handle(cx), cx);
    }

    /// The note a `[[link]]` points to: by its name first, otherwise by an alias in its
    /// front matter.
    pub(super) fn wiki_path(&self, name: &str) -> Option<PathBuf> {
        logic::wiki::resolve(&self.notes, name, |_| false).map(|note| note.path.clone())
    }

    pub(super) fn open_wiki(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.wiki_path(name).or_else(|| self.wiki_file(name)) {
            Some(path) => self.open(&path, window, cx),
            None if let Some(date) = daily::day_linked(name) => self.open_day(date, window, cx),
            None => {
                self.fresh_tab(window, cx);
                self.new_note(format!("# {name}\n\n"), cx);
                window.focus(&self.pane().editor.focus_handle(cx), cx);
            }
        }
    }
}

/// Where to write the other side's version of a conflicting note: next to it, as Dropbox and
/// Syncthing do (`inkuno_logic::names::conflict_name`), numbered when that name is taken: nothing is
/// overwritten.
fn free_conflict_path(path: &Path, date: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(inkuno_logic::names::free_conflict_name(&name, date, |n| {
        path.with_file_name(n).exists()
    }))
}

/// The folder an HTML page is served from, its own folder, when the page can be served from there.
/// Opening a page as a tab and restoring it at startup both use this test, so a restored page always
/// opens.
pub(super) fn html_page_root(file: &Path) -> Option<&Path> {
    let root = file.parent()?;
    platform::web::url_for(root, file).is_some().then_some(root)
}
