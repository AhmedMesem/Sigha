//! Every theorem the crate can build has to be a theorem `report()` builds.
//!
//! The local test beside a proof says the function returns the right type. It
//! does not say the theorem is in the report, and a theorem that is in the tree
//! but in no report is a theorem nobody has read: it is rebuilt by nothing, so
//! nothing checks it again. Six times in one day the thing that caught a real
//! error was `report()` and not the test beside the code, and every one of those
//! errors lived in a theorem the report already covered. The other case - a
//! theorem the report does not cover - would fail silently.
//!
//! So this gate is on the names. It reads the crate's own source, finds every
//! `pub fn NAME() -> Result<Thm, Error>` - a theorem with no term arguments, the
//! shape a statement has - and fails if `report()` does not print a line
//! `  NAME: ...` for it. A constructor that takes terms is not a statement and
//! is not on this list: `add_comm_at` is how a caller uses `add_comm`, not a
//! theorem of its own.

use std::fs;

/// The names of the zero-argument theorem constructors in the crate's source.
fn theorem_constructors() -> Vec<String> {
    let mut names = Vec::new();
    let mut files: Vec<_> = fs::read_dir("src")
        .expect("the crate's source directory")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().map(|e| e == "rs").unwrap_or(false))
        .collect();
    files.sort();
    for path in files {
        let text = fs::read_to_string(&path).expect("a source file");
        let mut rest = text.as_str();
        while let Some(at) = rest.find("pub fn ") {
            rest = &rest[at + "pub fn ".len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let after_name = &rest[name.len()..];
            // the signature has to be exactly `() -> Result<Thm, Error>`
            if after_name.starts_with("() -> Result<Thm, Error>") {
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// The names `report()` prints, one per derived theorem.
fn reported_names() -> Vec<String> {
    let report = burhan::peano::report().expect("the report builds");
    let mut names = Vec::new();
    for line in report.lines() {
        // derived lines are `  name: statement`; the trusted lines are `  rule`
        // and the section headers are neither
        if let Some(rest) = line.strip_prefix("  ") {
            if let Some((name, _)) = rest.split_once(": ") {
                names.push(name.to_string());
            }
        }
    }
    names
}

/// Every theorem the crate can build is printed by `report()`.
#[test]
fn every_theorem_the_crate_can_build_is_in_the_report() {
    let constructors = theorem_constructors();
    assert!(
        constructors.len() > 10,
        "the scan found only {} constructors, so it is not reading the source: {:?}",
        constructors.len(),
        constructors
    );
    let reported = reported_names();
    let missing: Vec<&String> = constructors
        .iter()
        .filter(|name| !reported.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "these theorems are built by the crate and printed by no report: {:?}\nreported: {:?}",
        missing,
        reported
    );
}

/// Every theorem constructor that takes arguments is used somewhere.
///
/// The name gate above can only see theorems with no arguments, because a
/// theorem that takes terms has no statement of its own until a caller supplies
/// them. What can still be checked is that a caller exists: a constructor
/// nothing calls is a theorem nothing uses, and the four that were in the tree
/// and in no report were exactly that shape - a step in another proof with
/// nothing pointing at it from a report.
///
/// This is the weaker half of the pair, and it is here because it is mechanical:
/// reachability is a property of the source, and the source is readable.
#[test]
fn every_theorem_constructor_that_takes_arguments_is_called() {
    let mut sources: Vec<(String, String)> = Vec::new();
    let mut entries: Vec<_> = fs::read_dir("src")
        .expect("the crate's source directory")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().map(|e| e == "rs").unwrap_or(false))
        .collect();
    entries.sort();
    for path in &entries {
        sources.push((
            path.display().to_string(),
            fs::read_to_string(path).expect("a source file"),
        ));
    }
    let mut test_paths: Vec<_> = fs::read_dir("tests")
        .expect("the crate's test directory")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().map(|e| e == "rs").unwrap_or(false))
        .collect();
    test_paths.sort();
    for path in &test_paths {
        sources.push((
            path.display().to_string(),
            fs::read_to_string(path).expect("a test file"),
        ));
    }

    // the constructors that take arguments, and where they are defined
    let mut taking: Vec<(String, String)> = Vec::new();
    for (path, text) in &sources {
        if path.ends_with("kernel.rs") {
            continue; // the rules are the trusted base, not theorems
        }
        if path.contains("/tests/") {
            continue;
        }
        let mut rest = text.as_str();
        while let Some(at) = rest.find("pub fn ") {
            rest = &rest[at + "pub fn ".len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let after = &rest[name.len()..];
            let takes_arguments = after.starts_with('(') && !after.starts_with("() -> Result<Thm, Error>");
            let returns_theorem = after.contains("-> Result<Thm, Error>");
            if takes_arguments && returns_theorem {
                taking.push((name, path.clone()));
            }
        }
    }
    assert!(
        taking.len() > 20,
        "the scan found only {} constructors, so it is not reading the source",
        taking.len()
    );

    let mut unused = Vec::new();
    for (name, _) in &taking {
        let mut calls = 0;
        for (path, text) in &sources {
            for line in text.lines() {
                if line.contains(&format!("pub fn {name}(")) {
                    continue; // the definition is not a call
                }
                if line.contains(&format!("{name}(")) || line.contains(&format!("{name})")) {
                    calls += 1;
                }
            }
            let _ = path;
        }
        if calls == 0 {
            unused.push(name.clone());
        }
    }
    unused.sort();
    assert!(
        unused.is_empty(),
        "these theorem constructors are called by nothing: {:?}",
        unused
    );
}
