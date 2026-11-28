//! Versions of a note (`Save a version`, `Ctrl+Alt+S`): the text as it is now becomes a revision of
//! the note's history (`platform/revisions.rs`), with the author and an optional line on what
//! changed. Nothing is saved when the text is the latest revision's already.

use super::*;
use crate::logic::revision;
use crate::platform::revisions::{self as history, Saved};

impl Shell {
    /// `Save a version`: asks for a line on what changed (Enter skips it, Escape cancels), then saves
    /// the note's text as a new revision. When the text is the latest revision's, says so and asks
    /// nothing.
    pub(super) fn save_revision(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A comparison is never saved: it is a read-only view of a version against the note.
        if self.pane().editor.read(cx).is_readonly() {
            return self.say(
                Tone::Info,
                tr(
                    "This is a comparison: it cannot be saved as a version.",
                    "Ceci est une comparaison : elle ne peut pas être enregistrée comme version.",
                ),
                cx,
            );
        }
        if !self.flush_one(cx) {
            return;
        }
        let Some(path) = self.pane().path.clone() else {
            return self.say(
                Tone::Info,
                tr(
                    "Nothing to save yet: write something first",
                    "Rien à enregistrer : écrivez d'abord",
                ),
                cx,
            );
        };
        let Some(home) = history::home_of(&path, self.vault.as_deref()) else {
            return self.say(
                Tone::Failed,
                tr(
                    "This note has no history: it is not in the vault",
                    "Cette note n'a pas d'historique : elle n'est pas dans le coffre",
                ),
                cx,
            );
        };
        // A version is the note's own text: its pending changes are not in it.
        let shown = self.pane().editor.read(cx).text().to_string();
        let text = platform::sidecar::split(Some(&home), &path, &shown, "").0;
        match history::latest(&home, &path) {
            Ok(Some(last)) if last.text == text => {
                return self.say(
                    Tone::Info,
                    format!(
                        "{} {}",
                        tr(
                            "Nothing changed since revision",
                            "Rien n'a changé depuis la version"
                        ),
                        last.number
                    ),
                    cx,
                );
            }
            Ok(_) => {}
            Err(e) => return self.fail(tr("Not saved", "Non enregistré"), &path, e, cx),
        }
        let (theme, label) = (
            self.theme,
            tr(
                "What changed or was decided? (Enter to skip)",
                "Qu'est-ce qui a changé ou été décidé ? (Entrée pour passer)",
            ),
        );
        let prompt = cx.new(|cx| Palette::prompt(label, "", theme, cx));
        cx.subscribe_in(&prompt, window, move |this, asked, event, window, cx| {
            // Only the prompt that asked may answer: another palette may have taken its place.
            if this.palette.as_ref() != Some(asked) {
                return;
            }
            match event {
                PaletteEvent::Submit(memo) => {
                    this.palette = None;
                    window.focus(&this.pane().editor.focus_handle(cx), cx);
                    this.write_revision(&path, memo, cx);
                }
                PaletteEvent::Dismiss => {
                    this.palette = None;
                    window.focus(&this.pane().editor.focus_handle(cx), cx);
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

    /// Clear history (palette, the Versions panel): asks, naming how many versions go, then deletes
    /// every saved version of the note. The note itself and its trashed copies are not touched.
    pub(super) fn clear_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.versions_note() else {
            return;
        };
        let Some(home) = history::home_of(&note, self.vault.as_deref()) else {
            return self.say(
                Tone::Info,
                tr(
                    "This note has no history: it is not in the vault",
                    "Cette note n'a pas d'historique : elle n'est pas dans le coffre",
                ),
                cx,
            );
        };
        let count = home
            .folder(&note)
            .map_or(0, |folder| history::count_versions(&folder).unwrap_or(0));
        if count == 0 {
            return self.say(
                Tone::Info,
                tr(
                    "This note has no saved versions",
                    "Cette note n'a aucune version enregistrée",
                ),
                cx,
            );
        }
        let label = format!(
            "{} {}",
            tr(
                "Clear the history of this note? The note stays, it cannot be undone:",
                "Effacer l'historique de cette note ? La note reste, c'est définitif :"
            ),
            vault::stem(&note)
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
            move |this, _, cx| match history::clear(&home, &note) {
                Ok(n) => {
                    this.versions_moved(cx);
                    this.say(
                        Tone::Done,
                        format!("{n} {}", tr("versions deleted", "versions supprimées")),
                        cx,
                    );
                }
                Err(e) => this.fail(
                    tr("History not cleared", "Historique non effacé"),
                    &note,
                    e,
                    cx,
                ),
            },
        );
    }

    /// Writes the revision of the note at `path`, its text as its tab shows it now, and says what
    /// became of it.
    fn write_revision(&mut self, path: &Path, memo: &str, cx: &mut Context<Self>) {
        // The Versions panel lists the new version when it is next drawn.
        self.versions_stale = true;
        let Some(home) = history::home_of(path, self.vault.as_deref()) else {
            return;
        };
        // A version is the note's own text: its pending changes are not in it.
        let shown = match self.pane_showing(path) {
            Some(tab) => self.panes[tab].editor.read(cx).text().to_string(),
            None => match fs::read_to_string(path) {
                Ok(disk) => platform::sidecar::display(Some(&home), path, &disk),
                Err(e) => return self.fail(tr("Not saved", "Non enregistré"), path, e, cx),
            },
        };
        let text = platform::sidecar::split(Some(&home), path, &shown, "").0;
        let memo = Some(memo.trim()).filter(|m| !m.is_empty());
        let author = self.revision_author();
        match history::save(&home, path, &author, memo, &text, history::now()) {
            Ok(Saved::Made { number, .. }) => self.say(
                Tone::Done,
                format!(
                    "{} {number} {}",
                    tr("Revision", "Version"),
                    tr("saved", "enregistrée")
                ),
                cx,
            ),
            Ok(Saved::Unchanged { latest }) => self.say(
                Tone::Info,
                format!(
                    "{} {latest}",
                    tr(
                        "Nothing changed since revision",
                        "Rien n'a changé depuis la version"
                    )
                ),
                cx,
            ),
            Err(e) => self.fail(tr("Not saved", "Non enregistré"), path, e, cx),
        }
    }

    /// The author of the revisions made here: the setting, else `INKUNO_AUTHOR`, else the system
    /// user name, else `unknown`.
    pub(super) fn revision_author(&self) -> String {
        Self::author_named(&self.prefs.author)
    }

    /// The author for the setting `setting` (the one in the Editor page; empty for none), as `revision_author`.
    pub(super) fn author_named(setting: &str) -> String {
        match revision::clean_author(setting) {
            name if !name.is_empty() => name,
            _ => revision::default_author(|key| std::env::var(key).ok()),
        }
    }
}
