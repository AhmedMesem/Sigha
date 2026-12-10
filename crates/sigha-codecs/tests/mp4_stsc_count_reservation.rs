//! The same for the sample-to-chunk table, at twelve bytes an entry.

#![cfg(target_os = "linux")]

mod common;

use sigha_codecs::media::container::mp4;

#[test]
fn an_entry_count_larger_than_its_box_is_refused_before_anything_is_reserved() {
    let mut d = common::fixture("fixtures/colour/untagged-720p.mp4");
    let at = common::count_field(&d, b"stsc");
    d[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());

    let before = common::peak_vm_bytes();
    let why = match mp4::tracks(&d) {
        Ok(ts) => panic!("a file claiming 4294967295 stsc entries was read as {} track(s)", ts.len()),
        Err(e) => format!("{e}"),
    };
    let grew = common::peak_vm_bytes().saturating_sub(before);

    assert!(grew < common::BOUND, "the refusal reserved {grew} bytes before refusing");
    assert!(why.contains("stsc"), "{why}");
    assert!(why.contains("has room for"), "{why}");
}
