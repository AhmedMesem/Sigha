//! Where a measurement asks git what tree it is running in.
//!
//! This lives in the tests and not in `crates/sigha-claims` because asking git
//! means starting a program, and `tests/no_third_party_code.rs` walks every `src`
//! in the workspace and fails on a `Command::new` it was not given. A dev-only
//! crate is still a `src` to that walk. A test starts what it likes; the code the
//! binary ships starts nothing.
//!
//! The answer goes into the row, and it has to be a fact rather than a sentence:
//! a row measured on a tree with uncommitted changes names a commit that does not
//! contain the code that produced it, so it cannot be regenerated from its own
//! text. `clean` is `None` when git could not be asked, which is not the same
//! answer as clean.

#![allow(dead_code)] // a test that includes `common` and measures nothing still compiles this

use std::process::Command;

use sigha_claims::{Measure, Tree};

/// A measurement, with the tree it is about to run on recorded first.
///
/// Every measurement in a harness starts here rather than at `Measure::default`,
/// so a row cannot be written without the tree it was measured on.
pub fn measure() -> Measure {
    sigha_claims::row::set_tree(probe());
    Measure::default()
}

/// Ask git where this tree is.
fn probe() -> Tree {
    let dir = env!("CARGO_MANIFEST_DIR");
    let Some(sha) = git(dir, &["rev-parse", "HEAD"]) else {
        return Tree { sha: "unknown".into(), clean: None, dirty: Vec::new(), dirty_count: 0 };
    };
    let mut dirty: Vec<String> = Vec::new();
    let mut dirty_count = 0usize;
    for line in git(dir, &["status", "--porcelain"]).unwrap_or_default().lines() {
        // `XY path`: two status letters, a space, then the path.
        if line.len() < 4 {
            continue;
        }
        dirty_count += 1;
        if dirty.len() < 200 {
            dirty.push(line.chars().skip(3).collect::<String>());
        }
    }
    Tree { sha, clean: Some(dirty_count == 0), dirty, dirty_count }
}

/// One git command, trimmed. `None` when git is missing or the command failed.
fn git(dir: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
