//! Tests that drive the whole app (GPUI's test platform, no screen): keystrokes go in, the
//! shell, the views and the vault on disk are checked. Pure functions are tested in their own
//! modules instead.

mod assistant;
mod benches;
mod chrome;
mod comments;
mod current_file;
mod editing;
mod end_to_end;
mod enlarge;
mod feedback;
mod figures;
mod find_bar;
mod floating;
mod home_tasks;
mod image_tab;
mod keyboard;
mod keycaps;
mod layout;
mod leftovers;
mod line_numbers;
mod menus;
mod motion;
mod multiwindow;
mod navigation;
mod outline;
mod panel_rows;
mod panes;
mod pending;
mod quick_task;
mod relative_links;
mod review;
mod revisions;
mod right_panel;
mod save_close;
mod scratch;
mod settings_tab;
mod shortcuts_page;
mod sidebar;
mod tabs;
mod trash_purge;
mod versions;
mod window;

use super::*;
use crate::{ui::theme::contrast, views::editor::grid};
use gpui::{Hsla, TestAppContext};
use inkuno_logic::block;

static CONFIG: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The text with each UTC minute it holds (`2026-11-24T10:02Z`, as a comment's markup writes it) shown as
/// `<T>`: the clock is the test's own, so a comment is compared without it.
pub(super) fn without_clock(text: &str) -> String {
    fn minute(b: &[u8]) -> bool {
        b.len() == 17
            && b.iter().enumerate().all(|(i, &c)| match i {
                4 | 7 => c == b'-',
                10 => c == b'T',
                13 => c == b':',
                16 => c == b'Z',
                _ => c.is_ascii_digit(),
            })
    }
    let mut out = String::new();
    let mut at = 0;
    while at < text.len() {
        if text.as_bytes()[at..].len() >= 17 && minute(&text.as_bytes()[at..at + 17]) {
            out.push_str("<T>");
            at += 17;
        } else {
            let ch = text[at..].chars().next().unwrap();
            out.push(ch);
            at += ch.len_utf8();
        }
    }
    out
}

/// The layers only depend downwards: `logic` and `platform` never see gpui nor the layers
/// above them, `ui` never sees the views, and the views never see the shell, whose code stays
/// in `src/shell`. See docs/design/architecture.md.
#[test]
fn layers_only_depend_downwards() {
    // Spelled in two pieces: this file lives in src/shell, and the scan reads the source.
    let cli = concat!("crate::", "cli");
    let rules: &[(&str, &[&str])] = &[
        (
            "src/logic",
            &[
                "gpui",
                "crate::platform",
                "crate::ui",
                "crate::views",
                "crate::shell",
                cli,
            ],
        ),
        // The extracted logic crate answers to the same rule, from its own tree.
        (
            "../inkuno-logic/src",
            &[
                "gpui",
                "crate::platform",
                "crate::ui",
                "crate::views",
                "crate::shell",
                cli,
            ],
        ),
        (
            "src/platform",
            &["gpui", "crate::ui", "crate::views", "crate::shell", cli],
        ),
        (
            "src/ui",
            &["crate::views", "crate::shell", "impl Shell", cli],
        ),
        // The extracted platform and ui crates answer to the same rules, from their own trees.
        (
            "../inkuno-platform/src",
            &["gpui", "crate::ui", "crate::views", "crate::shell", cli],
        ),
        (
            "../inkuno-ui/src",
            &["crate::views", "crate::shell", "impl Shell", cli],
        ),
        // The HTML viewer sits beside platform: a window of its own (tao, wry), never gpui, and
        // nothing of the look or the layers above.
        (
            "../inkuno-view/src",
            &[
                "gpui",
                "inkuno_ui",
                "crate::ui",
                "crate::views",
                "crate::shell",
                cli,
            ],
        ),
        ("src/views", &["crate::shell", "impl Shell", cli]),
        // The extracted Markdown viewer crate holds the editor and the views it needs: like the
        // views, it never sees the shell.
        (
            "../inkuno-markdown/src",
            &["crate::shell", "impl Shell", "inkuno::", cli],
        ),
        ("src/shell", &[cli]),
        // The command line reads the shortcut table of shell::keymap and the pure parts of ui,
        // and nothing that draws: no window, no view.
        ("src/cli", &["gpui", "crate::views", "impl Shell"]),
    ];
    fn files(dir: &Path) -> Vec<PathBuf> {
        let entries = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        entries
            .flat_map(|path| {
                if path.is_dir() {
                    files(&path)
                } else {
                    vec![path]
                }
            })
            .collect()
    }
    for (dir, banned) in rules {
        for path in files(Path::new(dir)) {
            let code = fs::read_to_string(&path).unwrap();
            // Comments may name anything; only code counts.
            let code: String = code
                .lines()
                .map(|l| l.split("//").next().unwrap())
                .collect::<Vec<_>>()
                .join("\n");
            for word in *banned {
                assert!(!code.contains(word), "{} uses `{word}`", path.display());
            }
        }
    }
}

/// The shapes come from the theme (`t.small()`, `t.large()`, `t.lifted()`, `t.floating()`, `t.hover`): a view that
/// writes a raw radius, a raw shadow or a hover in the colour of the lines brings back the drift of seven radii.
#[test]
fn shapes_come_from_the_theme() {
    fn files(dir: &Path) -> Vec<PathBuf> {
        let entries = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        entries
            .flat_map(|path| {
                if path.is_dir() {
                    files(&path)
                } else {
                    vec![path]
                }
            })
            .collect()
    }
    let banned = [
        ".rounded(px(",
        ".rounded(t.px(",
        "BoxShadow",
        ".shadow_sm",
        ".shadow_md",
        ".shadow_lg",
        ".shadow_xs",
        ".shadow_2xs",
        ".shadow_none",
        "s.bg(t.border)",
    ];
    for path in files(Path::new("src/views"))
        .into_iter()
        .chain(files(Path::new("src/shell")))
        .chain(files(Path::new("src/ui")))
    {
        if path.starts_with("src/shell/tests")
            || path.ends_with("theme.rs")
            || path.extension().is_none_or(|e| e != "rs")
        {
            continue;
        }
        let code = fs::read_to_string(&path).unwrap();
        let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
        for (n, line) in code
            .lines()
            .map(|l| l.split("//").next().unwrap())
            .enumerate()
        {
            for word in banned {
                assert!(
                    !line.contains(word),
                    "{}:{}: `{word}`, use the theme's shapes",
                    path.display(),
                    n + 1
                );
            }
        }
    }
}

/// The French interface speaks to the reader as « vous » (request of 2026-10-23): no « tu » form left in
/// a text of the app. Action labels stay in the infinitive.
#[test]
fn french_says_vous() {
    fn files(dir: &Path) -> Vec<PathBuf> {
        let entries = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        entries
            .flat_map(|path| {
                if path.is_dir() {
                    files(&path)
                } else {
                    vec![path]
                }
            })
            .collect()
    }
    let tu = [
        " tes ",
        " ton ",
        " ta ",
        "Tes ",
        "Ton ",
        " tu ",
        "Tu ",
        "-toi",
        " t'",
        "réessaie",
        "vérifie ",
        "installe-le",
        "Tape ",
        "Écris ",
        " écris ",
        "Ouvre ",
        "Choisis ",
        " fais ",
        "Rouvre-",
        "commence-",
    ];
    for path in files(Path::new("src"))
        .into_iter()
        .filter(|p| !p.starts_with("src/shell/tests") && p.extension().is_some_and(|e| e == "rs"))
    {
        let code = fs::read_to_string(&path).unwrap();
        // The texts only: what is between quotes, outside comments and tests.
        let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
        for line in code.lines().map(|l| l.split("//").next().unwrap()) {
            for text in line.split('"').skip(1).step_by(2) {
                if let Some(word) = tu.iter().find(|w| text.contains(*w)) {
                    panic!("{}: « {text} » says « {} »", path.display(), word.trim());
                }
            }
        }
    }
}

/// The config folder is global to the process (environment variables): a test that moves it under
/// `root` holds the lock until it ends, so that another does not move it while it uses it.
fn isolated_config(root: &Path) -> std::sync::MutexGuard<'static, ()> {
    let guard = CONFIG
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for key in ["XDG_CONFIG_HOME", "HOME", "APPDATA", "USERPROFILE"] {
        unsafe { std::env::set_var(key, root.join(".config")) };
    }
    platform::scratch::isolate(root.join(".config").join("inkuno").join("scratch"));
    guard
}

/// A shell on a fresh vault in a temporary folder, on its empty note (not Home).
pub(super) fn start<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (
    PathBuf,
    Entity<Shell>,
    &'a mut gpui::VisualTestContext,
    std::sync::MutexGuard<'static, ()>,
) {
    let root = std::env::temp_dir().join(format!("inkuno-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view({
        let root = root.clone();
        |window, cx| Shell::new(Some(root), Vec::new(), String::new(), window, cx)
    });
    cx.run_until_parked();
    // The window opens on Home; these journeys start on the empty note they type into, as before.
    blank_note(&shell, cx);
    (root, shell, cx, config)
}

/// Closes the Home tab a window opens on, first and shown beside the tabs of last time: these
/// journeys go on in the tab they restored, or, with nothing to restore, in an empty note.
/// Without a folder there is no Home: nothing to close.
pub(super) fn leave_home(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    if shell.read_with(cx, |s, _| s.panes.iter().any(|p| p.home.is_some())) {
        blank_note(shell, cx);
    }
}

/// Closes the Home tab a window opens on (nothing to restore): these journeys start on the empty note
/// they type into.
pub(super) fn blank_note(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    shell.update_in(cx, |s, window, cx| {
        // Home alone never closes (the last tab closed gives way to Home): a new empty note first,
        // as Ctrl+T does, then Home goes.
        if s.panes.len() == 1 {
            s.add_tab(window, cx);
        }
        let home = s.panes.iter().position(|p| p.home.is_some()).unwrap_or(0);
        s.close_tabs(&[home], None, window, cx);
    });
    cx.run_until_parked();
}

/// The tabs the session kept for the first window: what a window that reopens its folder is given
/// (`Shell::new`'s `panes`).
pub(super) fn saved_panes() -> String {
    session::read(&vault::load_session())
        .into_iter()
        .next()
        .map(|window| window.panes)
        .unwrap_or_default()
}

/// Pins a shell to Inkuno Light: the tests of Inkuno's own chrome. Quiet (the default) has its own
/// sidebar (search and today rows, the notes header, the scratch section, settings), see `sidebar`.
pub(super) fn pin_inkuno(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    shell.update_in(cx, |s, window, cx| {
        s.prefs.theme = "Inkuno Light".into();
        s.restyle(window, cx);
    });
    cx.run_until_parked();
}

/// Selectors are `&'static str`: the few built by the tests are leaked.
pub(super) fn leak(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}
