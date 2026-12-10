//! The GIF frame budget is asked before any frame is allocated.
//!
//! `to_gif` counts the frames the requested span holds and multiplies by the
//! picture size, and the count comes from the clip's declared duration, not from
//! the frames it carries: one picture and a header that says ten minutes is
//! 30,000 frames at 50 fps. The budget is the check that stands between that
//! number and an allocation of it.
//!
//! The fixture is the 720p clip with its `mdhd` duration patched to 600 s - the
//! shape a muxer writes when a clip's declared length and its frames disagree,
//! and the reason the budget has to be asked before the frames are read rather
//! than after.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down, so two measurements in one binary are one
//! observation. This file holds one test.

#![cfg(target_os = "linux")]

use std::path::PathBuf;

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

#[test]
fn a_span_that_asks_for_more_frames_than_the_budget_is_refused_before_allocating() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/colour/untagged-720p.mp4");
    let mut d = std::fs::read(&src).expect("the 720p fixture");
    let body = d.windows(4).position(|w| w == b"mdhd").expect("an mdhd box") + 4;
    let timescale = u32::from_be_bytes([d[body + 12], d[body + 13], d[body + 14], d[body + 15]]);
    let ten_minutes = 600u32.saturating_mul(timescale);
    d[body + 16..body + 20].copy_from_slice(&ten_minutes.to_be_bytes());

    let dir = std::env::temp_dir().join(format!("sigha-gif-budget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("long.mp4");
    let out = dir.join("out.gif");
    std::fs::write(&input, &d).expect("the patched clip");

    let before = peak_vm_bytes();
    let r = fileconv::video::to_gif(&input.to_string_lossy(), &out.to_string_lossy(), 50, 480, None, None);
    let grew = peak_vm_bytes().saturating_sub(before);
    let wrote = out.exists();
    let _ = std::fs::remove_dir_all(&dir);

    let why = match r {
        Ok(line) => panic!("a 600 s clip of one picture was converted: {line}"),
        Err(e) => format!("{e}"),
    };
    assert!(!wrote, "the refusal left a file behind");
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
    assert!(why.contains("more than this build writes in one gif"), "{why}");
    assert!(why.contains("30000 frame(s) at 480x270"), "{why}");
}
