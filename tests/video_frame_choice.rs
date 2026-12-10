//! Which picture a frame extraction writes, and what it says it wrote.
//!
//! A raw Annex-B stream carries no frame times, so every picture in it is at
//! 0.000s. A rule that takes "the last frame at or before t" therefore answered
//! with the last picture of the clip for every t it was asked for: converting a
//! 3-frame clip to one PNG wrote the third frame while the CLI printed
//! "1 frame at 0.000s". And a clip asked for more frames than it holds wrote the
//! frames it had over and over, then reported the number asked for.
//!
//! The clip used here is three pictures that are each a different constant
//! (black, mid, white), so a wrong choice cannot hide behind similar pixels, and
//! the mid picture also pins the colour conversion: Y=128 in limited range is
//! 1.164*(128-16) = 130.4, which rounds to 130, not to 128.

use fileconv::video_out::{Frames, frames};

const CLIP_RAW: &str = "fixtures/video/three_flat_frames.264";
const CLIP_MKV: &str = "fixtures/video/three_flat_frames.mkv";
const BLACK: [u8; 3] = [0, 0, 0];
const MID: [u8; 3] = [130, 130, 130];
const WHITE: [u8; 3] = [255, 255, 255];

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-frames-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn centre(path: &str) -> [u8; 3] {
    let pix = fileconv::imgconv::read_picture(path).expect("the frame it wrote is readable");
    let (w, h) = pix.dimensions();
    let rgb = pix.to_rgb8();
    let px: Vec<[u8; 3]> = rgb.pixels().copied().collect();
    px[(h as usize / 2) * w as usize + w as usize / 2]
}

fn run(dir: &std::path::Path, clip: &str, count: u32) -> (Vec<String>, Vec<String>) {
    match frames(clip, &dir.to_string_lossy(), count, "png", None, None, None, 90)
        .expect("the clip converts")
    {
        Frames::Ours { files, notes } => (files, notes),
        Frames::NotOurs { why } => panic!("{clip}: {why}"),
    }
}

#[test]
fn one_frame_from_a_raw_stream_is_the_first_picture_not_the_last() {
    let dir = scratch("one");
    let (files, notes) = run(&dir, CLIP_RAW, 1);
    assert_eq!(files.len(), 1, "one frame was asked for and {} came out", files.len());
    assert_eq!(
        centre(&files[0]),
        BLACK,
        "the first picture of the clip is black; the last one is white"
    );
    assert!(
        notes.iter().any(|n| n.contains("no frame times")),
        "a stream with no frame times has to say so, and it said {notes:?}"
    );
}

#[test]
fn a_clip_asked_for_more_frames_than_it_holds_writes_one_per_frame() {
    let dir = scratch("twelve");
    let (files, notes) = run(&dir, CLIP_RAW, 12);
    assert_eq!(files.len(), 3, "a 3-frame clip wrote {} files for 12 asked", files.len());
    assert_eq!(centre(&files[0]), BLACK);
    assert_eq!(centre(&files[1]), MID);
    assert_eq!(centre(&files[2]), WHITE);
    assert!(
        notes.iter().any(|n| n.contains("this clip holds 3")),
        "writing 3 of the 12 asked for has to be said, and it said {notes:?}"
    );
}

#[test]
fn a_container_with_real_times_still_chooses_by_time() {
    let dir = scratch("mkv");
    let (files, notes) = run(&dir, CLIP_MKV, 3);
    assert_eq!(files.len(), 3);
    assert_eq!(centre(&files[0]), BLACK);
    assert_eq!(centre(&files[1]), MID);
    assert_eq!(centre(&files[2]), WHITE);
    assert!(
        !notes.iter().any(|n| n.contains("no frame times")),
        "this container carries times, so the note about missing ones must not appear: {notes:?}"
    );
}
