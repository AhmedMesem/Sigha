//! Assert the vendored decoder's error messages are the text they were.
//!
//! The decoder arrived using a derive that wrote its `Display` and `Error`
//! implementations for it. Taking that dependency out meant writing all 264
//! messages out by hand, and a transcription error there does not fail
//! anywhere: the decoder still decodes, and the only thing that changes is
//! the sentence a person reads when a stream is rejected. Nothing else in the
//! tree would notice, which is why the list is frozen as a fixture and checked
//! against the source on every gate run.
//!
//! The fixture holds one line per message: the enum, the variant, and the
//! literal as it reads in the `Display` arm. A changed sentence, a dropped
//! placeholder, a variant that lost its arm, or a new arm that nobody
//! recorded all show up as a count or a line mismatch.
//!
//! The check reads the vendored sources as text. It deliberately does not
//! construct the error values: the point is what the arm says, and building
//! every variant to print it would be a second transcription of the same
//! thing.

use std::fs;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The identifier starting at the front of `s`.
fn ident(s: &str) -> String {
    s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

/// The body of the string literal starting at the front of `s`, escapes kept.
fn literal(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                let next = s[i + 1..].chars().next()?;
                out.push('\\');
                out.push(next);
                chars.next();
            }
            '"' => return Some(out),
            _ => out.push(c),
        }
    }
    None
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/sigha-codecs/vendor/oxideav-h264/src");
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    if files.is_empty() {
        println!("no vendored sources under {}", root.display());
        std::process::exit(1);
    }

    let mut found: Vec<String> = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("vendored source is readable");
        let mut current = String::new();
        for line in text.lines() {
            if let Some(rest) = line.split("impl std::fmt::Display for ").nth(1) {
                current = rest.trim().trim_end_matches('{').trim().to_string();
                continue;
            }
            let head = ["=> write!(f, \"", "=> f.write_str(\""];
            let Some((at, key)) = head
                .iter()
                .find_map(|k| line.find(k).map(|i| (i, *k)))
            else {
                continue;
            };
            let before = &line[..at];
            let variant = before
                .find("Self::")
                .map(|i| ident(&before[i + "Self::".len()..]))
                .unwrap_or_default();
            let Some(body) = literal(&line[at + key.len()..]) else {
                println!("{}: an arm's message has no closing quote", file.display());
                std::process::exit(1);
            };
            found.push(format!("{current}\t{variant}\t{body}"));
        }
    }

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/h264_vendor_messages.txt");
    let expected: Vec<String> = fs::read_to_string(&fixture)
        .expect("the frozen message list is readable")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();

    if found.len() != expected.len() {
        println!(
            "{} messages in the source, {} in the frozen list",
            found.len(),
            expected.len()
        );
    }
    let mut bad = 0usize;
    for (i, want) in expected.iter().enumerate() {
        match found.get(i) {
            None => {
                if bad < 10 {
                    println!("missing at {i}: {want}");
                }
                bad += 1;
            }
            Some(got) if got != want => {
                if bad < 10 {
                    println!("line {}:\n  frozen: {want}\n  source: {got}", i + 1);
                }
                bad += 1;
            }
            Some(_) => {}
        }
    }
    for extra in found.iter().skip(expected.len()) {
        if bad < 10 {
            println!("not in the frozen list: {extra}");
        }
        bad += 1;
    }

    if bad != 0 {
        println!("{bad} of {} messages differ from the frozen list", expected.len());
        std::process::exit(1);
    }
    println!(
        "{} messages match the frozen list, across {} vendored files",
        expected.len(),
        files.len()
    );
}
