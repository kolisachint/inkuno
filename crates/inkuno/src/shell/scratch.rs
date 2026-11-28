//! Scratch notes (Ctrl+N): a raw thought in a tab, written as it is typed to the scratch folder
//! (`platform/scratch.rs`), never to the vault. Closing one with text asks what becomes of it:
//! kept as scratch (the default), moved into the vault, or discarded.

use super::*;

impl Shell {
    /// Ctrl+N: a scratch note in a tab of its own, the cursor in it. Nothing is filed: its file is
    /// made at its first text, in the scratch folder, and no vault is needed.
    pub(super) fn new_scratch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fresh_tab(window, cx);
        self.new_note(String::new(), cx);
        let pane = self.pane_mut();
        pane.scratch = true;
        pane.fresh = false;
        pane.synced = false;
        if self.nav.panel == Panel::Full {
            self.nav.panel = Panel::Split;
        }
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        self.settle_nav(window, cx);
    }

    /// A scratch note is written to its own file as it is typed, vault or not. Its file is made
    /// at its first text: a note left blank has none, and nothing is filed in the vault.
    pub(super) fn flush_scratch(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.pane().dirty {
            return true;
        }
        if let Some(path) = self.pane().path.clone()
            && !self.take_outside(&path, cx)
        {
            return false;
        }
        let shown = self.migrated_text(cx);
        let path = match self.pane().path.clone() {
            Some(path) => path,
            None if logic::scratch::is_blank(&shown) => {
                self.pane_mut().dirty = false;
                return true;
            }
            None => platform::scratch::new_path(),
        };
        // The file holds the note's own text; its pending changes wait beside it, in the scratch folder.
        let home = platform::revisions::Home::Scratch(platform::scratch::dir());
        let (content, entries) =
            platform::sidecar::split(Some(&home), &path, &shown, &self.revision_author());
        match platform::scratch::write(&path, &content) {
            Ok(()) => {
                if let Err(e) = platform::sidecar::store(&home, &path, &entries) {
                    self.say(
                        Tone::Failed,
                        format!("{}: {}", path.display(), crate::lang::io_reason(&e)),
                        cx,
                    );
                }
                let first = self.pane().path.is_none();
                let pane = self.pane_mut();
                pane.path = Some(path);
                pane.dirty = false;
                pane.base = shown;
                if first {
                    self.push_dirs(cx);
                }
                self.scratch_rev += 1;
                self.calm();
            }
            Err(e) => {
                let name = vault::stem(&path);
                self.say(
                    Tone::Failed,
                    format!(
                        "{} « {name} » : {}",
                        tr("Scratch note not saved", "Brouillon non enregistré"),
                        crate::lang::io_reason(&e)
                    ),
                    cx,
                )
            }
        }
        cx.notify();
        !self.pane().dirty
    }

    /// A scratch note left blank goes with its tab: its file is deleted, so no empty note stays.
    pub(super) fn drop_blank_scratch(&mut self, cx: &App) {
        let pane = self.pane();
        if !pane.scratch || !logic::scratch::is_blank(pane.editor.read(cx).text()) {
            return;
        }
        if let Some(path) = pane.path.clone() {
            let _ = fs::remove_file(path);
            self.scratch_rev += 1;
        }
    }

    /// Closing a scratch note with text asks what becomes of it, in a short list: Keep as scratch
    /// (the default, Enter) closes the tab and leaves the file; Keep in vault moves the note into
    /// the vault; Discard moves it to the scratch `.inkuno/trash`. Escape cancels the close.
    pub(super) fn ask_scratch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = logic::scratch::choices(self.vault.is_some());
        let options: Vec<String> = choices.iter().map(|c| c.label().to_string()).collect();
        let label = tr(
            "Scratch note: what becomes of it?",
            "Brouillon : que devient-il ?",
        );
        let theme = self.theme;
        let current = choices[0].label();
        let prompt = cx.new(|cx| Palette::choose(label, options, current, theme, cx));
        cx.subscribe_in(&prompt, window, move |this, asked, event, window, cx| {
            // Only the prompt that asked may answer: another palette may have taken its place.
            if this.palette.as_ref() != Some(asked) {
                return;
            }
            match event {
                PaletteEvent::Submit(text) => {
                    this.palette = None;
                    if let Some(choice) = choices.iter().copied().find(|c| c.label() == text) {
                        this.choose_scratch(choice, window, cx);
                    }
                }
                PaletteEvent::Dismiss => {
                    this.palette = None;
                    this.scratch_ask = None;
                    this.focus_pane(this.active, window, cx);
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        window.focus(&prompt.focus_handle(cx), cx);
        self.palette = Some(prompt);
        self.scratch_ask = Some(self.pane().editor.clone());
        cx.notify();
    }

    /// The choice made for the scratch note whose close was asked.
    fn choose_scratch(
        &mut self,
        choice: logic::scratch::Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use logic::scratch::Choice;
        let Some(editor) = self.scratch_ask.take() else {
            return;
        };
        let Some(tab) = self.panes.iter().position(|pane| pane.editor == editor) else {
            return;
        };
        self.focus_pane(tab, window, cx);
        match choice {
            Choice::Keep => _ = self.close_now(window, cx),
            Choice::Vault => _ = self.keep_in_vault(cx),
            Choice::Discard => self.discard_scratch(window, cx),
        }
    }

    /// Discard: the file goes to the scratch folder's `.inkuno/trash` (nothing is destroyed), and the tab
    /// with it. A file that cannot be moved keeps its tab and its text.
    pub(super) fn discard_scratch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.pane().path.clone() {
            match platform::scratch::trash(&path) {
                Ok(trashed) => self.trash_scratch_history(&path, &trashed, cx),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    let name = vault::stem(&path);
                    let what = tr("Not discarded", "Non jeté");
                    self.say(
                        Tone::Failed,
                        format!("{what} « {name} » : {}", crate::lang::io_reason(&e)),
                        cx,
                    );
                    return;
                }
                Err(_) => {}
            }
        }
        // Nothing is left to write: the tab closes without saving the text it had.
        let pane = self.pane_mut();
        pane.dirty = false;
        pane.path = None;
        self.close_now(window, cx);
    }

    /// Moves the scratch note of the active tab into the vault: under its title, in the folder the
    /// tree shows (else the vault root), saved as any new note is. The tab stays, now a note of the
    /// vault; the scratch file goes once the note is written. False, with a message, when it is not.
    pub(super) fn keep_in_vault(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(root) = self.vault.clone() else {
            return false;
        };
        if !self.pane().scratch {
            return false;
        }
        let dir = self.nav.target_dir().unwrap_or(root.clone());
        let scratch_file = self.pane().path.clone();
        let pane = self.pane_mut();
        (pane.scratch, pane.path, pane.new_dir) = (false, None, Some(dir));
        (pane.synced, pane.fresh, pane.dirty, pane.origin) = (true, false, true, None);
        if self.flush_one(cx) {
            // The history follows the note into the vault; a copy left behind by a failed delete
            // is no loss: the note is in the vault.
            if let Some(file) = scratch_file {
                let new = self.pane().path.clone();
                if let Some(new) = new
                    && let Err(e) = platform::revisions::move_along(Some(&root), &file, &new)
                {
                    self.fail(
                        tr("Revisions not moved", "Révisions non déplacées"),
                        &file,
                        e,
                        cx,
                    );
                }
                let _ = fs::remove_file(file);
            }
            self.pane_mut().new_dir = None;
            self.scratch_rev += 1;
            return true;
        }
        let pane = self.pane_mut();
        (pane.scratch, pane.path, pane.new_dir, pane.synced) = (true, scratch_file, None, false);
        false
    }
    /// The Scratch panel's rows: the scratch notes that have text, newest first, by their title.
    pub(super) fn scratch_rows(&self) -> Vec<nav::Row> {
        platform::scratch::list()
            .into_iter()
            .filter_map(|path| {
                let text = fs::read_to_string(&path).ok()?;
                (!logic::scratch::is_blank(&text)).then(|| nav::Row {
                    name: logic::scratch::title(&text),
                    path,
                    depth: 0,
                    dir: None,
                })
            })
            .collect()
    }

    /// A gesture on a scratch note of the panel (its menu, the keys): it is outside the vault, so
    /// its gestures are its own.
    pub(super) fn scratch_do(
        &mut self,
        what: nav::Do,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match what {
            nav::Do::Open => self.open_from_nav(path, window, cx),
            nav::Do::OpenAside => self.open_aside(path, window, cx),
            nav::Do::KeepInVault => {
                self.open_from_nav(path, window, cx);
                _ = self.keep_in_vault(cx);
            }
            nav::Do::Trash | nav::Do::DeleteScratch => {
                let all = self.targets(path);
                self.delete_scratch(&all, window, cx);
            }
            nav::Do::CopyPath => {
                cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()))
            }
            nav::Do::Reveal => cx.reveal_path(path),
            _ => {}
        }
        cx.notify();
    }

    /// A trashed scratch note's revisions go to the scratch folder's trash with it.
    fn trash_scratch_history(&mut self, path: &Path, trashed: &Path, cx: &mut Context<Self>) {
        if let Err(e) = platform::revisions::trash_along(None, path, trashed) {
            self.fail(
                tr("Revisions not moved", "Révisions non déplacées"),
                path,
                e,
                cx,
            );
        }
    }

    /// Deletes scratch notes, as Discard does: each goes to the scratch `.inkuno/trash`; an open one leaves
    /// with its tab, unsaved text included. A file that cannot be moved is said so.
    fn delete_scratch(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        for path in paths {
            if let Some(tab) = self.pane_showing(path) {
                self.focus_pane(tab, window, cx);
                self.discard_scratch(window, cx);
            } else {
                match platform::scratch::trash(path) {
                    Ok(trashed) => self.trash_scratch_history(path, &trashed, cx),
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        let what = tr("Not deleted", "Non supprimé");
                        let name = vault::stem(path);
                        self.say(
                            Tone::Failed,
                            format!("{what} « {name} » : {}", crate::lang::io_reason(&e)),
                            cx,
                        );
                    }
                    Err(_) => {}
                }
            }
        }
        self.nav.marked.clear();
        self.scratch_rev += 1;
        cx.notify();
    }
}
