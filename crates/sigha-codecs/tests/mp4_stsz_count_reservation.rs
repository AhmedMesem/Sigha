//! A fixed-size sample table declares a count and carries no entries: the count
//! is the only thing that sizes the vectors built from it, and no box length
//! bounds it. Ten million samples in a 2,503-byte file reserved 200 MB and the
//! file was then read as a track. The refusal has to come first, and it has to
//! name the box.

#![cfg(target_os = "linux")]

mod common;

use sigha_codecs::media::container::mp4;

#[test]
fn a_fixed_sample_count_larger_than_the_file_is_refused_before_anything_is_reserved() {
    let mut d = common::fixture("fixtures/colour/small/a-untagged-64x48.mp4");
    // `stsz` puts a sample size before its count. A non-zero sample size is the
    // branch where every sample is that size and the box holds no per-sample
    // entries, so the room the box has says nothing about the count.
    let at = common::count_field(&d, b"stsz");
    d[at..at + 4].copy_from_slice(&1u32.to_be_bytes());
    d[at + 4..at + 8].copy_from_slice(&10_000_000u32.to_be_bytes());

    let before = common::peak_vm_bytes();
    let why = match mp4::tracks(&d) {
        Ok(ts) => panic!("a {} byte file claiming 10000000 samples was read as {} track(s)", d.len(), ts.len()),
        Err(e) => format!("{e}"),
    };
    let grew = common::peak_vm_bytes().saturating_sub(before);

    assert!(grew < common::BOUND, "the refusal reserved {grew} bytes before refusing");
    assert!(why.contains("stsz"), "{why}");
    assert!(why.contains("more samples than the file has bytes"), "{why}");
}
