//! The frozen corpus: streams this crate did not produce, decoded and compared
//! byte for byte against the hash and length pinned when they were frozen.
//!
//! `fixtures/MANIFEST` is the contract. Every line is one blob: which wrapper
//! it carries, what the decoder must do with it, and for a good blob the
//! SHA-256 and length of the bytes that must come out.

mod sha256;

use std::fs;
use std::path::PathBuf;

use sigha_inflate::{inflate, zlib_inflate, InflateError};

/// Generous: no fixture is meant to need more than its own length.
const LIMIT: usize = 8 << 20;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

struct Row {
    name: String,
    kind: String,
    expect: String,
    sha: String,
    len: String,
}

fn manifest() -> Vec<Row> {
    let path = fixtures().join("MANIFEST");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(fields.len(), 5, "manifest line is not five fields: {line}");
        rows.push(Row {
            name: fields[0].to_string(),
            kind: fields[1].to_string(),
            expect: fields[2].to_string(),
            sha: fields[3].to_string(),
            len: fields[4].to_string(),
        });
    }
    rows
}

fn decode(kind: &str, blob: &[u8], limit: usize) -> Result<Vec<u8>, InflateError> {
    match kind {
        "zlib" => zlib_inflate(blob, limit),
        "raw" => inflate(blob, limit),
        other => panic!("the manifest names a wrapper this test does not know: {other}"),
    }
}

#[test]
fn every_fixture_does_what_the_manifest_says() {
    let dir = fixtures();
    let rows = manifest();
    assert!(
        rows.len() >= 28,
        "the corpus shrank to {} rows; a fixture was removed rather than fixed",
        rows.len()
    );

    let mut good = 0;
    let mut bad = 0;
    for row in &rows {
        let path = dir.join(format!("{}.bin", row.name));
        let blob = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));

        if row.expect == "ok" {
            good += 1;
            let want_len: usize = row.len.parse().unwrap_or_else(|e| panic!("{}: {e}", row.name));
            let out = decode(&row.kind, &blob, want_len)
                .unwrap_or_else(|e| panic!("{} should decode: {e}", row.name));
            assert_eq!(out.len(), want_len, "{}: decoded length", row.name);
            assert_eq!(sha256::hex(&out), row.sha, "{}: decoded bytes", row.name);

            // The same stream one byte short of its own length must be refused,
            // not truncated: the limit is a ceiling on what a file can make us
            // hold, so it has to be exact at the boundary.
            if want_len > 0 {
                match decode(&row.kind, &blob, want_len - 1) {
                    Err(e) => assert_eq!(
                        e.name(),
                        "LimitExceeded",
                        "{}: one byte short gave {e}",
                        row.name
                    ),
                    Ok(out) => panic!(
                        "{}: decoded {} bytes under a limit of {}",
                        row.name,
                        out.len(),
                        want_len - 1
                    ),
                }
            }
        } else {
            bad += 1;
            let want = row
                .expect
                .strip_prefix("err:")
                .unwrap_or_else(|| panic!("{}: expect is neither ok nor err:", row.name));
            match decode(&row.kind, &blob, LIMIT) {
                Err(e) => assert_eq!(e.name(), want, "{}: wrong refusal", row.name),
                Ok(out) => panic!(
                    "{}: expected {want}, decoded {} bytes instead",
                    row.name,
                    out.len()
                ),
            }
        }
    }

    assert_eq!(good, 15, "good fixtures in the corpus");
    assert_eq!(bad, 13, "refusal fixtures in the corpus");
}

#[test]
fn the_manifest_covers_every_blob_on_disk() {
    let mut listed: Vec<String> = manifest()
        .iter()
        .map(|r| format!("{}.bin", r.name))
        .collect();
    listed.sort();
    let mut on_disk: Vec<String> = fs::read_dir(fixtures())
        .expect("fixtures directory")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            if name.ends_with(".bin") { Some(name) } else { None }
        })
        .collect();
    on_disk.sort();
    assert_eq!(listed, on_disk, "a blob on disk is not in the manifest, or the reverse");
}

#[test]
fn the_detector_reads_a_zlib_stream_as_zlib() {
    let dir = fixtures();
    let blob = fs::read(dir.join("text.bin")).expect("text fixture");
    let out = sigha_inflate::inflate_any(&blob, LIMIT).expect("text decodes");
    assert_eq!(out.len(), 4096);

    let raw = fs::read(dir.join("raw-text.bin")).expect("raw fixture");
    let out = sigha_inflate::inflate_any(&raw, LIMIT).expect("raw decodes");
    assert_eq!(out.len(), 4096);
}
