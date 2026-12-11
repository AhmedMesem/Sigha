//! `slice_qp_delta` is a signed Exp-Golomb field, and the QP a picture is decoded
//! with is `26 + pic_init_qp_minus26 + slice_qp_delta` made before anything looks
//! at it. A stream that states the largest `se()` value there is overflows that
//! sum, and `mb_qp` folds the wrapped result into a QP inside 0..=51: a picture
//! decoded with a quantiser the stream did not state, rather than a refusal.

use sigha_codecs::media::video::h264::{pps, reconstruct, slice, sps};

struct W {
    bits: Vec<u8>,
}

impl W {
    fn new() -> W {
        W { bits: Vec::new() }
    }

    fn bit(&mut self, v: u32) {
        self.bits.push((v & 1) as u8);
    }

    fn u(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            self.bit(v >> i);
        }
    }

    fn ue(&mut self, v: u32) {
        let coded = v + 1;
        let width = 32 - coded.leading_zeros();
        for _ in 0..width - 1 {
            self.bit(0);
        }
        for i in (0..width).rev() {
            self.bit(coded >> i);
        }
    }

    fn se(&mut self, v: i32) {
        let m = v.unsigned_abs();
        self.ue(if v > 0 { m.saturating_mul(2) - 1 } else { m.saturating_mul(2) });
    }

    fn rbsp(mut self) -> Vec<u8> {
        self.bit(1);
        while !self.bits.len().is_multiple_of(8) {
            self.bit(0);
        }
        let mut out = Vec::new();
        for chunk in self.bits.chunks(8) {
            let mut byte = 0u8;
            for (i, b) in chunk.iter().enumerate() {
                byte |= b << (7 - i);
            }
            out.push(byte);
        }
        out
    }
}

fn sps_rbsp() -> Vec<u8> {
    let mut b = W::new();
    b.u(66, 8); // profile_idc
    b.u(0, 8); // constraint flags
    b.u(30, 8); // level_idc
    b.ue(0); // seq_parameter_set_id
    b.ue(0); // log2_max_frame_num_minus4
    b.ue(2); // pic_order_cnt_type, so the header carries no POC fields
    b.ue(1); // max_num_ref_frames
    b.bit(0); // gaps_in_frame_num_value_allowed_flag
    b.ue(3); // pic_width_in_mbs_minus1
    b.ue(3); // pic_height_in_map_units_minus1
    b.bit(1); // frame_mbs_only_flag
    b.bit(1); // direct_8x8_inference_flag
    b.bit(0); // frame_cropping_flag
    b.bit(0); // vui_parameters_present_flag
    b.rbsp()
}

fn pps_rbsp() -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // pic_parameter_set_id
    b.ue(0); // seq_parameter_set_id
    b.bit(0); // entropy_coding_mode_flag
    b.bit(0); // bottom_field_pic_order_in_frame_present_flag
    b.ue(0); // num_slice_groups_minus1
    b.ue(0); // num_ref_idx_l0_default_active_minus1
    b.ue(0); // num_ref_idx_l1_default_active_minus1
    b.bit(0); // weighted_pred_flag
    b.u(0, 2); // weighted_bipred_idc
    b.ue(0); // pic_init_qp_minus26
    b.ue(0); // pic_init_qs_minus26
    b.ue(0); // chroma_qp_index_offset
    b.bit(0); // deblocking_filter_control_present_flag
    b.bit(0); // constrained_intra_pred_flag
    b.bit(0); // redundant_pic_cnt_present_flag
    b.rbsp()
}

fn slice_rbsp(slice_qp_delta: i32) -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // first_mb_in_slice
    b.ue(2); // slice_type, I
    b.ue(0); // pic_parameter_set_id
    b.u(0, 4); // frame_num
    b.ue(0); // idr_pic_id
    b.bit(0); // no_output_of_prior_pics_flag
    b.bit(0); // long_term_reference_flag
    b.se(slice_qp_delta);
    b.rbsp()
}

fn parse(delta: i32) -> Result<slice::SliceHeader, String> {
    let sequence = sps::parse(&sps_rbsp()).expect("the sequence parameter set parses");
    let mut picture = pps::parse(&pps_rbsp()).expect("the picture parameter set parses");
    picture.inherit_from(&sequence);
    slice::parse(&slice_rbsp(delta), &sequence, &picture, 5, 3).map_err(|e| e.to_string())
}

#[test]
fn a_slice_qp_delta_past_the_spec_range_is_refused() {
    let text = parse(i32::MAX).expect_err("a QP delta of i32::MAX is not a QP delta");
    assert!(text.contains("slice_qp_delta"), "the refusal names the field: {text}");
}

#[test]
fn the_top_and_the_floor_of_the_spec_range_are_accepted() {
    assert_eq!(parse(25).expect("25 is the ceiling").slice_qp_delta, 25);
    assert_eq!(parse(-26).expect("-26 is the floor").slice_qp_delta, -26);
}

#[test]
fn a_macroblock_qp_delta_past_the_count_is_folded_not_overflowed() {
    // The site itself: `mb_qp` is what `decode.rs` calls with the picture's QP
    // and the macroblock's own `se()` value. With the sum made in i32 this
    // panics with "attempt to add with overflow".
    let qp = reconstruct::mb_qp(-1, i32::MAX, 26);
    assert!((0..52).contains(&qp), "the answer is a QP, got {qp}");
    assert_eq!(reconstruct::mb_qp(-1, 0, 26), 26, "no delta keeps the picture's QP");
}
