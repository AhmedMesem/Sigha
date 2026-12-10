//! The same defect in the Matroska reader: the block sizes are a claim, and the
//! frames cannot total more bytes than the file holds.

#![cfg(target_os = "linux")]

mod common;

use sigha_codecs::media::container::mkv;

#[test]
fn extract_refuses_blocks_that_total_more_than_the_file_before_reserving() {
    let d = common::fixture("fixtures/audio/mkv_mp2.mkv");
    let (mut ts, _) = mkv::tracks(&d).expect("the fixture reads");
    assert!(!ts.is_empty(), "the fixture has tracks");
    ts[0].packets = vec![(0, u32::MAX)];

    let before = common::peak_vm_bytes();
    let why = match mkv::extract(&d, &ts[0]) {
        Ok(out) => panic!("{} bytes came out of a {} byte file", out.len(), d.len()),
        Err(e) => format!("{e}"),
    };
    let grew = common::peak_vm_bytes().saturating_sub(before);

    assert!(grew < common::BOUND, "the refusal reserved {grew} bytes before refusing");
    assert!(why.contains("block table"), "{why}");
    assert!(why.contains("bytes of frames"), "{why}");
}
