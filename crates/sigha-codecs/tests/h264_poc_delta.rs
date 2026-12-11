//! `delta_pic_order_cnt_bottom` is a signed Exp-Golomb field with no range of its
//! own, and the bottom field of the picture order count is `top + delta` made
//! before anything looks at it. A stream that states the largest `se()` value
//! there is overflows that sum: a panic in a build with overflow checks, and in a
//! release build a wrapped count, which places the picture at the wrong time
//! instead of refusing the file.

use sigha_codecs::media::video::h264::{nal, pps, slice, sps};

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

/// A baseline sequence parameter set with `pic_order_cnt_type` 0, which is the
/// only type that reads `delta_pic_order_cnt_bottom`.
fn sps_rbsp() -> Vec<u8> {
    let mut b = W::new();
    b.u(66, 8); // profile_idc
    b.u(0, 8); // constraint flags
    b.u(30, 8); // level_idc
    b.ue(0); // seq_parameter_set_id
    b.ue(0); // log2_max_frame_num_minus4
    b.ue(0); // pic_order_cnt_type
    b.ue(0); // log2_max_pic_order_cnt_lsb_minus4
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

/// A picture parameter set that states `bottom_field_pic_order_in_frame_present_flag`,
/// which is what makes the slice header read the field at all.
fn pps_rbsp() -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // pic_parameter_set_id
    b.ue(0); // seq_parameter_set_id
    b.bit(0); // entropy_coding_mode_flag
    b.bit(1); // bottom_field_pic_order_in_frame_present_flag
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

/// An IDR slice header carrying `delta_pic_order_cnt_bottom`.
fn slice_rbsp(delta: i32) -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // first_mb_in_slice
    b.ue(2); // slice_type, I
    b.ue(0); // pic_parameter_set_id
    b.u(0, 4); // frame_num, log2_max_frame_num = 4
    b.ue(0); // idr_pic_id
    b.u(15, 4); // pic_order_cnt_lsb, log2_max_pic_order_cnt_lsb = 4, the widest it holds
    b.se(delta); // delta_pic_order_cnt_bottom
    b.bit(0); // no_output_of_prior_pics_flag
    b.bit(0); // long_term_reference_flag
    b.ue(0); // slice_qp_delta
    b.rbsp()
}

fn parse(delta: i32) -> (sps::Sps, slice::SliceHeader) {
    let sequence = sps::parse(&sps_rbsp()).expect("the sequence parameter set parses");
    let mut picture = pps::parse(&pps_rbsp()).expect("the picture parameter set parses");
    picture.inherit_from(&sequence);
    let header = slice::parse(&slice_rbsp(delta), &sequence, &picture, 5, 3)
        .expect("the slice header parses");
    (sequence, header)
}

#[test]
fn a_bottom_field_past_the_count_is_refused() {
    let (sequence, header) = parse(i32::MAX);
    let mut state = slice::PocState::new();
    let e = state
        .picture_order_count(&header, &sequence)
        .expect_err("a top field plus i32::MAX is not a picture order count");
    let text = e.to_string();
    assert!(text.contains("delta_pic_order_cnt_bottom"), "the refusal names the field: {text}");
}

#[test]
fn a_bottom_field_inside_the_count_is_computed() {
    let (sequence, header) = parse(7);
    let mut state = slice::PocState::new();
    let (top, bottom) = state.picture_order_count(&header, &sequence).expect("7 is a count");
    assert_eq!((top, bottom), (15, 22), "the top field is the lsb and the bottom is the delta above it");
}
