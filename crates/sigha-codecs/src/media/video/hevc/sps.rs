use super::nal::{kind, Bits};
use crate::media::util::{err, Result};

#[derive(Clone, Copy, Debug, Default)]
pub struct ProfileTierLevel {
    pub profile_space: u8,
    pub tier_flag: bool,
    pub profile_idc: u8,
    pub level_idc: u8,
}

impl ProfileTierLevel {
    pub fn parse(b: &mut Bits, profile_present: bool, max_sub_layers_minus1: u8) -> Result<Self> {
        let mut out = ProfileTierLevel::default();
        if profile_present {
            out.profile_space = b.u(2)? as u8;
            out.tier_flag = b.flag()?;
            out.profile_idc = b.u(5)? as u8;
            
            b.u(32)?;
            b.u(4)?;
            b.u64(43)?;
            b.u(1)?;
            out.level_idc = b.u(8)? as u8;
        }
        let mut sub_profile = [false; 8];
        let mut sub_level = [false; 8];
        for i in 0..max_sub_layers_minus1 as usize {
            sub_profile[i] = b.flag()?;
            sub_level[i] = b.flag()?;
        }
        if max_sub_layers_minus1 > 0 {
            for _ in max_sub_layers_minus1..8 {
                b.u(2)?;
            }
        }
        for i in 0..max_sub_layers_minus1 as usize {
            if sub_profile[i] {
                
                b.u64(88)?;
            }
            if sub_level[i] {
                b.u(8)?;
            }
        }
        Ok(out)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShortTermRps {
    pub num_negative: usize,
    pub num_positive: usize,
    
    pub delta_s0: Vec<u32>,
    pub used_s0: Vec<bool>,
    
    pub delta_s1: Vec<u32>,
    pub used_s1: Vec<bool>,
}

impl ShortTermRps {
    
    pub fn num_delta_pocs(&self) -> usize {
        self.num_negative + self.num_positive
    }
}

pub fn parse_st_ref_pic_set(
    b: &mut Bits,
    idx: usize,
    sets: &[ShortTermRps],
    num_sets: usize,
) -> Result<ShortTermRps> {
    let mut inter_pred = false;
    if idx != 0 {
        inter_pred = b.flag()?;
    }
    if inter_pred {
        let ref_idx = if idx == num_sets {
            let delta_idx_minus1 = b.ue()? as usize;
            if delta_idx_minus1 + 1 > idx {
                return err("hevc: st_ref_pic_set delta_idx_minus1 points before the first set");
            }
            idx - (delta_idx_minus1 + 1)
        } else {
            idx - 1
        };
        let reference = sets
            .get(ref_idx)
            .ok_or_else(|| crate::media::util::MediaError("hevc: st_ref_pic_set references a set that is not parsed".into()))?
            .clone();
        let delta_rps_sign = b.flag()?;
        let abs_delta_rps_minus1 = b.ue()? as i64;
        let delta_rps = if delta_rps_sign {
            -(abs_delta_rps_minus1 + 1)
        } else {
            abs_delta_rps_minus1 + 1
        };
        
        let mut ref_deltas: Vec<i64> = Vec::new();
        for i in (0..reference.num_negative).rev() {
            ref_deltas.push(-(reference.delta_s0[i] as i64));
        }
        debug_assert!(reference.num_positive <= reference.delta_s1.len());
        for &d in reference.delta_s1.iter().take(reference.num_positive) {
            ref_deltas.push(d as i64);
        }
        let num_delta = ref_deltas.len();
        let mut used = vec![false; num_delta + 1];
        let mut use_delta = vec![true; num_delta + 1];
        for j in 0..=num_delta {
            used[j] = b.flag()?;
            if !used[j] {
                use_delta[j] = b.flag()?;
            }
        }
        
        let mut out = ShortTermRps::default();
        let mut neg: Vec<(u32, bool)> = Vec::new();
        let mut pos: Vec<(u32, bool)> = Vec::new();
        for j in 0..=num_delta {
            let d = if j < num_delta { ref_deltas[j] } else { 0 } + delta_rps;
            if d < 0 && (j < num_delta) {
                neg.push(((-d) as u32, used[j]));
            } else if d > 0 {
                pos.push((d as u32, used[j]));
            }
        }
        
        neg.sort_by(|a, b| b.0.cmp(&a.0));
        pos.sort_by_key(|a| a.0);
        for (d, u) in neg {
            out.delta_s0.push(d);
            out.used_s0.push(u);
        }
        for (d, u) in pos {
            out.delta_s1.push(d);
            out.used_s1.push(u);
        }
        out.num_negative = out.delta_s0.len();
        out.num_positive = out.delta_s1.len();
        Ok(out)
    } else {
        let num_negative = b.ue()? as usize;
        let num_positive = b.ue()? as usize;
        if num_negative + num_positive > 16 {
            return err("hevc: st_ref_pic_set carries more than 16 pictures");
        }
        let mut out = ShortTermRps { num_negative, num_positive, ..Default::default() };
        for _ in 0..num_negative {
            out.delta_s0.push(b.ue()? + 1);
            out.used_s0.push(b.flag()?);
        }
        for _ in 0..num_positive {
            out.delta_s1.push(b.ue()? + 1);
            out.used_s1.push(b.flag()?);
        }
        Ok(out)
    }
}

pub fn parse_scaling_list_data(b: &mut Bits) -> Result<()> {
    for size_id in 0..4u32 {
        let matrix_count = if size_id == 3 { 2 } else { 6 };
        for _ in 0..matrix_count {
            let pred_mode = b.flag()?;
            if !pred_mode {
                b.ue()?;
            } else {
                let coef_num = std::cmp::min(64, 1u32 << (4 + (size_id << 1)));
                if size_id > 1 {
                    b.se()?;
                }
                for _ in 0..coef_num {
                    b.se()?;
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vui {
    pub video_full_range: bool,
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coeffs: u8,
    pub aspect_ratio_idc: u8,
}

pub fn parse_vui(b: &mut Bits) -> Result<Vui> {
    let mut v = Vui::default();
    if b.flag()? {
        let aspect_ratio_idc = b.u(8)? as u8;
        v.aspect_ratio_idc = aspect_ratio_idc;
        if aspect_ratio_idc == 255 {
            b.u(16)?;
            b.u(16)?;
        }
    }
    if b.flag()? {
        b.u(1)?;
    }
    if b.flag()? {
        b.u(3)?;
        b.u(1)?;
        if b.flag()? {
            b.u(24)?;
        }
    }
    if b.flag()? {
        b.ue()?;
        b.ue()?;
    }
    if b.flag()? {
        b.u(32)?;
        b.u(32)?;
        b.ue()?;
    }
    if b.flag()? {
        b.ue()?;
    }
    if b.flag()? {
        b.ue()?;
    }
    if b.flag()? {
        b.u(3)?;
        v.video_full_range = b.flag()?;
        if b.flag()? {
            v.colour_primaries = b.u(8)? as u8;
            v.transfer_characteristics = b.u(8)? as u8;
            v.matrix_coeffs = b.u(8)? as u8;
        }
    }
    if b.flag()? {
        b.ue()?;
        b.ue()?;
    }
    if b.flag()? {
        
        b.u(2)?;
        b.ue()?;
        b.ue()?;
        b.ue()?;
        b.ue()?;
    }
    if b.flag()? {
        let num = b.ue()?;
        if num > 1024 {
            return err("hevc: VUI carries more than 1024 HRD entries");
        }
        for _ in 0..num {
            b.ue()?;
            b.ue()?;
        }
    }
    Ok(v)
}

/// The widest `log2_min_tb_size`: the `3` in
/// `log2_min_luma_transform_block_size_minus2` plus the 2 it adds.
pub const HEVC_MAX_LOG2_MIN_TB: u32 = 5;

/// The widest `log2_max_tb_size` the two checks above it allow: the widest
/// smallest transform block (5) plus the largest
/// `log2_diff_max_min_transform_block_size` (3). Named so a proof can name the
/// number the reader's two refusals add up to.
pub const HEVC_MAX_LOG2_TB: u32 = 8;

/// The widest `log2_min_pcm_cb_size`: the `2` in
/// `log2_min_pcm_luma_coding_block_size_minus3` plus the 3 it adds.
pub const HEVC_MAX_LOG2_MIN_PCM_CB: u32 = 5;

/// The widest `log2_max_pcm_cb_size`: the widest smallest PCM block (5) plus the
/// largest `log2_diff_max_min_pcm_coding_block_size` (3).
pub const HEVC_MAX_PCM_CB: u32 = 8;

/// The widest bit depth the spec states for either plane, which is what
/// `1 << (bit_depth - 5)` shifts by.
pub const HEVC_MAX_BIT_DEPTH: u32 = 16;

/// The widest `log2_min_cb_size`, which is what `1usize << log2_size` in
/// `residual.rs` shifts by at the smallest block.
pub const HEVC_MAX_LOG2_MIN_CB: u32 = 6;

/// A field added to a constant, checked before the addition.
///
/// Every caller is a `ue()` plus a small number, and the sum is what the range
/// check used to compare: `ue()` reaches u32::MAX - 1, so the addition overflows
/// first - a panic in a debug build, and in a release build a wrapped value that
/// lands inside the range the sum is then checked against, which is a bit count
/// or a block size this decoder would go on to use.
/// no-claim: it adds two numbers and refuses a sum past a bound the caller names. It
/// reads nothing, and the bound is the caller's, so it has no fact of its own to prove.
fn plus_checked(v: u32, add: u32, max: u32, field: &str) -> Result<u32> {
    if v > max {
        return err(format!(
            "hevc: {field} is {v}, so the value it makes is {}, past the {} the spec allows",
            v.saturating_add(add),
            max.saturating_add(add)
        ));
    }
    Ok(v + add)
}

#[derive(Clone, Debug, Default)]
pub struct Sps {
    pub id: u32,
    pub chroma_format_idc: u32,
    pub separate_colour_plane: bool,
    pub width: u32,
    pub height: u32,
    pub conf_win_left: u32,
    pub conf_win_right: u32,
    pub conf_win_top: u32,
    pub conf_win_bottom: u32,
    pub bit_depth_luma: u32,
    pub bit_depth_chroma: u32,
    pub log2_max_poc_lsb: u32,
    pub max_dec_pic_buffering: u32,
    pub max_num_reorder_pics: u32,
    pub log2_min_cb_size: u32,
    pub log2_ctb_size: u32,
    pub log2_min_tb_size: u32,
    pub log2_max_tb_size: u32,
    pub max_transform_hierarchy_depth_inter: u32,
    pub max_transform_hierarchy_depth_intra: u32,
    pub amp_enabled: bool,
    pub sao_enabled: bool,
    pub pcm_enabled: bool,
    pub pcm_sample_bit_depth_luma: u32,
    pub pcm_sample_bit_depth_chroma: u32,
    pub log2_min_pcm_cb_size: u32,
    pub log2_max_pcm_cb_size: u32,
    pub pcm_loop_filter_disabled: bool,
    pub num_short_term_ref_pic_sets: usize,
    pub short_term_rps: Vec<ShortTermRps>,
    pub long_term_ref_pics_present: bool,
    pub num_long_term_ref_pics: usize,
    pub temporal_mvp_enabled: bool,
    pub strong_intra_smoothing: bool,
    pub vui: Option<Vui>,
    pub ptl: ProfileTierLevel,
    pub max_sub_layers_minus1: u8,
    pub scaling_list_enabled: bool,
}

impl Sps {
    
    pub fn ctb_size(&self) -> u32 {
        1 << self.log2_ctb_size
    }

    pub fn display_width(&self) -> u32 {
        let sub = self.chroma_sub_width();
        self.width - sub * (self.conf_win_left + self.conf_win_right)
    }

    pub fn display_height(&self) -> u32 {
        let sub = self.chroma_sub_height();
        self.height - sub * (self.conf_win_top + self.conf_win_bottom)
    }

    fn chroma_sub_width(&self) -> u32 {
        if self.chroma_format_idc == 1 || self.chroma_format_idc == 2 {
            2
        } else {
            1
        }
    }

    fn chroma_sub_height(&self) -> u32 {
        if self.chroma_format_idc == 1 {
            2
        } else {
            1
        }
    }

    pub fn parse(rbsp: &[u8]) -> Result<Sps> {
        let mut b = Bits::new(rbsp);
        let mut s = Sps::default();
        b.u(4)?; 
        s.max_sub_layers_minus1 = b.u(3)? as u8;
        if s.max_sub_layers_minus1 > 6 {
            return err("hevc: sps_max_sub_layers_minus1 is greater than six");
        }
        b.u(1)?; 
        s.ptl = ProfileTierLevel::parse(&mut b, true, s.max_sub_layers_minus1)?;
        s.id = b.ue()?;
        s.chroma_format_idc = b.ue()?;
        if s.chroma_format_idc == 3 {
            s.separate_colour_plane = b.flag()?;
        }
        s.width = b.ue()?;
        s.height = b.ue()?;
        if s.width == 0 || s.height == 0 {
            return err("hevc: SPS gives a zero picture size");
        }
        if b.flag()? {
            s.conf_win_left = b.ue()?;
            s.conf_win_right = b.ue()?;
            s.conf_win_top = b.ue()?;
            s.conf_win_bottom = b.ue()?;
        }
        // 8..=16 per the spec. The bound is enforced here rather than left to
        // `check_supported`, because the addition itself overflows u32 long
        // before anything checks the value, and `1 << (bit_depth - 5)` uses it.
        // The field is what is compared, not the sum: `ue()` reaches u32::MAX - 1,
        // and a sum checked after it was made has already wrapped.
        s.bit_depth_luma = plus_checked(b.ue()?, 8, HEVC_MAX_BIT_DEPTH - 8, "bit_depth_luma_minus8")?;
        s.bit_depth_chroma = plus_checked(b.ue()?, 8, HEVC_MAX_BIT_DEPTH - 8, "bit_depth_chroma_minus8")?;
        s.log2_max_poc_lsb = plus_checked(b.ue()?, 4, 12, "log2_max_poc_lsb_minus4")?;
        // 4..=16, the same range the H.264 set states, and for the same reason:
        // this value is a bit count at `slice.rs` and a shift width here, and
        // nothing downstream may assume it.
        let ordering_info_present = b.flag()?;
        let first = if ordering_info_present { 0 } else { s.max_sub_layers_minus1 as usize };
        for _ in first..=s.max_sub_layers_minus1 as usize {
            let buffering = b.ue()?;
            let reorder = b.ue()?;
            b.ue()?; 
            if s.max_dec_pic_buffering == 0 {
                s.max_dec_pic_buffering = buffering + 1;
                s.max_num_reorder_pics = reorder;
            }
        }
        // The spec's ranges are 3..=6 for the minimum and a CTB of at most 6.
        // Without them the two additions below overflow u32 on a stream that
        // says so, which is a panic in debug and a wrong size afterwards.
        s.log2_min_cb_size = plus_checked(b.ue()?, 3, HEVC_MAX_LOG2_MIN_CB - 3, "log2_min_luma_coding_block_size_minus3")?;
        let diff = b.ue()?;
        if diff > 3 {
            return err(format!("hevc: log2_diff_max_min_luma_coding_block_size {diff} is past 3"));
        }
        s.log2_ctb_size = s.log2_min_cb_size + diff;
        // 2..=5 for the minimum and at most 6 for the maximum, which is the
        // CTB size. Both are used as shift widths (`1usize << log2_size` in
        // residual.rs), so an unbounded value is a shift overflow, not just a
        // wrong size.
        s.log2_min_tb_size = plus_checked(b.ue()?, 2, HEVC_MAX_LOG2_MIN_TB - 2, "log2_min_luma_transform_block_size_minus2")?;
        let tb_diff = b.ue()?;
        if tb_diff > 3 {
            return err(format!("hevc: log2_diff_max_min_transform_block_size {tb_diff} is past 3"));
        }
        s.log2_max_tb_size = s.log2_min_tb_size + tb_diff;
        s.max_transform_hierarchy_depth_inter = b.ue()?;
        s.max_transform_hierarchy_depth_intra = b.ue()?;
        s.scaling_list_enabled = b.flag()?;
        if s.scaling_list_enabled
            && b.flag()? {
                parse_scaling_list_data(&mut b)?;
            }
        s.amp_enabled = b.flag()?;
        s.sao_enabled = b.flag()?;
        s.pcm_enabled = b.flag()?;
        if s.pcm_enabled {
            s.pcm_sample_bit_depth_luma = b.u(4)? + 1;
            s.pcm_sample_bit_depth_chroma = b.u(4)? + 1;
            s.log2_min_pcm_cb_size = plus_checked(b.ue()?, 3, HEVC_MAX_LOG2_MIN_PCM_CB - 3, "log2_min_pcm_luma_coding_block_size_minus3")?;
            if s.log2_min_pcm_cb_size > s.log2_ctb_size {
                return err(format!(
                    "hevc: log2_min_pcm_cb_size {} is larger than the CTB",
                    s.log2_min_pcm_cb_size
                ));
            }
            let pcm_diff = b.ue()?;
            if pcm_diff > 3 {
                return err(format!("hevc: log2_diff_max_min_pcm_coding_block_size {pcm_diff} is past 3"));
            }
            s.log2_max_pcm_cb_size = s.log2_min_pcm_cb_size + pcm_diff;
            s.pcm_loop_filter_disabled = b.flag()?;
        }
        s.num_short_term_ref_pic_sets = b.ue()? as usize;
        if s.num_short_term_ref_pic_sets > 64 {
            return err("hevc: SPS carries more than 64 short-term reference picture sets");
        }
        for i in 0..s.num_short_term_ref_pic_sets {
            let set = parse_st_ref_pic_set(&mut b, i, &s.short_term_rps, s.num_short_term_ref_pic_sets)?;
            s.short_term_rps.push(set);
        }
        s.long_term_ref_pics_present = b.flag()?;
        if s.long_term_ref_pics_present {
            s.num_long_term_ref_pics = b.ue()? as usize;
            for _ in 0..s.num_long_term_ref_pics {
                b.u(s.log2_max_poc_lsb)?;
                b.u(1)?;
            }
        }
        s.temporal_mvp_enabled = b.flag()?;
        s.strong_intra_smoothing = b.flag()?;
        if b.flag()? {
            s.vui = Some(parse_vui(&mut b)?);
        }
        
        Ok(s)
    }

    pub fn check_supported(&self) -> Result<()> {
        if self.chroma_format_idc != 1 {
            return err(format!(
                "hevc: chroma_format_idc {} is not supported (8-bit 4:2:0 only)",
                self.chroma_format_idc
            ));
        }
        if self.separate_colour_plane {
            return err("hevc: separate_colour_plane_flag is not supported");
        }
        if self.bit_depth_luma != 8 || self.bit_depth_chroma != 8 {
            return err(format!(
                "hevc: {}-bit luma / {}-bit chroma is not supported (8-bit only)",
                self.bit_depth_luma, self.bit_depth_chroma
            ));
        }
        if self.log2_ctb_size < 4 || self.log2_ctb_size > 6 {
            return err(format!("hevc: log2_ctb_size {} is outside 4..=6", self.log2_ctb_size));
        }
        if self.scaling_list_enabled {
            return err("hevc: scaling lists are not supported yet");
        }
        Ok(())
    }
}

pub fn first_sps(data: &[u8]) -> Result<Sps> {
    for nal in super::nal::split_annex_b(data) {
        if nal.kind == kind::SPS {
            return Sps::parse(&nal.rbsp());
        }
    }
    err("hevc: no sequence parameter set in the stream")
}
