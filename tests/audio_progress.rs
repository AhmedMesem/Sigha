//! What a conversion reports while it runs.
//!
//! The bar used to be set once at the top of a conversion and left there, so a
//! long transcode showed a still bar for its whole length. The fraction here
//! comes from the source that feeds the encoder: frames it has delivered over
//! the frames the container says it holds. A source that does not state how
//! many frames it holds reports nothing rather than a made-up total.

use fileconv::codecs::media::audio::convert_file_range;
use std::cell::RefCell;
use std::rc::Rc;

/// A canonical PCM WAV, one channel of silence at 8000 Hz.
fn wav(frames: usize) -> Vec<u8> {
    let data_len = (frames * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&8000u32.to_le_bytes());
    v.extend_from_slice(&(8000u32 * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    v.extend(std::iter::repeat_n(0u8, data_len as usize));
    v
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-audio-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn a_conversion_reports_a_series_that_rises_and_ends_at_its_target() {
    let dir = scratch("progress");
    let inp = dir.join("in.wav");
    let out = dir.join("out.flac");
    std::fs::write(&inp, wav(40_000)).expect("write the fixture");

    let seen = Rc::new(RefCell::new(Vec::<f32>::new()));
    let sink = Rc::clone(&seen);
    convert_file_range(
        inp.to_str().expect("utf-8 path"),
        out.to_str().expect("utf-8 path"),
        None,
        None,
        Some(Box::new(move |p| sink.borrow_mut().push(p))),
    )
    .expect("converts");
    let _ = std::fs::remove_dir_all(&dir);

    let seen = seen.borrow();
    assert!(seen.len() > 1, "one report per block read: {seen:?}");
    assert!(
        seen.windows(2).all(|w| w[1] >= w[0]),
        "never backwards: {seen:?}"
    );
    assert!(
        seen.windows(2).any(|w| w[1] > w[0]),
        "never still: {seen:?}"
    );
    let last = *seen.last().expect("a report");
    assert!((last - 1.0).abs() < 1e-6, "ends at its target: {seen:?}");
}

#[test]
fn a_trimmed_conversion_reports_against_what_it_will_deliver() {
    let dir = scratch("trim");
    let inp = dir.join("in.wav");
    let out = dir.join("out.flac");
    std::fs::write(&inp, wav(40_000)).expect("write the fixture");

    let seen = Rc::new(RefCell::new(Vec::<f32>::new()));
    let sink = Rc::clone(&seen);
    convert_file_range(
        inp.to_str().expect("utf-8 path"),
        out.to_str().expect("utf-8 path"),
        Some(1.0),
        Some(1.5),
        Some(Box::new(move |p| sink.borrow_mut().push(p))),
    )
    .expect("converts");
    let _ = std::fs::remove_dir_all(&dir);

    let seen = seen.borrow();
    assert!(!seen.is_empty(), "a trimmed conversion still reports");
    assert!(
        seen.windows(2).all(|w| w[1] >= w[0]),
        "never backwards: {seen:?}"
    );
    let last = *seen.last().expect("a report");
    assert!(
        (last - 1.0).abs() < 1e-6,
        "the fraction is of the part it delivers, not of the whole file: {seen:?}"
    );
}

#[test]
fn the_label_says_encoding_while_the_encoder_is_fed() {
    let dir = scratch("stage");
    let inp = dir.join("in.wav");
    let out = dir.join("out.flac");
    std::fs::write(&inp, wav(40_000)).expect("write the fixture");

    fileconv::progress::reset();
    fileconv::audio_out::convert(
        inp.to_str().expect("utf-8 path"),
        out.to_str().expect("utf-8 path"),
        "wav",
        "flac",
        "audio",
        None,
        None,
    )
    .expect("converts");
    let _ = std::fs::remove_dir_all(&dir);

    let (p, stage) = fileconv::progress::get();
    assert_eq!(
        stage,
        fileconv::progress::Stage::Encoding,
        "the label says what is happening, not what it started as"
    );
    assert!((p - 1.0).abs() < 1e-6, "the bar ends at one, got {p}");
}
