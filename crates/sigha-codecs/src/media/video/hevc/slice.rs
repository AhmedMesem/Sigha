use super::nal::{kind, Bits, Nal};
use super::pps::Pps;
use super::sps::{parse_st_ref_pic_set, ShortTermRps, Sps};
use crate::media::util::{err, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceType {
    B,
    P,
    I,
}

impl SliceType {
    fn from_code(v: u32) -> Result<SliceType> {
        match v {
            0 => Ok(SliceType::B),
            1 => Ok(SliceType::P),
            2 => Ok(SliceType::I),
            _ => err(format!("hevc: slice_type {v} is not 0, 1 or 2")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SliceHeader {
    pub nal_kind: u8,
    pub first_slice_segment: bool,
    pub pps_id: u32,
    pub slice_type: SliceType,
    pub pic_order_cnt_lsb: u32,
    
    pub short_term_ref_pic_set_sps: bool,
    pub short_term_rps: ShortTermRps,
    pub temporal_mvp_enabled: bool,
    pub sao_luma: bool,
    pub sao_chroma: bool,
    pub num_ref_idx_l0_active: u32,
    pub num_ref_idx_l1_active: u32,
    pub num_ref_idx_active_override: bool,
    pub mvd_l1_zero: bool,
    pub cabac_init_flag: bool,
    pub collocated_from_l0: bool,
    pub collocated_ref_idx: u32,
    pub five_minus_max_num_merge_cand: u32,
    pub slice_qp_delta: i32,
    pub slice_cb_qp_offset: i32,
    pub slice_cr_qp_offset: i32,
    pub deblocking_filter_override: bool,
    pub deblocking_filter_disabled: bool,
    pub beta_offset_div2: i32,
    pub tc_offset_div2: i32,
    pub loop_filter_across_slices: bool,
    
    pub data_offset: usize,
}

impl SliceHeader {
    pub fn is_irap(nal_kind: u8) -> bool {
        (16..=23).contains(&nal_kind)
    }

    pub fn rap_pic(nal_kind: u8) -> bool {
        Self::is_irap(nal_kind)
    }

    pub fn parse(nal: &Nal, sps: &Sps, pps: &Pps) -> Result<SliceHeader> {
        let rbsp = nal.rbsp();
        let mut b = Bits::new(&rbsp);
        let mut h = SliceHeader {
            nal_kind: nal.kind,
            first_slice_segment: false,
            pps_id: 0,
            slice_type: SliceType::I,
            pic_order_cnt_lsb: 0,
            short_term_ref_pic_set_sps: true,
            short_term_rps: ShortTermRps::default(),
            temporal_mvp_enabled: false,
            sao_luma: false,
            sao_chroma: false,
            num_ref_idx_l0_active: pps.num_ref_idx_l0_default_active,
            num_ref_idx_l1_active: pps.num_ref_idx_l1_default_active,
            num_ref_idx_active_override: false,
            mvd_l1_zero: false,
            cabac_init_flag: false,
            collocated_from_l0: true,
            collocated_ref_idx: 0,
            five_minus_max_num_merge_cand: 0,
            slice_qp_delta: 0,
            slice_cb_qp_offset: 0,
            slice_cr_qp_offset: 0,
            deblocking_filter_override: false,
            deblocking_filter_disabled: pps.deblocking_filter_disabled,
            beta_offset_div2: pps.beta_offset_div2,
            tc_offset_div2: pps.tc_offset_div2,
            loop_filter_across_slices: true,
            data_offset: 0,
        };
        h.first_slice_segment = b.flag()?;
        if Self::rap_pic(nal.kind) {
            b.u(1)?; 
        }
        h.pps_id = b.ue()?;
        if !h.first_slice_segment {
            if pps.dependent_slice_segments_enabled {
                let dependent = b.flag()?;
                if dependent {
                    return err("hevc: dependent slice segments are not supported");
                }
            }
            let pic_size_in_ctbs = ((sps.width + sps.ctb_size() - 1) / sps.ctb_size())
                * ((sps.height + sps.ctb_size() - 1) / sps.ctb_size());
            let bits = 32 - (pic_size_in_ctbs.max(1) - 1).leading_zeros();
            b.u(bits)?; 
            return err("hevc: a second slice segment in one picture is not supported");
        }
        for _ in 0..pps.num_extra_slice_header_bits {
            b.u(1)?;
        }
        h.slice_type = SliceType::from_code(b.ue()?)?;
        if pps.output_flag_present {
            b.u(1)?;
        }
        if sps.separate_colour_plane {
            b.u(2)?;
        }
        let idr = nal.kind == kind::IDR_W_RADL || nal.kind == kind::IDR_N_LP;
        if !idr {
            h.pic_order_cnt_lsb = b.u(sps.log2_max_poc_lsb)?;
            h.short_term_ref_pic_set_sps = b.flag()?;
            if !h.short_term_ref_pic_set_sps {
                h.short_term_rps = parse_st_ref_pic_set(
                    &mut b,
                    sps.num_short_term_ref_pic_sets,
                    &sps.short_term_rps,
                    sps.num_short_term_ref_pic_sets,
                )?;
            } else if sps.num_short_term_ref_pic_sets > 1 {
                let bits = 32 - ((sps.num_short_term_ref_pic_sets as u32) - 1).leading_zeros();
                let idx = b.u(bits)? as usize;
                h.short_term_rps = sps
                    .short_term_rps
                    .get(idx)
                    .ok_or_else(|| crate::media::util::MediaError("hevc: slice names an RPS the SPS does not carry".into()))?
                    .clone();
            } else if sps.num_short_term_ref_pic_sets == 1 {
                h.short_term_rps = sps.short_term_rps[0].clone();
            }
            if sps.long_term_ref_pics_present {
                let mut total = 0u32;
                if sps.num_long_term_ref_pics > 0 {
                    let n = b.ue()?;
                    if n as usize > sps.num_long_term_ref_pics {
                        return err("hevc: slice names more long-term SPS pictures than the SPS carries");
                    }
                    total += n;
                }
                let n = b.ue()?;
                if n > 32 {
                    return err("hevc: slice carries more than 32 long-term reference pictures");
                }
                total += n;
                for i in 0..total {
                    if (i as usize) < sps.num_long_term_ref_pics {
                        if sps.num_long_term_ref_pics > 1 {
                            let bits = 32 - ((sps.num_long_term_ref_pics as u32) - 1).leading_zeros();
                            b.u(bits)?;
                        }
                    } else {
                        b.u(sps.log2_max_poc_lsb)?;
                        b.u(1)?;
                    }
                    if b.flag()? {
                        b.ue()?;
                    }
                }
            }
            if sps.temporal_mvp_enabled {
                h.temporal_mvp_enabled = b.flag()?;
            }
        }
        if sps.sao_enabled {
            h.sao_luma = b.flag()?;
            h.sao_chroma = b.flag()?;
        }
        if h.slice_type != SliceType::I {
            h.num_ref_idx_active_override = b.flag()?;
            if h.num_ref_idx_active_override {
                h.num_ref_idx_l0_active = b.ue()? + 1;
                if h.slice_type == SliceType::B {
                    h.num_ref_idx_l1_active = b.ue()? + 1;
                }
            }
            if pps.lists_modification_present {
                
                let num_pic_total_curr = h.short_term_rps.used_s0.iter().filter(|&&u| u).count()
                    + h.short_term_rps.used_s1.iter().filter(|&&u| u).count();
                if num_pic_total_curr > 1 {
                    // Both counts are `ue()` + 1 and reach u32::MAX on their
                    // own, so the sum of the two overflows in a build with
                    // overflow checks. Nothing here needs the total, only whether
                    // there is one entry at all.
                    let entries = if h.slice_type == SliceType::B {
                        h.num_ref_idx_l0_active.saturating_add(h.num_ref_idx_l1_active)
                    } else {
                        h.num_ref_idx_l0_active
                    };
                    if entries > 0 && b.flag()? {
                        return err("hevc: ref_pic_lists_modification is not supported yet");
                    }
                }
            }
            if h.slice_type == SliceType::B {
                h.mvd_l1_zero = b.flag()?;
            }
            if pps.cabac_init_present {
                h.cabac_init_flag = b.flag()?;
            }
            if h.temporal_mvp_enabled {
                if h.slice_type == SliceType::B {
                    h.collocated_from_l0 = b.flag()?;
                }
                let from_l0 = h.collocated_from_l0 || h.slice_type == SliceType::P;
                if (from_l0 && h.num_ref_idx_l0_active > 1) || (!from_l0 && h.num_ref_idx_l1_active > 1) {
                    h.collocated_ref_idx = b.ue()?;
                }
            }
            if (pps.weighted_pred && h.slice_type == SliceType::P)
                || (pps.weighted_bipred && h.slice_type == SliceType::B)
            {
                return err("hevc: pred_weight_table is not supported yet");
            }
            h.five_minus_max_num_merge_cand = b.ue()?;
            if h.five_minus_max_num_merge_cand > 4 {
                return err("hevc: five_minus_max_num_merge_cand is greater than four");
            }
        }
        h.slice_qp_delta = b.se()?;
        if pps.slice_chroma_qp_offsets_present {
            h.slice_cb_qp_offset = b.se()?;
            h.slice_cr_qp_offset = b.se()?;
        }
        if pps.deblocking_filter_override_enabled {
            h.deblocking_filter_override = b.flag()?;
        }
        if h.deblocking_filter_override {
            h.deblocking_filter_disabled = b.flag()?;
            if !h.deblocking_filter_disabled {
                h.beta_offset_div2 = b.se()?;
                h.tc_offset_div2 = b.se()?;
            }
        }
        if pps.loop_filter_across_slices_enabled
            && (h.sao_luma || h.sao_chroma || !h.deblocking_filter_disabled)
        {
            h.loop_filter_across_slices = b.flag()?;
        }
        if pps.tiles_enabled || pps.entropy_coding_sync_enabled {
            let num_entry_point_offsets = b.ue()?;
            if num_entry_point_offsets > 0 {
                let offset_len = b.ue()? + 1;
                for _ in 0..num_entry_point_offsets {
                    b.u(offset_len)?;
                }
            }
        }
        if pps.slice_segment_header_extension_present {
            let len = b.ue()?;
            if len > 1024 {
                return err("hevc: slice segment header extension is longer than 1024 bits");
            }
            for _ in 0..len {
                b.u(1)?;
            }
        }
        b.byte_alignment()?;
        h.data_offset = b.tell() / 8;
        Ok(h)
    }

    pub fn slice_qp(&self, pps: &Pps) -> i32 {
        26 + pps.init_qp_minus26 + self.slice_qp_delta
    }
}
