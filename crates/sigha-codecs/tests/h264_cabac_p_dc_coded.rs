//! Regression: a CABAC P slice with two coded macroblocks in a row decodes.
//!
//! 9.3.3.1.1.9 makes the coded_block_flag of a neighbouring macroblock's DC
//! block the condTermFlagN the next macroblock reads for its own DC block, and
//! 9.3.3.1.1.1 gives the DC blocks a context of their own (85 for luma, 89 for
//! chroma). The P reader threw that flag away and recorded "no DC coded" for
//! every macroblock, so the second coded macroblock in a row read its DC
//! context at ctxIdxInc 0 where the stream coded it at 2, and the parse
//! desynchronised inside that macroblock. It surfaced as "the slice has more
//! macroblocks than the picture holds", which is the arithmetic reader
//! reporting the symptom rather than the cause.
//!
//! Two fixtures, because the discarded flag has two halves:
//!
//! - cabac_p_two_coded_intra16x16: 32x16, five frames, both macroblocks
//!   Intra_16x16 with luma_cbp 15 in every P frame, so the luma DC block is the
//!   one whose flag was lost. Refused before the fix.
//! - cabac_p_two_coded_inter_chroma: 32x16, five frames, both macroblocks Inter
//!   P_16x16 with luma_cbp 15 and chroma_cbp 2, so the chroma DC block is. Also
//!   refused before the fix.
//!
//! Both were encoded with
//!   ffmpeg 8.1.3 -f rawvideo -pix_fmt yuv420p -s 32x16 -r 10 -i src.yuv \
//!     -c:v libx264 -profile:v main -coder 1 -bf 0 -g 30 -refs 1 -crf 18 \
//!     -x264-params "8x8dct=0:weightp=0:partitions=none" -f h264 out.264
//! from a scrolling texture with a per-frame dither, and the reference planes
//! beside each are ffmpeg's own decode of that file. The test asserts every
//! plane byte, not the absence of a refusal: a stream that decodes to the
//! wrong picture is the failure this is here to catch.

use sigha_codecs::media::video::h264::p_slice::{decode_stream, LoopFilter};

fn decode_and_compare(stream: &[u8], reference: &[u8]) -> usize {
    let frames = match decode_stream(stream, LoopFilter::On) {
        Ok(f) => f,
        Err(e) => panic!("the slice must decode, not be refused: {e}"),
    };
    let mut got = Vec::new();
    for frame in &frames {
        let (y, u, v) = frame.planes();
        got.extend_from_slice(&y);
        got.extend_from_slice(&u);
        got.extend_from_slice(&v);
    }
    assert_eq!(got.len(), reference.len(), "plane sizes");
    got.iter().zip(reference.iter()).filter(|(a, b)| a != b).count()
}

#[test]
fn two_coded_intra16x16_macroblocks_in_a_p_slice_decode() {
    let stream = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/h264/cabac_p_two_coded_intra16x16.264"
    ));
    let reference = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/h264/cabac_p_two_coded_intra16x16.reference.yuv"
    ));
    assert_eq!(decode_and_compare(stream, reference), 0, "luma DC coded_block_flag");
}

#[test]
fn two_coded_inter_macroblocks_with_chroma_in_a_p_slice_decode() {
    let stream = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/h264/cabac_p_two_coded_inter_chroma.264"
    ));
    let reference = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/h264/cabac_p_two_coded_inter_chroma.reference.yuv"
    ));
    assert_eq!(decode_and_compare(stream, reference), 0, "chroma DC coded_block_flag");
}
