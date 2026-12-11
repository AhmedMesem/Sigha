use super::nal::{Bits, Nal};
use crate::media::util::{err, Result};

/// H.265 6.5.1: a picture has at most 20 tile columns and 22 tile rows.
///
/// The two counts are read from the stream and then used as loop counts. A
/// stream that says 50 columns is a wrong stream, not a short one, so it is
/// refused where the count is read: clamping would decode a picture the encoder
/// did not write, and reading on would walk a damaged file to its end.
pub const MAX_TILE_COLUMNS: u32 = 20;
pub const MAX_TILE_ROWS: u32 = 22;

#[derive(Clone, Debug, Default)]
pub struct Pps {
    pub id: u32,
    pub sps_id: u32,
    pub dependent_slice_segments_enabled: bool,
    pub output_flag_present: bool,
    pub num_extra_slice_header_bits: u32,
    pub sign_data_hiding_enabled: bool,
    pub cabac_init_present: bool,
    pub num_ref_idx_l0_default_active: u32,
    pub num_ref_idx_l1_default_active: u32,
    pub init_qp_minus26: i32,
    pub constrained_intra_pred: bool,
    pub transform_skip_enabled: bool,
    pub cu_qp_delta_enabled: bool,
    pub diff_cu_qp_delta_depth: u32,
    pub cb_qp_offset: i32,
    pub cr_qp_offset: i32,
    pub slice_chroma_qp_offsets_present: bool,
    pub weighted_pred: bool,
    pub weighted_bipred: bool,
    pub transquant_bypass_enabled: bool,
    pub tiles_enabled: bool,
    pub entropy_coding_sync_enabled: bool,
    pub loop_filter_across_slices_enabled: bool,
    pub deblocking_filter_control_present: bool,
    pub deblocking_filter_override_enabled: bool,
    pub deblocking_filter_disabled: bool,
    pub beta_offset_div2: i32,
    pub tc_offset_div2: i32,
    pub lists_modification_present: bool,
    pub log2_parallel_merge_level: u32,
    pub slice_segment_header_extension_present: bool,
}

impl Pps {
    pub fn parse(rbsp: &[u8]) -> Result<Pps> {
        let mut b = Bits::new(rbsp);
        let mut p = Pps::default();
        p.id = b.ue()?;
        p.sps_id = b.ue()?;
        p.dependent_slice_segments_enabled = b.flag()?;
        p.output_flag_present = b.flag()?;
        p.num_extra_slice_header_bits = b.u(3)?;
        p.sign_data_hiding_enabled = b.flag()?;
        p.cabac_init_present = b.flag()?;
        p.num_ref_idx_l0_default_active = b.ue()? + 1;
        p.num_ref_idx_l1_default_active = b.ue()? + 1;
        p.init_qp_minus26 = b.se()?;
        p.constrained_intra_pred = b.flag()?;
        p.transform_skip_enabled = b.flag()?;
        p.cu_qp_delta_enabled = b.flag()?;
        if p.cu_qp_delta_enabled {
            p.diff_cu_qp_delta_depth = b.ue()?;
        }
        p.cb_qp_offset = b.se()?;
        p.cr_qp_offset = b.se()?;
        p.slice_chroma_qp_offsets_present = b.flag()?;
        p.weighted_pred = b.flag()?;
        p.weighted_bipred = b.flag()?;
        p.transquant_bypass_enabled = b.flag()?;
        p.tiles_enabled = b.flag()?;
        p.entropy_coding_sync_enabled = b.flag()?;
        if p.tiles_enabled {
            let num_tile_columns = b.ue()?.saturating_add(1);
            let num_tile_rows = b.ue()?.saturating_add(1);
            if num_tile_columns > MAX_TILE_COLUMNS {
                return err(format!(
                    "hevc: pps: {num_tile_columns} tile columns, past the {MAX_TILE_COLUMNS} the spec allows"
                ));
            }
            if num_tile_rows > MAX_TILE_ROWS {
                return err(format!(
                    "hevc: pps: {num_tile_rows} tile rows, past the {MAX_TILE_ROWS} the spec allows"
                ));
            }
            let uniform_spacing = b.flag()?;
            if !uniform_spacing {
                for _ in 0..num_tile_columns.saturating_sub(1) {
                    b.ue()?;
                }
                for _ in 0..num_tile_rows.saturating_sub(1) {
                    b.ue()?;
                }
            }
            b.u(1)?; 
        }
        p.loop_filter_across_slices_enabled = b.flag()?;
        p.deblocking_filter_control_present = b.flag()?;
        if p.deblocking_filter_control_present {
            p.deblocking_filter_override_enabled = b.flag()?;
            p.deblocking_filter_disabled = b.flag()?;
            if !p.deblocking_filter_disabled {
                p.beta_offset_div2 = b.se()?;
                p.tc_offset_div2 = b.se()?;
            }
        }
        if b.flag()? {
            
            super::sps::parse_scaling_list_data(&mut b)?;
        }
        p.lists_modification_present = b.flag()?;
        // 7.4.3.2.3 puts log2_parallel_merge_level_minus2 in 0..=2. The field is
        // compared before the two is added: `ue()` reaches u32::MAX - 1, so the
        // sum overflows first - a panic in a debug build, and a wrapped value in
        // a release build that reads as a merge level the stream did not state.
        let merge_minus2 = b.ue()?;
        if merge_minus2 > 2 {
            return err(format!(
                "hevc: log2_parallel_merge_level_minus2 is {merge_minus2}, past the 2 the spec allows"
            ));
        }
        p.log2_parallel_merge_level = merge_minus2 + 2;
        p.slice_segment_header_extension_present = b.flag()?;
        Ok(p)
    }

    pub fn check_supported(&self) -> Result<()> {
        if self.tiles_enabled {
            return err("hevc: tiles are not supported yet (the CTU walk order changes)");
        }
        if self.transquant_bypass_enabled {
            return err("hevc: transquant bypass is not supported yet");
        }
        Ok(())
    }
}

pub fn parse_pps_nal(nal: &Nal) -> Result<Pps> {
    Pps::parse(&nal.rbsp())
}
