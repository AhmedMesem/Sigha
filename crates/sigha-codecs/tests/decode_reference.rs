//! Regression: the mp3 and the vorbis decoder each stay within one 16-bit step
//! of a reference decode of the same file.
//!
//! A decoder that drifts still writes a file that plays, so the shape of the
//! output is not evidence of anything. The expected samples are stored beside
//! each fixture as 16-bit FLAC and read back through this build's own FLAC
//! decoder, which is bit-exact against the same reference (peak difference 0),
//! so a fault in the reference read shows up as a whole-file error rather than
//! as a one-step one.
//!
//! Measured on this fixture, 1.0 s stereo 44.1 kHz, compared at zero offset
//! with `audio_diff diff <our decode>.wav <reference>.flac`:
//!   mp3    peak 1 step, rms -114.5 dBFS
//!   vorbis peak 1 step, rms -120.1 dBFS
//!
//! The last test in this file checks that the comparison still rejects a file
//! it should reject, so a tolerance that quietly grew to cover a drift fails
//! the run instead of passing it.

use sigha_codecs::media::audio as audio;

/// One 16-bit step. The reference is another decoder's output, so a difference
/// at the last bit is rounding; anything past it is a divergence.
const TOLERANCE: i32 = 1;

// The fixtures sit with the tree's other pinned files, in fixtures, and
// are read at compile time so a missing one fails the build instead of quietly
// turning the test into a pass.
const MP3: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/reference.mp3"));
const VORBIS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/reference.ogg"));
const MP2: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/reference.mp2"));
const MP3_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/mp3.reference.flac"));
const VORBIS_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/vorbis.reference.flac"));
const MP2_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/mp2.reference.flac"));

fn ints(b: &audio::AudioBuffer) -> Vec<i32> {
    match &b.samples {
        audio::BlockSamples::Int(v) => v.clone(),
        audio::BlockSamples::Float(v) => v.iter().map(|&x| (x * 32768.0).round() as i32).collect(),
    }
}

struct Gap {
    worst: i32,
    at: usize,
    over: usize,
    compared: usize,
}

fn gap(ours: &audio::AudioBuffer, reference: &audio::AudioBuffer) -> Gap {
    let o = ints(ours);
    let r = ints(reference);
    let mut g = Gap { worst: 0, at: 0, over: 0, compared: o.len().min(r.len()) };
    for (i, (a, b)) in o.iter().zip(r.iter()).enumerate() {
        let d = (a - b).abs();
        if d > TOLERANCE {
            g.over += 1;
        }
        if d > g.worst {
            g.worst = d;
            g.at = i;
        }
    }
    g
}

fn compare(name: &str, ours: &audio::AudioBuffer, reference: &audio::AudioBuffer) {
    assert_eq!(
        ours.stream.sample_rate, reference.stream.sample_rate,
        "{name}: sample rate {} against the reference's {}",
        ours.stream.sample_rate, reference.stream.sample_rate
    );
    assert_eq!(
        ours.stream.channels(), reference.stream.channels(),
        "{name}: {} channels against the reference's {}",
        ours.stream.channels(), reference.stream.channels()
    );
    assert_eq!(
        ints(ours).len(),
        ints(reference).len(),
        "{name}: {} samples against the reference's {}; a decoder that loses or adds a \
         frame cannot be compared at zero offset, so the count is part of the check",
        ints(ours).len(),
        ints(reference).len()
    );
    let g = gap(ours, reference);
    assert!(
        g.over == 0,
        "{name}: {} of {} samples differ by more than {TOLERANCE} step, worst {} at sample {}",
        g.over, g.compared, g.worst, g.at
    );
}

#[test]
fn mp3_decode_matches_the_reference() {
    let ours = audio::mp3::decode(MP3).expect("mp3 decode");
    let reference = audio::flac::decode(MP3_REF).expect("reference decode");
    compare("mp3", &ours, &reference);
}

/// MPEG-1 Layer II: 1.0 s of a sweep, 44.1 kHz mono at 192 kbit/s.
///
/// This is the fixture that makes the decoder's one-step agreement with an
/// outside reader reproducible: reference.mp2 is the file, mp2.reference.flac
/// is that reader's decode of it, and the comparison below is the claim. The
/// differences are symmetric - on this fixture 11848 samples sit one step above
/// the reference and 10070 one step below - which is what a decoder carrying
/// its subband samples in float shows against one that rounds each of them into
/// a fixed-point domain before the filterbank. No choice of rounding mode on
/// this side would close that gap, because the rounding on the other side has
/// already happened by the time the samples reach the filterbank.
#[test]
fn mp2_decode_matches_the_reference() {
    let ours = audio::mp2::decode(MP2).expect("mp2 decode");
    let reference = audio::flac::decode(MP2_REF).expect("reference decode");
    compare("mp2", &ours, &reference);
}

#[test]
fn vorbis_decode_matches_the_reference() {
    let ours = audio::vorbis::decode(VORBIS).expect("vorbis decode");
    let reference = audio::flac::decode(VORBIS_REF).expect("reference decode");
    compare("vorbis", &ours, &reference);
}

#[test]
fn the_reference_is_not_silent() {
    // A reference of zeros would make the comparison above pass for a decoder
    // that returned nothing at all, so the expected samples have to carry
    // signal of their own.
    for (name, bytes) in [("mp3", MP3_REF), ("vorbis", VORBIS_REF), ("mp2", MP2_REF)] {
        let reference = audio::flac::decode(bytes).expect("reference decode");
        let peak = ints(&reference).iter().map(|v| v.abs()).max().unwrap_or(0);
        assert!(
            peak > 32768 / 16,
            "the {name} reference peaks at {peak}, which is too quiet to compare against"
        );
    }
}

#[test]
fn the_comparison_rejects_a_decode_of_another_file() {
    // The check has to be able to fail. Our mp3 decode against the vorbis
    // reference is a comparison that must come out far outside the tolerance,
    // and if it ever lands inside it, the tolerance has stopped meaning
    // anything.
    let ours = audio::mp3::decode(MP3).expect("mp3 decode");
    let other = audio::flac::decode(VORBIS_REF).expect("reference decode");
    let g = gap(&ours, &other);
    assert!(
        g.worst > TOLERANCE,
        "our mp3 decode sits within {TOLERANCE} step of a different file's reference \
         (worst {}), so this comparison cannot tell two files apart",
        g.worst
    );
}
