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
const MKV_MP2: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/mkv_mp2.mkv"));
const MKV_MP2_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/mkv_mp2.reference.flac"));
const TS_MP2: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/ts_mp2.ts"));
const TS_MP2_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/ts_mp2.reference.flac"));
const TS_AAC: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/ts_aac.ts"));
const TS_AAC_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/audio/ts_aac.reference.flac"));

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

/// Decode a container through the same entry the converter uses, which takes a
/// path: the bytes go to a file named after this process, are read back as a
/// source, and the source is drained into one buffer.
fn drain_container(bytes: &[u8], name: &str, ext: &str) -> audio::AudioBuffer {
    // The name carries the fixture as well as the process: the tests in this
    // file run in parallel threads of one process, and two that shared a path
    // would read each other's bytes.
    let p = std::env::temp_dir().join(format!("sigha-ref-{}-{name}.{ext}", std::process::id()));
    std::fs::write(&p, bytes).expect("write the fixture out");
    let mut src = audio::open_source(&p.to_string_lossy()).expect("open the container");
    let f = src.format();
    let nch = f.channels().max(1) as usize;
    let mut all: Vec<i32> = Vec::new();
    let mut block: Vec<i32> = Vec::new();
    loop {
        let n = src.read_block(&mut block, 4096).expect("read a block");
        if n == 0 {
            break;
        }
        all.extend_from_slice(&block[..n * nch]);
    }
    let _ = std::fs::remove_file(&p);
    audio::int_block(f.sample_rate, f.channels(), f.source_bits, all).expect("one block")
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

/// MPEG-1 Layer II inside a Matroska file: the same decoder reached through a
/// container instead of through a bare .mp2.
///
/// This is the fixture that pins the container side rather than the decoder:
/// the file carries an H.264 video track as well as the A_MPEG/L2 sound track,
/// so the path has to pick the sound track out of two, join its blocks into one
/// run of frames, and apply the delay the container states. A branch that got
/// any of those wrong would still decode and still play - it would be short, or
/// late, or starting on a stray byte - and this comparison at zero offset is
/// what refuses it. Measured on this fixture: 89375 samples, and 22157 of them
/// one step from the reference (12092 above, 10065 below), the same symmetric
/// last-bit spread the bare .mp2 fixture shows against the same reader.
#[test]
fn mkv_mp2_decodes_through_its_container() {
    let ours = drain_container(MKV_MP2, "mkv-mp2", "mkv");
    let reference = audio::flac::decode(MKV_MP2_REF).expect("reference decode");
    compare("mkv mp2", &ours, &reference);
}

/// MPEG-1 Layer II inside an MPEG transport stream.
///
/// The demuxer hands back one packet per frame, so what this pins is the join:
/// the frames of one stream, taken out of a file where they are interleaved
/// with video, put back in order, and handed to the Layer II decoder. A branch
/// that picked the wrong stream, or lost the last partial packet, would still
/// decode and still play. Measured: 89856 samples on both sides, 22254 of them
/// one step from the reference (12143 above, 10111 below).
#[test]
fn ts_mp2_decodes_through_its_container() {
    let ours = drain_container(TS_MP2, "ts-mp2", "ts");
    let reference = audio::flac::decode(TS_MP2_REF).expect("reference decode");
    compare("ts mp2", &ours, &reference);
}

/// ADTS AAC inside an MPEG transport stream: the same join, with frames that
/// carry their own headers rather than a fixed-width code.
///
/// Measured: 90112 samples on both sides and 36 of them one step out (19 above,
/// 17 below), which is the AAC decoder agreeing with the reference decoder
/// rather than anything the container did.
#[test]
fn ts_aac_decodes_through_its_container() {
    let ours = drain_container(TS_AAC, "ts-aac", "ts");
    let reference = audio::flac::decode(TS_AAC_REF).expect("reference decode");
    compare("ts aac", &ours, &reference);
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
    for (name, bytes) in [
        ("mp3", MP3_REF),
        ("vorbis", VORBIS_REF),
        ("mp2", MP2_REF),
        ("mkv mp2", MKV_MP2_REF),
        ("ts mp2", TS_MP2_REF),
        ("ts aac", TS_AAC_REF),
    ] {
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
