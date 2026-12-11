//! One binary called `sigha`, in one package.
//!
//! `cargo run` at the root answered "could not determine which binary to run"
//! with a list of forty names, and part of the cause was two packages each
//! producing a binary called `sigha`: the root package pointing at the cli's
//! source while the cli package still produced its own. Nothing in a build shows
//! that, and it is one manifest edit away from coming back.

#[path = "common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};

/// How a manifest path is written when it is compared against the value expected
/// below. Every path this test compares goes through here, so the Windows spelling
/// and the slash spelling are the same manifest before anything is compared.
fn shown(path: &Path) -> String {
    common::as_slash(path)
}

fn manifest_paths() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("Cargo.toml")];
    for dir in ["crates", "tests"] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path().join("Cargo.toml");
            if p.is_file() {
                out.push(p);
            }
        }
    }
    out
}

/// The names under every `[[bin]]` section of one manifest.
fn bin_names(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_bin = false;
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_bin = t == "[[bin]]";
            continue;
        }
        if in_bin
            && let Some(rest) = t.strip_prefix("name = ") {
                names.push(rest.trim().trim_matches('"').to_string());
            }
    }
    names
}

#[test]
fn exactly_one_package_declares_a_binary_named_sigha() {
    let mut holders: Vec<String> = Vec::new();
    for path in manifest_paths() {
        let text = std::fs::read_to_string(&path).expect("a manifest reads");
        if bin_names(&text).iter().any(|n| n == "sigha") {
            holders.push(shown(&path));
        }
    }
    assert_eq!(
        holders,
        vec!["crates/sigha-cli/Cargo.toml".to_string()],
        "more than one manifest declares a binary called `sigha`, or the one that does has moved. \
         Two packages producing one name is how `cargo run` stopped being able to choose at the \
         root, and it does not show up in a build"
    );
}

/// The comparison above is between a path found by walking the tree and a path
/// written with slashes in this file. On Windows the walk hands back backslashes,
/// so the two spellings have to be the same path before they are compared: the
/// suite went red there on run 48425066539 with `crates\\sigha-cli\\Cargo.toml`
/// against `crates/sigha-cli/Cargo.toml`, and nothing about the manifest was wrong.
///
/// The case is synthetic on purpose: it is the Windows spelling, written here, so
/// that a Linux run of this suite can watch the comparison fail.
#[test]
fn a_manifest_path_written_the_way_windows_hands_it_back_is_the_same_manifest() {
    assert_eq!(
        shown(Path::new("crates\\sigha-cli\\Cargo.toml")),
        "crates/sigha-cli/Cargo.toml"
    );
    assert_eq!(
        shown(Path::new("crates/sigha-cli/Cargo.toml")),
        "crates/sigha-cli/Cargo.toml"
    );
    // The normalisation must not make two different manifests the same manifest.
    assert_ne!(
        shown(Path::new("crates\\other\\Cargo.toml")),
        "crates/sigha-cli/Cargo.toml"
    );
}
