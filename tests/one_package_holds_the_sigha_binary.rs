//! One binary called `sigha`, in one package.
//!
//! `cargo run` at the root answered "could not determine which binary to run"
//! with a list of forty names, and part of the cause was two packages each
//! producing a binary called `sigha`: the root package pointing at the cli's
//! source while the cli package still produced its own. Nothing in a build shows
//! that, and it is one manifest edit away from coming back.

use std::path::PathBuf;

fn manifest_paths() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("Cargo.toml")];
    for dir in ["crates", "harness"] {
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
        if in_bin {
            if let Some(rest) = t.strip_prefix("name = ") {
                names.push(rest.trim().trim_matches('"').to_string());
            }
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
            holders.push(path.display().to_string());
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
