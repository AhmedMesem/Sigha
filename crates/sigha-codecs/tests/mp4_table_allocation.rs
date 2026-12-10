//! The chunk table is a number in the file, and the `Vec` it sizes must not be
//! sized by a number nothing checked.
//!
//! `VmPeak` is the only observable that shows a reservation: an untouched `mmap`
//! leaves RSS flat, so a witness that reads RSS sees nothing whether the
//! reservation happened or not. The bound is 100 MB, and the count written below
//! is 0xFFFFFFFF, which is 34.3 GB of entries if the reservation happens at all -
//! a 2.5 KB file that parses has no business asking for either.

#![cfg(target_os = "linux")]

use std::path::PathBuf;

fn vmpeak_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:")
            && let Some(n) = rest.split_whitespace().next()
        {
            return n.parse().unwrap_or(0);
        }
    }
    0
}

#[test]
fn a_chunk_count_is_refused_before_it_sizes_a_vec() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/colour/small/a-untagged-64x48.mp4");
    let mut d = std::fs::read(&path).expect("the 2.5 KB mp4 fixture");
    let at = d.windows(4).position(|w| w == b"stco").expect("an stco box") + 8;
    d[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());

    let before = vmpeak_kb();
    let out = sigha_codecs::media::container::mp4::tracks(&d);
    let grew = vmpeak_kb().saturating_sub(before);

    assert!(out.is_err(), "a chunk count of 0xFFFFFFFF in a 2.5 KB file was accepted");
    assert!(
        grew < 100 * 1024,
        "reading the chunk table grew VmPeak by {grew} kB before refusing it"
    );
}
