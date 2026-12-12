use crate::media::util::{err, Result};
use crate::media::video::h264::nal::Rbsp;
use crate::media::video::h264::pps::{self, Pps};
use crate::media::video::h264::sps::Sps;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceType {
    P,
    B,
    I,
    Sp,
    Si,
}

impl SliceType {
    pub fn name(self) -> &'static str {
        match self {
            SliceType::P => "P",
            SliceType::B => "B",
            SliceType::I => "I",
            SliceType::Sp => "SP",
            SliceType::Si => "SI",
        }
    }

    pub fn is_intra(self) -> bool {
        matches!(self, SliceType::I | SliceType::Si)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMod {
    
    Sub { abs_diff_pic_num_minus1: u32 },
    
    Add { abs_diff_pic_num_minus1: u32 },
    
    LongTerm { long_term_pic_num: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weight {
    pub luma_w: i32,
    pub luma_o: i32,
    pub chroma_w: [i32; 2],
    pub chroma_o: [i32; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredWeights {
    pub luma_log2: u32,
    pub chroma_log2: u32,
    pub l0: Vec<Weight>,
    
    pub l1: Vec<Weight>,
}

#[derive(Debug, Clone)]
pub struct SliceHeader {
    pub nal_unit_type: u8,
    pub nal_ref_idc: u8,
    pub idr: bool,
    pub first_mb_in_slice: u32,
    pub slice_type: SliceType,
    pub all_slices_same: bool,
    pub pps_id: u32,
    pub frame_num: u32,
    pub idr_pic_id: u32,
    pub pic_order_cnt_lsb: u32,
    pub delta_pic_order_cnt_bottom: i32,
    pub delta_pic_order_cnt: [i32; 2],
    pub redundant_pic_cnt: u32,
    
    pub marking: Option<RefPicMarking>,
    pub direct_spatial_mv_pred: bool,
    pub num_ref_idx_l0: u32,
    pub num_ref_idx_l1: u32,
    
    pub list_modification: bool,
    
    pub list_mod_l0: Vec<ListMod>,
    
    pub weights: Option<PredWeights>,
    
    pub cabac_init_idc: u32,
    
    
    
    /// Set when the stream writes something other than ones where the standard wants
    /// cabac_alignment_one_bit. The decode path warns rather than dropping the file.
    pub cabac_padding_nonconforming: bool,
    
    pub slice_qp_delta: i32,
    
    pub sp_for_switch_flag: bool,
    
    pub slice_qs_delta: i32,
    
    pub disable_deblocking_filter_idc: u32,
    pub slice_alpha_c0_offset_div2: i32,
    pub slice_beta_offset_div2: i32,
    
    pub header_bits: usize,
}

pub fn parse(rbsp: &[u8], sps: &Sps, pps: &Pps, nal_type: u8, nal_ref_idc: u8) -> Result<SliceHeader> {
    
    let mut r = Rbsp::new(rbsp);
    let first_mb_in_slice = r.ue()?;
    let raw_type = r.ue()?;
    if raw_type > 9 {
        return err(format!("h264: slice_type is {raw_type}, which is not a slice type"));
    }
    let all_slices_same = raw_type >= 5;
    let slice_type = match raw_type % 5 {
        0 => SliceType::P,
        1 => SliceType::B,
        2 => SliceType::I,
        3 => SliceType::Sp,
        _ => SliceType::Si,
    };
    let idr = nal_type == 5;
    if idr && !slice_type.is_intra() {
        return err(format!(
            "h264: an IDR picture carries a {} slice, which is not a slice a decoder can start a stream on",
            slice_type.name()
        ));
    }
    let pps_id = r.ue()?;
    if pps_id != pps.id {
        return err(format!(
            "h264: the slice names picture parameter set {pps_id}, but the one supplied is {}",
            pps.id
        ));
    }
    let frame_num = r.u(sps.log2_max_frame_num)?;

    if sps.pic_height_in_map_units == 0 {
        return err("h264: sequence parameter set has no picture height");
    }

    let mut idr_pic_id = 0;
    if idr {
        idr_pic_id = r.ue()?;
        if idr_pic_id > 65_535 {
            return err(format!("h264: idr_pic_id is {idr_pic_id}, which is out of range"));
        }
    }

    let mut pic_order_cnt_lsb = 0;
    let mut delta_pic_order_cnt_bottom = 0;
    let mut delta_pic_order_cnt = [0i32; 2];
    match sps.pic_order_cnt_type {
        0 => {
            pic_order_cnt_lsb = r.u(sps.log2_max_pic_order_cnt_lsb)?;
            if pps.bottom_field_pic_order_in_frame_present {
                delta_pic_order_cnt_bottom = r.se()?;
            }
        }
        1
            if !sps.delta_pic_order_always_zero => {
                delta_pic_order_cnt[0] = r.se()?;
                if pps.bottom_field_pic_order_in_frame_present {
                    delta_pic_order_cnt[1] = r.se()?;
                }
            }
        _ => {}
    }

    let mut redundant_pic_cnt = 0;
    if pps.redundant_pic_cnt_present {
        redundant_pic_cnt = r.ue()?;
        if redundant_pic_cnt > 0 {
            return err(format!(
                "h264: this slice is a redundant coded picture (redundant_pic_cnt {redundant_pic_cnt}), which this build does not decode"
            ));
        }
    }

    let mut direct_spatial_mv_pred = true;
    let mut num_ref_idx_l0 = pps.num_ref_idx_l0_default;
    let mut num_ref_idx_l1 = pps.num_ref_idx_l1_default;
    let mut list_modification = false;
    let mut list_mod_l0: Vec<ListMod> = Vec::new();
    let mut weights: Option<PredWeights> = None;
    if slice_type == SliceType::B {
        direct_spatial_mv_pred = r.flag()?;
    }
    if matches!(slice_type, SliceType::P | SliceType::Sp | SliceType::B)
        && r.flag()? {
            // 7.4.3 puts num_ref_idx_l0_active_minus1 in 0..=31, and this count
            // is what sizes the weight table's Vec below - before its first bit is
            // read. Bounded where it is read, through the same function the
            // parameter set's default goes through.
            num_ref_idx_l0 = pps::ref_idx_count(r.ue()?, "num_ref_idx_l0_active_minus1")?;
            if slice_type == SliceType::B {
                num_ref_idx_l1 = pps::ref_idx_count(r.ue()?, "num_ref_idx_l1_active_minus1")?;
            }
        }
    if !slice_type.is_intra() {
        if r.flag()? {
            list_modification = true;
            list_mod_l0 = read_list_modification(&mut r)?;
        }
        if slice_type == SliceType::B && r.flag()? {
            
            list_modification = true;
            read_list_modification(&mut r)?;
        }
        let wants_weights = (pps.weighted_pred && matches!(slice_type, SliceType::P | SliceType::Sp))
            || (pps.weighted_bipred_idc == 1 && slice_type == SliceType::B);
        if wants_weights {
            weights = Some(read_pred_weight_table(
                &mut r,
                num_ref_idx_l0,
                num_ref_idx_l1,
                slice_type == SliceType::B,
            )?);
        }
    }

    let marking = if nal_ref_idc != 0 { Some(read_marking(&mut r, idr)?) } else { None };

    let cabac_init_idc = if pps.cabac && !slice_type.is_intra() { r.ue()? } else { 0 };
    let slice_qp_delta = r.se()?;
    // 7.4.3 puts slice_qp_delta in -(26 + QpBdOffsetY)..=25, which is -26..=25 for
    // the 8-bit pictures this build decodes. `slice_qp` is
    // `26 + pic_init_qp_minus26 + slice_qp_delta` and has to be a QP, and the sum
    // is made in `decode.rs` before anything looks at it.
    if !(-26..=25).contains(&slice_qp_delta) {
        return err(format!(
            "h264: slice_qp_delta is {slice_qp_delta}, outside the -26..=25 the spec allows"
        ));
    }
    
    let sp_for_switch_flag = if slice_type == SliceType::Sp { r.flag()? } else { false };
    let slice_qs_delta = if matches!(slice_type, SliceType::Sp | SliceType::Si) { r.se()? } else { 0 };
    let mut disable_deblocking_filter_idc = 0;
    let mut slice_alpha_c0_offset_div2 = 0;
    let mut slice_beta_offset_div2 = 0;
    if pps.deblocking_filter_control_present {
        disable_deblocking_filter_idc = r.ue()?;
        if disable_deblocking_filter_idc > 2 {
            return err(format!(
                "h264: disable_deblocking_filter_idc is {}, which is not 0, 1 or 2",
                disable_deblocking_filter_idc
            ));
        }
        if disable_deblocking_filter_idc != 1 {
            slice_alpha_c0_offset_div2 = r.se()?;
            slice_beta_offset_div2 = r.se()?;
            // 7.4.3 puts both offsets in -6..=6, and the loop filter multiplies
            // each by two before it adds them to a QP: a larger value overflows
            // that product in a build with overflow checks, and wraps to an
            // offset that only weakens or strengthens the filter in a release
            // one, which is a picture that looks plausible and is not the one
            // the stream stated.
            for (value, field) in [
                (slice_alpha_c0_offset_div2, "slice_alpha_c0_offset_div2"),
                (slice_beta_offset_div2, "slice_beta_offset_div2"),
            ] {
                if !(-6..=6).contains(&value) {
                    return err(format!(
                        "h264: {field} is {value}, outside the -6..=6 the spec allows"
                    ));
                }
            }
        }
    }

    let mut nonconforming = false;
    if pps.cabac {
        // The standard says these bits are all 1, and real streams do not
        // always write them that way: vss.264 puts 0000001 here and the
        // reference decoder reads the picture anyway, because it does not look
        // at the bits at all, only at the byte the slice data starts on. So
        // this skips to the byte boundary and does not judge what it skips;
        // judging it rejects files that decode.
        while !r.tell().is_multiple_of(8) {
            if r.u(1)? != 1 {
                nonconforming = true;
            }
        }
    }
    Ok(SliceHeader {
        nal_unit_type: nal_type,
        nal_ref_idc,
        idr,
        first_mb_in_slice,
        slice_type,
        all_slices_same,
        pps_id,
        frame_num,
        idr_pic_id,
        pic_order_cnt_lsb,
        delta_pic_order_cnt_bottom,
        delta_pic_order_cnt,
        redundant_pic_cnt,
        marking,
        direct_spatial_mv_pred,
        num_ref_idx_l0,
        num_ref_idx_l1,
        list_modification,
        list_mod_l0,
        weights,
        header_bits: r.tell(),
        cabac_init_idc,
        cabac_padding_nonconforming: nonconforming,
        slice_qp_delta,
        sp_for_switch_flag,
        slice_qs_delta,
        disable_deblocking_filter_idc,
        slice_alpha_c0_offset_div2,
        slice_beta_offset_div2,
    })
}

fn read_list_modification(r: &mut Rbsp) -> Result<Vec<ListMod>> {
    let mut ops = Vec::new();
    loop {
        let idc = r.ue()?;
        match idc {
            0 | 1 => {
                let abs_diff_pic_num_minus1 = r.ue()?;
                ops.push(if idc == 0 {
                    ListMod::Sub { abs_diff_pic_num_minus1 }
                } else {
                    ListMod::Add { abs_diff_pic_num_minus1 }
                });
            }
            2 => ops.push(ListMod::LongTerm { long_term_pic_num: r.ue()? }),
            3 => return Ok(ops),
            other => {
                return err(format!(
                    "h264: modification_of_pic_nums_idc is {other}, which is not a list modification"
                ))
            }
        }
    }
}

fn read_pred_weight_table(r: &mut Rbsp, l0: u32, l1: u32, is_b: bool) -> Result<PredWeights> {
    let luma_log2 = r.ue()?;
    let chroma_log2 = r.ue()?;
    if luma_log2 > 7 || chroma_log2 > 7 {
        return err(format!(
            "h264: the prediction weight denominators are {luma_log2} luma and {chroma_log2} chroma, and this build accepts at most 7"
        ));
    }
    let entry = |r: &mut Rbsp, luma_w: i32, chroma_w: i32| -> Result<Weight> {
        let mut w = Weight {
            luma_w,
            luma_o: 0,
            chroma_w: [chroma_w; 2],
            chroma_o: [0; 2],
        };
        if r.flag()? {
            w.luma_w = r.se()?;
            w.luma_o = r.se()?;
        }
        if r.flag()? {
            for i in 0..2 {
                w.chroma_w[i] = r.se()?;
                w.chroma_o[i] = r.se()?;
            }
        }
        Ok(w)
    };
    let luma_default = 1i32 << luma_log2;
    let chroma_default = 1i32 << chroma_log2;
    let mut l0_weights = Vec::with_capacity(l0 as usize);
    for _ in 0..l0 {
        l0_weights.push(entry(r, luma_default, chroma_default)?);
    }
    let mut l1_weights = Vec::new();
    if is_b {
        for _ in 0..l1 {
            l1_weights.push(entry(r, luma_default, chroma_default)?);
        }
    }
    Ok(PredWeights { luma_log2, chroma_log2, l0: l0_weights, l1: l1_weights })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mmco {
    
    ShortTermUnused { difference_of_pic_nums_minus1: u32 },
    
    LongTermUnused { long_term_pic_num: u32 },
    
    ShortTermToLong { difference_of_pic_nums_minus1: u32, long_term_frame_idx: u32 },
    
    SetMaxLongTermIndex { max_long_term_frame_idx_plus1: u32 },
    
    ClearAll { long_term_frame_idx: u32 },
    
    CurrentToLong { long_term_frame_idx: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPicMarking {
    
    pub no_output_of_prior_pics: bool,
    
    pub long_term_reference: bool,
    
    pub adaptive: bool,
    pub ops: Vec<Mmco>,
}

fn read_marking(r: &mut Rbsp, idr: bool) -> Result<RefPicMarking> {
    if idr {
        let no_output_of_prior_pics = r.flag()?;
        let long_term_reference = r.flag()?;
        return Ok(RefPicMarking {
            no_output_of_prior_pics,
            long_term_reference,
            adaptive: true,
            ops: if long_term_reference {
                vec![Mmco::CurrentToLong { long_term_frame_idx: 0 }]
            } else {
                Vec::new()
            },
        });
    }
    let adaptive = r.flag()?;
    let mut ops = Vec::new();
    if adaptive {
        loop {
            let op = r.ue()?;
            let mmco = match op {
                0 => break,
                1 => Mmco::ShortTermUnused { difference_of_pic_nums_minus1: r.ue()? },
                2 => Mmco::LongTermUnused { long_term_pic_num: r.ue()? },
                3 => Mmco::ShortTermToLong {
                    difference_of_pic_nums_minus1: r.ue()?,
                    long_term_frame_idx: r.ue()?,
                },
                4 => Mmco::SetMaxLongTermIndex { max_long_term_frame_idx_plus1: r.ue()? },
                5 => Mmco::ClearAll { long_term_frame_idx: r.ue()? },
                6 => Mmco::CurrentToLong { long_term_frame_idx: r.ue()? },
                other => {
                    return err(format!(
                        "h264: memory management control operation {other} does not exist"
                    ))
                }
            };
            ops.push(mmco);
            if ops.len() > 66 {
                return err("h264: more than 66 memory management operations in one slice");
            }
        }
    }
    Ok(RefPicMarking { no_output_of_prior_pics: false, long_term_reference: false, adaptive, ops })
}

#[derive(Debug, Clone, Default)]
pub struct PocState {
    prev_msb: i32,
    prev_lsb: i32,
    prev_frame_num: u32,
    prev_frame_num_offset: u32,
    seen: bool,
}

impl PocState {
    pub fn new() -> PocState {
        PocState::default()
    }

    pub fn picture_order_count(&mut self, h: &SliceHeader, sps: &Sps) -> Result<(i32, i32)> {
        let max_frame_num = 1u32 << sps.log2_max_frame_num;
        let (top, bottom) = match sps.pic_order_cnt_type {
            0 => {
                let max_lsb = 1i32 << sps.log2_max_pic_order_cnt_lsb;
                // The SPS now bounds log2_max_pic_order_cnt_lsb to 16, so the
                // value read with that many bits fits; the conversion is checked
                // so a future reader cannot reintroduce the truncation.
                let lsb = i32::try_from(h.pic_order_cnt_lsb).map_err(|_| {
                    crate::media::util::MediaError("h264: pic_order_cnt_lsb does not fit i32".into())
                })?;
                let mut msb = if h.idr { 0 } else { self.prev_msb };
                if !h.idr && self.seen {
                    if lsb < self.prev_lsb && self.prev_lsb - lsb >= max_lsb / 2 {
                        // `prev_msb` accumulates one `max_lsb` per wrap, and nothing
                        // in the spec bounds how many wraps a long stream may state,
                        // so the step is checked: a value past i32 is refused rather
                        // than wrapped into a picture at the wrong time.
                        msb = self.prev_msb.checked_add(max_lsb).ok_or_else(|| {
                            crate::media::util::MediaError(format!(
                                "h264: pic_order_cnt_msb {} plus MaxPicOrderCntLsb {max_lsb} is not a picture order count",
                                self.prev_msb
                            ))
                        })?;
                    } else if lsb > self.prev_lsb && lsb - self.prev_lsb > max_lsb / 2 {
                        msb = self.prev_msb.checked_sub(max_lsb).ok_or_else(|| {
                            crate::media::util::MediaError(format!(
                                "h264: pic_order_cnt_msb {} minus MaxPicOrderCntLsb {max_lsb} is not a picture order count",
                                self.prev_msb
                            ))
                        })?;
                    }
                }
                self.prev_msb = msb;
                self.prev_lsb = lsb;
                // The msb accumulates across frames and the lsb is up to 2^16 wide,
                // and the sum is the picture order count itself: it is refused when
                // it does not fit rather than wrapped, which would place the picture
                // at the wrong time instead of refusing the file.
                let top = msb.checked_add(lsb).ok_or_else(|| {
                    crate::media::util::MediaError(format!(
                        "h264: pic_order_cnt_msb {msb} plus pic_order_cnt_lsb {lsb} is not a picture order count"
                    ))
                })?;
                // `delta_pic_order_cnt_bottom` is a signed Exp-Golomb value with
                // no range of its own, and this sum is made before anything looks
                // at it: a panic in a build with overflow checks, and a wrapped
                // picture order count in a release one, which is a picture placed
                // at the wrong time rather than a file that is refused.
                let bottom = top.checked_add(h.delta_pic_order_cnt_bottom).ok_or_else(|| {
                    crate::media::util::MediaError(format!(
                        "h264: delta_pic_order_cnt_bottom {} added to a top field of {top} is not a picture order count",
                        h.delta_pic_order_cnt_bottom
                    ))
                })?;
                (top, bottom)
            }
            2 => {
                let frame_num_offset = if h.idr {
                    0
                } else if self.seen && self.prev_frame_num > h.frame_num {
                    self.prev_frame_num_offset.wrapping_add(max_frame_num)
                } else {
                    self.prev_frame_num_offset
                };
                self.prev_frame_num_offset = frame_num_offset;
                let frame_num = i32::try_from(h.frame_num).map_err(|_| {
                    crate::media::util::MediaError("h264: frame_num does not fit i32".into())
                })?;
                // Type 2 derives the count as twice a frame count, and both the
                // frame count and its offset are stream values: the sum and the
                // doubling are checked, with the refusal the two sites above use.
                let counted = (frame_num_offset as i32).checked_add(frame_num).ok_or_else(|| {
                    crate::media::util::MediaError(format!(
                        "h264: frame_num_offset {frame_num_offset} plus frame_num {frame_num} is not a picture order count"
                    ))
                })?;
                let doubled = 2i32.checked_mul(counted).ok_or_else(|| {
                    crate::media::util::MediaError(format!(
                        "h264: twice the frame count {counted} is not a picture order count"
                    ))
                })?;
                let temp = if h.nal_ref_idc == 0 {
                    doubled.checked_sub(1).ok_or_else(|| {
                        crate::media::util::MediaError(format!(
                            "h264: one less than twice the frame count {doubled} is not a picture order count"
                        ))
                    })?
                } else {
                    doubled
                };
                if h.idr {
                    (0, 0)
                } else {
                    (temp, temp)
                }
            }
            other => {
                return err(format!(
                    "h264: pic_order_cnt_type is {other}, and only types 0 and 2 are computed here"
                ))
            }
        };
        self.prev_frame_num = h.frame_num;
        self.seen = true;
        Ok((top, bottom))
    }
}

/// The test build's zero value: a header (or an SPS) with every field at its
/// smallest. It is `#[cfg(test)]` and not a derived `Default` on purpose - a
/// zero SPS is not a valid SPS, and a production caller that reached for one
/// would be reaching for a trap.
#[cfg(test)]
impl Default for SliceHeader {
    /// no-claim: it writes zero into every field and reads nothing, and it exists only
    /// in the test build; what it holds is the shape of the struct, not a fact about the
    /// format, so there is nothing here a stream could refute.
    fn default() -> Self {
        SliceHeader {
            nal_unit_type: 0,
            nal_ref_idc: 0,
            idr: false,
            first_mb_in_slice: 0,
            slice_type: SliceType::P,
            all_slices_same: false,
            pps_id: 0,
            frame_num: 0,
            idr_pic_id: 0,
            pic_order_cnt_lsb: 0,
            delta_pic_order_cnt_bottom: 0,
            delta_pic_order_cnt: [0; 2],
            redundant_pic_cnt: 0,
            marking: None,
            direct_spatial_mv_pred: false,
            num_ref_idx_l0: 0,
            num_ref_idx_l1: 0,
            list_modification: false,
            list_mod_l0: Vec::new(),
            weights: None,
            cabac_init_idc: 0,
            cabac_padding_nonconforming: false,
            slice_qp_delta: 0,
            sp_for_switch_flag: false,
            slice_qs_delta: 0,
            disable_deblocking_filter_idc: 0,
            slice_alpha_c0_offset_div2: 0,
            slice_beta_offset_div2: 0,
            header_bits: 0,
        }
    }
}

#[cfg(test)]
mod picture_order_count_guards {
    use super::*;

    fn type_two_sps() -> Sps {
        Sps {
            pic_order_cnt_type: 2,
            log2_max_frame_num: 16,
            log2_max_pic_order_cnt_lsb: 16,
            ..Sps::default()
        }
    }

    fn header(frame_num: u32, nal_ref_idc: u8) -> SliceHeader {
        SliceHeader { frame_num, nal_ref_idc, ..SliceHeader::default() }
    }

    /// Type 2 derives the count as twice a frame count, and the doubling is
    /// checked: a frame count of 2^30 doubles to 2^31, which is not an i32.
    #[test]
    fn twice_a_frame_count_that_is_not_an_i32_is_refused() {
        let sps = type_two_sps();
        let mut state = PocState::new();
        assert!(
            state.picture_order_count(&header(1 << 30, 1), &sps).is_err(),
            "2 * 2^30 does not fit an i32"
        );

        let mut state = PocState::new();
        let (top, bottom) = state
            .picture_order_count(&header(1 << 29, 1), &sps)
            .expect("2 * 2^29 is an i32");
        assert_eq!((top, bottom), (1 << 30, 1 << 30), "the count is twice the frame count");
    }

    /// The frame count is added to an offset that accumulates one frame-number
    /// range per wrap, and the sum is checked.
    #[test]
    fn a_frame_count_added_to_its_offset_is_refused_past_an_i32() {
        let sps = type_two_sps();
        let mut state = PocState::new();
        state.picture_order_count(&header(100, 1), &sps).expect("the first frame");
        state
            .picture_order_count(&header(50, 1), &sps)
            .expect("a frame number below the last wraps the offset");

        assert!(
            state.picture_order_count(&header(i32::MAX as u32, 1), &sps).is_err(),
            "2^16 + (2^31 - 1) does not fit an i32"
        );

        let mut state = PocState::new();
        state.picture_order_count(&header(100, 1), &sps).expect("the first frame");
        state.picture_order_count(&header(50, 1), &sps).expect("the wrap");
        // The count is doubled after the sum, so the control keeps the sum at
        // half the top: one range below that is the largest frame number whose
        // count is still an i32.
        let (top, _) = state
            .picture_order_count(&header((i32::MAX / 2 - (1 << 16)) as u32, 1), &sps)
            .expect("a frame number whose doubled count is still an i32");
        assert_eq!(top, i32::MAX - 1, "twice the sum, one below the largest i32");
    }
}
