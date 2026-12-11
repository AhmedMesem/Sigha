//! One VP8 keyframe from another encoder, decoded to the bytes it holds.
//!
//! The lossy reader had nothing to read. `fixtures/foreign/photo.webp` is VP8L,
//! and the only webp `tests/decoder_sweep.rs` hands the reader is this tree's own
//! `webp::encode_lossless` output, so before this file `src/webp/lossy.rs` had
//! only ever decoded what this tree wrote - a reader agreeing with its own writer
//! by construction, including where both are wrong.
//!
//! The fixture is one 550x368 keyframe published ready-made. Its bytes and where
//! they came from are in `tests/fixtures.manifest`, and the first two tests are
//! about that record: the file on disk is still the file its row names, and the
//! record has no holes in either direction.
//!
//! The third test pins the sha256 of the whole decoded picture - 809,600 bytes
//! of RGBA in the order the reader hands them out - rather than a sample of it. A
//! picture that looks right and differs anywhere fails it. The constant was
//! checked against an independent decoder's reading of the same file, and
//! `fixtures/webp/SOURCES` names which and records that the two agreed.
//!
//! The fourth is what keeps the pin honest: it hashes a picture that is not the
//! file's and requires the comparison to reject it, so a constant that stopped
//! covering the picture fails the run instead of passing it.

use sigha_base::hash::sha2::sha256;

const FIXTURE: &str = "fixtures/webp/lossy-photo.webp";
const MANIFEST: &str = "tests/fixtures.manifest";
const BYTES_SUMS: &str = "fixtures/SHA256SUMS";
const BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/webp/lossy-photo.webp"));

/// The whole picture, RGBA, 550 by 368, as `webp::pixels` returns it.
const DECODED: &str = "e974d8951a49a7eee85d935181d6487298464b4bf573203dc241e66bb1c54cc4";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The manifest row for `path`, as (sha256, source).
fn manifest_row(path: &str) -> (String, String) {
    let text = std::fs::read_to_string(MANIFEST)
        .unwrap_or_else(|e| panic!("{MANIFEST} is the record of where the fixtures came from and it did not read: {e}"));
    let mut found = None;
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 3, "{MANIFEST}: a line is not `<path> <TAB> <sha256> <TAB> <source>`: {line}");
        if fields[0] == path {
            assert!(found.is_none(), "{MANIFEST} names {path} twice");
            found = Some((fields[1].to_string(), fields[2].to_string()));
        }
    }
    found.unwrap_or_else(|| panic!("{MANIFEST} has no row for {path}, so nothing records where it came from"))
}

/// The hash `fixtures/SHA256SUMS` records for `path`.
fn sums_row(path: &str) -> String {
    let text = std::fs::read_to_string(BYTES_SUMS)
        .unwrap_or_else(|e| panic!("{BYTES_SUMS} is the record of the fixture bytes and it did not read: {e}"));
    for line in text.lines() {
        if let Some((hash, named)) = line.split_once("  ")
            && named == path {
                return hash.to_string();
            }
    }
    panic!("{BYTES_SUMS} has no row for {path}")
}

/// The manifest is the record, and a record with a hole in it is not one. Both
/// directions fail: a row for a file that is not there, and a file in the
/// directory with no row.
#[test]
fn every_fixture_in_the_directory_has_a_row_and_every_row_has_a_file() {
    let text = std::fs::read_to_string(MANIFEST)
        .unwrap_or_else(|e| panic!("{MANIFEST} is the record of where the fixtures came from and it did not read: {e}"));
    let mut listed: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 3, "{MANIFEST}: a line is not `<path> <TAB> <sha256> <TAB> <source>`: {line}");
        assert!(std::path::Path::new(fields[0]).exists(), "{MANIFEST} names {} and it is not in this checkout", fields[0]);
        listed.push(fields[0].to_string());
    }
    let dir = std::path::Path::new(FIXTURE).parent().expect("the fixture has a directory");
    let mut unlisted: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{} did not read: {e}", dir.display())).flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name == "SOURCES" {
            continue;
        }
        let rel = path.to_string_lossy().replace('\\', "/");
        if !listed.contains(&rel) {
            unlisted.push(rel);
        }
    }
    assert!(unlisted.is_empty(), "fixtures with no row in {MANIFEST}, so nothing records where they came from:\n{}", unlisted.join("\n"));
}

#[test]
fn the_fixture_is_the_file_the_manifest_names() {
    let (recorded, source) = manifest_row(FIXTURE);
    let got = hex(&sha256(BYTES));
    assert_eq!(
        got, recorded,
        "{FIXTURE} is not the file {MANIFEST} names: the row says {recorded}, this checkout has {got}"
    );
    assert_eq!(
        got,
        sums_row(FIXTURE),
        "{FIXTURE} and {BYTES_SUMS} disagree about the same bytes; both records have to name the file that is here"
    );
    assert!(source.starts_with("https://"), "{MANIFEST}: {FIXTURE}'s source is not an address: {source}");
}

#[test]
fn a_vp8_keyframe_decodes_to_the_bytes_the_producer_hands_out() {
    let picture = fileconv::webp::pixels(BYTES).expect("the fixture is a webp and it decodes");
    assert_eq!((picture.width, picture.height), (550, 368), "the producer wrote a 550x368 picture");
    assert!(!picture.alpha, "the file has no alpha chunk, so the reader must not claim one");
    assert_eq!(picture.rgba.len(), 550 * 368 * 4, "one RGBA pixel per pixel of the picture");
    let got = hex(&sha256(&picture.rgba));
    assert_eq!(
        got, DECODED,
        "the decoded picture is not the one this test pins. 550x368 RGBA, {} bytes, hashed to {got}",
        picture.rgba.len()
    );
}

/// A comparison that accepts anything is not a comparison. One row shifted by a
/// pixel is what a reader with an off-by-one row or a wrong stride produces, and
/// the pinned hash has to reject it.
#[test]
fn the_pinned_hash_rejects_a_picture_that_is_not_the_files() {
    let picture = fileconv::webp::pixels(BYTES).expect("the fixture decodes");
    let mut shifted = picture.rgba.clone();
    shifted.rotate_left(550 * 4);
    assert_ne!(hex(&sha256(&shifted)), DECODED, "a picture shifted by one row matched the pinned hash");
}
