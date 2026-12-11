//! The tile counts in a picture parameter set are read from the stream and then
//! used as loop counts. H.265 6.5.1 allows 20 columns and 22 rows; a stream past
//! that is refused where the count is read, before either loop runs.

use sigha_codecs::media::video::hevc::pps::Pps;

/// A bit writer, big-endian, for the fields up to and including the tile counts.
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

    /// Unsigned Exp-Golomb. `se` with the value 0 codes the same as `ue` with 0.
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
        self.bit(1); // rbsp stop bit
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

/// A PPS whose only interesting fields are the two tile counts. Uniform spacing
/// is on, so the two counts are the whole of the tile geometry.
fn pps(num_tile_columns: u32, num_tile_rows: u32) -> Vec<u8> {
    pps_with_merge(num_tile_columns, num_tile_rows, 0)
}

/// The same set, with the merge level chosen: `log2_parallel_merge_level_minus2`
/// is the last field before the extension flag, and the level is that plus two.
fn pps_with_merge(num_tile_columns: u32, num_tile_rows: u32, merge_minus2: u32) -> Vec<u8> {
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
    b.ue(0); // init_qp_minus26, se 0
    b.bit(0); // constrained_intra_pred_flag
    b.bit(0); // transform_skip_enabled_flag
    b.bit(0); // cu_qp_delta_enabled_flag
    b.ue(0); // pps_cb_qp_offset, se 0
    b.ue(0); // pps_cr_qp_offset, se 0
    b.bit(0); // pps_slice_chroma_qp_offsets_present_flag
    b.bit(0); // weighted_pred_flag
    b.bit(0); // weighted_bipred_flag
    b.bit(0); // transquant_bypass_enabled_flag
    b.bit(1); // tiles_enabled_flag
    b.bit(0); // entropy_coding_sync_enabled_flag
    b.ue(num_tile_columns - 1); // num_tile_columns_minus1
    b.ue(num_tile_rows - 1); // num_tile_rows_minus1
    b.bit(1); // uniform_spacing_flag
    b.bit(1); // loop_filter_across_tiles_enabled_flag
    b.bit(0); // pps_loop_filter_across_slices_enabled_flag
    b.bit(0); // deblocking_filter_control_present_flag
    b.bit(0); // pps_scaling_list_data_present_flag
    b.bit(0); // lists_modification_present_flag
    b.ue(merge_minus2); // log2_parallel_merge_level_minus2
    b.bit(0); // slice_segment_header_extension_present_flag
    b.rbsp()
}

#[test]
fn twenty_columns_and_twenty_two_rows_are_accepted() {
    assert!(Pps::parse(&pps(20, 22)).is_ok(), "the spec ceiling is inside the bound");
}

#[test]
fn twenty_one_columns_are_refused() {
    let e = Pps::parse(&pps(21, 1)).expect_err("21 columns is past the 20 the spec allows");
    let text = e.to_string();
    assert!(text.contains("21 tile columns"), "the message names the count it read: {text}");
    assert!(text.contains("20"), "the message names the ceiling: {text}");
}

#[test]
fn twenty_three_rows_are_refused() {
    let e = Pps::parse(&pps(1, 23)).expect_err("23 rows is past the 22 the spec allows");
    let text = e.to_string();
    assert!(text.contains("23 tile rows"), "the message names the count it read: {text}");
    assert!(text.contains("22"), "the message names the ceiling: {text}");
}

#[test]
fn the_column_ceiling_is_checked_before_the_row_ceiling() {
    // Both counts are read before either is checked, so a stream past both is
    // refused on the first one and says which.
    let text = Pps::parse(&pps(21, 23)).unwrap_err().to_string();
    assert!(text.contains("21 tile columns"), "{text}");
}

#[test]
fn a_merge_level_past_the_spec_range_is_refused() {
    // 7.4.3.2.3 puts log2_parallel_merge_level_minus2 in 0..=2. Three makes a
    // level of five, which is not a level this decoder has.
    let e = Pps::parse(&pps_with_merge(1, 1, 3)).expect_err("3 is past the 2 the spec allows");
    let text = e.to_string();
    assert!(text.contains("log2_parallel_merge_level_minus2"), "the message names the field: {text}");
}

#[test]
fn a_merge_level_at_the_top_of_the_range_is_accepted() {
    assert!(Pps::parse(&pps_with_merge(1, 1, 2)).is_ok(), "2 makes a level of 4, the spec ceiling");
}

#[test]
fn a_merge_level_whose_sum_overflows_is_refused() {
    // The longest code `ue()` accepts: `v + 2` wraps, and the wrapped value is a
    // merge level of 0 or 1 rather than the number the stream stated.
    let e = Pps::parse(&pps_with_merge(1, 1, u32::MAX - 1)).expect_err("this field cannot make a level");
    assert!(e.to_string().contains("log2_parallel_merge_level_minus2"), "{e}");
}
