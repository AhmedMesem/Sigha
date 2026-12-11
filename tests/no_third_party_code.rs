//! Nothing third-party arrives quietly, and the only program the shipped build
//! may start.
//!
//! The tree reached zero registry crates on 2026-12-09 and none comes back: one
//! `cargo add` puts a registry package in the lock, and nothing in a build says
//! so. Code copied in from another project is a different thing and it does
//! not arrive at all. The owner's rule, stated 2026-12-09: any learning method
//! is allowed as long as the product comes out better and competitive, and
//! reading a public implementation to understand a format is fine - no code is
//! taken and no third-party name appears in the tree. Vendored code is their
//! code, not ours, and 44a2555 removed the last copy on that reading.
//!
//! This file used to permit a copy under four conditions. Those conditions read
//! as permission for exactly what the rule refuses, so they are gone and a
//! vendor directory now fails by name. What stays is the accounting for
//! third-party text that ships as data rather than as code - a generated table,
//! a notice that has to travel with it - which is a different category and is
//! checked at the bottom of this file.
//!
//! The second half is the program the build starts. OCR starts none at all: the
//! reader was removed and the image-to-text route refuses instead, so the name
//! it used to carry is gone from the allowance rather than left behind. The
//! external media tool is still started from `src/video.rs`, and
//! that is the one exception this file carries: it is a named constant, it is
//! allowed exactly one site, and the test fails when it grows and fails again
//! when it is gone, so the exception cannot outlive the reason for it. Every
//! other program has to fail here rather than arrive quietly.
//!
//! The scan covers what ships: `src/`, every `crates/*/src/`, and every vendor
//! directory under them. Tests, the harness, xtask and build scripts are
//! developer tooling and are not compiled into the binary.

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
    for dir in ["crates", "tests"] {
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
            if in_package
                && let Some(rest) = t.strip_prefix("name = ") {
                    names.push(rest.trim().trim_matches('"').to_string());
                    break;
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
        for (i, &b) in bytes.iter().enumerate().skip(open) {
            match b {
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
            if let Some(rest) = rest.strip_prefix('"')
                && let Some(end) = rest.find('"') {
                    let name = &rest[..end];
                    if !name.is_empty()
                        && name.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'/'
                        })
                    {
                        out.push(name.to_string());
                    }
                }
            at = after;
        }
    }
    out
}

/// Every shipped file that starts a process at all, whatever it names, so a
/// program whose name is computed is still covered by where it is started.
/// Each one is here for a reason: `video.rs` the media tool, `pty.rs` the
/// terminal program the person typed, and `repair.rs`,
/// `imgconv.rs` and `util.rs` restart this same binary for one file.
/// Whether two paths name the same site, whatever separator the platform hands
/// back. A path found by walking the tree carries the platform's separator, so on
/// Windows `src\\video.rs` and the slash-written constant below are the same file
/// and a plain string comparison says they are not.
fn same_site(found: &str, named: &str) -> bool {
    as_slash(found) == as_slash(named)
}

/// The form a path is compared in: whatever separator the platform handed back,
/// compared as slashes. A bug that only appears on Windows is pinned by feeding
/// this the Windows-shaped string, not by waiting for a Windows runner.
fn as_slash(path: &str) -> String {
    path.replace('\\', "/")
}

const FILES_THAT_START_A_PROCESS: &[&str] = &[
    "src/video.rs",
    "src/repair.rs",
    "src/imgconv.rs",
    "src/util.rs",
    "crates/lawha/src/pty.rs",
    // The fuzz harness starts one program and it is a copy of itself: the child
    // process is the crash isolation, so a panic, a hang or an abort in a reader
    // kills the child and the run keeps going with the bytes that did it. It is a
    // development tool, not code that ships.
    "crates/sigha-fuzz/src/main.rs",
    // The AppImage runtime starts one program and it is the payload's own copy
    // of this program: `usr/bin/sigha`, extracted from the image the file is
    // running out of, with the arguments it was given. It is `CommandExt::exec`,
    // which replaces this process rather than spawning a child, so no child
    // process ships - the question a reader will ask first, and the reason this
    // is an entry rather than a violation of the rule above.
    "crates/sigha-appimage/src/launcher.rs",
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

/// The collection hands every comparison a slash-form path, so a file found as
/// `src\\ocr.rs` on Windows matches the constant written as `src/ocr.rs`. This
/// is the witness for a bug the Linux runner cannot otherwise produce: with the
/// normalisation removed this fails on Linux, naming the path it could not match.
#[test]
fn a_windows_shaped_path_names_the_site_the_constant_names() {
    for windows_shaped in ["src\\repair.rs", "src\\video.rs", "crates\\lawha\\src\\pty.rs"] {
        assert!(
            FILES_THAT_START_A_PROCESS
                .iter()
                .any(|named| as_slash(windows_shaped) == *named),
            "a path found as {windows_shaped} does not name any site in the constant; \
             the comparison is not normalised"
        );
    }
}

/// The other direction: a file that is genuinely absent must still be reported,
/// on the platform's spelling as much as on ours. Without this, a normalisation
/// that got looser while it got more general would make the strangers check pass
/// for the wrong reason.
#[test]
fn a_windows_shaped_path_that_names_no_site_is_still_reported() {
    // The dangerous shape is a file whose *name* is allow-listed but whose
    // place is not: a copy of video.rs outside src/. A matcher that got looser
    // while it got more general would let that through unreported.
    let absent = ["tools\\video.rs", "src\\extra\\ocr.rs", "src\\wui\\pty_copy.rs"];
    for windows_shaped in absent {
        assert!(
            !FILES_THAT_START_A_PROCESS
                .iter()
                .any(|named| as_slash(windows_shaped) == *named),
            "{windows_shaped} matched an allow-listed site; the matcher is too loose"
        );
    }
    let spawns_in: Vec<String> = absent.iter().map(|p| as_slash(p)).collect();
    let strangers: Vec<&String> = spawns_in
        .iter()
        .filter(|f| !FILES_THAT_START_A_PROCESS.contains(&f.as_str()))
        .collect();
    assert_eq!(
        strangers.len(),
        absent.len(),
        "a file that is not allow-listed was not reported as a stranger: {strangers:?}"
    );
}

#[test]
fn the_shipped_code_starts_no_program_it_was_not_given() {
    // Empty on purpose: the OCR reader that used to be the one entry is gone
    // from the tree, and a name left in an allowance outlives the reason for it.
    const ALLOWED: &[&str] = &[];
    // The external media tool, on its way out. One site, no more, and the test
    // fails when the site is gone so this constant is deleted with it.
    const GRANDFATHERED: &str = "ffmpeg";

    let mut found: Vec<(String, String)> = Vec::new();
    let mut spawns_in: Vec<String> = Vec::new();
    for path in all_shipped_rust() {
        // Normalised here, where the path is collected, rather than at each
        // comparison: this file already had `same_site` for the allowance check
        // and this one comparison bypassed it, which is why a commit that
        // normalised the notice lookup still left Windows red.
        let shown = as_slash(&path.display().to_string());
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
    assert!(
        same_site(&grandfathered[0].1, "src/video.rs"),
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
fn a_path_found_on_the_platform_names_the_same_site_as_the_one_written_with_slashes() {
    // The allowance check compares a path found by walking the tree against a
    // constant written with slashes. On Windows the walk hands back backslashes,
    // and before this the comparison failed there while the file it was looking at
    // was the right file: run 48411727661, windows job, "src\\video.rs" against
    // "src/video.rs".
    assert!(same_site("src\\video.rs", "src/video.rs"));
    assert!(same_site("src/video.rs", "src/video.rs"));
    assert!(same_site("src\\video.rs", "src\\video.rs"));
    assert!(!same_site("src\\other.rs", "src/video.rs"));
    assert!(!same_site("src\\video.rs", "src/other.rs"));

    // And the same normalisation reaches the two helpers every notice check goes
    // through, so a NOTICE written with slashes is found from a Windows walk.
    let notice = "File: crates/sigha-base/src/std14_widths.rs\n  Adobe terms\n";
    assert!(listed_path(notice, "crates\\sigha-base\\src\\std14_widths.rs"));
    assert!(names_path(
        "File: crates/sigha-base/src/std14_widths.rs",
        "crates\\sigha-base\\src\\std14_widths.rs"
    ));
    assert!(!listed_path(notice, "crates\\sigha-base\\src\\other.rs"));
}

#[test]
fn every_third_party_notice_in_the_shipped_code_is_accounted_for() {
    // Two kinds of third-party text ship here and each has exactly one way to be
    // accounted for.
    //
    // Our own files carry no notice at all: a notice in one of them means a copy
    // arrived outside a vendor directory, where nothing says where it came from.
    // The one exception is a file generated from published data, whose entry has
    // to say so in words, because a header in it would be ours on someone else's
    // data.
    //
    // A copy does not arrive at all, so there is nothing here to describe. The
    // conditions that used to sit in this place - Rust, a permissive licence, a
    // vendor directory, a NOTICE entry naming the commit - are what a lane
    // would have cited as permission. The refusal below is the rule instead.
    //
    // The licences that oblige something of our own code rather than of the
    // copy. A candidate under one of these is a question for the owner, not a
    // decision this test can make for him.
    const FORBIDDEN: &[&str] = &["MPL", "EPL", "LGPL", "GPL", "AGPL"];

    // The one licence the owner has answered for. The CA root bundle is certificate
    // data rather than anybody's program text, and on 2026-12-11 he decided it ships
    // with its terms recorded in NOTICE rather than being removed or read from the
    // machine it runs on. The exemption is the file, not the licence: the same terms
    // in any other entry of NOTICE still fail here.
    const ANSWERED_FOR: &str = "crates/sigha-net/src/crypto/roots/mozilla-2026-12-03.pem";

    let notice = std::fs::read_to_string("NOTICE").expect("NOTICE at the package root");
    let entries = notice_entries(&notice);
    // The entry a line belongs to is the last one that starts at or before it, and an
    // entry names its files by path, so this asks the entry rather than the line.
    let answered_for = |at: usize| -> bool {
        entries
            .iter()
            .rev()
            .find(|e| e.0 <= at)
            .is_some_and(|e| names_path(&e.1, ANSWERED_FOR))
    };

    for (at, line) in notice.lines().enumerate() {
        if answered_for(at + 1) {
            continue;
        }
        for licence in FORBIDDEN {
            if names_licence(line, licence) {
                panic!(
                    "NOTICE names {licence} at line {}: \"{}\". \
                     That licence obliges something of our own code, so the answer on it is \
                     no whatever the candidate is worth. The copy does not arrive and the \
                     licence question goes to the owner rather than being settled here.",
                    at + 1,
                    line.trim()
                );
            }
        }
    }

    let copies = vendor_dirs();
    assert!(
        copies.is_empty(),
        "these are copies of somebody else's code: {:?}. No third-party code ships \
         in this tree (owner's rule, 2026-12-09): any learning method is allowed and \
         reading a public implementation to understand a format is fine, but no code \
         is taken and no third-party name appears in the build. Write it here instead.",
        copies.iter().map(|d| d.display().to_string()).collect::<Vec<_>>()
    );

    // The other direction, which nothing read before this. The assert above
    // fails when a vendor directory exists; nothing looked at the entries, so an
    // entry listing a directory that is not here kept reading as a copy that
    // ships. It is not: the entry outlives the source, and no patch has to touch
    // it to make that so.
    let here: Vec<String> = vendor_dirs()
        .iter()
        .map(|d| d.display().to_string())
        .collect();
    let mut phantom = Vec::new();
    for (line, entry) in &entries {
        for named in vendor_dirs_listed(entry) {
            if !here.contains(&named) {
                phantom.push(format!(
                    "NOTICE line {line} names {named}, and there is no such directory in the tree"
                ));
            }
        }
    }
    assert!(
        phantom.is_empty(),
        "these NOTICE entries name a vendored copy that is not here: {phantom:?}. Either the \
         directory comes back or the entry goes with it; a notice for absent source is a claim \
         about the tree that is not true."
    );

    let mut unaccounted = Vec::new();
    let mut orphaned = Vec::new();
    for path in shipped_sources() {
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(&path).expect("source read");
        let carries = carries_a_notice(&text);
        let named = listed_path(&notice, &shown);
        match (carries, named) {
            (true, false) => unaccounted.push(shown),
            (false, true) => {
                let argued = entries
                    .iter()
                    .any(|(_, e)| names_path(e, &shown) && e.contains("generated from"));
                if !argued {
                    orphaned.push(shown);
                }
            }
            _ => {}
        }
    }
    assert!(
        unaccounted.is_empty(),
        "these shipped files carry someone else's notice and NOTICE does not name them: \
         {unaccounted:?}. A copy belongs in a vendor directory with its licence beside it; \
         anywhere else it is code nobody can trace."
    );
    assert!(
        orphaned.is_empty(),
        "NOTICE names these files and they carry no notice of their own: {orphaned:?}. \
         Either the header went with a rewrite, and the entry goes too, or the copy arrived \
         without it, and it goes back. A file generated from published data is the one \
         exception, and its entry says so in those words, because a header there would be \
         ours on someone else's data."
    );
}

/// Every vendor directory a NOTICE entry lists, as the path up to and including
/// the directory under `vendor/`. Only the `File:` and `Files:` block counts. An
/// entry that says a copy was removed names the old path in its prose, and that
/// is provenance rather than a listing of something that ships: item 8 names the
/// vendored `cavlc.rs` to say where the CAVLC tables came from.
fn vendor_dirs_listed(entry: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_files = false;
    for line in entry.lines() {
        let t = line.trim_start();
        let rest = if let Some(r) = t.strip_prefix("Files:") {
            in_files = true;
            r
        } else if let Some(r) = t.strip_prefix("File:") {
            in_files = true;
            r
        } else if opens_another_field(t) {
            in_files = false;
            continue;
        } else {
            t
        };
        if !in_files {
            continue;
        }
        for token in rest.split(|c: char| {
            c.is_whitespace() || c == ',' || c == '(' || c == ')' || c == '"' || c == '`'
        }) {
            let Some(at) = token.find("vendor/") else { continue };
            let head = &token[..at];
            if !(at == 0 || head.ends_with('/')) {
                continue;
            }
            let name: String = token[at + "vendor/".len()..]
                .chars()
                .take_while(|c| *c != '/')
                .collect();
            if name.is_empty() {
                continue;
            }
            let dir = format!("{head}vendor/{name}");
            if !out.contains(&dir) {
                out.push(dir);
            }
        }
    }
    out
}

/// Whether a NOTICE line opens a field other than the file list, which ends the
/// list above it.
fn opens_another_field(t: &str) -> bool {
    const FIELDS: [&str; 7] = [
        "Date added:",
        "Source:",
        "Material:",
        "Licence:",
        "License:",
        "Copyright",
        "sha256:",
    ];
    if FIELDS.iter().any(|f| t.starts_with(f)) {
        return true;
    }
    match t.split_once(". ") {
        Some((n, _)) => !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

fn vendor_dirs() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("src/vendor"), PathBuf::from("vendor")];
    if let Ok(entries) = std::fs::read_dir("crates") {
        for entry in entries.flatten() {
            if entry.file_name() == "xtask" {
                continue;
            }
            roots.push(entry.path().join("vendor"));
        }
    }
    let mut out = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                out.push(entry.path());
            }
        }
    }
    out.sort();
    out
}

/// The Rust files in a directory tree.
fn rust_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(dir, &mut out);
    out.sort();
    out
}

/// Every Rust file that ships: ours, and the copies that ship beside it.
fn all_shipped_rust() -> Vec<PathBuf> {
    let mut out = shipped_sources();
    for dir in vendor_dirs() {
        out.extend(rust_under(&dir));
    }
    out.sort();
    out
}

/// Whether NOTICE lists this path rather than merely mentioning it. A path in a
/// sentence is not a listing: item 6 says the encoder modules are deleted from
/// the vendored `src/lib.rs`, and a plain search would read that as naming our
/// own `src/lib.rs`. A listing is a `File:` or `Files:` line, or a line that
/// begins with the path because it continues the list above it.
fn listed_path(notice: &str, path: &str) -> bool {
    // NOTICE is written with forward slashes and a path found by walking the tree
    // carries the platform's separator. Normalising here means every caller gets
    // the same answer on Windows as on Linux, rather than each comparison having
    // to remember to do it.
    let path = path.replace('\\', "/");
    notice.lines().any(|line| {
        let t = line.trim_start().replace('\\', "/");
        (t.starts_with("File:") || t.starts_with("Files:")) && names_path(&t, &path)
            || t.starts_with(&path)
    })
}

/// Whether `text` names this path, at a boundary where a path can start. A plain
/// substring search is wrong here: `src/lib.rs` is inside
/// `crates/.../vendor/oxideav-h264/src/lib.rs`, and a NOTICE that mentions the
/// copy would then be read as naming a file of ours that carries no notice.
fn names_path(text: &str, path: &str) -> bool {
    // Both sides normalised, for the same reason as in `listed_path`: a path that
    // came from the file system has the platform's separator and NOTICE does not.
    let text = &text.replace('\\', "/");
    let path = &path.replace('\\', "/");
    let bytes = text.as_bytes();
    let mut at = 0usize;
    while let Some(found) = text[at..].find(path) {
        let start = at + found;
        let end = start + path.len();
        let before_ok = start == 0 || {
            let b = bytes[start - 1];
            !(b.is_ascii_alphanumeric() || b == b'/' || b == b'-' || b == b'_' || b == b'.')
        };
        // A directory is written with a trailing slash, a file is not, so only
        // the characters that would extend a name disqualify the right edge.
        let after_ok = end >= bytes.len() || {
            let b = bytes[end];
            !(b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        };
        if before_ok && after_ok {
            return true;
        }
        at = start + 1;
    }
    false
}

/// NOTICE split into its numbered entries, each with the line it starts on. The
/// unnumbered head of the file is entry zero.
fn notice_entries(notice: &str) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    for (at, line) in notice.lines().enumerate() {
        let t = line.trim_start();
        let leads_with_a_number = match t.split_once(". ") {
            Some((n, _)) => !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()),
            None => false,
        };
        if leads_with_a_number || out.is_empty() {
            out.push((at + 1, String::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        }
    }
    out
}

/// Whether a line of NOTICE names `licence` as a word of its own, so that GPL
/// inside LGPL is one hit and not two, and letters that merely sit inside a
/// longer word are not a hit at all.
fn names_licence(line: &str, licence: &str) -> bool {
    let hay = line.to_ascii_uppercase();
    let needle = licence.to_ascii_uppercase();
    let bytes = hay.as_bytes();
    let mut at = 0usize;
    while let Some(found) = hay[at..].find(&needle) {
        let start = at + found;
        let end = start + needle.len();
        let before = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let after = end >= bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before && after {
            return true;
        }
        at = end;
    }
    false
}

/// The lines a third-party notice uses to say whose the text below them is.
fn carries_a_notice(src: &str) -> bool {
    const MARKERS: &[&str] = &[
        "copyright (c)",
        "copyright \u{a9}",
        "spdx-license-identifier",
        "all rights reserved",
        "permission is hereby granted",
        "licensed under the apache license",
        "redistribution and use in source and binary forms",
        "licensed under the isc license",
    ];
    shipped_part(src).lines().any(|line| {
        let low = line.to_ascii_lowercase();
        MARKERS.iter().any(|m| low.contains(m))
    })
}

/// Every file that ships, whatever its kind: ours under `src/` and
/// `crates/*/src/`, and everything in a vendor directory.
fn every_shipped_file() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut roots = vec![PathBuf::from("src")];
    if let Ok(entries) = std::fs::read_dir("crates") {
        for entry in entries.flatten() {
            if entry.file_name() == "xtask" {
                continue;
            }
            roots.push(entry.path().join("src"));
        }
    }
    for root in roots {
        collect_files(&root, &mut out);
    }
    for dir in vendor_dirs() {
        collect_files(&dir, &mut out);
    }
    out.sort();
    out
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn the_shipped_code_is_rust() {
    // A copy has to be Rust. A C or C++ file in the tree is a dependency in
    // everything but the manifest: it needs a compiler at build time, nothing
    // else here checks it, and it is not ours to change in the language the
    // rest of the tree is written in. This holds whatever the licence says, and
    // it holds inside a vendor directory as much as outside one.
    const C_FAMILY: &[&str] = &[
        "c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "c++", "m", "mm", "cu",
    ];
    let mut found = Vec::new();
    for path in every_shipped_file() {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if C_FAMILY.contains(&ext.as_str()) {
            found.push(path.display().to_string());
        }
    }
    assert!(
        found.is_empty(),
        "these shipped files are C or C++: {found:?}. The tree is Rust, and a C file is a \
         build dependency whatever its licence. If a format can only be read in C, that is a \
         fact worth reporting, not a file to add here."
    );
}

/// Every commit a NOTICE line names, as the token that follows "in ".
///
/// NOTICE says when each item arrived and in which commit, and a reference a
/// reader cannot resolve is the same as no reference: it looks like provenance
/// and is not. The scan is deliberately narrow. It takes only the token after
/// "in ", and only when it is 7 to 40 lowercase hex characters, because that is
/// the shape git abbreviates a commit to and nothing else on these lines has it:
/// a date is "2026-12-08" and stops at the hyphen, a sha256 is 64 characters and
/// is longer than any abbreviation, and a number inside a URL is not preceded by
/// "in ". A path is not a commit and is not scanned.
fn named_commits(notice: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in notice.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("in ") {
            let after = &rest[at + 3..];
            let token: String = after
                .chars()
                .take_while(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                .collect();
            if (7..=40).contains(&token.len()) {
                out.push(token);
            }
            rest = after;
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether this clone holds one commit, which is what a CI checkout is by
/// default. `None` when git could not be asked at all.
fn shallow_clone() -> Option<bool> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--is-shallow-repository"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim() == "true")
}

#[test]
fn every_commit_notice_names_is_in_this_repository() {
    // On 2026-12-10 six of the nine entries in NOTICE named a commit that does
    // not exist - `git cat-file -t 321b1ff` printed "Not a valid object name" -
    // and two said "in this commit", which names none. The file whose whole job
    // is to be followable could not be followed on seven of nine items, and no
    // test read it. This is that test.
    //
    // It cannot catch the other half of the defect: a hash that resolves to a
    // commit that did not add the file. 09e9a3a existed and added none of the
    // three things it was cited for. A reference that resolves to the wrong
    // commit is a sentence a person has to check, and the commit that added a
    // path is one command: `git log --follow --diff-filter=A -- <path>`.
    let notice = std::fs::read_to_string("NOTICE").expect("NOTICE at the package root");

    assert!(
        !notice.contains("in this commit"),
        "NOTICE says \"in this commit\", which names no commit at all: the commit it \
         is written in has no name until it lands, and a reader who arrives later \
         cannot resolve it. Name the commit the item arrived in."
    );

    let named = named_commits(&notice);
    assert!(
        !named.is_empty(),
        "NOTICE names no commit, and the scan found nothing to check. Either the \
         entries lost their dates or the wording changed under this scan; a check \
         that reads nothing passes for the wrong reason."
    );

    match shallow_clone() {
        Some(true) => {
            println!(
                "skipped the {} commits NOTICE names: this is a shallow clone, which holds \
                 one commit and cannot resolve an older reference. A full clone checks them.",
                named.len()
            );
            return;
        }
        None => {
            println!(
                "skipped the {} commits NOTICE names: git could not be run here, so their \
                 existence is unverified rather than checked.",
                named.len()
            );
            return;
        }
        Some(false) => {}
    }

    let mut missing = Vec::new();
    for commit in &named {
        let status = std::process::Command::new("git")
            .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if !matches!(status, Ok(s) if s.success()) {
            missing.push(commit.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "NOTICE names these commits and they are not in this repository: {missing:?}. A \
         reference that resolves to nothing reads as provenance and is not; the commit that \
         added a path is `git log --follow --diff-filter=A -- <path>`. Checked {} of the {} \
         commits the file names.",
        named.len() - missing.len(),
        named.len()
    );
}
