//! The session: the windows of the app, each with its folder, its bounds and its tabs, as the
//! `session` file keeps them, and which of them open when the app starts. The tabs stay text here
//! (a window's `panes` layout, read by the shell): this module only writes and reads the blocks.

use std::path::PathBuf;

use crate::prefs::Launch;

/// A window as the session keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    /// The vault folder; `None` for a window with no vault (scratch notes only, or the welcome page).
    pub folder: Option<PathBuf>,
    /// Position and size in px (x, y, width, height); `None` when they are not known.
    pub bounds: Option<[f32; 4]>,
    /// The window's tabs and their layout, one `panes` text (empty: no layout saved).
    pub panes: String,
}

/// The file's text: one block per window, in the order the windows were opened. A block starts with
/// a `window` line (`window`, then the bounds as four fields, then the folder, all tab separated) and
/// holds the window's `panes` text under it.
pub fn write(windows: &[Saved]) -> String {
    let mut text = String::new();
    for window in windows {
        let bounds = match window.bounds {
            Some([x, y, width, height]) => format!("{x}\t{y}\t{width}\t{height}"),
            None => "\t\t\t".to_string(),
        };
        let folder = window
            .folder
            .as_deref()
            .map(|folder| folder.display().to_string())
            .unwrap_or_default();
        text.push_str(&format!("window\t{bounds}\t{folder}\n{}", window.panes));
        if !window.panes.is_empty() && !window.panes.ends_with('\n') {
            text.push('\n');
        }
    }
    text
}

/// The windows of a session file's text. Lines before the first `window` line are not a window and
/// are dropped; a block whose bounds do not read has none.
pub fn read(text: &str) -> Vec<Saved> {
    let number = |field: &str| field.parse::<f32>().ok().filter(|value| value.is_finite());
    let mut windows: Vec<Saved> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.splitn(6, '\t').collect();
        if fields.len() == 6 && fields[0] == "window" {
            let bounds = match (
                number(fields[1]),
                number(fields[2]),
                number(fields[3]),
                number(fields[4]),
            ) {
                (Some(x), Some(y), Some(width), Some(height)) if width > 0. && height > 0. => {
                    Some([x, y, width, height])
                }
                _ => None,
            };
            windows.push(Saved {
                folder: (!fields[5].is_empty()).then(|| PathBuf::from(fields[5])),
                bounds,
                panes: String::new(),
            });
        } else if let Some(window) = windows.last_mut() {
            window.panes.push_str(line);
            window.panes.push('\n');
        }
    }
    windows
}

/// The session of the version that kept one window: the `panes` file, whose folder is the vault
/// the config names. Nothing when there is neither a vault nor a layout.
pub fn legacy(vault: Option<PathBuf>, panes: &str) -> Vec<Saved> {
    if vault.is_none() && panes.trim().is_empty() {
        return Vec::new();
    }
    vec![Saved {
        folder: vault,
        bounds: None,
        panes: panes.to_string(),
    }]
}

/// The windows that open on start. `last` is the folder the app used last (the config's vault).
/// `All` reopens every saved window; `Last` only the window of that folder, with its tabs; `Blank`
/// a window on that folder with no tab but a new note, keeping its place on the screen. Nothing saved
/// gives one window on `last`.
pub fn launch(saved: Vec<Saved>, last: Option<PathBuf>, how: Launch) -> Vec<Saved> {
    let of_last = saved.iter().find(|window| window.folder == last).cloned();
    match how {
        Launch::All if !saved.is_empty() => saved,
        Launch::All | Launch::Last => {
            vec![of_last.unwrap_or(Saved {
                folder: last,
                ..Saved::default()
            })]
        }
        Launch::Blank => vec![Saved {
            folder: last,
            bounds: of_last.and_then(|window| window.bounds),
            panes: String::new(),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Option<PathBuf> {
        Some(PathBuf::from(name))
    }

    #[test]
    fn each_window_keeps_its_folder_bounds_and_tabs() {
        let windows = vec![
            Saved {
                folder: folder("/notes/Work"),
                bounds: Some([120., 64.5, 860., 720.]),
                panes: "v3 0\n*/notes/Work/A.md\t/notes/Work/B.md\n".into(),
            },
            // A window with no folder, and no bounds yet: its header keeps the empty fields.
            Saved::default(),
        ];
        let text = write(&windows);
        assert!(text.starts_with("window\t120\t64.5\t860\t720\t/notes/Work\nv3 0\n"));
        assert!(text.contains("\nwindow\t\t\t\t\t\n"));
        assert_eq!(read(&text), windows);
        // A folder with a tab keeps it, the fields before it are read as they are.
        let tabbed = Saved {
            folder: folder("/a\tb"),
            ..Saved::default()
        };
        assert_eq!(read(&write(std::slice::from_ref(&tabbed))), vec![tabbed]);
    }

    #[test]
    fn a_faulty_header_is_no_window_and_its_lines_are_dropped() {
        let text = "stray\nwindow\tx\t1\t2\t3\t/kept\nv3 0\nwindow\t\t\t\t\t/second\n*/a.md\n";
        let windows = read(text);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].bounds, None);
        assert_eq!(windows[0].folder, folder("/kept"));
        assert_eq!(windows[0].panes, "v3 0\n");
        assert_eq!(windows[1].panes, "*/a.md\n");
        // A zero-sized window has no bounds worth keeping.
        assert_eq!(read("window\t1\t2\t0\t9\t/x\n")[0].bounds, None);
    }

    #[test]
    fn the_old_panes_file_is_one_window_on_the_config_vault() {
        let panes = "v3 0\n*/notes/A.md\n";
        assert_eq!(
            legacy(folder("/notes"), panes),
            vec![Saved {
                folder: folder("/notes"),
                bounds: None,
                panes: panes.into(),
            }]
        );
        // Nothing to restore: no vault and no layout.
        assert!(legacy(None, "  \n").is_empty());
        // Scratch notes alone keep their window without a vault.
        assert_eq!(legacy(None, panes)[0].folder, None);
    }

    #[test]
    fn the_launch_picks_what_opens() {
        let work = Saved {
            folder: folder("/work"),
            bounds: Some([1., 2., 3., 4.]),
            panes: "v3 0\n".into(),
        };
        let home = Saved {
            folder: folder("/home"),
            bounds: None,
            panes: "v3 0\n*/home/a.md\n".into(),
        };
        let saved = vec![work.clone(), home.clone()];
        // All: every saved window, in its order.
        assert_eq!(
            launch(saved.clone(), folder("/home"), Launch::All),
            saved.clone()
        );
        // Last: the window of the last folder alone, with its tabs.
        assert_eq!(
            launch(saved.clone(), folder("/home"), Launch::Last),
            vec![home.clone()]
        );
        // Blank: the last folder, no tab, the place of its window kept.
        assert_eq!(
            launch(saved.clone(), folder("/work"), Launch::Blank),
            vec![Saved {
                folder: folder("/work"),
                bounds: work.bounds,
                panes: String::new(),
            }]
        );
        // Nothing saved: one window on the last folder, or on no folder.
        assert_eq!(
            launch(Vec::new(), folder("/work"), Launch::All),
            vec![Saved {
                folder: folder("/work"),
                ..Saved::default()
            }]
        );
        assert_eq!(
            launch(Vec::new(), None, Launch::All),
            vec![Saved::default()]
        );
        // The last folder has no window saved: Last opens it blank.
        assert_eq!(
            launch(vec![work], folder("/elsewhere"), Launch::Last),
            vec![Saved {
                folder: folder("/elsewhere"),
                ..Saved::default()
            }]
        );
    }
}
