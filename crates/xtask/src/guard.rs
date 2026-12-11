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
/// the cargo target directory, so they are never committed and never mistaken
/// for a source.
pub fn originals_dir(root: &Path) -> PathBuf {
    std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"))
        .join("xtask-originals")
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
    let files: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();

    // The snapshot records what was present before an interrupted run, not
    // whether later edits belong to that run or to the person working in the
    // tree. Validate every path before touching any of them. If one has moved,
    // preserve both the working tree and this recovery record for inspection.
    let mut changed = Vec::new();
    let mut missing = Vec::new();
    for rel in &files {
        let from = slot(orig_dir, rel);
        let original = match std::fs::read(&from) {
            Ok(bytes) => bytes,
            Err(_) => {
                missing.push((*rel).to_string());
                continue;
            }
        };
        match std::fs::read(root.join(rel)) {
            Ok(current) if current == original => {}
            _ => changed.push((*rel).to_string()),
        }
    }
    if !missing.is_empty() || !changed.is_empty() {
        let mut reasons = Vec::new();
        if !changed.is_empty() {
            reasons.push(format!("working-tree files differ from saved originals: {}", changed.join(", ")));
        }
        if !missing.is_empty() {
            reasons.push(format!("saved originals are missing for: {}", missing.join(", ")));
        }
        return Err(format!(
            "{}; kept {} for inspection and made no changes",
            reasons.join("; "),
            orig_dir.display()
        ));
    }

    for rel in files {
        let from = slot(orig_dir, rel);
        std::fs::remove_file(&from).map_err(|e| format!("cannot empty {}: {e}", from.display()))?;
    }
    std::fs::remove_file(&index_path).map_err(|e| format!("cannot empty {}: {e}", index_path.display()))?;
    Ok(Vec::new())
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

    /// The defect this pins: a run killed between the edit and the put-back left
    /// the file changed on disk, and the process that could have said so was
    /// gone.
    #[test]
    fn changed_working_tree_is_reported_without_overwriting() {
        let root = scratch("changed");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = originals_dir(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        std::fs::write(&file, "fn the_persons_work() {}\n").expect("edit");

        let error = recover_originals(&root, &orig_dir).expect_err("changed content must stop recovery");
        assert!(error.contains("a.rs"), "the error names the changed path: {error}");
        assert!(error.contains("made no changes"), "the error says no writes occurred: {error}");
        assert_eq!(
            std::fs::read_to_string(&file).expect("read"),
            "fn the_persons_work() {}\n",
            "recovery overwrote the changed working-tree content"
        );
        assert!(orig_dir.join(INDEX).exists(), "the recovery record remains for inspection");
    }

    #[test]
    fn recovery_preflights_every_file_before_refusing() {
        let root = scratch("preflight");
        std::fs::write(root.join("a.rs"), "fn a() {}\n").expect("write a");
        std::fs::write(root.join("b.rs"), "fn b() {}\n").expect("write b");
        let orig_dir = originals_dir(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string(), "b.rs".to_string()]).expect("record");
        std::fs::write(root.join("a.rs"), "fn moved_a() {}\n").expect("edit a");
        std::fs::write(root.join("b.rs"), "fn moved_b() {}\n").expect("edit b");

        let error = recover_originals(&root, &orig_dir).expect_err("changed files must stop recovery");
        assert!(error.contains("a.rs"), "the error names a.rs: {error}");
        assert!(error.contains("b.rs"), "the error names b.rs: {error}");
        assert_eq!(std::fs::read_to_string(root.join("a.rs")).expect("read a"), "fn moved_a() {}\n");
        assert_eq!(std::fs::read_to_string(root.join("b.rs")).expect("read b"), "fn moved_b() {}\n");
        assert!(orig_dir.join(INDEX).exists(), "the recovery record remains for inspection");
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
    fn a_second_recording_does_not_authorize_overwriting_changed_content() {
        let root = scratch("second-record");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = originals_dir(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        std::fs::write(&file, "fn b() {}\n").expect("edit");
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record again");
        let error = recover_originals(&root, &orig_dir).expect_err("changed content must be preserved");
        assert!(error.contains("a.rs"), "the error names the changed path: {error}");
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "fn b() {}\n");
        assert!(orig_dir.join(INDEX).exists(), "the recovery record remains for inspection");
    }
}
