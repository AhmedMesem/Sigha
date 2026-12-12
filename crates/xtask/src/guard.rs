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
