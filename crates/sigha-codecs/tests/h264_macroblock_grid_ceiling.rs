//! The picture ceiling is asked about the cropped size, and the decoder walks and
//! allocates for the macroblock grid. A crop can remove all but one column, so a
//! stream can pass the ceiling at 2x32768 and still ask for 2048x2048
//! macroblocks: `qp_grid` is four bytes each, and `Counts` and `Modes` are sized
//! by the same grid. The grid is what the ceiling has to be asked about, before
//! the first of those allocations.

use sigha_codecs::media::video::h264::decode;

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

fn nal(header: u8, rbsp: Vec<u8>) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 1, header];
    out.extend_from_slice(&rbsp);
    out
}

/// A baseline sequence parameter set whose grid is 2048x2048 macroblocks and
/// whose crop leaves a 2x32768 picture: inside the one-picture ceiling, and the
/// grid is not.
fn sps() -> Vec<u8> {
    let mut b = W::new();
    b.u(66, 8); // profile_idc, baseline
    b.u(0, 8); // constraint flags
    b.u(30, 8); // level_idc
    b.ue(0); // seq_parameter_set_id
    b.ue(0); // log2_max_frame_num_minus4
    b.ue(2); // pic_order_cnt_type
    b.ue(1); // max_num_ref_frames
    b.bit(0); // gaps_in_frame_num_value_allowed_flag
    b.ue(2047); // pic_width_in_mbs_minus1
    b.ue(2047); // pic_height_in_map_units_minus1
    b.bit(1); // frame_mbs_only_flag
    b.bit(1); // direct_8x8_inference_flag
    b.bit(1); // frame_cropping_flag
    b.ue(16383); // frame_crop_left_offset
    b.ue(0); // frame_crop_right_offset
    b.ue(0); // frame_crop_top_offset
    b.ue(0); // frame_crop_bottom_offset
    b.bit(0); // vui_parameters_present_flag
    b.rbsp()
}

fn pps() -> Vec<u8> {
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
    b.ue(0); // pic_init_qp_minus26 (se 0)
    b.ue(0); // pic_init_qs_minus26 (se 0)
    b.ue(0); // chroma_qp_index_offset (se 0)
    b.bit(0); // deblocking_filter_control_present_flag
    b.bit(0); // constrained_intra_pred_flag
    b.bit(0); // redundant_pic_cnt_present_flag
    b.rbsp()
}

/// An IDR slice header and no macroblock data: the guard this test is about runs
/// before the first macroblock is read, so the slice only has to parse.
fn idr() -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // first_mb_in_slice
    b.ue(2); // slice_type, I
    b.ue(0); // pic_parameter_set_id
    b.u(0, 4); // frame_num, log2_max_frame_num = 4
    b.ue(0); // idr_pic_id
    b.bit(0); // no_output_of_prior_pics_flag
    b.bit(0); // long_term_reference_flag
    b.ue(0); // slice_qp_delta (se 0)
    b.rbsp()
}

fn stream() -> Vec<u8> {
    let mut out = nal(0x67, sps());
    out.extend_from_slice(&nal(0x68, pps()));
    out.extend_from_slice(&nal(0x65, idr()));
    out
}

#[test]
fn a_cropped_picture_whose_grid_is_past_the_ceiling_is_refused() {
    let e = decode::decode_idr(&stream()).expect_err("a 2048x2048 grid is not a picture this build holds");
    let text = e.to_string();
    assert!(
        text.contains("32768x32768"),
        "the refusal names the grid it refused, not the cropped picture: {text}"
    );
}

#[test]
fn the_cropped_size_is_inside_the_ceiling_so_the_grid_is_the_reason() {
    // The same stream with the crop removed from the numbers that are checked:
    // the visible picture is 2 x 32768, which is 98,304 bytes and inside the
    // 64 MiB one-picture ceiling. If the refusal were about the visible size,
    // this stream would not be refused at all.
    let mut b = W::new();
    b.u(66, 8);
    b.u(0, 8);
    b.u(30, 8);
    b.ue(0);
    b.ue(0);
    b.ue(2);
    b.ue(1);
    b.bit(0);
    b.ue(0); // pic_width_in_mbs_minus1 = 0, so 16 pixels wide
    b.ue(2047); // pic_height_in_map_units_minus1, 32768 pixels tall
    b.bit(1);
    b.bit(1);
    b.bit(0); // no crop
    b.bit(0);
    let mut out = nal(0x67, b.rbsp());
    out.extend_from_slice(&nal(0x68, pps()));
    let e = decode::decode_idr(&out).expect_err("this stream carries no slice");
    assert!(
        !e.to_string().contains("32768x32768"),
        "a 16x32768 picture is inside the ceiling and must not be refused for its size: {e}"
    );
}
