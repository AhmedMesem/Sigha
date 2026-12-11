//! Six sequence-parameter-set fields that are `ue()` plus a constant. The range
//! check used to compare the sum, which is one overflow too late: `ue()` returns
//! at most u32::MAX - 1, so the addition wraps first, and a wrapped value lands
//! inside the range the sum is then checked against. Each field is compared
//! before the constant is added.

use sigha_codecs::media::video::hevc::sps::Sps;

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

/// Everything up to the first field under test: the header, a profile-tier-level
/// with no sub-layers, and a 64x64 4:2:0 picture with no conformance window.
fn prefix(b: &mut W) {
    b.u(0, 4); // sps_video_parameter_set_id
    b.u(0, 3); // sps_max_sub_layers_minus1
    b.bit(1); // sps_temporal_id_nesting_flag
    b.u(0, 2); // profile_space
    b.bit(0); // tier_flag
    b.u(1, 5); // profile_idc
    b.u(0, 32); // compatibility flags
    b.u(0, 4); // constraint flags
    for _ in 0..43 {
        b.bit(0); // the 43 reserved bits of a profile-tier-level
    }
    b.bit(0);
    b.u(120, 8); // level_idc
    b.ue(0); // sps_seq_parameter_set_id
    b.ue(1); // chroma_format_idc
    b.ue(64); // pic_width_in_luma_samples
    b.ue(64); // pic_height_in_luma_samples
    b.bit(0); // conformance_window_flag
}

fn sps(tail: impl FnOnce(&mut W)) -> Vec<u8> {
    let mut b = W::new();
    prefix(&mut b);
    tail(&mut b);
    b.rbsp()
}

/// The longest code `ue()` accepts, which is the value whose sum with a small
/// constant wraps.
const HUGE: u32 = u32::MAX - 1;

#[test]
fn a_bit_depth_luma_whose_sum_overflows_is_refused() {
    let e = Sps::parse(&sps(|b| b.ue(HUGE))).expect_err("the bit depth is not a bit depth");
    assert!(
        e.to_string().contains("bit_depth_luma_minus8"),
        "the refusal names the field it read: {e}"
    );
}

#[test]
fn a_bit_depth_chroma_whose_sum_overflows_is_refused() {
    let e = Sps::parse(&sps(|b| {
        b.ue(0); // bit_depth_luma_minus8
        b.ue(HUGE);
    }))
    .expect_err("the bit depth is not a bit depth");
    assert!(e.to_string().contains("bit_depth_chroma_minus8"), "{e}");
}

#[test]
fn a_log2_max_poc_lsb_whose_sum_overflows_is_refused() {
    let e = Sps::parse(&sps(|b| {
        b.ue(0); // bit_depth_luma_minus8
        b.ue(0); // bit_depth_chroma_minus8
        b.ue(HUGE);
    }))
    .expect_err("the POC width is not a width");
    assert!(e.to_string().contains("log2_max_poc_lsb_minus4"), "{e}");
}

#[test]
fn a_log2_min_cb_size_whose_sum_overflows_is_refused() {
    let e = Sps::parse(&sps(|b| {
        b.ue(0); // bit_depth_luma_minus8
        b.ue(0); // bit_depth_chroma_minus8
        b.ue(0); // log2_max_poc_lsb_minus4
        b.bit(0); // sps_sub_layer_ordering_info_present_flag
        b.ue(0); // sps_max_dec_pic_buffering_minus1
        b.ue(0); // sps_max_num_reorder_pics
        b.ue(0); // sps_max_latency_increase_plus1
        b.ue(HUGE);
    }))
    .expect_err("the coding block size is not a size");
    assert!(e.to_string().contains("log2_min_luma_coding_block_size_minus3"), "{e}");
}

#[test]
fn a_log2_min_tb_size_whose_sum_overflows_is_refused() {
    let e = Sps::parse(&sps(|b| {
        b.ue(0); // bit_depth_luma_minus8
        b.ue(0); // bit_depth_chroma_minus8
        b.ue(0); // log2_max_poc_lsb_minus4
        b.bit(0); // sps_sub_layer_ordering_info_present_flag
        b.ue(0); // sps_max_dec_pic_buffering_minus1
        b.ue(0); // sps_max_num_reorder_pics
        b.ue(0); // sps_max_latency_increase_plus1
        b.ue(0); // log2_min_luma_coding_block_size_minus3
        b.ue(0); // log2_diff_max_min_luma_coding_block_size
        b.ue(HUGE);
    }))
    .expect_err("the transform block size is not a size");
    assert!(e.to_string().contains("log2_min_luma_transform_block_size_minus2"), "{e}");
}

#[test]
fn a_log2_min_pcm_cb_size_whose_sum_overflows_is_refused() {
    let e = Sps::parse(&sps(|b| {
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
        b.bit(1); // pcm_enabled_flag
        b.u(0, 4); // pcm_sample_bit_depth_luma_minus1
        b.u(0, 4); // pcm_sample_bit_depth_chroma_minus1
        b.ue(HUGE);
    }))
    .expect_err("the PCM coding block size is not a size");
    assert!(e.to_string().contains("log2_min_pcm_luma_coding_block_size_minus3"), "{e}");
}

#[test]
fn the_top_of_each_range_is_not_refused_for_that() {
    // 8, 8, 12, 3, 3 and 2 are the spec's ceilings. The stream stops before the
    // rest of the set, so the parse fails - but not because of these fields.
    let e = Sps::parse(&sps(|b| {
        b.ue(8); // bit_depth_luma_minus8
        b.ue(8); // bit_depth_chroma_minus8
        b.ue(12); // log2_max_poc_lsb_minus4
        b.bit(0);
        b.ue(0);
        b.ue(0);
        b.ue(0);
        b.ue(3); // log2_min_luma_coding_block_size_minus3
        b.ue(0);
        b.ue(3); // log2_min_luma_transform_block_size_minus2
    }))
    .expect_err("this stream stops before the rest of the set");
    let text = e.to_string();
    for field in ["bit_depth", "log2_max_poc_lsb", "log2_min_luma_coding_block_size", "log2_min_luma_transform_block_size"] {
        assert!(!text.contains(field), "{field} is inside its range and must not be refused: {text}");
    }
}
