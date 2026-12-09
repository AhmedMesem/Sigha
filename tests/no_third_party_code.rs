//! Zero third-party code, and the only program the shipped build may start.
//!
//! The tree reached zero third-party crates on 2026-12-09 and the number is not
//! allowed to come back: one `cargo add` puts a registry crate back in the
//! lock, and nothing in a build says so. Vendoring is the other way it comes
//! back, as code pasted in with a licence header on it, which the lock cannot
//! see at all.
//!
//! The second half is the program the build starts. OCR needs `tesseract`
//! installed, and that name is allowed because a person has to be told what to
//! install. The external media tool is still started from `src/video.rs`, and
//! that is the one exception this file carries: it is a named constant, it is
//! allowed exactly one site, and the test fails when it grows and fails again
//! when it is gone, so the exception cannot outlive the reason for it. Every
//! other program has to fail here rather than arrive quietly.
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

/// The name a `Command::new(...)` or `which(...)` call gives as a string
/// literal. Both are read because a program looked up by name and started from
/// the result is the same dependency as one named at the spawn, and the one we
/// are trying to remove is spelled the second way: `which("ffmpeg")` at
/// `src/video.rs:25`, then `Command::new(&bin)` at `:1142`. A call whose
/// argument is a path, a variable or a computed value names no program here.
fn program_names(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for call in ["Command::new(", "which("] {
        let mut at = 0usize;
        while let Some(found) = src[at..].find(call) {
            let after = at + found + call.len();
            let rest = src[after..].trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                if let Some(end) = rest.find('"') {
                    let name = &rest[..end];
                    if !name.is_empty()
                        && name.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'/'
                        })
                    {
                        out.push(name.to_string());
                    }
                }
            }
            at = after;
        }
    }
    out
}

/// Every shipped file that starts a process at all, whatever it names, so a
/// program whose name is computed is still covered by where it is started.
/// Each one is here for a reason: `video.rs` the media tool, `ocr.rs`
/// `tesseract`, `pty.rs` the terminal program the person typed, and `repair.rs`,
/// `imgconv.rs` and `util.rs` restart this same binary for one file.
const FILES_THAT_START_A_PROCESS: &[&str] = &[
    "src/video.rs",
    "src/ocr.rs",
    "src/repair.rs",
    "src/imgconv.rs",
    "src/util.rs",
    "src/wui/pty.rs",
];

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
    // OCR is an external program the build may start. It is named so the person
    // can install it; every other name here would be a dependency that ships
    // without being one.
    const ALLOWED: &[&str] = &["tesseract"];
    // The external media tool, on its way out. One site, no more, and the test
    // fails when the site is gone so this constant is deleted with it.
    const GRANDFATHERED: &str = "ffmpeg";

    let mut found: Vec<(String, String)> = Vec::new();
    let mut spawns_in: Vec<String> = Vec::new();
    for path in shipped_sources() {
        let shown = path.display().to_string();
        let text = shipped_part(&std::fs::read_to_string(&path).expect("source read"));
        for name in program_names(&text) {
            found.push((name, shown.clone()));
        }
        if text.contains("Command::new(") {
            spawns_in.push(shown);
        }
    }

    let unexpected: Vec<&(String, String)> = found
        .iter()
        .filter(|(n, _)| !ALLOWED.contains(&n.as_str()) && n != GRANDFATHERED)
        .collect();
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

    let grandfathered: Vec<&(String, String)> =
        found.iter().filter(|(n, _)| n == GRANDFATHERED).collect();
    assert!(
        grandfathered.len() <= 1,
        "{GRANDFATHERED} is reached from {} places: {grandfathered:?}. \
         The allowance is one site and it only shrinks; a second way to reach it is a \
         second dependency to remove.",
        grandfathered.len()
    );
    assert!(
        !grandfathered.is_empty(),
        "{GRANDFATHERED} is no longer reached from the shipped code: the fallback is gone, \
         so delete GRANDFATHERED from this test in the same commit. An allowance left behind \
         reads as a dependency that is still there."
    );
    assert_eq!(
        grandfathered[0].1, "src/video.rs",
        "the {GRANDFATHERED} allowance has moved out of src/video.rs, to {}; \
         the constant names one site and this is not it",
        grandfathered[0].1
    );

    let strangers: Vec<&String> = spawns_in
        .iter()
        .filter(|f| !FILES_THAT_START_A_PROCESS.contains(&f.as_str()))
        .collect();
    assert!(
        strangers.is_empty(),
        "a shipped file that was not known to start a process does now: {strangers:?}. \
         Add it here with what it starts and why, or keep the spawn out of the build."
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
