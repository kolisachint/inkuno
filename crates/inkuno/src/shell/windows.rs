//! The windows of the app. Each window is a `Shell` with its own folder, panes and views; this file
//! opens them, keeps the list of the open ones, and writes the session (`session` file, see
//! `inkuno_logic::session`) on each change and on quit. The launch reopens the saved windows
//! (`Launch`). The command line's `show` reaches the window whose folder holds the file.

use super::*;
use crate::logic::{
    prefs::Prefs,
    session::{self, Saved},
};
use gpui::{AnyWindowHandle, Global, WeakEntity, WindowId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The session is written on every change of folder or tabs, but a window being moved or resized
/// (every frame of it, through `Shell::publish`) writes at most once per `SAVE_GAP`: the place is
/// held back and flushed after the gap, or when a window closes.
const SAVE_GAP: Duration = Duration::from_millis(500);

/// When the session was last written, and the windows it holds.
static LAST_SAVE: Mutex<(Option<Instant>, Vec<Saved>)> = Mutex::new((None, Vec::new()));
/// A place-only change held back by the throttle: the newest windows, written after the gap.
static PENDING: Mutex<Option<Vec<Saved>>> = Mutex::new(None);

/// A window open now: its handle, its shell, and what the session holds for it (kept up to date by
/// `record`, which saves the session when it changes).
pub(super) struct Open {
    window: AnyWindowHandle,
    shell: WeakEntity<Shell>,
    saved: Saved,
}

/// The open windows, in the order they were opened.
#[derive(Default)]
pub(super) struct Windows {
    open: Vec<Open>,
}

impl Global for Windows {}

/// Test: the shells of the open windows, in the order they opened.
#[cfg(test)]
pub(super) fn shells(cx: &mut App) -> Vec<Entity<Shell>> {
    cx.default_global::<Windows>()
        .open
        .iter()
        .filter_map(|open| open.shell.upgrade())
        .collect()
}

/// Size of a window opened without a saved place.
const SIZE: (f32, f32) = (860., 720.);

/// How far each new window without a saved place is set from the one before it.
const STEP: f32 = 28.;

/// Adds the window of `shell` (the one being built) to the open ones, with what it shows now.
pub(super) fn register(window: &Window, shell: WeakEntity<Shell>, cx: &mut App) {
    cx.default_global::<Windows>().open.push(Open {
        window: window.window_handle(),
        shell,
        saved: Saved::default(),
    });
}

/// Records what window `id` shows (its folder, place and tabs). The session is saved only when it
/// differs from what was recorded last.
pub(super) fn record(id: WindowId, saved: Saved, cx: &mut App) {
    let Some(open) = cx
        .default_global::<Windows>()
        .open
        .iter_mut()
        .find(|open| open.window.window_id() == id)
    else {
        return;
    };
    if open.saved == saved {
        return;
    }
    open.saved = saved;
    save(cx);
}

/// Writes the session: every open window, in the order they were opened. A change of folder or tabs
/// writes at once; a window that only moved writes at most once per `SAVE_GAP` (the rest waits in
/// `PENDING` for the gap or the quit).
fn save(cx: &mut App) {
    let windows: Vec<Saved> = cx
        .default_global::<Windows>()
        .open
        .iter()
        .map(|open| open.saved.clone())
        .collect();
    let mut last = LAST_SAVE.lock().unwrap_or_else(|e| e.into_inner());
    if windows == last.1 {
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    if holds_back(&last.1, &windows, last.0.map(|at| at.elapsed())) {
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(windows);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SAVE_GAP).await;
            cx.update(|_| flush());
        })
        .detach();
        return;
    }
    vault::save_session(&session::write(&windows));
    *last = (Some(Instant::now()), windows);
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether a session change waits for the gap: the windows are the same ones showing the same
/// things, and only their place changed since a recent write. Anything else (a folder opened, a tab
/// changed, nothing written yet) writes at once.
fn holds_back(before: &[Saved], after: &[Saved], since_write: Option<Duration>) -> bool {
    before != after
        && before.len() == after.len()
        && before
            .iter()
            .zip(after)
            .all(|(old, new)| old.folder == new.folder && old.panes == new.panes)
        && since_write.is_some_and(|gap| gap < SAVE_GAP)
}

/// Writes a held-back session, if there is one.
fn flush() {
    let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(windows) = pending {
        vault::save_session(&session::write(&windows));
        *LAST_SAVE.lock().unwrap_or_else(|e| e.into_inner()) = (Some(Instant::now()), windows);
    }
}

/// A window was closed. The others stay and the session forgets it; the last one closing flushes
/// the session (so the place it was saved at is the last one) and quits the app, and the next start
/// reopens it.
pub(super) fn closed(cx: &mut App, id: WindowId) {
    let windows = cx.default_global::<Windows>();
    let before = windows.open.len();
    windows.open.retain(|open| open.window.window_id() != id);
    if windows.open.is_empty() {
        flush();
        cx.quit();
    } else if windows.open.len() != before {
        save(cx);
    }
}

/// Whether the windows other than `me` may close: each saves its tabs first (`Shell::may_close_window`).
/// A window that keeps its tabs for a failed save is brought to the front.
pub(super) fn others_may_close(me: WindowId, cx: &mut App) -> bool {
    let others: Vec<(AnyWindowHandle, WeakEntity<Shell>)> = cx
        .default_global::<Windows>()
        .open
        .iter()
        .filter(|open| open.window.window_id() != me)
        .map(|open| (open.window, open.shell.clone()))
        .collect();
    others.into_iter().all(|(window, shell)| {
        window
            .update(cx, |_, window, cx| {
                let may = shell
                    .update(cx, |this, cx| this.may_close_window(window, cx))
                    .unwrap_or(true);
                if !may {
                    window.activate_window();
                }
                may
            })
            .unwrap_or(true)
    })
}

/// The window whose folder is `folder`, brought to the front. `false` when no window shows it.
pub(super) fn focus_folder(folder: &Path, cx: &mut App) -> bool {
    let found = cx
        .default_global::<Windows>()
        .open
        .iter()
        .find(|open| {
            open.saved
                .folder
                .as_deref()
                .is_some_and(|shown| vault::same_file(shown, folder))
        })
        .map(|open| open.window);
    let Some(window) = found else {
        return false;
    };
    let _ = window.update(cx, |_, window, _| window.activate_window());
    true
}

/// The folders of the open windows, in the order they were opened.
pub(super) fn folders(cx: &mut App) -> Vec<PathBuf> {
    cx.default_global::<Windows>()
        .open
        .iter()
        .filter_map(|open| open.saved.folder.clone())
        .collect()
}

/// Opens a window on `folder`, or brings the window that shows it to the front.
pub(super) fn open_folder(folder: PathBuf, cx: &mut App) {
    if !focus_folder(&folder, cx) {
        open(
            Saved {
                folder: Some(folder),
                ..Saved::default()
            },
            cx,
        );
    }
}

/// Opens a window with no folder: the welcome page, where a folder is chosen or a scratch note written.
pub(super) fn open_blank(cx: &mut App) {
    open(Saved::default(), cx);
}

/// Opens a window as `saved` says: its folder (one that is gone since shows the welcome page), its
/// place and its tabs. gpui opens the window on its next turn, so the window is not there yet when
/// this returns.
pub(super) fn open(saved: Saved, cx: &mut App) {
    let vault = saved.folder.clone().filter(|folder| folder.is_dir());
    let lost = saved.folder.clone().filter(|folder| !folder.is_dir());
    let recent = vault::load_config().1;
    let bounds = match saved.bounds {
        Some([x, y, width, height]) => Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(height)),
        },
        None => {
            // Each new window steps down and right from the centre, so that windows do not stack.
            let count = cx.default_global::<Windows>().open.len() % 8;
            let mut bounds = Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx);
            bounds.origin += point(px(STEP * count as f32), px(STEP * count as f32));
            bounds
        }
    };
    let title = match vault.as_ref().map(|v| vault::stem(v)) {
        Some(name) => format!("{name} — Inkuno"),
        None => "Inkuno".into(),
    };
    let opening = cx.open_window(options(bounds, title), move |window, cx| {
        cx.new(|cx| {
            let mut shell = Shell::new(vault, recent, saved.panes, window, cx);
            shell.lost = lost;
            shell
        })
    });
    cx.spawn(async move |cx| {
        if let Ok(handle) = opening.await {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
    })
    .detach();
}

/// The options of every window: the same title bar, app id and decorations.
fn options(bounds: Bounds<Pixels>, title: String) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            // macOS: the content runs under the transparent bar, which `app::ToggleTitleBar`
            // and focus mode hide with the traffic lights (`platform::mac_chrome`). gpui reads
            // this at creation only, and Windows keeps its own bar.
            appears_transparent: cfg!(target_os = "macos"),
            ..Default::default()
        }),
        // Must match the .desktop file name for the desktop to associate the icon.
        app_id: Some("com.inkuno.Inkuno".into()),
        // On Linux the app draws its title bar. Asking for
        // `Server` does not work on GNOME/Wayland, which provides none
        // while gpui 0.2 still believes it is decorated. macOS and Windows
        // ignore the request and keep their native bar.
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(360.), px(240.))),
        ..Default::default()
    }
}

/// Opens the windows of the launch: the session of last time (or the `panes` file of the version that
/// kept one window), chosen by the setting `Launch`. Blank scratch notes of a crash go first.
pub(super) fn launch(cx: &mut App) {
    platform::scratch::clean_blank();
    let (last, _) = vault::load_config();
    let text = vault::load_session();
    let saved = if text.trim().is_empty() {
        session::legacy(last.clone(), &vault::load_file("panes"))
    } else {
        session::read(&text)
    };
    let how = Prefs::parse(&vault::load_settings()).on_launch();
    // A session that names one folder twice opens it once (under either spelling of it).
    let mut opened: Vec<PathBuf> = Vec::new();
    for window in session::launch(saved, last, how) {
        if let Some(folder) = window.folder.as_ref().filter(|folder| folder.is_dir())
            && opened.iter().any(|done| vault::same_file(done, folder))
        {
            continue;
        }
        opened.extend(window.folder.clone());
        open(window, cx);
    }
    listen(cx);
}

/// The window's door for `inkuno show` (`platform::link`): one for the app, not one per window. A
/// request goes to the window whose folder holds the file.
fn listen(cx: &mut App) {
    if cfg!(test) {
        return;
    }
    let asked = Arc::new(Mutex::new(Vec::new()));
    let signal = Arc::new(vault::Signal::default());
    if platform::link::open(asked.clone(), signal.clone()).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            signal
                .wait(cx.background_executor().timer(Duration::from_secs(3600)))
                .await;
            let each: Vec<platform::link::Asked> = std::mem::take(&mut *asked.lock().unwrap());
            for ask in each {
                let answer = cx.update(|cx| show_asked(&ask.path, cx));
                let _ = ask.answer.send(answer);
            }
        }
    })
    .detach();
}

/// Whether the folder `root` holds `path`, both spelled as the disk spells them.
fn holds(root: &Path, path: &Path) -> bool {
    matches!(
        (root.canonicalize(), path.canonicalize()),
        (Ok(root), Ok(path)) if path.starts_with(&root)
    )
}

/// Shows a file an agent asked for in the window whose folder holds it (`Shell::show_asked`).
fn show_asked(path: &Path, cx: &mut App) -> Result<(), String> {
    let folders: Vec<(PathBuf, AnyWindowHandle, WeakEntity<Shell>)> = cx
        .default_global::<Windows>()
        .open
        .iter()
        .filter_map(|open| Some((open.saved.folder.clone()?, open.window, open.shell.clone())))
        .collect();
    let Some((_, window, shell)) = folders.iter().find(|(root, ..)| holds(root, path)).cloned()
    else {
        return Err(match folders.first() {
            Some((root, ..)) => format!("Inkuno has another vault open: {}", root.display()),
            None => "Inkuno has no vault open".into(),
        });
    };
    match window.update(cx, |_, window, cx| {
        shell.update(cx, |this, cx| this.show_asked(path, window, cx))
    }) {
        Ok(Ok(answer)) => answer,
        _ => Err(format!("no window shows {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(folder: Option<&str>, bounds: Option<[f32; 4]>, panes: &str) -> Saved {
        Saved {
            folder: folder.map(PathBuf::from),
            bounds,
            panes: panes.into(),
        }
    }

    #[test]
    fn only_a_fresh_place_change_waits_for_the_gap() {
        let before = vec![saved(Some("/v"), Some([0., 0., 800., 600.]), "tabs")];
        let moved = vec![saved(Some("/v"), Some([10., 0., 800., 600.]), "tabs")];
        // Only the place changed, and the last write is fresh: held back.
        assert!(holds_back(
            &before,
            &moved,
            Some(Duration::from_millis(100))
        ));
        // The gap passed: written at once.
        assert!(!holds_back(
            &before,
            &moved,
            Some(Duration::from_millis(600))
        ));
        // Nothing written yet: written at once.
        assert!(!holds_back(&before, &moved, None));
        // Nothing changed: nothing to write.
        assert!(!holds_back(&before, &before, Some(Duration::ZERO)));
        // Another folder, other tabs, another window: content, written at once.
        let elsewhere = vec![saved(Some("/w"), Some([10., 0., 800., 600.]), "tabs")];
        assert!(!holds_back(&before, &elsewhere, Some(Duration::ZERO)));
        let retabbed = vec![saved(Some("/v"), Some([10., 0., 800., 600.]), "other")];
        assert!(!holds_back(&before, &retabbed, Some(Duration::ZERO)));
        let closed = vec![];
        assert!(!holds_back(&before, &closed, Some(Duration::ZERO)));
    }
}
