//! `num_ref_idx_l0_active` and `num_ref_idx_l1_active` are `ue()` + 1 and each
//! reaches u32::MAX on its own. A B slice that overrides both sums them before
//! anything looks at the total, and nothing here needs the total: the sum only
//! answers whether there is an entry at all. A stream that states both at the top
//! of the range overflows that sum in a build with overflow checks.

use sigha_codecs::media::video::hevc::{nal, pps, slice, sps};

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

fn sps_rbsp() -> Vec<u8> {
    let mut b = W::new();
    b.u(0, 4); // sps_video_parameter_set_id
    b.u(0, 3); // sps_max_sub_layers_minus1
    b.bit(1); // sps_temporal_id_nesting_flag
    b.u(0, 2); // profile_space
    b.bit(0); // tier_flag
    b.u(1, 5); // profile_idc
    b.u(0, 32); // compatibility flags
    b.u(0, 4); // constraint flags
    for _ in 0..43 {
        b.bit(0);
    }
    b.bit(0); // the one reserved bit between the 43 and the level
    b.u(120, 8); // level_idc
    b.ue(0); // sps_seq_parameter_set_id
    b.ue(1); // chroma_format_idc
    b.ue(64); // pic_width_in_luma_samples
    b.ue(64); // pic_height_in_luma_samples
    b.bit(0); // conformance_window_flag
    b.ue(0); // bit_depth_luma_minus8
    b.ue(0); // bit_depth_chroma_minus8
    b.ue(0); // log2_max_poc_lsb_minus4
    b.bit(0); // sps_sub_layer_ordering_info_present_flag
    b.ue(0); // sps_max_dec_pic_buffering_minus1
    b.ue(0); // sps_max_num_reorder_pics
    b.ue(0); // sps_max_latency_increase_plus1
    b.ue(0); // log2_min_luma_coding_block_size_minus3
    b.ue(0); // log2_diff_max_min_luma_coding_block_size
    b.ue(0); // log2_min_luma_transform_block_size_minus2
    b.ue(0); // log2_diff_max_min_transform_block_size
    b.ue(0); // max_transform_hierarchy_depth_inter
    b.ue(0); // max_transform_hierarchy_depth_intra
    b.bit(0); // scaling_list_enabled_flag
    b.bit(0); // amp_enabled_flag
    b.bit(0); // sample_adaptive_offset_enabled_flag
    b.bit(0); // pcm_enabled_flag
    b.ue(0); // num_short_term_ref_pic_sets
    b.bit(0); // long_term_ref_pics_present_flag
    b.bit(0); // sps_temporal_mvp_enabled_flag
    b.bit(0); // strong_intra_smoothing_enabled_flag
    b.bit(0); // vui_parameters_present_flag
    b.rbsp()
}

/// `lists_modification_present_flag` is what makes the slice header compute the
/// entry total at all.
fn pps_rbsp() -> Vec<u8> {
    let mut b = W::new();
    b.ue(0); // pps_pic_parameter_set_id
    b.ue(0); // pps_seq_parameter_set_id
    b.bit(0); // dependent_slice_segments_enabled_flag
    b.bit(0); // output_flag_present_flag
    b.u(0, 3); // num_extra_slice_header_bits
    b.bit(0); // sign_data_hiding_enabled_flag
    b.bit(0); // cabac_init_present_flag
    b.ue(0); // num_ref_idx_l0_default_active_minus1
    b.ue(0); // num_ref_idx_l1_default_active_minus1
    b.ue(0); // init_qp_minus26
    b.bit(0); // constrained_intra_pred_flag
    b.bit(0); // transform_skip_enabled_flag
    b.bit(0); // cu_qp_delta_enabled_flag
    b.ue(0); // pps_cb_qp_offset
    b.ue(0); // pps_cr_qp_offset
    b.bit(0); // pps_slice_chroma_qp_offsets_present_flag
    b.bit(0); // weighted_pred_flag
    b.bit(0); // weighted_bipred_flag
    b.bit(0); // transquant_bypass_enabled_flag
    b.bit(0); // tiles_enabled_flag
    b.bit(0); // entropy_coding_sync_enabled_flag
    b.bit(0); // pps_loop_filter_across_slices_enabled_flag
    b.bit(0); // deblocking_filter_control_present_flag
    b.bit(0); // pps_scaling_list_data_present_flag
    b.bit(1); // lists_modification_present_flag
    b.ue(0); // log2_parallel_merge_level_minus2
    b.bit(0); // slice_segment_header_extension_present_flag
    b.rbsp()
}

/// A B slice that overrides both reference counts and carries a short-term set
/// with two used pictures, which is the condition the total is computed under.
fn slice_rbsp(ref_idx_minus1: u32) -> Vec<u8> {
    let mut b = W::new();
    b.bit(1); // first_slice_segment_in_pic_flag
    b.ue(0); // slice_pic_parameter_set_id
    b.ue(0); // slice_type, B
    b.u(0, 4); // slice_pic_order_cnt_lsb, log2_max_poc_lsb = 4
    b.bit(0); // short_term_ref_pic_set_sps_flag, so the set is here
    b.ue(2); // num_negative_pics
    b.ue(0); // num_positive_pics
    for _ in 0..2 {
        b.ue(0); // delta_poc_s0_minus1
        b.bit(1); // used_by_curr_pic_s0_flag
    }
    b.bit(1); // num_ref_idx_active_override_flag
    b.ue(ref_idx_minus1); // num_ref_idx_l0_active_minus1
    b.ue(ref_idx_minus1); // num_ref_idx_l1_active_minus1
    b.rbsp()
}

fn parse(ref_idx_minus1: u32) -> Result<slice::SliceHeader, String> {
    let sequence = sps::Sps::parse(&sps_rbsp()).expect("the sequence parameter set parses");
    let picture = pps::Pps::parse(&pps_rbsp()).expect("the picture parameter set parses");
    let rbsp = slice_rbsp(ref_idx_minus1);
    let payload = &rbsp[..];
    let nal = nal::Nal { kind: 1, layer_id: 0, temporal_id_plus1: 1, payload };
    slice::SliceHeader::parse(&nal, &sequence, &picture).map_err(|e| e.to_string())
}

#[test]
fn two_reference_counts_at_the_top_of_the_range_do_not_overflow_the_total() {
    // u32::MAX - 1 is the longest `ue()` code, so each count is u32::MAX. The sum
    // is only compared `> 0`, and the refusal the parse reaches is the list
    // modification it does not support - which is the proof it got past the sum.
    let text = parse(u32::MAX - 1).expect_err("a list modification is not supported");
    assert!(
        text.contains("ref_pic_lists_modification"),
        "the parse reaches the refusal past the total: {text}"
    );
}

#[test]
fn one_reference_frame_still_parses_through_the_same_path() {
    let text = parse(0).expect_err("a list modification is not supported");
    assert!(text.contains("ref_pic_lists_modification"), "{text}");
}
