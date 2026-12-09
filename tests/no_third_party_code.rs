//! Zero third-party code, and the only program the shipped build may start.
//!
//! The tree reached zero third-party crates on 2026-12-09 and the number is not
//! allowed to come back: one `cargo add` puts a registry crate back in the
//! lock, and nothing in a build says so. Vendoring is the other way it comes
//! back, as code pasted in with a licence header on it, which the lock cannot
//! see at all.
//!
//! The second half is the program the build starts: OCR needs `tesseract`
//! installed, and that is the one name allowed to appear because a person has to
//! be told what to install. Every other external program is either gone or on
//! its way out, and a new one has to fail here rather than arrive quietly.
//!
//! The scan covers what ships: `src/` and every `crates/*/src/`. Tests, the
//! harness, xtask and build scripts are developer tooling and are not compiled
//! into the binary.

use std::path::{Path, PathBuf};

/// Every Rust source that ships in the binary.
fn shipped_sources() -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(&PathBuf::from("src"), &mut out);
    let Ok(entries) = std::fs::read_dir("crates") else { return out };
    for entry in entries.flatten() {
        // xtask is the tree's own tooling: it runs git, cargo and the resource
        // compiler for us, and none of it is compiled into the binary.
        if entry.file_name() == "xtask" {
            continue;
        }
        let dir = entry.path().join("src");
        if dir.is_dir() {
            collect(&dir, &mut out);
        }
    }
    out.sort();
    out
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// The package names the workspace itself builds, read from the manifests.
fn workspace_packages() -> Vec<String> {
    let mut names = Vec::new();
    let mut manifests = vec![PathBuf::from("Cargo.toml")];
    for dir in ["crates", "harness"] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let p = if entry.file_name() == "Cargo.toml" {
                entry.path()
            } else {
                entry.path().join("Cargo.toml")
            };
            if p.is_file() {
                manifests.push(p);
            }
        }
    }
    for m in manifests {
        let text = std::fs::read_to_string(&m).unwrap_or_default();
        let mut in_package = false;
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with('[') {
                in_package = t == "[package]";
                continue;
            }
            if in_package {
                if let Some(rest) = t.strip_prefix("name = ") {
                    names.push(rest.trim().trim_matches('"').to_string());
                    break;
                }
            }
        }
    }
    names
}

/// The source with every `#[cfg(test)]` module cut out, because a test helper is
/// not shipped. The attribute is followed by a `mod` whose braces are matched so
/// the cut ends where the module does.
fn shipped_part(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut at = 0usize;
    while let Some(found) = src[at..].find("cfg(test)") {
        let start = at + found;
        let Some(open_rel) = src[start..].find('{') else { break };
        let open = start + open_rel;
        let mut depth = 0usize;
        let mut close = None;
        for i in open..bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        out.push_str(&src[at..start]);
        at = close + 1;
    }
    out.push_str(&src[at..]);
    out
}

/// The first argument of every `Command::new(...)` that is a string literal.
/// A call whose argument is a path, a variable or a lookup is not a name the
/// build chose, so it is not collected here.
fn program_literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(found) = src[at..].find("Command::new(") {
        let after = at + found + "Command::new(".len();
        let rest = src[after..].trim_start();
        if let Some(rest) = rest.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                let name = &rest[..end];
                if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'/') {
                    out.push(name.to_string());
                }
            }
        }
        at = after;
    }
    out
}

#[test]
fn every_package_in_the_lock_is_one_of_ours() {
    let lock = std::fs::read_to_string("Cargo.lock").expect("Cargo.lock at the package root");
    let ours = workspace_packages();
    assert!(ours.len() >= 9, "the workspace manifests were not read: {ours:?}");

    let mut found = Vec::new();
    for line in lock.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("name = ") {
            found.push(rest.trim().trim_matches('"').to_string());
        }
        assert!(
            !t.starts_with("source = "),
            "a package in Cargo.lock comes from somewhere other than this tree: {t}. \
             The tree is ours from end to end; a replacement is written here, not pulled in."
        );
    }
    assert!(!found.is_empty(), "Cargo.lock names no package");
    for name in &found {
        assert!(
            ours.contains(name),
            "{name} is in Cargo.lock and is not a package of this workspace: {ours:?}"
        );
    }
}

#[test]
fn the_shipped_code_starts_no_program_it_was_not_given() {
    // OCR is the one external program the build may start. It is named so the
    // person can install it; every other name here would be a dependency that
    // ships without being one.
    const ALLOWED: &[&str] = &["tesseract"];
    let mut found: Vec<(String, String)> = Vec::new();
    for path in shipped_sources() {
        let text = std::fs::read_to_string(&path).expect("source read");
        for name in program_literals(&shipped_part(&text)) {
            found.push((name, path.display().to_string()));
        }
    }
    let unexpected: Vec<&(String, String)> =
        found.iter().filter(|(n, _)| !ALLOWED.contains(&n.as_str())).collect();
    assert!(
        unexpected.is_empty(),
        "shipped code starts a program the build was not given: {unexpected:?}. \
         The rule is our own code or a tool a person installs by name."
    );
    assert!(
        found.iter().any(|(n, _)| n == "tesseract"),
        "tesseract is not started anywhere in the shipped code any more; \
         if OCR no longer shells out, remove it from ALLOWED so the exception does not outlive it"
    );
}

#[test]
fn no_shipped_file_carries_someone_elses_licence_header() {
    // The one file that keeps a third-party notice is the PDF core-font metrics,
    // which are Adobe's numbers rather than Adobe's code; NOTICE records it.
    const NOTICED: &[&str] = &["crates/sigha-base/src/std14_widths.rs"];
    let mut offenders = Vec::new();
    for path in shipped_sources() {
        let shown = path.display().to_string();
        if NOTICED.iter().any(|n| shown.ends_with(n)) {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("source read");
        for line in shipped_part(&text).lines() {
            let low = line.to_ascii_lowercase();
            if low.contains("copyright (c)")
                || low.contains("spdx-license-identifier")
                || low.contains("all rights reserved")
            {
                offenders.push(format!("{shown}: {}", line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "third-party code is back in the tree: {offenders:?}. \
         Vendored code is still someone else's code; it is rewritten here or it is not here."
    );
}
