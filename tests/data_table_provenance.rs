//! Every data table in the tree says where it came from, and no table arrives
//! without saying so.
//!
//! `tests/no_third_party_code.rs` reads the tree for someone else's notice text.
//! That finds the careless case, where a file carries a licence header with it.
//! It cannot find the quiet one: a table of numbers copied out of a data file or
//! a standard carries no notice text at all, and a file full of numbers looks
//! exactly like a file full of numbers somebody typed. Three such modules sat in
//! `crates/sigha-base/src/` until 2026-12-10 with nothing anywhere saying where
//! their values came from, and no test could have seen them.
//!
//! So this is the same question asked in a different shape. `tests/data-table-provenance.tsv`
//! lists every module that carries data from outside this tree, with its source,
//! and with whether a value has actually been compared against that source. Two
//! directions fail:
//!
//!   * a listed table whose file does not name its source in its header, which is
//!     how a header gets written once and then drifts away from the file it was
//!     written for;
//!   * a shipped file that looks like a data table and is not listed at all,
//!     which is how the three in November would have been caught.
//!
//! The second direction needs a pattern and a pattern is never complete. This one
//! counts rows: a line that is a tuple of three or more fields, or a line that is
//! nothing but numbers, hex and punctuation. Forty of those in a shipped source
//! file makes it a candidate. It catches every table the tree had on 2026-12-10
//! that is larger than a handful of entries, and it misses small ones (a
//! four-entry table is not worth a manifest row) and tables written as string
//! literals or as `&str` prose. When it misses one, the fix is to add the file to
//! the manifest and, if the miss is a shape rather than a size, to widen the
//! pattern here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "tests/data-table-provenance.tsv";

/// How many table-looking lines make a file worth listing.
const ROW_THRESHOLD: usize = 40;

/// How far into a file the header is allowed to end.
const HEADER_LINES: usize = 40;

struct Entry {
    path: String,
    kind: String,
    sources: Vec<String>,
    compared: String,
}

fn manifest() -> Vec<Entry> {
    let text = std::fs::read_to_string(MANIFEST).expect("the manifest is readable");
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(
            fields.len(),
            4,
            "{}:{}: four tab-separated fields, found {}",
            MANIFEST,
            n + 1,
            fields.len()
        );
        let kind = fields[1].to_string();
        assert!(
            kind == "table" || kind == "code",
            "{}:{}: kind is table or code, found {:?}",
            MANIFEST,
            n + 1,
            kind
        );
        assert!(
            !fields[3].trim().is_empty(),
            "{}:{}: a row says what has been compared, even when the answer is no",
            MANIFEST,
            n + 1
        );
        out.push(Entry {
            path: fields[0].to_string(),
            kind,
            sources: fields[2].split(';').map(|s| s.trim().to_string()).collect(),
            compared: fields[3].to_string(),
        });
    }
    assert!(!out.is_empty(), "the manifest lists at least one file");
    out
}

/// Every Rust source that ships in the binary, the same set the third-party
/// check walks.
fn shipped_sources() -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect(&PathBuf::from("src"), &mut out);
    let Ok(entries) = std::fs::read_dir("crates") else {
        return out;
    };
    for entry in entries.flatten() {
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
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// A line that carries numbers and nothing else, which is what a copied table
/// looks like once it is in Rust.
fn is_data_line(line: &str) -> bool {
    let s = line.trim();
    if s.len() >= 8
        && s.bytes().all(|b| {
            b.is_ascii_digit()
                || b.is_ascii_hexdigit()
                || matches!(b, b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b';' | b'_' | b' ' | b'\t' | b'\\' | b'"')
                || b == b'x'
                || b == b'X'
        })
    {
        return true;
    }
    // A tuple of three or more fields is a table row whatever its values are:
    // `(0xFB50, "\u{0671}"),` and `("Aacute", 0x00C1),` both land here.
    s.starts_with('(') && s.matches(',').count() >= 2
}

fn looks_like_a_table(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.lines().filter(|l| is_data_line(l)).count() >= ROW_THRESHOLD
}

fn header(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("a listed file is readable");
    text.lines()
        .take(HEADER_LINES)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_table_names_its_source_and_every_table_is_listed() {
    let entries = manifest();

    // Nothing is listed twice: a second row for one file is how a table gets
    // checked under one name and forgotten under another.
    let mut seen = BTreeSet::new();
    for e in &entries {
        assert!(
            seen.insert(e.path.clone()),
            "{} is listed more than once",
            e.path
        );
    }

    // Direction one: a listed table's file names its source in its header.
    for e in &entries {
        let path = PathBuf::from(&e.path);
        assert!(
            path.is_file(),
            "{} is listed in {} and is not in the tree. The row describes a file that is \
             gone, so the fix is to delete that one row: a manifest row is one line, and the \
             path is its first column",
            e.path,
            MANIFEST
        );
        if e.kind != "table" {
            continue;
        }
        let head = header(&path);
        for source in &e.sources {
            assert!(
                !source.is_empty(),
                "{}: a table row names a source",
                e.path
            );
            assert!(
                head.contains(source.as_str()),
                "{}: the header does not name {:?}, so a reader cannot tell where \
                 the values came from. The manifest says it is compared {}.",
                e.path,
                source,
                e.compared
            );
        }
    }

    // Direction two: a shipped file that looks like a table is in the manifest.
    let listed: BTreeSet<String> = entries.iter().map(|e| e.path.clone()).collect();
    let mut unlisted = Vec::new();
    for path in shipped_sources() {
        if !looks_like_a_table(&path) {
            continue;
        }
        let shown = path.to_string_lossy().replace('\\', "/");
        if !listed.contains(&shown) {
            unlisted.push(shown);
        }
    }
    assert!(
        unlisted.is_empty(),
        "these shipped files carry a data table and are not in {}: {:?}. \
         Add one row per file, tab separated, as: <path>\\t<table|code>\\t<the document \
         or dataset the values came from>\\t- . Say in the file's own header where the \
         values came from - or, when nobody knows, say that nobody knows.",
        MANIFEST,
        unlisted
    );
}
