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
