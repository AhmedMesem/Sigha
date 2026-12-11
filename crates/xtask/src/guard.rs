//! The bytes a step replaced, and the two ways they come back.
//!
//! `mutate` and `prove` both rewrite a source file, run something that takes
//! minutes, and put the bytes back. Two things can stop the put-back: this
//! process leaves early, or something kills it outright. `Restore` covers the
//! first with `Drop`. `recover_originals` covers the second by keeping the bytes
//! where the next run looks before it believes anything about the tree.

use std::path::{Path, PathBuf};

/// A file that has been rewritten, and the promise to put it back.
pub struct Restore<'a> {
    root: &'a Path,
    file: String,
    original: String,
    armed: bool,
}

impl<'a> Restore<'a> {
    pub fn arm(root: &'a Path, file: &str, original: String) -> Restore<'a> {
        Restore { root, file: file.to_string(), original, armed: true }
    }

    /// Put the bytes back now, verified, and stop the guard from trying again.
    pub fn disarm(&mut self) -> Result<(), String> {
        write_back(self.root, &self.file, &self.original)?;
        self.armed = false;
        Ok(())
    }
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        if self.armed
            && let Err(e) = write_back(self.root, &self.file, &self.original)
        {
            eprintln!("xtask: {e}; the tree may still hold the change");
        }
    }
}

fn write_back(root: &Path, file: &str, original: &str) -> Result<(), String> {
    let path = root.join(file);
    std::fs::write(&path, original).map_err(|e| format!("cannot restore {file}: {e}"))?;
    let now = std::fs::read_to_string(&path).map_err(|e| format!("cannot re-read {file}: {e}"))?;
    if now != original {
        return Err(format!("{file} did not come back byte for byte"));
    }
    Ok(())
}

/// Where the bytes of a file are kept between the edit and the way back: under
/// the tree the run was given, so they are never committed and never mistaken
/// for a source.
///
/// It is resolved from `root` and from nothing else. It used to read
/// `CARGO_TARGET_DIR` first, so every test in one process recorded into the same
/// directory whenever that variable was exported, and the guard, mutate and
/// prove tests each assumed they owned it: under the default parallel harness one
/// test's `recover_originals` emptied the index another was reading. A test that
/// is only correct while a variable happens to be unset is not correct, and a
/// shared target directory says nothing about the tree a run is working on.
pub fn originals_dir(root: &Path) -> PathBuf {
    root.join("target").join("xtask-originals")
}

const INDEX: &str = "index.txt";

fn slot(orig_dir: &Path, rel: &str) -> PathBuf {
    orig_dir.join(rel.replace('/', "_"))
}

/// Keep the bytes of a file a run is about to rewrite, before it rewrites it.
///
/// Appending rather than replacing, so a step that records one file at a time
/// and a step that records its whole target list share one directory and one
/// index.
pub fn record_originals(root: &Path, orig_dir: &Path, files: &[String]) -> Result<(), String> {
    std::fs::create_dir_all(orig_dir)
        .map_err(|e| format!("cannot make {}: {e}", orig_dir.display()))?;
    let index_path = orig_dir.join(INDEX);
    let mut index = std::fs::read_to_string(&index_path).unwrap_or_default();
    for rel in files {
        let Ok(text) = std::fs::read_to_string(root.join(rel)) else { continue };
        let kept = slot(orig_dir, rel);
        // The first recording wins. A second one is a run that found the tree
        // already changed, and the bytes in the slot are older than the ones it
        // is holding: writing them here would make a mutant the original and
        // leave the repair with nothing to put back.
        if !kept.exists() {
            std::fs::write(&kept, &text).map_err(|e| format!("cannot keep {rel}: {e}"))?;
        }
        if !index.lines().any(|l| l.trim() == rel.as_str()) {
            index.push_str(rel);
            index.push('\n');
        }
    }
    std::fs::write(&index_path, index).map_err(|e| format!("cannot write {}: {e}", index_path.display()))
}

/// Put back what a run that was killed left changed.
///
/// Only files that differ are written, each one is verified byte for byte, and
/// the directory is emptied once they are back, so a repair cannot be read as an
/// edit someone else made. A run that cannot repair refuses to continue rather
/// than call the tree clean.
pub fn recover_originals(root: &Path, orig_dir: &Path) -> Result<Vec<String>, String> {
    let index_path = orig_dir.join(INDEX);
    let Ok(text) = std::fs::read_to_string(&index_path) else { return Ok(Vec::new()) };
    let mut repaired = Vec::new();
    for rel in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let from = slot(orig_dir, rel);
        let Ok(original) = std::fs::read_to_string(&from) else { continue };
        if std::fs::read_to_string(root.join(rel)).unwrap_or_default() != original {
            write_back(root, rel, &original)?;
            repaired.push(rel.to_string());
        }
        std::fs::remove_file(&from).map_err(|e| format!("cannot empty {}: {e}", from.display()))?;
    }
    std::fs::remove_file(&index_path).map_err(|e| format!("cannot empty {}: {e}", index_path.display()))?;
    Ok(repaired)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    /// The defect this pins: the originals directory was resolved from
    /// `CARGO_TARGET_DIR`, so two tests in one process shared one index and the
    /// first `recover_originals` emptied it under the others. Two roots have to
    /// resolve to two directories, whatever the environment says.
    #[test]
    fn two_roots_get_two_originals_directories() {
        let a = scratch("distinct-a");
        let b = scratch("distinct-b");
        let da = originals_dir(&a);
        let db = originals_dir(&b);
        assert_ne!(da, db, "both roots resolve to {}", da.display());
        assert!(da.starts_with(&a), "{} is not under {}", da.display(), a.display());
        assert!(db.starts_with(&b), "{} is not under {}", db.display(), b.display());
    }

    /// The same thing as a run, not as a path: two users of the helper at once
    /// each get their own bytes back, and neither empties the other's index.
    #[test]
    fn two_runs_at_once_do_not_empty_each_other() {
        let mut joins = Vec::new();
        for name in ["race-a", "race-b"] {
            let root = scratch(name);
            std::fs::write(root.join("a.rs"), "fn a() {}\n").expect("write");
            joins.push(std::thread::spawn(move || {
                let dir = originals_dir(&root);
                record_originals(&root, &dir, &["a.rs".to_string()]).expect("record");
                std::fs::write(root.join("a.rs"), "fn mutant() {}\n").expect("mutate");
                let repaired = recover_originals(&root, &dir).expect("recover");
                (repaired, std::fs::read_to_string(root.join("a.rs")).expect("read"))
            }));
        }
        for join in joins {
            let (repaired, text) = join.join().expect("thread");
            assert_eq!(repaired, vec!["a.rs".to_string()]);
            assert_eq!(text, "fn a() {}\n");
        }
    }

    /// The defect this pins: a run killed between the edit and the put-back left
    /// the file changed on disk, and the process that could have said so was
    /// gone.
    #[test]
    fn a_killed_run_is_repaired_by_the_next_one() {
        let root = scratch("recover");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = originals_dir(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        std::fs::write(&file, "fn b() {}\n").expect("mutate");
        let repaired = recover_originals(&root, &orig_dir).expect("recover");
        assert_eq!(repaired, vec!["a.rs".to_string()]);
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "fn a() {}\n");
        assert!(!orig_dir.join(INDEX).exists());
    }

    #[test]
    fn a_clean_file_is_not_rewritten() {
        let root = scratch("clean");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = originals_dir(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        let repaired = recover_originals(&root, &orig_dir).expect("recover");
        assert!(repaired.is_empty());
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "fn a() {}\n");
    }

    /// The defect this pins: the next run recorded the bytes it found as the
    /// original before it recovered them, so the mutant became the truth and the
    /// repair had nothing left to put back.
    #[test]
    fn a_second_recording_keeps_the_first_bytes() {
        let root = scratch("second-record");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = originals_dir(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        std::fs::write(&file, "fn b() {}\n").expect("mutate");
        // The run that finds a changed tree records what it finds before it
        // looks at anything; that must not be able to make the mutant the
        // original.
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record again");
        let repaired = recover_originals(&root, &orig_dir).expect("recover");
        assert_eq!(repaired, vec!["a.rs".to_string()]);
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "fn a() {}\n");
    }
}
