//! The vault: choosing it, scanning and watching it, icons, backup, trash, terminal.

use super::*;
use std::sync::Arc;

impl Shell {
    /// Rereads the vault right away, without waiting for the watcher: what the merge wrote
    /// shows, each note keeping its cursor and scroll (`reload`).
    #[cfg(test)]
    pub(super) fn rescan(&mut self, root: &Path, cx: &mut Context<Self>) {
        let (notes, dirs, images, unreadable) = vault::rescan_full(root, &self.notes);
        self.unreadable = unreadable;
        self.sync(notes, dirs, images, cx);
    }

    /// Shows a file an agent asked for (`path` absolute), in a tab of its own, and brings the
    /// window to the front.
    pub(super) fn show_asked(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(root) = self.vault.clone() else {
            return Err("Inkuno has no vault open".into());
        };
        // The agent and the window may write the vault's path differently (a link, `/private` on macOS).
        let (Ok(canon_root), Ok(canon)) = (root.canonicalize(), path.canonicalize()) else {
            return Err(format!("no file at {}", path.display()));
        };
        let Ok(inside) = canon.strip_prefix(&canon_root) else {
            return Err(format!("Inkuno has another vault open: {}", root.display()));
        };
        self.open(&root.join(inside), window, cx);
        window.activate_window();
        Ok(())
    }

    /// Follows what other programs change in the vault: notes added,
    /// renamed, deleted, or modified while they are shown.
    ///
    /// The system reports changes (inotify, FSEvents…): the reread follows
    /// within a fraction of a second. A check reread still happens every
    /// 30 s, in case an event gets lost. Without a possible watcher (inotify
    /// limit reached, network folder), the vault's fingerprint is recomputed every
    /// 2 s.
    // ponytail: the fingerprint (names and dates, without reading the files) is computed off
    // the UI thread and never takes more than 0.5 % of a core: a big vault is
    // thus looked at less often (5,000 notes: every 5 s, or 100 s for the check).
    // Tests install no watcher: their clock is simulated.
    pub(super) fn watch(&mut self, cx: &mut Context<Self>) {
        // A revision written (`inkuno rev save`, another window) marks the Versions list stale and
        // redraws: nothing else is reread, the vault's files did not change.
        let history = Arc::new(vault::Signal::default());
        let revisions = history.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let raised = revisions
                    .wait(cx.background_executor().timer(Duration::from_secs(2)))
                    .await;
                // Each wake asks the shell whether it is still there: a closed window ends the task.
                let alive = this.update(cx, |this, cx| {
                    if raised {
                        this.versions_moved(cx);
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let changed = Arc::new(vault::Signal::default());
            let mut watched: Option<(PathBuf, Option<notify::RecommendedWatcher>)> = None;
            let mut last = None;
            let mut pause = Duration::from_secs(2);
            // Next watcher check.
            let mut next_check = Instant::now();
            loop {
                let live = watched.as_ref().is_some_and(|(_, w)| w.is_some());
                // With a watcher, the task sleeps until the system's signal; it still wakes up
                // every 2 s to see whether the vault changed.
                let notified = if live {
                    changed
                        .wait(cx.background_executor().timer(Duration::from_secs(2)))
                        .await
                } else {
                    cx.background_executor().timer(pause).await;
                    false
                };
                let Ok(state) = this.update(cx, |this, _| {
                    this.vault.clone().map(|root| (root, this.save_gen))
                }) else {
                    return;
                };
                let Some((root, generation)) = state else {
                    continue;
                };
                if watched.as_ref().map(|(r, _)| r) != Some(&root) {
                    let watcher = if cfg!(test) {
                        None
                    } else {
                        vault::watch(&root, changed.clone(), history.clone())
                    };
                    watched = Some((root.clone(), watcher));
                    next_check = Instant::now();
                }
                let live = watched.as_ref().is_some_and(|(_, w)| w.is_some());
                if live {
                    if !notified && Instant::now() < next_check {
                        continue;
                    }
                    if notified {
                        // A save or a sync often touches several
                        // files in a row: let the burst finish.
                        cx.background_executor()
                            .timer(Duration::from_millis(250))
                            .await;
                        changed.take();
                    }
                }
                let print_root = root.clone();
                let (took, print) = cx
                    .background_executor()
                    .spawn(async move {
                        let start = Instant::now();
                        let print = vault::fingerprint(&print_root);
                        (start.elapsed(), print)
                    })
                    .await;
                pause = Duration::from_secs(2).max(took * 200);
                next_check = Instant::now() + Duration::from_secs(30).max(took * 200);
                if last == Some((root.clone(), print)) {
                    continue;
                }
                // Only notes whose date changed are reread.
                let Ok(known) = this.update(cx, |this, _| this.notes.clone()) else {
                    return;
                };
                let scan_root = root.clone();
                let (notes, dirs, images, unreadable) = cx
                    .background_executor()
                    .spawn(async move { vault::rescan_full(&scan_root, &known) })
                    .await;
                let mut applied = false;
                this.update(cx, |this, cx| {
                    // A keystroke or a save during the read: try again on the next round.
                    if this.vault.as_ref() == Some(&root)
                        && this.save_gen == generation
                        && !this.panes.iter().any(|pane| pane.dirty)
                    {
                        // A conflict copy a sync tool left (Dropbox, Syncthing, another Inkuno) is
                        // settled first, while no note is being edited: the next round rereads
                        // what it wrote.
                        let (settled, waiting) = this.settle_copies(&root, &notes, true, cx);
                        if settled {
                            return;
                        }
                        this.unreadable = unreadable;
                        this.sync(notes, dirs, images, cx);
                        // A copy still being written is settled on a later round: the vault is
                        // read again then, even if nothing else changed.
                        if !waiting {
                            last = Some((root, print));
                        }
                        applied = true;
                    }
                })
                .ok();
                if !applied {
                    // With a watcher, the next round is the check: bring it closer.
                    next_check = Instant::now() + Duration::from_secs(1);
                }
            }
        })
        .detach();
    }

    /// Settles the conflict copies among `notes` (`platform::sync`), and tells what was done. A shown
    /// note that took changes to review is reread, so its marks show. With `wait_fresh`, a copy
    /// written in the last seconds is left for a later round (`platform::sync::SETTLE_AFTER`).
    /// Returns whether a file changed, and whether a copy was left for later.
    pub(super) fn settle_copies(
        &mut self,
        root: &Path,
        notes: &[Note],
        wait_fresh: bool,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        let copies: Vec<PathBuf> = notes
            .iter()
            .filter(|n| {
                logic::sync::target_of(&n.path.file_name().unwrap_or_default().to_string_lossy())
                    .is_some()
            })
            .map(|n| n.path.clone())
            .collect();
        let (paths, fresh): (Vec<PathBuf>, Vec<PathBuf>) = copies
            .into_iter()
            .partition(|path| !wait_fresh || !platform::sync::is_fresh(path));
        let waiting = !fresh.is_empty();
        if paths.is_empty() {
            return (false, waiting);
        }
        let settled: Vec<_> = platform::sync::settle_all(root, &paths, |_| false)
            .into_iter()
            .filter(|s| s.outcome != platform::sync::Outcome::Kept)
            .collect();
        if settled.is_empty() {
            return (false, waiting);
        }
        self.each_pane(|this| {
            if settled
                .iter()
                .any(|s| this.pane().path.as_ref() == Some(&s.note))
            {
                this.reload(cx);
            }
        });
        let text = match settled.as_slice() {
            [one] => {
                let name = vault::stem(&one.note);
                match one.outcome {
                    platform::sync::Outcome::Review(n) => format!(
                        "{} « {name} » : {n} {}",
                        tr(
                            "Changed on two devices on the same lines:",
                            "Modifiée sur deux appareils aux mêmes lignes :"
                        ),
                        tr("change(s) to review", "modification(s) à revoir"),
                    ),
                    platform::sync::Outcome::Merged => format!(
                        "{} « {name} »",
                        tr(
                            "Both versions of a sync conflict merged into",
                            "Les deux versions d'un conflit de synchronisation réunies dans"
                        )
                    ),
                    _ => format!(
                        "{} « {name} »",
                        tr(
                            "A sync conflict copy held nothing new, moved to the trash:",
                            "Une copie de conflit sans rien de neuf, mise à la corbeille :"
                        )
                    ),
                }
            }
            many => format!(
                "{} {}",
                many.len(),
                tr(
                    "sync conflicts settled: merged, or waiting as changes to review",
                    "conflits de synchronisation réglés : réunis, ou en modifications à revoir"
                )
            ),
        };
        self.say(Tone::Info, text, cx);
        cx.notify();
        (true, waiting)
    }

    /// Aligns the app with the vault as just reread.
    pub(super) fn sync(
        &mut self,
        notes: Vec<Note>,
        mut dirs: Vec<PathBuf>,
        mut images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        // Same notes, same tags, same links? Each reread note is compared with the one we had
        // under its path, without copying or sorting anything.
        let had: std::collections::HashMap<&Path, &Note> =
            self.notes.iter().map(|n| (n.path.as_path(), n)).collect();
        let same = notes.len() == had.len()
            && notes.iter().all(|n| {
                had.get(n.path.as_path())
                    .is_some_and(|o| o.tags == n.tags && o.links == n.links)
            });
        dirs.sort();
        self.dirs.sort();
        images.sort();
        self.images.sort();
        if !same || dirs != self.dirs || images != self.images {
            self.notes = notes;
            self.dirs = dirs;
            self.images = images;
            self.push_names(cx);
            cx.notify();
        } else {
            // No name, tag or link changed, but the text may have: search follows it.
            self.notes = notes;
        }
        // The tasks follow the text too: their index is rebuilt when the notes' dates changed.
        self.refresh_tasks(cx);
        self.each_pane(|this| {
            // The shown note was rewritten elsewhere: reread it. With no modification
            // pending here (the caller makes sure of it), nothing is lost.
            if let Some(path) = &this.pane().path
                && let Ok(text) = fs::read_to_string(path)
                && text != this.pane().editor.read(cx).text()
            {
                this.reload(cx);
            }
        });
    }

    pub(super) fn set_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_close_window(window, cx) {
            return;
        }
        // Another vault: a single pane, on a new note.
        self.panes.truncate(1);
        self.active = 0;
        self.groups = vec![Group::of(0)];
        (self.layout, self.zoomed) = (Node::default(), None);
        self.closed.clear();
        self.vault = Some(root.clone());
        // The scratch folder is the vault's from now on: the Scratch panel and the next note follow.
        platform::scratch::set_vault(Some(root.clone()));
        platform::scratch::clean_blank();
        self.scratch_rev += 1;
        self.assistant_reset(cx);
        self.lost = None;
        self.icons = vault::load_icons(&root);
        self.notes.clear();
        self.dirs.clear();
        self.images.clear();
        self.recent.clear();
        self.new_note(String::new(), cx);
        vault::save_config(&root, &[]);
        self.publish(cx);
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        // The index (names, tags) is built off the UI thread.
        cx.spawn(async move |this, cx| {
            let scan_root = root.clone();
            let (notes, dirs, images, unreadable) = cx
                .background_executor()
                .spawn(async move { vault::rescan_full(&scan_root, &[]) })
                .await;
            this.update(cx, |this, cx| {
                if this.vault.as_ref() == Some(&root) {
                    this.unreadable = unreadable;
                    this.notes = notes;
                    this.dirs = dirs;
                    this.images = images;
                    this.push_names(cx);
                    this.refresh_tasks(cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Creates the vault folder if it does not exist, then opens it: a folder already there is
    /// opened as is. A fresh folder (no note in it) is seeded with the welcome notes, and the
    /// first one is shown; nothing present is ever overwritten.
    pub(super) fn create_vault(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match fs::create_dir_all(&root) {
            Ok(()) => {
                let seeded = vault::seed_welcome(&root);
                self.set_vault(root, window, cx);
                match seeded.first() {
                    Some(first) => self.open(first, window, cx),
                    // A folder that already has notes opens on Home, as at launch.
                    None => self.open_home(window, cx),
                }
            }
            Err(e) => {
                let what = tr("Cannot create the vault", "Impossible de créer le coffre");
                self.say(
                    Tone::Failed,
                    format!("{what} {} : {}", root.display(), crate::lang::io_reason(&e)),
                    cx,
                );
            }
        }
    }

    /// Asks for a folder, then opens it as `open_folder` says.
    pub(super) fn choose_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_folder(false, window, cx)
    }

    /// Asks for a folder, then opens it in a window of its own (`open_folder`).
    pub(super) fn choose_vault_in_new_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_folder(true, window, cx)
    }

    fn ask_folder(&mut self, new_window: bool, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Use this vault", "Choisir ce coffre").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(root) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| {
                    this.open_folder(root, new_window, window, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// Opens `root` as a folder chosen in the window. A window that already shows it comes to the
    /// front; a folder goes to a window of its own when asked for (`new_window`), or when the setting
    /// says so and this window has a folder; otherwise this window takes it in place.
    pub(super) fn open_folder(
        &mut self,
        root: PathBuf,
        new_window: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .vault
            .as_deref()
            .is_some_and(|vault| vault::same_file(vault, &root))
        {
            window.activate_window();
            return;
        }
        if windows::focus_folder(&root, cx) {
            return;
        }
        if new_window || (self.prefs.folder_in_new_window() && self.vault.is_some()) {
            windows::open_folder(root, cx);
        } else {
            self.set_vault(root, window, cx);
            // Another folder opens on Home, as at launch.
            self.open_home(window, cx);
        }
    }

    pub(super) fn push_names(&mut self, cx: &mut Context<Self>) {
        self.push_names_to(0..self.panes.len(), cx);
    }

    /// The same, to some tabs only: a new tab gets them without the others laying out again.
    pub(super) fn push_names_to(&mut self, tabs: std::ops::Range<usize>, cx: &mut Context<Self>) {
        // Aliases are offered after `[[` like names.
        let names: std::rc::Rc<[String]> = self
            .notes
            .iter()
            .map(|n| n.name.clone())
            .chain(self.notes.iter().flat_map(|n| n.aliases.iter().cloned()))
            .collect();
        let targets: std::rc::Rc<[(String, PathBuf)]> = self
            .notes
            .iter()
            .flat_map(|n| {
                std::iter::once(n.name.clone())
                    .chain(n.aliases.iter().cloned())
                    .map(|name| (name, n.path.clone()))
            })
            .collect();
        let pictures = vault::pictures(&self.images);
        // The HTML pages, offered after `[[` (the backlink) with the notes and pictures.
        let pages: Vec<PathBuf> = self
            .images
            .iter()
            .filter(|p| platform::viewer::is_html(p.as_path()))
            .cloned()
            .collect();
        for pane in &self.panes[tabs] {
            pane.editor.update(cx, |e, _| {
                e.set_notes(names.clone());
                e.set_targets(targets.clone());
                e.set_images(&pictures);
                e.set_pages(&pages);
            });
        }
    }

    /// Tells the editor where to look for images: next to the note, then in the vault.
    pub(super) fn push_dirs(&mut self, cx: &mut Context<Self>) {
        let note_dir = self
            .pane()
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let dirs = note_dir.into_iter().chain(self.vault.clone()).collect();
        // A note of the vault (not a template): dropped files go to its `Attachments/` folder.
        let attach = self.vault.clone().and_then(|root| {
            let path = self.pane().path.clone()?;
            if vault::in_templates(&root, &path) {
                return None;
            }
            let rel = path.strip_prefix(&root).ok()?.to_str()?.replace('\\', "/");
            Some((root, rel))
        });
        self.pane().editor.update(cx, |e, _| {
            e.set_dirs(dirs);
            e.set_attach(attach);
        });
    }

    /// Puts the note at the head of the recent ones and saves the list.
    pub(super) fn touch(&mut self, path: &Path) {
        // A scratch note is no vault note: the recent list keeps to the vault.
        if platform::scratch::holds(path) {
            return;
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(200);
        if let Some(root) = &self.vault {
            vault::save_config(root, &self.recent);
        }
    }

    /// The notes, from the most recently opened to the oldest; those never
    /// opened follow, by modification date.
    pub(super) fn by_recency(&self) -> Vec<&Note> {
        // The rank of each recent note, found in one go: no list reread for each note.
        let rank: std::collections::HashMap<&Path, usize> = self
            .recent
            .iter()
            .enumerate()
            .rev()
            .map(|(i, p)| (p.as_path(), i))
            .collect();
        let mut notes: Vec<&Note> = self.notes.iter().collect();
        notes.sort_by_cached_key(|n| rank.get(n.path.as_path()).copied().unwrap_or(usize::MAX));
        notes
    }

    /// Gives icon `icon` to the note, file or folder `path`; `None` removes it.
    pub(super) fn set_icon(&mut self, path: PathBuf, icon: Option<&str>, cx: &mut Context<Self>) {
        match icon {
            Some(icon) => self.icons.insert(path, icon.to_string()),
            None => self.icons.remove(&path),
        };
        self.save_icons(cx);
    }

    pub(super) fn save_icons(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = &self.vault
            && let Err(e) = vault::save_icons(root, &self.icons)
        {
            self.say(
                Tone::Failed,
                format!(
                    "{} : {}",
                    tr("Icons not saved", "Icônes non enregistrées"),
                    crate::lang::io_reason(&e)
                ),
                cx,
            );
        }
        cx.notify();
    }

    /// Opens the system terminal in the vault, or says it found none.
    pub(super) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        if !vault::open_terminal(&root) {
            let hint = tr(
                "No terminal found: name yours in $TERMINAL",
                "Aucun terminal trouvé : nommer le vôtre dans $TERMINAL",
            );
            self.say(Tone::Failed, hint, cx);
        }
    }

    /// Vault backup: asks where to put it.
    pub(super) fn choose_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Save the backup here", "Enregistrer la sauvegarde ici").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(dir) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.backup_to(dir, cx)).ok();
            }
        })
        .detach();
    }

    /// Writes into `dir`, in the background, the dated archive of the whole vault, then says where it is.
    pub(super) fn backup_to(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        self.flush(cx);
        self.say(
            Tone::Busy,
            tr("Backing up the vault…", "Sauvegarde du coffre…"),
            cx,
        );
        let date = date_name(today());
        cx.spawn(async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move { vault::backup(&root, &dir, &date) })
                .await;
            this.update(cx, |this, cx| match done {
                Ok(to) => this.say(
                    Tone::Done,
                    format!(
                        "{} {}",
                        tr("Backup saved:", "Sauvegarde enregistrée :"),
                        to.display()
                    ),
                    cx,
                ),
                Err(e) => this.say(
                    Tone::Failed,
                    format!(
                        "{} : {}",
                        tr("Backup failed", "Sauvegarde impossible"),
                        crate::lang::io_reason(&e)
                    ),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }

    /// The folder the trash and revision gestures of the palette act on: the vault, or the scratch
    /// folder while no vault is open.
    pub(super) fn folder_in_use(&self) -> PathBuf {
        self.vault.clone().unwrap_or_else(platform::scratch::dir)
    }

    /// A confirmation before a deletion, in a short list: the destructive choice named by `yes`, and
    /// Cancel (the default, Enter). Escape cancels too. Empty Trash, Purge Revisions and Clear history
    /// are the only gestures that delete files, and each goes through here.
    pub(super) fn ask_destroy(
        &mut self,
        label: String,
        yes: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_yes: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let cancel = tr("Cancel", "Annuler").to_string();
        let theme = self.theme;
        let options = vec![yes.clone(), cancel.clone()];
        let prompt = cx.new(|cx| Palette::choose(&label, options, &cancel, theme, cx));
        let mut on_yes = Some(on_yes);
        cx.subscribe_in(&prompt, window, move |this, asked, event, window, cx| {
            if this.palette.as_ref() != Some(asked) {
                return;
            }
            match event {
                PaletteEvent::Submit(text) => {
                    this.palette = None;
                    this.focus_note(window, cx);
                    if *text == yes
                        && let Some(run) = on_yes.take()
                    {
                        run(this, window, cx);
                    }
                }
                PaletteEvent::Dismiss => {
                    this.palette = None;
                    this.focus_note(window, cx);
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        window.focus(&prompt.focus_handle(cx), cx);
        self.palette = Some(prompt);
        cx.notify();
    }

    /// Empty Trash (palette, the trash list, Settings → Files): asks, naming how many items go, then
    /// deletes the trash of `folder` for good, with the histories and pending changes it kept.
    pub(super) fn empty_trash(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The listing the confirmation names: only these paths go, anything trashed after stays.
        let items = vault::trashed(&folder);
        if items.is_empty() {
            return self.say(
                Tone::Info,
                tr("The trash is empty", "La corbeille est vide"),
                cx,
            );
        }
        let label = format!(
            "{} {}",
            tr(
                "Empty the trash? It cannot be undone:",
                "Vider la corbeille ? C'est définitif :"
            ),
            vault::shown(&logic::trash::dir(&folder))
        );
        let yes = format!(
            "{} {} {}",
            tr("Delete", "Supprimer"),
            items.len(),
            tr("items for good", "éléments pour toujours")
        );
        self.ask_destroy(
            label,
            yes,
            window,
            cx,
            move |this, _, cx| match vault::empty_trash(&folder, &items) {
                Ok(n) => this.say(
                    Tone::Done,
                    format!(
                        "{n} {}",
                        tr(
                            "items deleted from the trash",
                            "éléments supprimés de la corbeille"
                        )
                    ),
                    cx,
                ),
                Err(e) => this.say(
                    Tone::Failed,
                    format!(
                        "{} : {}",
                        tr(
                            "The trash was not emptied",
                            "La corbeille n'a pas été vidée"
                        ),
                        crate::lang::io_reason(&e)
                    ),
                    cx,
                ),
            },
        );
    }

    /// Purge Revisions (palette, Settings → Files): asks, naming how many versions go, then deletes
    /// every saved version of `folder`, and the histories of its trashed notes. The notes stay.
    pub(super) fn purge_revisions(
        &mut self,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = platform::revisions::count_versions(&folder.join(logic::revision::DIR))
            .unwrap_or(0)
            + platform::revisions::count_versions(&logic::trash::revision_bin(&folder))
                .unwrap_or(0);
        if count == 0 {
            return self.say(
                Tone::Info,
                tr(
                    "There are no saved versions",
                    "Il n'y a aucune version enregistrée",
                ),
                cx,
            );
        }
        let label = format!(
            "{} {}",
            tr(
                "Purge the versions of every note? The notes stay, it cannot be undone:",
                "Purger les versions de toutes les notes ? Les notes restent, c'est définitif :"
            ),
            vault::shown(&folder)
        );
        let yes = format!(
            "{} {count} {}",
            tr("Delete", "Supprimer"),
            tr("versions for good", "versions pour toujours")
        );
        self.ask_destroy(
            label,
            yes,
            window,
            cx,
            move |this, _, cx| match platform::revisions::purge(&folder) {
                Ok(n) => {
                    this.say(
                        Tone::Done,
                        format!("{n} {}", tr("versions deleted", "versions supprimées")),
                        cx,
                    );
                    this.versions_moved(cx);
                }
                Err(e) => this.say(
                    Tone::Failed,
                    format!(
                        "{} : {}",
                        tr(
                            "The versions were not purged",
                            "Les versions n'ont pas été purgées"
                        ),
                        crate::lang::io_reason(&e)
                    ),
                    cx,
                ),
            },
        );
    }

    /// Settings → Files: the folder of the scratch notes, chosen in a folder dialog. It is read when
    /// Inkuno starts, so the notes already in the old folder stay there until then.
    pub(super) fn choose_scratch_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Use this folder", "Choisir ce dossier").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(dir) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| {
                    this.set_scratch_folder(dir.to_string_lossy().into_owned(), window, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// Saves the scratch folder setting (`""`: the default folder) and says when it takes effect.
    /// The home folder, the disk root and the open vaults are refused, with an error.
    pub(super) fn set_scratch_folder(
        &mut self,
        dir: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !dir.is_empty() {
            let path = PathBuf::from(&dir);
            let home = std::env::var_os("HOME").map(PathBuf::from);
            let mut vaults = self.vault.clone().into_iter().collect::<Vec<_>>();
            vaults.extend(windows::folders(cx));
            if platform::scratch::refused(&path, home.as_deref(), &vaults) {
                self.say(
                    Tone::Failed,
                    tr(
                        "The scratch folder cannot be your home folder, the disk root or an open vault",
                        "Le dossier des brouillons ne peut pas être votre dossier personnel, la racine du disque ou un coffre ouvert",
                    ),
                    cx,
                );
                return;
            }
        }
        self.edit_prefs(window, cx, |p| p.scratch = dir);
        self.say(
            Tone::Info,
            tr(
                "The scratch folder changes the next time Inkuno starts",
                "Le dossier des brouillons change au prochain lancement d'Inkuno",
            ),
            cx,
        );
    }

    /// Vault trash: the list of what it holds, its first row empties it (after a confirmation); Enter
    /// on an item puts it back at the vault root, where the file watcher finds it.
    pub(super) fn open_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else {
            return;
        };
        let found = vault::trashed(&root);
        if found.is_empty() {
            return self.say(
                Tone::Info,
                tr("The trash is empty", "La corbeille est vide"),
                cx,
            );
        }
        let empty = format!(
            "{} ({})",
            tr("Empty the trash…", "Vider la corbeille…"),
            found.len()
        );
        let names = std::iter::once(empty)
            .chain(found.iter().map(|p| {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }))
            .collect();
        let theme = self.theme;
        let palette = cx.new(|cx| {
            Palette::choose(
                tr("Restore from the trash", "Restaurer depuis la corbeille"),
                names,
                "",
                theme,
                cx,
            )
        });
        cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            if matches!(event, PaletteEvent::Preview(_)) {
                return;
            }
            let picked = palette.read(cx).chosen();
            if picked == Some(0) && matches!(event, PaletteEvent::Submit(_)) {
                this.palette = None;
                this.empty_trash(root.clone(), window, cx);
                return;
            }
            let chosen = picked
                .and_then(|i| found.get(i.wrapping_sub(1)))
                .filter(|_| matches!(event, PaletteEvent::Submit(_)));
            match chosen.map(|path| vault::restore(&root, path)) {
                Some(Ok(to)) => {
                    let name = to
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    if let Some(from) = chosen {
                        let moved = platform::revisions::restore_along(Some(&root), from, &to);
                        if let Err(e) = moved {
                            this.fail(
                                tr("Revisions not put back", "Révisions non remises"),
                                &to,
                                e,
                                cx,
                            );
                        }
                    }
                    this.say(
                        Tone::Done,
                        format!("{} {name}", tr("Restored:", "Restauré :")),
                        cx,
                    );
                }
                Some(Err(e)) => this.say(
                    Tone::Failed,
                    format!(
                        "{} : {}",
                        tr("Not restored", "Restauration impossible"),
                        crate::lang::io_reason(&e)
                    ),
                    cx,
                ),
                None => {}
            }
            this.palette = None;
            window.focus(&this.pane().editor.focus_handle(cx), cx);
            cx.notify();
        })
        .detach();
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }
}
