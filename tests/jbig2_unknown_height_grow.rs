//! The crash in `fixtures/fuzz/jbig2-unknown-height.bin`, held by its own bytes.
//!
//! The file is 65 bytes: a page information segment a hundred thousand pixels
//! wide and `0xFFFFFFFF` high, and an immediate refinement region one pixel
//! square at y = 1,000,000,000. The height of `0xFFFFFFFF` means "unknown", and
//! the guard in `decode_segments` (`src/jbig2.rs:911`) compares the height it
//! was handed - the caller's fallback, zero, for a pdf image - so the page was
//! created and then `grow` (`:810`) resized it to 100000 * 1000000001 bytes:
//!
//! ```text
//! memory allocation of 100000000100000 bytes failed
//! signal: 6, SIGABRT
//! ```
//!
//! `grow` now asks the same ceiling the page information segment is held to,
//! `MAX_PIXELS`, before it resizes, and answers `false` when the page would pass
//! it. This test feeds the bytes that aborted the process and holds the refusal.
//!
//! Call path: `fileconv in.pdf out.png` -> `pdf_read::render_pages` -> the image
//! decode -> `jbig2::decode` (`src/pdf_read.rs:759`) -> `decode_segments` ->
//! `grow`.
//!
//! `VmPeak` is the observable and it needs its own process: per process, never
//! comes back down. This file holds one test.

#![cfg(target_os = "linux")]

const MIB: usize = 1 << 20;
/// Nothing this large may be reserved before the refusal: the page the fixture
/// asks for is 100,000,000,100,000 bytes.
const BOUND: u64 = 100 * MIB as u64;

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

#[test]
fn the_stream_that_aborted_the_process_is_refused_before_the_page_grows() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/fuzz/jbig2-unknown-height.bin");
    let bytes = std::fs::read(path).expect("the saved crash input reads");
    assert_eq!(bytes.len(), 65, "the saved input is not the file that aborted");

    let before = peak_vm_bytes();
    let got = fileconv::jbig2::decode(&bytes, None, 8, 8);
    let grew = peak_vm_bytes().saturating_sub(before);

    assert!(
        got.is_none(),
        "a page of 100000 by 1000000001 pixels was built: {:?}",
        got.map(|v| v.len())
    );
    assert!(
        grew < BOUND,
        "the refusal reserved {grew} bytes before refusing, and the page it refuses is 100000000100000"
    );
}
