//! Shared by the four reservation witnesses.
//!
//! `VmPeak` is the observable: a `Vec::with_capacity` over 128 kB is an untouched
//! mmap, so it raises peak virtual size and leaves RSS flat. A witness that reads
//! RSS sees nothing either way.
//!
//! The peak is process-wide and never comes back down, so two reservations of the
//! same size in one process are one observation: the second one reuses the range
//! the first gave back and the peak does not move. That is why each witness is its
//! own file, and therefore its own process, with exactly one measurement in it.

#![allow(dead_code)]

/// 100 MB. Every number below is 4 GiB or 32 GiB if the reservation happens.
pub const BOUND: u64 = 100 * 1024 * 1024;

pub fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

pub fn fixture(rel: &str) -> Vec<u8> {
    let p = format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{rel} is in the tree: {e}"))
}

/// Where the entry count of a full box sits: the box type is at `i`, the box
/// header starts four bytes before it, and the count follows version and flags.
pub fn count_field(d: &[u8], ty: &[u8; 4]) -> usize {
    let i = d.windows(4).position(|w| w == ty).expect("the box is in the fixture");
    i + 8
}
