//! Conflict copies on disk: the file a sync tool (Dropbox, Syncthing) or Inkuno itself leaves beside a
//! note changed on two devices at once, settled as `logic::sync::settle` decides. The copy goes to the
//! vault's trash once its text is in the note, merged or waiting as pending changes: nothing is lost,
//! and the trash and the note's Versions keep the way back.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    revisions::{self, Home},
    sidecar, vault,
};
use inkuno_logic::sync::{self, Settled};

/// Unix milliseconds now: the run of the changes one settle proposes.
fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The author of the pending changes and the revision a settle writes.
pub const AUTHOR: &str = "Sync conflict";

/// What settling one conflict copy did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The note held the copy's text already: the copy is in the trash.
    Same,
    /// The note now holds both versions: the copy is in the trash.
    Merged,
    /// The copy's differences wait on the note as this many pending changes: the copy is in the trash.
    Review(usize),
    /// Left as it is: both files stay (the note or the copy has pending changes of its own).
    Kept,
}

/// One settled copy: the note it belonged to, what was done, and where the copy went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settle {
    pub note: PathBuf,
    pub outcome: Outcome,
    pub trashed: Option<PathBuf>,
}

/// The note `path` is a conflict copy of, beside it, when that note is there.
pub fn note_of(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let target = sync::target_of(name)?;
    let note = path.with_file_name(target);
    (note != path && note.is_file()).then_some(note)
}

/// Settles the conflict copy at `copy`, in the vault at `root`. `Ok(None)` when it is no copy, or its
/// note is gone (the copy is a note of its own then, and stays).
pub fn settle_copy(root: &Path, copy: &Path) -> io::Result<Option<Settle>> {
    let Some(note) = note_of(copy) else {
        return Ok(None);
    };
    let home = Home::Vault(root.to_path_buf());
    let theirs = fs::read_to_string(copy)?;
    let ours = fs::read_to_string(&note)?;
    let lists = !sidecar::read(&home, &note).is_empty() || !sidecar::read(&home, copy).is_empty();
    let outcome = match sync::settle_files(&ours, &theirs, lists) {
        Settled::Same => Outcome::Same,
        Settled::Keep => Outcome::Kept,
        Settled::Merged(both) => {
            // The note's text before the merge stays in its Versions.
            revisions::save_auto(
                &home,
                &note,
                AUTHOR,
                "Before merging a sync conflict",
                &ours,
            )?;
            vault::write(&note, both)?;
            Outcome::Merged
        }
        Settled::Review(display) => {
            match sync::review_entries(&ours, &display, AUTHOR, now_millis()) {
                Some(entries) => {
                    sidecar::store(&home, &note, &entries)?;
                    Outcome::Review(entries.len())
                }
                None => Outcome::Kept,
            }
        }
    };
    let trashed = match outcome {
        Outcome::Kept => None,
        _ => {
            let trashed = vault::trash(root, copy)?;
            revisions::trash_along(Some(root), copy, &trashed)?;
            Some(trashed)
        }
    };
    Ok(Some(Settle {
        note,
        outcome,
        trashed,
    }))
}

/// How old a copy must be before the watcher settles it: a sync tool writing it, or still
/// downloading it, has finished by then, and the next round settles it.
pub const SETTLE_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the file at `path` changed less than [`SETTLE_AFTER`] ago (a date in the future counts
/// as fresh: the clocks of two devices differ).
pub fn is_fresh(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|at| {
            std::time::SystemTime::now()
                .duration_since(at)
                .map_or(true, |age| age < SETTLE_AFTER)
        })
        .unwrap_or(false)
}

/// Settles every conflict copy among `paths` (a vault's notes), skipping those whose note `skip`
/// refuses (a note being edited). A copy that fails to settle is left as it is.
pub fn settle_all(root: &Path, paths: &[PathBuf], skip: impl Fn(&Path) -> bool) -> Vec<Settle> {
    paths
        .iter()
        .filter(|path| note_of(path).is_some_and(|note| !skip(&note)))
        .filter_map(|copy| settle_copy(root, copy).ok().flatten())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkuno_logic::pending;

    fn temp(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("inkuno-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Projects")).unwrap();
        root
    }

    fn put(path: &Path, text: &str) {
        fs::write(path, text).unwrap();
    }

    #[test]
    fn a_copy_just_written_is_fresh() {
        let root = temp("fresh");
        let copy = root.join("Plan (Ana's conflicted copy).md");
        put(&copy, "a\n");
        assert!(is_fresh(&copy));
        let old = std::time::SystemTime::now() - SETTLE_AFTER * 2;
        fs::File::options()
            .write(true)
            .open(&copy)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(!is_fresh(&copy));
        assert!(!is_fresh(&root.join("gone.md")));
    }

    #[test]
    fn a_copy_with_nothing_new_goes_to_the_trash() {
        let root = temp("same");
        let note = root.join("Projects/HooMate.md");
        let copy = root.join("Projects/HooMate (sachin koli's conflicted copy).md");
        put(&note, "# HooMate\nPrototype: x\nhoomate\n");
        put(&copy, "# HooMate\nPrototyhoomate\n");
        let done = settle_copy(&root, &copy).unwrap().unwrap();
        assert_eq!(done.outcome, Outcome::Same);
        assert!(!copy.exists());
        assert!(done.trashed.unwrap().exists());
        assert_eq!(
            fs::read_to_string(&note).unwrap(),
            "# HooMate\nPrototype: x\nhoomate\n"
        );
    }

    #[test]
    fn separate_edits_merge_and_the_old_text_stays_in_versions() {
        let root = temp("merge");
        let note = root.join("Plan.md");
        let copy = root.join("Plan (Mac's conflicted copy 2026-12-14).md");
        put(&note, "top\nmine\nmiddle\nend\n");
        put(&copy, "top\nmiddle\ntheirs\nend\n");
        let done = settle_copy(&root, &copy).unwrap().unwrap();
        assert_eq!(done.outcome, Outcome::Merged);
        assert_eq!(
            fs::read_to_string(&note).unwrap(),
            "top\nmine\nmiddle\ntheirs\nend\n"
        );
        let home = Home::Vault(root.clone());
        let versions = revisions::all(&home, &note).unwrap();
        assert_eq!(versions.last().unwrap().text, "top\nmine\nmiddle\nend\n");
        assert!(!copy.exists());
    }

    #[test]
    fn a_clash_waits_on_the_note_as_changes_to_review() {
        let root = temp("review");
        let note = root.join("Plan.md");
        let copy = root.join("Plan.sync-conflict-20261214-101500-ABCDEFG.md");
        put(&note, "a\nmine\nz\n");
        put(&copy, "a\ntheirs\nz\n");
        let done = settle_copy(&root, &copy).unwrap().unwrap();
        assert_eq!(done.outcome, Outcome::Review(1));
        assert_eq!(fs::read_to_string(&note).unwrap(), "a\nmine\nz\n");
        let home = Home::Vault(root.clone());
        let shown = sidecar::display(Some(&home), &note, "a\nmine\nz\n");
        assert_eq!(pending::accept_all(&shown), "a\ntheirs\nz\n");
        assert!(!copy.exists());
    }

    #[test]
    fn a_note_with_changes_of_its_own_keeps_both_files() {
        let root = temp("busy");
        let note = root.join("Plan.md");
        let copy = root.join("Plan (conflict 2026-12-14).md");
        put(&note, "a\nmine\nz\n");
        put(&copy, "a\ntheirs\nz\n");
        let home = Home::Vault(root.clone());
        let marked = pending::propose("a\nmine\nz\n", "a\nmine\nz\n", "a\nother\nz\n").unwrap();
        sidecar::save(Some(&home), &note, &marked, "ana").unwrap();
        let done = settle_copy(&root, &copy).unwrap().unwrap();
        assert_eq!(done.outcome, Outcome::Kept);
        assert!(copy.exists());
    }

    #[test]
    fn a_copy_without_its_note_or_a_plain_note_is_left_alone() {
        let root = temp("alone");
        let copy = root.join("Gone (Mac's conflicted copy).md");
        put(&copy, "a\n");
        assert_eq!(settle_copy(&root, &copy).unwrap(), None);
        let plain = root.join("Week (plan).md");
        put(&plain, "a\n");
        assert_eq!(settle_copy(&root, &plain).unwrap(), None);
        let all = settle_all(&root, &[copy.clone(), plain.clone()], |_| false);
        assert!(all.is_empty());
        assert!(copy.exists() && plain.exists());
    }

    #[test]
    fn a_note_being_edited_is_skipped() {
        let root = temp("skip");
        let note = root.join("Plan.md");
        let copy = root.join("Plan (Mac's conflicted copy).md");
        put(&note, "a\n");
        put(&copy, "a\n");
        assert!(settle_all(&root, std::slice::from_ref(&copy), |n| n == note).is_empty());
        assert!(copy.exists());
        assert_eq!(
            settle_all(&root, std::slice::from_ref(&copy), |_| false).len(),
            1
        );
        assert!(!copy.exists());
    }
}

/// Measures, not checks: `cargo test -p inkuno-platform --release -- --ignored --nocapture bench_vault`.
#[cfg(test)]
mod bench {
    use super::*;
    use std::time::Instant;

    fn vault(notes: usize) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("inkuno-bench-{notes}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for i in 0..notes {
            let dir = root.join(format!("folder {}", i % 40));
            fs::create_dir_all(&dir).unwrap();
            let body = format!(
                "# Note {i}\n\nArea: [[Note {}]] #tag{}\n\n- [ ] task {i} due:2026-12-{:02}\n{}\n",
                (i * 7) % notes,
                i % 30,
                1 + i % 28,
                "Some words about the project and its plan. ".repeat(20)
            );
            fs::write(dir.join(format!("Note {i}.md")), body).unwrap();
        }
        root
    }

    #[test]
    #[ignore]
    fn bench_vault() {
        for notes in [2_000, 10_000] {
            let root = vault(notes);
            let start = Instant::now();
            let (found, _, _) = vault::scan(&root);
            let scan = start.elapsed();
            let start = Instant::now();
            let _ = vault::rescan_full(&root, &found);
            let rescan = start.elapsed();
            let paths: Vec<PathBuf> = found.iter().map(|n| n.path.clone()).collect();
            let start = Instant::now();
            let copies = paths
                .iter()
                .filter(|p| sync::target_of(&p.file_name().unwrap().to_string_lossy()).is_some())
                .count();
            let detect = start.elapsed();
            let note = root.join("folder 1/Note 1.md");
            let text = fs::read_to_string(&note).unwrap();
            let start = Instant::now();
            for _ in 0..100 {
                vault::write(&note, &text).unwrap();
            }
            let save = start.elapsed() / 100;
            let copy = root.join("folder 1/Note 1 (iPhone's conflicted copy).md");
            fs::write(&copy, text.replace("task 1", "task one")).unwrap();
            let start = Instant::now();
            let settled = settle_all(&root, std::slice::from_ref(&copy), |_| false);
            let settle = start.elapsed();
            println!(
                "{notes} notes: first scan {scan:?}, rescan unchanged {rescan:?}, find copies {detect:?} ({copies}), save {save:?}, settle one copy {settle:?} ({:?})",
                settled[0].outcome
            );
            fs::remove_dir_all(&root).unwrap();
        }
    }
}
