//! Scratch notes on disk: plain Markdown files in the scratch folder, by default in the app's own config
//! folder, next to the layout and the keys (the Files settings can name another one, read at the start).
//! They are never in a vault: the vault's scan, search and links do not see them, and a scratch note
//! moves into a vault only when the person keeps it there. The folder has the vault's layout: its trash
//! is `.inkuno/trash` and its revisions `.inkuno/revisions` (`inkuno_logic::trash`, `revision`).

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use super::{clock, vault};
use inkuno_logic::{lang::tr, prefs::Prefs, scratch, trash};

/// The folder of the scratch notes: the one the Files settings chose, else `inkuno/scratch` under the
/// config folder of the platform. The first call of the process settles the folder's layout
/// (`vault::migrate_folder`): the notes of an older layout are moved into place, once.
pub fn dir() -> PathBuf {
    let dir = folder();
    settle(&dir);
    dir
}

/// The folder the app uses, before its layout is settled. Tests pin it with `isolate`.
fn folder() -> PathBuf {
    #[cfg(any(test, feature = "test-support"))]
    {
        if let Some(dir) = TEST_DIR.with(|dir| dir.borrow().clone()) {
            return dir;
        }
    }
    chosen().unwrap_or_else(|| vault::config_dir().join("inkuno").join("scratch"))
}

/// The folder the Files settings chose, read from the settings file once per process. Tests never read
/// the settings of the machine: they pin their folder with `isolate`.
fn chosen() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    static CHOSEN: OnceLock<Option<PathBuf>> = OnceLock::new();
    CHOSEN
        .get_or_init(|| {
            Prefs::parse(&vault::load_settings())
                .scratch_dir()
                .map(PathBuf::from)
        })
        .clone()
}

/// The folders whose layout was settled in this process: a folder is migrated once.
static SETTLED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Moves what an older layout left in `dir` into place, once per process (see `dir`). A failure is
/// reported and the folder is used as it is: the notes stay where they are until the next start.
fn settle(dir: &Path) {
    let mut settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    if settled.iter().any(|done| done == dir) {
        return;
    }
    settled.push(dir.to_path_buf());
    if let Err(e) = vault::migrate_folder(dir, true) {
        eprintln!(
            "inkuno: {} ({}): {e}",
            tr(
                "scratch folder not moved",
                "dossier des brouillons non rangé"
            ),
            dir.display()
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static TEST_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Tests: this thread's scratch folder, whatever the config folder becomes meanwhile. The app
/// still writes at teardown, after the test has released its config folder (another test may hold
/// it by then), so the folder is pinned per test thread.
#[cfg(any(test, feature = "test-support"))]
pub fn isolate(dir: PathBuf) {
    TEST_DIR.with(|cell| *cell.borrow_mut() = Some(dir));
}

/// Whether `path` is a scratch note (a file of the scratch folder).
pub fn holds(path: &Path) -> bool {
    path.starts_with(dir())
}

/// Whether `dir` is refused as the scratch folder: the home folder, the filesystem root, or one of
/// `vaults` (the open vault roots). Scratch notes there would mix with a home, a whole disk, or a
/// vault's notes. Compared by spelling and by file, so a symlinked spelling counts too.
pub fn refused(dir: &Path, home: Option<&Path>, vaults: &[PathBuf]) -> bool {
    if dir == Path::new("/") {
        return true;
    }
    if home.is_some_and(|home| dir == home || vault::same_file(dir, home)) {
        return true;
    }
    vaults
        .iter()
        .any(|root| dir == root.as_path() || vault::same_file(dir, root))
}

/// A free file for a new scratch note, named after the moment it is made.
pub fn new_path() -> PathBuf {
    let stem = scratch::stem(clock::today(), clock::hms());
    vault::free_path(&dir(), &stem, "md")
}

/// The folder where deleted scratch notes go: `.inkuno/trash` inside the scratch folder. The scratch
/// panel lists only the `.md` files of the scratch folder itself, so it never shows this one.
pub fn bin() -> PathBuf {
    trash::dir(&dir())
}

/// Moves a scratch note into `bin()`, under its name (numbered when taken, as the vault's trash
/// does): nothing is destroyed on disk. Returns the new path. A missing file is `NotFound`.
pub fn trash(path: &Path) -> io::Result<PathBuf> {
    let root = dir();
    // The revision bin comes with the trash: its folder is made with it, so the layout stays whole.
    fs::create_dir_all(trash::revision_bin(&root))?;
    let bin = trash::dir(&root);
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let free = bin.join(trash::name(&name, |c| bin.join(c).exists()));
    fs::rename(path, &free)?;
    Ok(free)
}

/// Writes the scratch note whole, atomically, creating the folder when it is missing.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    vault::write(path, text)
}

/// The scratch notes on disk, newest first.
pub fn list() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut stems: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .filter_map(|path| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    scratch::newest_first(&mut stems);
    stems
        .into_iter()
        .map(|stem| dir().join(format!("{stem}.md")))
        .collect()
}

/// Removes the scratch notes left blank (a crash before their tab closed): nothing written is lost.
pub fn clean_blank() {
    for path in list() {
        if fs::read_to_string(&path).is_ok_and(|text| scratch::is_blank(&text)) {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_the_root_and_open_vaults_are_no_scratch_folder() {
        let home = Path::new("/home/a");
        let vault = PathBuf::from("/home/a/vault");
        assert!(refused(Path::new("/"), Some(home), &[]));
        assert!(refused(home, Some(home), &[]));
        assert!(refused(&vault, Some(home), std::slice::from_ref(&vault)));
        assert!(refused(
            &PathBuf::from("/home/a/vault/"),
            Some(home),
            std::slice::from_ref(&vault)
        ));
        assert!(!refused(
            Path::new("/home/a/scratch"),
            Some(home),
            &[vault]
        ));
        assert!(!refused(Path::new("/tmp/scratch"), None, &[]));
    }

    #[test]
    fn trash_keeps_every_note_under_a_free_name() {
        let root = std::env::temp_dir().join(format!("inkuno-scratch-bin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        isolate(root.clone());
        fs::write(root.join("A.md"), "un").unwrap();
        let first = trash(&root.join("A.md")).unwrap();
        fs::write(root.join("A.md"), "deux").unwrap();
        let second = trash(&root.join("A.md")).unwrap();
        assert_eq!(first, bin().join("A.md"));
        assert_eq!(second, bin().join("2 A.md"));
        assert_eq!(fs::read_to_string(&second).unwrap(), "deux");
        assert_eq!(fs::read_to_string(&first).unwrap(), "un");
        // The panel reads the scratch folder itself: the bin is not a note of it.
        assert!(list().is_empty());
        assert_eq!(
            trash(&root.join("A.md")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        let _ = fs::remove_dir_all(root);
    }
}
