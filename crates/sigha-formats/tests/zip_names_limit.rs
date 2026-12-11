//! An archive past a ceiling is a refusal, not a file that is not an archive.
//!
//! `zip_names` answers `None` when it cannot open a file, and the sniffing code
//! that calls it reads `None` as "look at the bytes instead". A zip past the
//! entry ceiling used to arrive the same way, so a file the reader refuses was
//! handed on as a file of unknown kind.

use std::path::PathBuf;

fn temp_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("sigha-zip-names-{}-{tag}.zip", std::process::id()))
}

/// The smallest file that is an end-of-central-directory record and nothing
/// else, declaring `entries` entries: the count is checked before the directory
/// is read, so this is the whole fixture the entry ceiling needs.
fn declaring(entries: u16) -> Vec<u8> {
    let mut out = b"PK\x05\x06".to_vec();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&entries.to_le_bytes());
    out.extend_from_slice(&entries.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn an_archive_declaring_more_entries_than_the_ceiling_is_refused() {
    let path = temp_path("over");
    std::fs::write(&path, declaring(20_001)).expect("the fixture is written");
    let got = sigha_formats::compat::zip_names(path.to_str().expect("a utf-8 temp path"), 400);
    let _ = std::fs::remove_file(&path);
    assert!(
        got.is_err(),
        "an archive past the entry ceiling was answered as a file that is not one: {got:?}"
    );
}

#[test]
fn an_archive_at_the_ceiling_is_read() {
    let parts: Vec<(String, Vec<u8>)> =
        (0..20_000).map(|i| (format!("part{i}.txt"), b"x".to_vec())).collect();
    let refs: Vec<(&str, &[u8])> = parts.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let bytes = sigha_formats::zip_write::zip(&refs).expect("the fixture is built by our own writer");
    let path = temp_path("at");
    std::fs::write(&path, bytes).expect("the fixture is written");
    let got = sigha_formats::compat::zip_names(path.to_str().expect("a utf-8 temp path"), 400);
    let _ = std::fs::remove_file(&path);
    let names = got.expect("an archive at the ceiling is read").expect("an archive at the ceiling has names");
    assert_eq!(names.len(), 400, "the reader asked for 400 names and got {}", names.len());
}

#[test]
fn a_file_that_is_not_an_archive_is_still_answered_as_one() {
    let path = temp_path("damaged");
    std::fs::write(&path, b"this is not a zip at all").expect("the fixture is written");
    let got = sigha_formats::compat::zip_names(path.to_str().expect("a utf-8 temp path"), 400);
    let _ = std::fs::remove_file(&path);
    assert!(matches!(got, Ok(None)), "a damaged file was not answered as a file that is not an archive: {got:?}");
}
