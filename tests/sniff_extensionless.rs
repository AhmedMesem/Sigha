//! A file is named by the bytes it holds, not by the name it arrived with.
//!
//! The corpus is one directory per input format, `fixtures/<kind>/<file>`, and
//! every file in it was acquired as the format its own name says. This test
//! takes each fixture's bytes, writes them under a name with no extension at
//! all, and asks the sniffer what they are. Nothing but the bytes reaches it:
//! no name, no directory, no hint.
//!
//! Three claims, and the difference between them matters:
//!
//! - Never misnamed: if the sniffer names a fixture at all, the name it gives
//!   is the format the fixture was acquired as. A wrong name sends a file to
//!   the wrong reader, which is worse than no answer at all.
//! - Named where the bytes are the format: for a format whose opening bytes are
//!   its signature, the sniffer names it instead of falling back on the name
//!   the file does not have.
//! - The corpus keeps its own rule: a file that is a format lives in that
//!   format's directory, so "what this file is" has one answer in the tree.
//!
//! `a_flipped_signature_byte_loses_the_name` is the test of the test. If the
//! same fixture with one byte of its signature changed is still named, the
//! name is not coming from the bytes, and the other tests prove nothing.

use std::path::{Path, PathBuf};

/// Formats whose opening bytes are the format itself and which this build
/// reads. A fixture in one of these is expected to be named from its bytes.
const SIGNATURE_IS_THE_FORMAT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "tiff", "tif", "webp", "pdf", "docx", "xlsx", "pptx",
    "odt", "epub", "mp3", "mp2", "aac", "wav", "flac", "ogg", "mp4", "m4v", "mov", "mkv", "avi",
    "ts", "m2ts", "h264", "264", "hevc", "265",
];

/// Files that sit in a format directory without being that format, with the
/// reason each one is there. An entry is a decision that a firing is
/// legitimate; a file added later that is not in this list fails the test.
const NOT_THE_DIRECTORY_FORMAT: &[(&str, &str)] = &[(
    "fixtures/h264/refused_high.mp4",
    "the MP4 the H.264 decoder refuses, kept beside the streams it is about",
)];

fn as_slash(path: &str) -> String {
    path.replace('\\', "/")
}

fn fixtures() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::from("fixtures")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// The one name a set of extensions shares, so that a file acquired as .jpeg
/// and named jpeg by its bytes is not a disagreement. An Opus stream is an Ogg
/// stream: the sniffer names the container, which is what the bytes are.
fn family(ext: &str) -> &str {
    match ext {
        "jpg" | "jpeg" => "jpeg",
        "tif" | "tiff" => "tiff",
        "htm" | "html" => "html",
        "text" | "txt" => "txt",
        "md" | "markdown" | "mdown" | "mkd" => "md",
        "264" | "avc" | "h264" => "h264",
        "265" | "hevc" | "h265" => "hevc",
        "ts" | "m2ts" | "mts" => "ts",
        "opus" => "ogg",
        other => other,
    }
}

/// The kind this build says an extension is, or nothing when the extension is
/// not an input format at all.
fn kind_of(ext: &str) -> Option<&'static str> {
    fileconv::matrix::INPUT_EXTS
        .iter()
        .find(|(name, _)| *name == ext)
        .map(|(_, kind)| *kind)
}

/// The format a fixture was acquired as: the extension its own name carries.
/// The directory is checked against it by `the_corpus_is_one_directory_per_format`
/// rather than used as the answer, so the answer and the check stay separate.
fn acquired_as(path: &Path) -> Option<(String, &'static str)> {
    let ext = ext_of(path);
    kind_of(&ext).map(|kind| (ext, kind))
}

fn agrees(got: &fileconv::sniff::Sniff, want_format: &str, want_kind: &str) -> bool {
    let text = |kind: &str| matches!(kind, "txt" | "md" | "html" | "csv" | "tsv");
    if text(got.kind) && text(want_kind) {
        return true;
    }
    got.kind == want_kind && family(got.ext) == family(want_format)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-sniff-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory for the copies");
    dir
}

fn identify_copy(bytes: &[u8], dir: &Path, n: usize) -> fileconv::sniff::Identified {
    let copy = dir.join(format!("{n:04}"));
    std::fs::write(&copy, bytes).expect("the copy is writable");
    let id = fileconv::sniff::identify(copy.to_str().expect("a utf-8 scratch path"))
        .expect("the copy is readable");
    std::fs::remove_file(&copy).expect("the copy is removed");
    id
}

/// Copy a fixture to a name with no extension and identify the copy.
fn identify_without_a_name(path: &Path, dir: &Path, n: usize) -> fileconv::sniff::Identified {
    let bytes = std::fs::read(path).expect("the fixture is readable");
    identify_copy(&bytes, dir, n)
}

#[test]
fn no_fixture_is_named_as_a_format_it_is_not() {
    let dir = scratch("misnamed");
    let mut checked = 0usize;
    let mut unnamed = 0usize;
    let mut wrong = Vec::new();
    for path in fixtures() {
        let Some((want_format, want_kind)) = acquired_as(&path) else {
            continue;
        };
        checked += 1;
        let id = identify_without_a_name(&path, &dir, checked);
        match id.sniff.as_ref() {
            None => unnamed += 1,
            Some(got) if !agrees(got, &want_format, want_kind) => wrong.push(format!(
                "{}: acquired as {want_format}, named {} ({})",
                path.display(),
                got.ext,
                got.format
            )),
            Some(_) => {}
        }
    }
    println!(
        "checked {checked} fixtures, {unnamed} not named, {} misnamed",
        wrong.len()
    );
    assert!(
        checked > 100,
        "the corpus walk found {checked} fixtures, which is too few to be the corpus"
    );
    assert!(
        wrong.is_empty(),
        "fixtures named as something they are not:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_format_whose_bytes_are_its_signature_is_named_without_a_name() {
    let dir = scratch("signature");
    let mut checked = 0usize;
    let mut unnamed = Vec::new();
    for path in fixtures() {
        let Some((want_format, _)) = acquired_as(&path) else {
            continue;
        };
        if !SIGNATURE_IS_THE_FORMAT.contains(&family(&want_format)) {
            continue;
        }
        checked += 1;
        let id = identify_without_a_name(&path, &dir, checked);
        if id.sniff.is_none() {
            unnamed.push(format!("{} (expected {want_format})", path.display()));
        }
    }
    println!(
        "checked {checked} fixtures whose bytes are their signature, {} not named",
        unnamed.len()
    );
    assert!(checked > 50, "only {checked} signature fixtures were checked");
    assert!(
        unnamed.is_empty(),
        "formats carried by the bytes were not named:\n{}",
        unnamed.join("\n")
    );
}

#[test]
fn the_corpus_is_one_directory_per_format() {
    let mut wrong = Vec::new();
    for path in fixtures() {
        let Some((want_format, _)) = acquired_as(&path) else {
            continue;
        };
        let Some(dir) = path.parent().and_then(|p| p.file_name()) else {
            continue;
        };
        let dir = dir.to_string_lossy().to_lowercase();
        if kind_of(&dir).is_none() || family(&dir) == family(&want_format) {
            continue;
        }
        let shown = as_slash(&path.display().to_string());
        if NOT_THE_DIRECTORY_FORMAT.iter().any(|(known, _)| *known == shown) {
            continue;
        }
        wrong.push(format!(
            "{shown}: in the {dir} directory but named .{want_format}"
        ));
    }
    assert!(
        wrong.is_empty(),
        "files in a format directory that are not that format:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_flipped_signature_byte_loses_the_name() {
    let dir = scratch("flipped");
    let mut checked = 0usize;
    for path in fixtures() {
        let Some((want_format, _)) = acquired_as(&path) else {
            continue;
        };
        if !SIGNATURE_IS_THE_FORMAT.contains(&family(&want_format)) {
            continue;
        }
        let mut bytes = std::fs::read(&path).expect("the fixture is readable");
        if bytes.len() < 2 {
            continue;
        }
        // The second byte, because every signature in the list has a byte there
        // that is part of the format itself: the first byte alone is shared
        // (0xFF opens several, PK opens every package).
        bytes[1] ^= 0xFF;
        checked += 1;
        let id = identify_copy(&bytes, &dir, checked);
        let still_named = id
            .sniff
            .as_ref()
            .is_some_and(|got| agrees(got, &want_format, "x"));
        assert!(
            !still_named,
            "{} is still named {:?} after the second byte of its opening bytes was changed, so the name is not coming from the bytes",
            path.display(),
            id.sniff.as_ref().map(|s| s.ext)
        );
    }
    println!("broke the second byte of {checked} fixtures and none kept its name");
    assert!(
        checked > 50,
        "only {checked} fixtures were broken, which is too few to prove anything"
    );
}

#[test]
fn bytes_that_are_not_a_file_are_not_named_as_a_format() {
    let dir = scratch("refusal");
    let mut x: u32 = 0x9E37_79B9;
    let mut noise = vec![0u8; 4096];
    for byte in noise.iter_mut() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *byte = (x >> 24) as u8;
    }
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("an empty file", Vec::new()),
        ("4096 bytes of noise", noise),
        ("4096 bytes of 0xFF", vec![0xFF; 4096]),
        (
            "an mp3 sync pattern with no frame behind it",
            vec![0xFF, 0xFB, 0xFF, 0xFF, 0xFF, 0xFF],
        ),
        ("a run of 0xFF 0xF0 bytes", vec![0xFF, 0xF0, 0xFF, 0xF0, 0xFF, 0xF0, 0xFF, 0xF0]),
        ("four bytes of a png signature", b"\x89PNG".to_vec()),
    ];
    let mut named = Vec::new();
    for (n, (what, bytes)) in cases.iter().enumerate() {
        let id = identify_copy(bytes, &dir, n);
        // Text is the one answer any byte soup can claim, and a person who is
        // handed a sentence about text can still open the file and look. A
        // binary format claimed from bytes that are not that format is the
        // failure worth failing on.
        if let Some(got) = id.sniff.as_ref().filter(|got| got.kind != "txt") {
            named.push(format!("{what}: named {} ({})", got.ext, got.format));
        }
    }
    println!("{} cases, {} named as a format", cases.len(), named.len());
    assert!(
        named.is_empty(),
        "bytes that are not a file were named as a format:\n{}",
        named.join("\n")
    );
}

#[test]
fn a_truncated_signature_is_not_the_format() {
    let dir = scratch("truncated");
    let cases: [(&str, &[u8]); 2] = [
        ("four bytes of a png signature", b"\x89PNG"),
        ("seven of the eight png signature bytes", b"\x89PNG\r\n\x1a"),
    ];
    for (n, (what, bytes)) in cases.iter().enumerate() {
        let id = identify_copy(bytes, &dir, n);
        assert!(
            id.sniff.as_ref().is_none_or(|got| got.ext != "png"),
            "{what} was named {:?}",
            id.sniff.as_ref().map(|s| s.ext)
        );
    }
    println!("{} truncated signatures, none named as the format", cases.len());
}

/// A tag in front of the frames says nothing about them, and the layer behind
/// it is what decides the name. The corpus has no tagged Layer II file, so the
/// two cases are built here from a header and a tag rather than borrowed from a
/// fixture: without them the tag-skipping branch would never have been red.
#[test]
fn a_tag_in_front_of_the_frames_does_not_hide_the_layer() {
    let dir = scratch("tagged");
    let tag = b"ID3\x04\x00\x00\x00\x00\x00\x00";
    let mut layer_two = tag.to_vec();
    layer_two.extend_from_slice(&[0xFF, 0xFD, 0xA0, 0xC4, 0x00, 0x00, 0x00, 0x00]);
    let mut layer_three = tag.to_vec();
    layer_three.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64, 0x00, 0x00, 0x00, 0x00]);
    for (n, (want, bytes)) in [("mp2", layer_two), ("mp3", layer_three)].iter().enumerate() {
        let id = identify_copy(bytes, &dir, n);
        let got = id.sniff.as_ref().map(|s| s.ext);
        assert_eq!(
            got,
            Some(*want),
            "a tag in front of {want} frames changed the name to {got:?}"
        );
    }
    println!("2 tagged files named by the layer behind the tag");
}

/// The table behind the claims above: every fixture, the format it was
/// acquired as, and what the bytes alone said. Run it with
/// `cargo test -p sigha --test suite -- sniff_extensionless --ignored --nocapture` to see the
/// corpus rather than the verdict.
#[test]
#[ignore]
fn the_whole_corpus_by_the_bytes_alone() {
    let dir = scratch("table");
    let mut checked = 0usize;
    for path in fixtures() {
        let Some((want_format, want_kind)) = acquired_as(&path) else {
            continue;
        };
        checked += 1;
        let id = identify_without_a_name(&path, &dir, checked);
        let (got_ext, got_kind, got_format) = match id.sniff.as_ref() {
            Some(s) => (s.ext, s.kind, s.format),
            None => ("-", "-", "not named"),
        };
        println!(
            "{:<56} want {:<6} ({:<6}) got {:<6} ({:<6}) {}",
            path.display().to_string(),
            want_format,
            want_kind,
            got_ext,
            got_kind,
            got_format
        );
    }
    println!("{checked} fixtures");
}
