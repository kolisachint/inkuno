//! Scratch notes on disk: plain Markdown files in the scratch folder. While a vault is open the folder is
//! the vault's own hidden `.inkuno/scratch`; with no vault open it is the Files setting's folder, else the
//! app's config folder, next to the layout and the keys. They are never notes of the vault: its scan,
//! search and links skip the hidden `.inkuno` folder, and a scratch note moves into a vault only when the
//! person keeps it there. The folder has the vault's layout: its trash is `.inkuno/trash` and its
//! revisions `.inkuno/revisions` (`inkuno_logic::trash`, `revision`).

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

/// The root of the vault open in the window, `None` with no vault. Set by `set_vault`.
static VAULT: Mutex<Option<PathBuf>> = Mutex::new(None);

use super::{clock, vault};
use inkuno_logic::{lang::tr, prefs::Prefs, scratch, trash};

/// The vault open in the window now: the scratch folder is its `.inkuno/scratch`. Called wherever a
/// vault is opened or switched (`Shell::set_vault`), before the notes of the new vault are used.
pub fn set_vault(root: Option<PathBuf>) {
    *VAULT.lock().unwrap_or_else(|e| e.into_inner()) = root;
}

/// The folder of the scratch notes: the open vault's `.inkuno/scratch`; with no vault open, the one the
/// Files settings chose, else `inkuno/scratch` under the config folder of the platform. The first call
/// for a folder settles its layout (`vault::migrate_folder`): the notes of an older layout are moved
/// into place, once per folder.
pub fn dir() -> PathBuf {
    let dir = folder();
    settle(&dir);
    dir
}

/// The folder the app uses, before its layout is settled. Tests pin it with `isolate`, which wins over
/// the vault too.
fn folder() -> PathBuf {
    #[cfg(any(test, feature = "test-support"))]
    {
        if let Some(dir) = TEST_DIR.with(|dir| dir.borrow().clone()) {
            return dir;
        }
    }
    let open = VAULT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // ponytail: scratch notes written before a vault was opened stay in the no-vault folder. They are
    // listed and opened only while no vault is open, and nothing moves them: the person files them.
    // ponytail: the folder is process-wide, so two windows on two vaults share the last one switched
    // to. A per-window folder would need every scratch path to carry its window.
    match open {
        Some(root) => root.join(".inkuno").join("scratch"),
        None => chosen().unwrap_or_else(|| vault::config_dir().join("inkuno").join("scratch")),
    }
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
/// it by then), so the folder is pinned per test thread. It wins over the open vault too.
#[cfg(any(test, feature = "test-support"))]
pub fn isolate(dir: PathBuf) {
    TEST_DIR.with(|cell| *cell.borrow_mut() = Some(dir));
}

/// Tests: lifts `isolate` on this thread, so that the scratch folder follows the open vault again (the
/// no-vault folder then sits in the test's own config folder, `XDG_CONFIG_HOME` pointed there).
#[cfg(any(test, feature = "test-support"))]
pub fn follow_vault() {
    TEST_DIR.with(|cell| *cell.borrow_mut() = None);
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
    let names = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned());
    scratch::note_names(names)
        .into_iter()
        .map(|name| dir().join(name))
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
        assert!(!refused(Path::new("/home/a/scratch"), Some(home), &[vault]));
        assert!(!refused(Path::new("/tmp/scratch"), None, &[]));
    }

    #[test]
    fn the_folder_follows_the_open_vault_and_falls_back_without_one() {
        let root =
            std::env::temp_dir().join(format!("inkuno-scratch-follows-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let fallback = vault::config_dir().join("inkuno").join("scratch");
        set_vault(Some(root.clone()));
        assert_eq!(dir(), root.join(".inkuno").join("scratch"));
        // The folder is hidden in the vault: the scan skips `.inkuno`.
        assert!(holds(&root.join(".inkuno").join("scratch").join("A.md")));
        assert!(!holds(&root.join("A.md")));
        // Isolation still wins over the open vault.
        let pinned = root.join("pinned");
        isolate(pinned.clone());
        assert_eq!(dir(), pinned);
        follow_vault();
        set_vault(None);
        assert_eq!(folder(), fallback);
        let _ = fs::remove_dir_all(&root);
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
