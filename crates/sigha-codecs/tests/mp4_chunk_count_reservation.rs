//! A chunk offset count is read before the box is checked for room: four bytes
//! saying 4294967295 reserved 32 GB of chunk offsets and only then found the box
//! too short. The refusal has to come first, and it has to name the box.

#![cfg(target_os = "linux")]

mod common;

use sigha_codecs::media::container::mp4;

#[test]
fn a_chunk_count_larger_than_its_box_is_refused_before_anything_is_reserved() {
    let mut d = common::fixture("fixtures/colour/untagged-720p.mp4");
    let at = common::count_field(&d, b"stco");
    d[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());

    let before = common::peak_vm_bytes();
    let why = match mp4::tracks(&d) {
        Ok(ts) => panic!("a file claiming 4294967295 chunk offsets was read as {} track(s)", ts.len()),
        Err(e) => format!("{e}"),
    };
    let grew = common::peak_vm_bytes().saturating_sub(before);

    assert!(grew < common::BOUND, "the refusal reserved {grew} bytes before refusing");
    assert!(why.contains("stco"), "{why}");
    assert!(why.contains("has room for"), "{why}");
}
