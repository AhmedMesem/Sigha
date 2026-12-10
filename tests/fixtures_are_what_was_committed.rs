//! Every fixture is the bytes that were committed.
//!
//! A checkout can rewrite a file on the way out: git converts line endings on
//! anything it reads as text, and a fixture that holds NUL bytes is not always
//! read as binary by that rule. A rewritten fixture is not a broken test - it is
//! a test measuring a file nobody committed, which is why the matrix-check's ogg
//! row came back `unidentified` on Windows and `converted` here.
//!
//! `fixtures/SHA256SUMS` is the record. It is regenerated on purpose, in the
//! commit that changes a fixture, with the command the failure message prints.

use sigha_base::hash::sha2::sha256;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "fixtures/SHA256SUMS";

/// What to run when the record and the tree disagree. A failure that says only
/// "this file changed" leaves the next person to edit the record by hand or turn
/// the test off, so the message carries the command.
const REGENERATE: &str = "regenerate the record with: find fixtures -type f ! -name SHA256SUMS | sort | xargs sha256sum > /tmp/SHA256SUMS && (echo '# The bytes of every fixture, so a checkout that rewrote one is caught'; echo '# rather than measured as a different file.'; cat /tmp/SHA256SUMS) > fixtures/SHA256SUMS";

fn recorded() -> BTreeMap<PathBuf, String> {
    let text = std::fs::read_to_string(MANIFEST)
        .unwrap_or_else(|e| panic!("{MANIFEST} is the record of the fixture bytes and it did not read: {e}"));
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hash, path)) = line.split_once("  ") else {
            panic!("{MANIFEST}: a line is not `<sha256>  <path>`: {line}");
        };
        out.insert(PathBuf::from(path), hash.to_string());
    }
    out
}

fn every_file(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            every_file(&path, out);
        } else if path != Path::new(MANIFEST) {
            out.push(path);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn every_fixture_is_the_bytes_that_were_committed() {
    let recorded = recorded();
    let mut changed = Vec::new();
    let mut missing = Vec::new();
    for (path, want) in &recorded {
        match std::fs::read(path) {
            Ok(bytes) => {
                let got = hex(&sha256(&bytes));
                if &got != want {
                    changed.push(format!("{}: recorded {want}, this checkout has {got}", path.display()));
                }
            }
            Err(e) => missing.push(format!("{}: {e}", path.display())),
        }
    }
    assert!(
        changed.is_empty(),
        "fixtures whose bytes are not the ones committed (a checkout that rewrote them, or a fixture changed without regenerating {MANIFEST}):\n{}\n\n{REGENERATE}",
        changed.join("\n")
    );
    assert!(missing.is_empty(), "fixtures in {MANIFEST} that are not here:\n{}", missing.join("\n"));
}

#[test]
fn every_fixture_in_the_tree_is_in_the_record() {
    let recorded = recorded();
    let mut found = Vec::new();
    every_file(Path::new("fixtures"), &mut found);
    let unrecorded: Vec<String> = found
        .iter()
        .filter(|p| !recorded.contains_key(*p))
        .map(|p| p.display().to_string())
        .collect();
    assert!(
        unrecorded.is_empty(),
        "fixtures with no line in {MANIFEST} (add one, so the bytes are checked):\n{}\n\n{REGENERATE}",
        unrecorded.join("\n")
    );
}
