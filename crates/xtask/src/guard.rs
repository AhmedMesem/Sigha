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

/// What `HEAD` holds for a file, or `None` when git cannot say (a root that is
/// not a repository, a file nobody has committed).
///
/// This is the check a saved copy needs before it is written over the tree. The
/// slot was filled by a run that has since died, and the tree may have moved
/// under it: on 11 December a slot holding the old `gates/laws/lzw.txt` was put
/// back over a commit that had rewritten the file, the tree turned dirty by an
/// act nobody had just done, and `mutate` refused to run. A saved copy that
/// disagrees with `HEAD` is not an original - it is a leftover.
fn committed_bytes(root: &Path, rel: &str) -> HeadState {
    let has_head = std::process::Command::new("git")
        .args(["-C"])
        .arg(root)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_head {
        return HeadState::Unknown;
    }
    match std::process::Command::new("git")
        .args(["-C"])
        .arg(root)
        .args(["show", &format!("HEAD:{rel}")])
        .output()
    {
        Ok(out) if out.status.success() => match String::from_utf8(out.stdout) {
            Ok(text) => HeadState::Bytes(text),
            Err(_) => HeadState::Unknown,
        },
        Ok(_) => HeadState::Absent,
        Err(_) => HeadState::Unknown,
    }
}

/// What `HEAD` says about a path a saved copy names.
#[derive(Debug, PartialEq, Eq)]
enum HeadState {
    /// git cannot answer: no repository, no commit, or no git at all.
    Unknown,
    /// There is a commit, and the path is not in it.
    Absent,
    /// The bytes the commit holds for the path.
    Bytes(String),
}

/// Put back what a run that was killed left changed.
///
/// Only files that differ are written, each one is verified byte for byte, and
/// the directory is emptied once they are back, so a repair cannot be read as an
/// edit someone else made. A run that cannot repair refuses to continue rather
/// than call the tree clean.
///
/// A slot is used only when git agrees it holds what `HEAD` holds. When it does
/// not, the slot is dropped: the bytes in it are older than a commit, so writing
/// them back would make the tree dirty with an edit no one made, which is the
/// state that made `mutate` refuse a tree that was fine.
pub fn recover_originals(root: &Path, orig_dir: &Path) -> Result<Vec<String>, String> {
    let index_path = orig_dir.join(INDEX);
    let Ok(text) = std::fs::read_to_string(&index_path) else { return Ok(Vec::new()) };
    let mut repaired = Vec::new();
    for rel in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let from = slot(orig_dir, rel);
        let Ok(original) = std::fs::read_to_string(&from) else { continue };
        match committed_bytes(root, rel) {
            HeadState::Absent => {
                // The commit does not have this path at all: the file was renamed
                // or removed since the copy was taken, so writing it back creates
                // an untracked file and the tree is dirty with an edit nobody
                // made. Measured on 11 December: a slot for gates/laws/castwrite.txt
                // outlived the rename to casts.txt and mutate refused every run.
                eprintln!(
                    "xtask: dropped a saved copy of {rel}: HEAD has no such path, so the copy names a file that was renamed or removed"
                );
                std::fs::remove_file(&from)
                    .map_err(|e| format!("cannot empty {}: {e}", from.display()))?;
                continue;
            }
            HeadState::Bytes(head) if head != original => {
                // The saved copy is older than the commit that holds the file. It
                // is a leftover, not an original: drop it and leave the tree alone.
                eprintln!(
                    "xtask: dropped a saved copy of {rel}: HEAD holds different bytes, so the copy is older than a commit and not an original"
                );
                std::fs::remove_file(&from)
                    .map_err(|e| format!("cannot empty {}: {e}", from.display()))?;
                continue;
            }
            _ => {}
        }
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

    /// Where one test's originals live.
    ///
    /// `originals_dir` reads `CARGO_TARGET_DIR`, and every lane exports one, so
    /// three tests that each asked it shared a single directory and a single
    /// index: a test that recovered emptied the slot another had recorded, and
    /// the surviving slot could hold another test's mutant bytes. The suite
    /// passed alone and failed beside its siblings - green, then red, then red
    /// in three consecutive runs. Each test keeps its own under its own scratch
    /// root, which is what the directory is for.
    fn test_originals(root: &Path) -> PathBuf {
        root.join("target").join("xtask-originals")
    }

    /// The defect this pins: a run killed between the edit and the put-back left
    /// the file changed on disk, and the process that could have said so was
    /// gone.
    #[test]
    fn a_killed_run_is_repaired_by_the_next_one() {
        let root = scratch("recover");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = test_originals(&root);
        record_originals(&root, &orig_dir, &["a.rs".to_string()]).expect("record");
        std::fs::write(&file, "fn b() {}\n").expect("mutate");
        let repaired = recover_originals(&root, &orig_dir).expect("recover");
        assert_eq!(repaired, vec!["a.rs".to_string()]);
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "fn a() {}\n");
        assert!(!orig_dir.join(INDEX).exists());
    }


    /// The defect this pins: a saved copy outlived the commit that rewrote the
    /// file, and the next run put it back, so the tree was dirty with an edit
    /// nobody had just made and `mutate` refused to run over it. The copy is a
    /// leftover, and a leftover is dropped, not restored.
    #[test]
    fn a_saved_copy_older_than_the_commit_is_dropped_not_put_back() {
        let root = scratch("stale-slot");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .expect("git")
        };
        git(&["init", "-q"]);
        std::fs::write(root.join("a.rs"), "fn now() {}\n").expect("write");
        git(&["add", "a.rs"]);
        git(&["commit", "-q", "-m", "the file as committed"]);
        let orig_dir = originals_dir(&root);
        std::fs::create_dir_all(&orig_dir).expect("dir");
        std::fs::write(orig_dir.join("a.rs"), "fn old() {}\n").expect("stale slot");
        std::fs::write(orig_dir.join(INDEX), "a.rs\n").expect("index");
        let repaired = recover_originals(&root, &orig_dir).expect("recover");
        assert!(repaired.is_empty(), "a leftover was put back: {repaired:?}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.rs")).expect("read"),
            "fn now() {}\n",
            "the file was overwritten by a leftover"
        );
        assert!(!orig_dir.join(INDEX).exists());
        assert!(!orig_dir.join("a.rs").exists(), "the leftover is still on disk");
    }


    /// The defect this pins: a saved copy for a path the commit does not have -
    /// a file renamed since the copy was taken - was put back, and the tree was
    /// dirty with an untracked file that no one had created.
    #[test]
    fn a_saved_copy_of_a_path_the_commit_does_not_have_is_dropped() {
        let root = scratch("absent-path");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .expect("git")
        };
        git(&["init", "-q"]);
        std::fs::write(root.join("kept.rs"), "fn kept() {}\n").expect("write");
        git(&["add", "kept.rs"]);
        git(&["commit", "-q", "-m", "one file"]);
        let orig_dir = originals_dir(&root);
        std::fs::create_dir_all(&orig_dir).expect("dir");
        std::fs::write(orig_dir.join("gone.rs"), "fn gone() {}\n").expect("stale slot");
        std::fs::write(orig_dir.join(INDEX), "gone.rs\n").expect("index");
        let repaired = recover_originals(&root, &orig_dir).expect("recover");
        assert!(repaired.is_empty(), "a path the commit lacks was put back: {repaired:?}");
        assert!(
            !root.join("gone.rs").exists(),
            "the restore created an untracked file the commit does not have"
        );
        assert!(!orig_dir.join(INDEX).exists());
    }

    #[test]
    fn a_clean_file_is_not_rewritten() {
        let root = scratch("clean");
        let file = root.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").expect("write");
        let orig_dir = test_originals(&root);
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
        let orig_dir = test_originals(&root);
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
