//! Regression: a macroblock with more than one partition decodes.
//!
//! 9.3.3.1.1.7 gives a partition after the first one its mvd context from the
//! partition decoded immediately beside it, in the same macroblock: the
//! neighbour's |mvd| is already known to the parser at that point. The reader
//! published every partition's |mvd| into the macroblock state only after the
//! residuals were read, so every later partition asked for a neighbour that had
//! not been written and got zero. A zero where the spec says a value is a
//! context index one too low, and a context index one too low consumes the
//! wrong number of bins - so the slice desynchronised a few fields later and the
//! reader reported it as "RBSP ended mid-field" or as "more macroblocks than the
//! picture holds", never as anything near the macroblock that caused it.
//!
//! The stream is a 64x48, eight-frame clip, Main profile, CABAC, with the 8x8
//! partition allowed, encoded from a sweeping vertical edge:
//!
//!   ffmpeg 8.1.3 -f rawvideo -pix_fmt yuv420p -s 64x48 -r 10 -i src.yuv \
//!     -c:v libx264 -profile:v main -coder 1 -bf 0 -g 30 -refs 1 -crf 18 \
//!     -x264-params "8x8dct=0:weightp=0:partitions=p8x8,p8x4,p4x8,p4x4" \
//!     -f h264 p8x8_partition_neighbour.264
//!
//! The digest below is FNV-1a 64 over ffmpeg's own decode of that file, planes
//! concatenated in the order this test concatenates them, so the test checks the
//! picture and not only the absence of a refusal.

use sigha_codecs::media::video::h264::p_slice::{decode_stream, LoopFilter};

const STREAM: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/h264/p8x8_partition_neighbour.264"
));

/// FNV-1a 64 of ffmpeg 8.1.3's decode of STREAM, Y then U then V per frame.
const REFERENCE_DIGEST: u64 = 0x01bf_ec14_8408_92f9;

fn digest(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

#[test]
fn a_macroblock_with_two_partitions_reads_the_neighbour_it_just_decoded() {
    let frames = decode_stream(STREAM, LoopFilter::On)
        .expect("the stream must decode, not be refused");
    assert_eq!(frames.len(), 8, "frame count");
    let mut got = Vec::new();
    for f in &frames {
        let (y, u, v) = f.planes();
        got.extend_from_slice(&y);
        got.extend_from_slice(&u);
        got.extend_from_slice(&v);
    }
    assert_eq!(
        digest(&got),
        REFERENCE_DIGEST,
        "the picture must match ffmpeg's decode, not merely decode"
    );
}
