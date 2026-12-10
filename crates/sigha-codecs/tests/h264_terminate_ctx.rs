//! ctxIdx 276 is the terminate bin and not a context.
//!
//! 9.3.3.2.4 decodes end_of_slice_flag, and the bin of mb_type that says I_PCM,
//! without a context state at all; the initialisation tables stop at 275 and
//! begin again at 277. The I path refused 276 while the P and B paths would have
//! handed back the table's zero, so the refusal now sits where every path
//! passes: the context read itself. The last test is the one that matters, that
//! a real CABAC picture still decodes to its reference with the refusal in.

use sigha_codecs::media::video::h264::{cabac_init, cabac_res, decode};

const CABAC: &[u8] = include_bytes!("../../../fixtures/h264/cabac8x8_off.264");
const CABAC_REFERENCE: &[u8] = include_bytes!("../../../fixtures/h264/cabac8x8_off.yuv");

/// A frame as the flat 4:2:0 buffer a reference decoder writes.
fn planes(frame: &sigha_codecs::media::video::h264::frame::Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(frame.width * frame.height * 3 / 2);
    for y in 0..frame.height {
        out.extend_from_slice(&frame.y[y * frame.stride_y..][..frame.width]);
    }
    for plane in [&frame.u, &frame.v] {
        for y in 0..frame.height.div_ceil(2) {
            out.extend_from_slice(&plane[y * frame.stride_c..][..frame.width.div_ceil(2)]);
        }
    }
    out
}

#[test]
fn no_slice_type_initialises_the_terminate_context() {
    let e = cabac_init::init_i(cabac_res::TERMINATE_CTX)
        .expect_err("ctxIdx 276 has no initial values, so asking for them has to fail");
    let m = e.to_string();
    assert!(m.contains("276"), "the refusal has to name the context, and it said: {m}");
    assert!(
        m.contains("terminate"),
        "the refusal has to say what 276 is, and it said: {m}"
    );
    assert!(
        !m.contains("I slice"),
        "276 is not an I-slice gap; it is every slice type, and it said: {m}"
    );
}

#[test]
fn a_decision_at_the_terminate_context_is_refused_and_its_neighbours_are_not() {
    let e = cabac_res::check_decision_ctx(cabac_res::TERMINATE_CTX)
        .expect_err("a decision read at 276 is a walk that has gone wrong");
    let m = e.to_string();
    assert!(m.contains("276") && m.contains("terminate"), "the refusal has to say what it refused: {m}");
    for ctx in [275, 277] {
        cabac_res::check_decision_ctx(ctx).unwrap_or_else(|e| {
            panic!("ctxIdx {ctx} is a real context and must not be refused: {e}")
        });
    }
}

#[test]
fn a_cabac_picture_still_decodes_to_its_reference() {
    let decoded = decode::decode_idr_deblocked(CABAC).expect("the control picture decodes");
    let got = planes(&decoded.frame);
    assert_eq!(got.len(), CABAC_REFERENCE.len(), "the picture is the size the reference is");
    for (i, (a, b)) in got.iter().zip(CABAC_REFERENCE.iter()).enumerate() {
        assert_eq!(a, b, "byte {i} of the decoded picture is {a} and the reference has {b}");
    }
}
