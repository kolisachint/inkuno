//! The folder page (v6.2): a tab that shows one folder of the vault, the Notes page at its root. It has
//! the folder's notes count, its name, two actions (New note here, New folder), its subfolders and its
//! notes, and at the root the scratch notes that are not filed yet. A pane has one folder tab at most:
//! going into another folder replaces its page in place, and Back (Ctrl+[) comes back to it.

use std::time::SystemTime;

use super::home::{card, card_head, card_note};
use super::*;
use crate::logic::recall;
use crate::views::nav::Do;
use gpui::FontWeight;
use gpui::SharedString;

/// The folder tab of a pane: the folder it shows (the vault's root for the Notes page) and its focus.
pub(super) struct FolderTab {
    pub(super) focus: FocusHandle,
    pub(super) dir: PathBuf,
}

/// The rows a folder page lists, read from the vault in memory: its subfolders with how many notes are
/// under each, and its own notes, newest first.
pub(super) struct FolderView {
    pub(super) folders: Vec<(PathBuf, usize)>,
    pub(super) notes: Vec<(PathBuf, SystemTime, String)>,
    /// Every note under the folder, at any depth: the page's eyebrow.
    pub(super) all: usize,
}

/// What the folder page shows of `dir`, given the vault's notes and folders. Folders are sorted by
/// name, ignoring case; notes newest first. Template folders stay out of the lists, as in the tree.
pub(super) fn folder_view(dir: &Path, notes: &[Note], dirs: &[PathBuf]) -> FolderView {
    let under = |path: &Path, of: &Path| path.starts_with(of);
    let mut folders: Vec<(PathBuf, usize)> = dirs
        .iter()
        .filter(|d| d.parent() == Some(dir))
        .filter(|d| {
            !d.file_name()
                .is_some_and(|n| inkuno_logic::note::is_template_folder(&n.to_string_lossy()))
        })
        .map(|d| {
            let count = notes.iter().filter(|n| under(&n.path, d)).count();
            (d.clone(), count)
        })
        .collect();
    folders.sort_by_key(|(d, _)| vault::stem(d).to_lowercase());
    let mut mine: Vec<(PathBuf, SystemTime, String)> = notes
        .iter()
        .filter(|n| n.path.parent() == Some(dir))
        .map(|n| (n.path.clone(), n.mtime, recall::first_line(&n.body)))
        .collect();
    mine.sort_by_key(|n| std::cmp::Reverse(n.1));
    let all = notes.iter().filter(|n| under(&n.path, dir)).count();
    FolderView {
        folders,
        notes: mine,
        all,
    }
}

/// How many scratch notes the Notes page lists, newest first.
const SCRATCH_SHOWN: usize = 12;

/// A scratch note as the Notes page lists it: its file, its date, its title and its first line.
pub(super) type ScratchRow = (PathBuf, SystemTime, String, String);

/// How a folder is named on its page and in the address: the vault's root is "Notes".
pub(super) fn folder_label(dir: &Path, root: Option<&Path>) -> String {
    match root {
        Some(root) if dir == root => tr("Notes", "Notes").to_string(),
        _ => vault::stem(dir),
    }
}

impl Shell {
    /// The scratch notes, newest first, as the Notes page lists them. They are read from disk again
    /// only when they changed (`scratch_rev`), not each time the page is drawn.
    fn scratch_seen(&self) -> std::rc::Rc<Vec<ScratchRow>> {
        if let Some((rev, rows)) = &*self.scratch_seen.borrow()
            && *rev == self.scratch_rev
        {
            return rows.clone();
        }
        let mut found: Vec<(PathBuf, SystemTime)> = platform::scratch::list()
            .into_iter()
            .filter_map(|p| {
                let mtime = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                Some((p, mtime))
            })
            .collect();
        found.sort_by_key(|n| std::cmp::Reverse(n.1));
        // Only the notes the page lists are read.
        let read: Vec<ScratchRow> = found
            .into_iter()
            .take(SCRATCH_SHOWN)
            .map(|(p, mtime)| {
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                let (title, line) = (logic::scratch::title(&text), recall::first_line(&text));
                (p, mtime, title, line)
            })
            .collect();
        let rows = std::rc::Rc::new(read);
        *self.scratch_seen.borrow_mut() = Some((self.scratch_rev, rows.clone()));
        rows
    }

    /// Shows the folder page of `dir` (`None`: the vault's root, the Notes page) in the active pane. The
    /// pane's folder tab takes the new page in place; without one, a tab opens after Home (or first).
    /// Input goes to the page.
    pub(super) fn open_folder_page(
        &mut self,
        dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The scratch notes are read again each time the page is opened: their text may have changed.
        *self.scratch_seen.borrow_mut() = None;
        let Some(root) = self.vault.clone() else {
            return;
        };
        let dir = dir.filter(|d| d.starts_with(&root)).unwrap_or(root);
        let group = self.group();
        let tab = match self.groups[group]
            .tabs
            .iter()
            .copied()
            .find(|&tab| self.panes[tab].folder.is_some())
        {
            Some(tab) => tab,
            None => {
                self.add_tab(window, cx);
                let tab = self.active;
                // After Home when the pane has it, otherwise first: where the prototype puts it.
                let tabs = &mut self.groups[group].tabs;
                if let Some(at) = tabs.iter().position(|t| *t == tab) {
                    tabs.remove(at);
                    let home = tabs
                        .iter()
                        .position(|&t| self.panes[t].home.is_some())
                        .map_or(0, |at| at + 1);
                    tabs.insert(home, tab);
                }
                self.panes[tab]
                    .editor
                    .update(cx, |editor, _| editor.set_readonly(true));
                tab
            }
        };
        self.panes[tab].folder = Some(FolderTab {
            focus: cx.focus_handle(),
            dir,
        });
        self.active = tab;
        self.focus_pane(tab, window, cx);
        cx.notify();
    }

    /// The folder page of the active pane, drawn in place of its note.
    pub(super) fn render_folder_tab(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let Some(page) = self.pane().folder.as_ref() else {
            return div().into_any_element();
        };
        let root = self.vault.as_deref();
        let dir = page.dir.clone();
        let at_root = root == Some(dir.as_path());
        let view = folder_view(&dir, &self.notes, &self.dirs);
        let place = match root {
            Some(root) if !at_root => dir
                .strip_prefix(root)
                .map_or_else(|_| dir.display().to_string(), |p| p.display().to_string()),
            _ => dir.display().to_string(),
        };
        let eyebrow = div()
            .text_size(t.px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.accent)
            .child(format!(
                "{} {} {place}",
                view.all,
                match view.all {
                    1 => tr("note in", "note dans"),
                    _ => tr("notes in", "notes dans"),
                }
            ));
        let title = div()
            .mt(t.px(2.))
            .mb(t.px(18.))
            .font_family(crate::ui::assets::serif())
            .text_size(t.px(40.))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(t.px(44.))
            .text_color(t.text)
            .child(folder_label(&dir, root));
        let button = |id: &'static str, icon: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .h(t.px(34.))
                .px(t.px(12.))
                .flex()
                .flex_none()
                .items_center()
                .gap(t.px(8.))
                .rounded(t.tab())
                .border_1()
                .border_color(t.hairline())
                .bg(t.panel)
                .text_size(t.px(13.))
                .text_color(t.text)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(
                    svg()
                        .path(icon)
                        .size(t.px(16.))
                        .flex_none()
                        .text_color(t.accent),
                )
                .child(label)
        };
        let (new_in, folder_in) = (dir.clone(), dir.clone());
        let actions = div()
            .mb(t.px(24.))
            .flex()
            .flex_wrap()
            .gap(t.px(8.))
            .child(
                button(
                    "folder-new-note",
                    "plus.svg",
                    tr("New note here", "Nouvelle note ici"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.new_note_in(Some(new_in.clone()), window, cx)
                })),
            )
            .child(
                button(
                    "folder-new-folder",
                    "folder-plus.svg",
                    tr("New folder", "Nouveau dossier"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.menu_do(Do::NewFolder, Some(folder_in.clone()), window, cx)
                })),
            );
        let now = SystemTime::now();
        let row = |id: SharedString, name: String, right: String, line: Option<String>| {
            // A folder row has its icon before the name (the prototype's `.frow`); a note row has none.
            let icon = line.is_none().then(|| {
                svg()
                    .path("folder.svg")
                    .size(t.px(16.))
                    .flex_none()
                    .text_color(t.soft)
            });
            div()
                .id(id.clone())
                .debug_selector(move || id.to_string())
                .w_full()
                .min_w_0()
                .px(t.px(14.))
                .py(t.px(10.))
                .border_t_1()
                .border_color(t.hairline())
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t.px(8.))
                        .children(icon)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(t.px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text)
                                .child(name),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(t.px(12.))
                                .text_color(t.dim)
                                .child(right),
                        ),
                )
                .children(line.map(|line| {
                    div()
                        .mt(t.px(2.))
                        .truncate()
                        .text_size(t.px(13.))
                        .text_color(t.soft)
                        .child(line)
                }))
        };
        let age = |mtime: SystemTime| {
            let days = now.duration_since(mtime).unwrap_or_default().as_secs() / 86_400;
            recall::ago(days as i64).to_string()
        };
        let mut body = div().flex().flex_col().gap(t.px(16.));
        if !view.folders.is_empty() {
            let mut folders = card(t).child(card_head(
                t,
                tr("Folders", "Dossiers"),
                Some(view.folders.len()),
                None,
            ));
            for (i, (sub, count)) in view.folders.iter().enumerate() {
                let to = sub.clone();
                let n = match count {
                    1 => format!("1 {}", tr("note", "note")),
                    n => format!("{n} {}", tr("notes", "notes")),
                };
                folders = folders.child(
                    row(format!("folder-dir-{i}").into(), vault::stem(sub), n, None).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.open_folder_page(Some(to.clone()), window, cx)
                        }),
                    ),
                );
            }
            body = body.child(folders);
        }
        let mut list = card(t).child(card_head(
            t,
            tr("Notes", "Notes"),
            Some(view.notes.len()),
            None,
        ));
        if view.notes.is_empty() {
            list = list.child(card_note(
                t,
                tr("No notes here yet.", "Aucune note ici pour l'instant.").to_string(),
            ));
        }
        for (i, (path, mtime, line)) in view.notes.iter().enumerate() {
            let to = path.clone();
            list = list.child(
                row(
                    format!("folder-note-{i}").into(),
                    vault::stem(path),
                    age(*mtime),
                    Some(line.clone()),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open(&to, window, cx))),
            );
        }
        body = body.child(list);
        if at_root {
            // The scratch notes, which are not filed in a folder yet, under the Notes page's lists.
            let head = div()
                .flex()
                .items_baseline()
                .px(t.px(14.))
                .pt(t.px(12.))
                .pb(t.px(10.))
                .text_size(t.px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(tr("Scratch", "Brouillons"))
                .child(
                    div()
                        .ml(t.px(8.))
                        .text_size(t.px(11.5))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(t.dim)
                        .child(tr("not filed yet", "pas encore classés")),
                );
            let mut scratch = card(t)
                .debug_selector(|| "folder-scratch".into())
                .child(head);
            let found = self.scratch_seen();
            if found.is_empty() {
                scratch = scratch.child(card_note(
                    t,
                    tr("No scratch notes.", "Aucun brouillon.").to_string(),
                ));
            }
            for (i, (path, mtime, title, line)) in found.iter().enumerate() {
                let to = path.clone();
                scratch = scratch.child(
                    row(
                        format!("folder-scratch-{i}").into(),
                        title.clone(),
                        age(*mtime),
                        Some(line.clone()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.open(&to, window, cx))),
                );
            }
            body = body.child(scratch);
        }
        let page_box = div()
            .id("folder-page")
            .debug_selector(|| "folder-page".into())
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(t.px(820.))
                    .mx_auto()
                    .px(t.px(48.))
                    .pt(t.px(40.))
                    .pb(t.px(80.))
                    .flex()
                    .flex_col()
                    .child(eyebrow)
                    .child(title)
                    .child(actions)
                    .child(body),
            );
        page_box.track_focus(&page.focus).into_any_element()
    }
}
