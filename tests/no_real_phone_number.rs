//! No source file in this tree carries a real phone number.
//!
//! The samples that need a number in them use a placeholder whose subscriber
//! digits are zeros, and that value is the only one this test allows. A number
//! written into a repository leaves with the repository, so the check is on the
//! shape and not on one known value: an Egyptian mobile is +20 followed by ten
//! digits, or a leading 01 followed by nine.
//!
//! Source files only: no build, no network, no fixtures.

use std::fs;
use std::path::{Path, PathBuf};

/// The one value the tree may carry: the sample number, fake by construction.
const PLACEHOLDER: &str = "201000000000";

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every run of digits on one line that has the shape of an Egyptian mobile.
fn numbers(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let digits = |from: usize, count: usize| -> Option<String> {
        let run: String = chars.get(from..from + count)?.iter().collect();
        if run.len() == count && run.chars().all(|c| c.is_ascii_digit()) {
            Some(run)
        } else {
            None
        }
    };
    let mut found = Vec::new();
    for i in 0..chars.len() {
        // +20 and ten digits, with nothing numeric after them.
        if chars[i] == '+' && chars.get(i + 1) == Some(&'2') && chars.get(i + 2) == Some(&'0') {
            if let Some(rest) = digits(i + 3, 10) {
                if !chars.get(i + 13).is_some_and(|c| c.is_ascii_digit()) {
                    found.push(format!("+20{rest}"));
                }
            }
        }
        // A leading 01 and nine digits, with nothing numeric on either side.
        if chars[i] == '0' && chars.get(i + 1) == Some(&'1') {
            let before = if i == 0 { None } else { chars.get(i - 1).copied() };
            if !before.is_some_and(|c| c.is_ascii_digit()) {
                if let Some(rest) = digits(i + 2, 9) {
                    if !chars.get(i + 11).is_some_and(|c| c.is_ascii_digit()) {
                        found.push(format!("01{rest}"));
                    }
                }
            }
        }
    }
    found
}

#[test]
fn no_source_file_carries_a_real_phone_number() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    rust_files(&root.join("crates"), &mut files);
    assert!(!files.is_empty(), "there were no source files to scan");

    let mut hits = Vec::new();
    let mut scanned = 0;
    for path in &files {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        scanned += 1;
        for (n, line) in text.lines().enumerate() {
            for number in numbers(line) {
                let run: String = number.chars().filter(|c| c.is_ascii_digit()).collect();
                if run == PLACEHOLDER {
                    continue;
                }
                hits.push(format!("{}:{} {number}", path.display(), n + 1));
            }
        }
    }
    assert!(scanned > 100, "only {scanned} source files were read");
    assert!(
        hits.is_empty(),
        "a phone number is written in the tree:\n{}",
        hits.join("\n")
    );
}
