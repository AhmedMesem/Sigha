//! A picture whose declared width the file's own pixel data cannot fill one row
//! of is refused before anything is allocated.
//!
//! `crate::util::check_pixels` bounds the *claim*: eighty megapixels. It does not
//! bound what the claim costs against what the file carries, and a 355-byte TIFF
//! with one byte moved passes every size check and then asks for 455 MB. The
//! bound that cannot be talked around is the pixel bytes the strips actually
//! supply, and `decode_inner` reads them before the first row buffer is
//! allocated (`src/tiff_read.rs`, the check above the plane loop).
//!
//! The witness is the written-RGBA entry of `tests/tiff_corpus_pin.rs`, 355
//! bytes, with byte 217 set to `0x7f`: the width tag becomes 8323081, the row of
//! that picture is 33,292,324 bytes, and the file supplies 355. Before the check
//! this read returned `Ok` with an `ImageIncomplete` note after 8.0 s and a
//! `VmHWM` of 458 MB. The same byte at `0xff` is refused in 27 us by the eighty
//! megapixel ceiling, which is the shape of a guard that bounds the claim and not
//! the work.
//!
//! `VmPeak` is the observable and it needs its own process: it is per process and
//! never comes back down, so two measurements in one binary are one observation.
//! This file holds one test.

#![cfg(target_os = "linux")]

use fileconv::pix::{Pix, Rgba8};
use fileconv::tiff_read;

/// The ceiling the read has to stay under. The allocation this witness used to
/// make was 455 MB; the process before the read stands on a few megabytes.
const BOUND: u64 = 100 * 1024 * 1024;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

/// The 355-byte RGBA tiff the writer produces for the pin's first entry, with
/// byte 217 moved to `0x7f`: a width of 8323081 pixels against 355 bytes of
/// pixel data.
fn one_byte_wide_claim() -> Vec<u8> {
    let rgba = Pix::Rgba8(Rgba8::from_fn(9, 7, |x, y| {
        [(x * 20) as u8, (y * 30) as u8, (x * y) as u8, 255]
    }));
    let mut bytes = fileconv::tiff_write::encode(&rgba);
    assert_eq!(bytes.len(), 355, "the fixture this witness was measured on moved");
    bytes[217] = 0x7f;
    bytes
}

#[test]
fn a_width_the_file_cannot_fill_one_row_of_is_refused_before_it_is_allocated() {
    let claimed = one_byte_wide_claim();
    // `VmPeak` is the process's high-water mark and the test binary already
    // stands on some of it, so the observable is how much the read moves it. The
    // read that this witness was written against moved it by 455 MB.
    let before = peak_vm_bytes();
    let read = tiff_read::decode(&claimed);
    let after = peak_vm_bytes();
    let grew = after.saturating_sub(before);
    assert!(
        read.is_err(),
        "a 355-byte file claiming 8323081 x 7 pixels was read as a picture: {:?}",
        read.map(|p| p.dimensions())
    );
    assert!(
        grew < BOUND,
        "the read grew the peak by {grew} bytes (VmPeak {before} -> {after}) for a {}-byte file",
        claimed.len()
    );
}
