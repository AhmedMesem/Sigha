//! The extraction: the sample sizes are a claim, and the samples cannot total more
//! bytes than the file holds. One four-byte size of 4294967295 asked for four
//! gigabytes before the loop found the sample past the end.

#![cfg(target_os = "linux")]

mod common;

use sigha_codecs::media::container::mp4;

#[test]
fn extract_refuses_samples_that_total_more_than_the_file_before_reserving() {
    let d = common::fixture("fixtures/colour/untagged-720p.mp4");
    let mut t = mp4::tracks(&d).expect("the fixture reads").remove(0);
    t.packets = vec![(0, u32::MAX)];

    let before = common::peak_vm_bytes();
    let why = match mp4::extract(&d, &t) {
        Ok(out) => panic!("{} bytes came out of a {} byte file", out.len(), d.len()),
        Err(e) => format!("{e}"),
    };
    let grew = common::peak_vm_bytes().saturating_sub(before);

    assert!(grew < common::BOUND, "the refusal reserved {grew} bytes before refusing");
    assert!(why.contains("sample table"), "{why}");
    assert!(why.contains("bytes of samples"), "{why}");
}
