use crate::media::util::{err, MediaError, Result};
use crate::media::video::h264::nal::Rbsp;
use crate::media::video::h264::transform;

#[derive(Debug, Clone)]
pub struct Sps {
    pub profile_idc: u8,
    pub constraint_flags: u8,
    pub level_idc: u8,
    pub id: u32,
    pub log2_max_frame_num: u32,
    pub pic_order_cnt_type: u32,
    pub log2_max_pic_order_cnt_lsb: u32,
    pub delta_pic_order_always_zero: bool,
    pub offset_for_non_ref_pic: i32,
    pub offset_for_top_to_bottom_field: i32,
    pub offsets_for_ref_frame: Vec<i32>,
    pub max_num_ref_frames: u32,
    pub gaps_in_frame_num_allowed: bool,
    pub pic_width_in_mbs: usize,
    pub pic_height_in_map_units: usize,
    pub direct_8x8_inference: bool,
    pub crop: (usize, usize, usize, usize),
    
    pub matrix_coefficients: Option<u8>,
    
    pub full_range: bool,
    /// Whether the stream says its range at all. The range flag and the colour
    /// description are separate fields: a stream can give one and not the other,
    /// and a note about an assumption has to know which of them was missing.
    pub has_video_signal_type: bool,
    pub has_vui_colour: bool,
    /// The lists this sequence states, when it states any. A picture parameter
    /// set that leaves a list out inherits the one here (7.4.1.2.1.1).
    pub scaling: Option<transform::Scaling>,
}

impl Sps {
    pub fn width(&self) -> usize {
        
        self.pic_width_in_mbs * 16 - 2 * (self.crop.0 + self.crop.1)
    }

    pub fn height(&self) -> usize {
        self.pic_height_in_map_units * 16 - 2 * (self.crop.2 + self.crop.3)
    }

    pub fn profile_name(&self) -> &'static str { profile_name(self.profile_idc) }
}

pub fn profile_name(profile_idc: u8) -> &'static str {
    match profile_idc {
        66 => "baseline",
        77 => "main",
        88 => "extended",
        100 => "high",
        110 => "high 10",
        122 => "high 4:2:2",
        244 => "high 4:4:4 predictive",
        44 => "cavlc 4:4:4",
        83 => "scalable baseline",
        86 => "scalable high",
        118 => "multiview high",
        128 => "sterescopic high",
        _ => "unnamed profile",
    }
}

/// A bit count from a `log2_*_minus4` field, whose spec range is 4..=16 once
/// four is added (H.264 7.4.2.1.1). The field is compared before the addition
/// because `ue()` returns up to u32::MAX - 1, and a sum that wrapped is a number
/// inside 4..=16 that this decoder would then use as a bit count.
/// no-claim: the guard on a `log2_*_minus4` value already read, and 4..=16 is the
/// range H.264 7.4.2.1.1 states for it; a claim would restate that clause.
fn log2_from_minus4(minus4: u32, field: &str) -> Result<u32> {
    if minus4 > 12 {
        return err(format!(
            "h264: {field} {} is outside the 4..=16 the spec allows",
            minus4.saturating_add(4)
        ));
    }
    Ok(minus4 + 4)
}

pub fn parse(rbsp: &[u8]) -> Result<Sps> {
    let mut r = Rbsp::new(rbsp);
    // `u(8)` reads eight bits, so the value fits a byte; the conversion is
    // checked rather than asserted because the reader's contract could change.
    let profile_idc = u8::try_from(r.u(8)?)
        .map_err(|_| MediaError("h264: profile_idc wider than a byte".into()))?;
    let constraint_flags = u8::try_from(r.u(8)?)
        .map_err(|_| MediaError("h264: constraint_flags wider than a byte".into()))?;
    let level_idc = u8::try_from(r.u(8)?)
        .map_err(|_| MediaError("h264: level_idc wider than a byte".into()))?;
    let id = r.ue()?;
    
    let extended = matches!(profile_idc, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135);
    let mut scaling: Option<transform::Scaling> = None;
    if extended {
        let chroma_format_idc = r.ue()?;
        if chroma_format_idc != 1 {
            return err(format!(
                "h264: chroma_format_idc {chroma_format_idc} is not decoded here; this build does 4:2:0 only"
            ));
        }
        let luma_depth = r.ue()?;
        let chroma_depth = r.ue()?;
        if luma_depth != 0 || chroma_depth != 0 {
            return err(format!(
                "h264: {}-bit luma and {}-bit chroma are not decoded here; this build does 8-bit only",
                luma_depth + 8,
                chroma_depth + 8
            ));
        }
        let _qpprime_y_zero_transform_bypass = r.flag()?;
        // A 4:2:0 sequence states eight lists: the six 4x4 ones and the two
        // 8x8 luma ones. 4:4:4 would make it twelve, and this build refuses
        // that chroma format above, so the count is fixed here rather than
        // read from a field the parser has already rejected.
        if r.flag()? {
            let mut lists = transform::Scaling::FLAT;
            for i in 0..8 {
                if r.flag()? {
                    if i < 6 {
                        transform::parse_scaling_list(&mut r, 16, &mut lists.list4[i])?;
                    } else {
                        transform::parse_scaling_list(&mut r, 64, &mut lists.list8[i - 6])?;
                    }
                }
            }
            scaling = Some(lists);
        }
    }
    
    if !matches!(profile_idc, 66 | 77 | 88 | 100) {
        return err(format!(
            "h264: profile_idc {profile_idc} ({}) is not decoded here; this build does baseline (66), extended (88), main (77) and high (100)",
            profile_name(profile_idc)
        ));
    }
    // The spec's range is 4..=16 (log2_max_frame_num_minus4 is 0..=12). Nothing
    // below this line may assume it, so it is refused here: `frame_num` is read
    // with this many bits and a wider value would be truncated on its way to
    // i32, and `1u32 << log2_max_frame_num` overflows at 32. The field is what is
    // compared, not the sum: `ue()` reaches u32::MAX - 1 and `v + 4` overflows
    // before a comparison on the sum can see it.
    let log2_max_frame_num = log2_from_minus4(r.ue()?, "log2_max_frame_num")?;
    let pic_order_cnt_type = r.ue()?;
    let mut log2_max_pic_order_cnt_lsb = 0;
    let mut delta_pic_order_always_zero = false;
    let mut offset_for_non_ref_pic = 0;
    let mut offset_for_top_to_bottom_field = 0;
    let mut offsets_for_ref_frame = Vec::new();
    match pic_order_cnt_type {
        0 => {
            log2_max_pic_order_cnt_lsb = log2_from_minus4(r.ue()?, "log2_max_pic_order_cnt_lsb")?;
        }
        1 => {
            delta_pic_order_always_zero = r.flag()?;
            offset_for_non_ref_pic = r.se()?;
            offset_for_top_to_bottom_field = r.se()?;
            let n = r.ue()?;
            if n > 255 { return err(format!("h264: num_ref_frames_in_pic_order_cnt_cycle {n} is out of range")); }
            for _ in 0..n { offsets_for_ref_frame.push(r.se()?); }
        }
        2 => {}
        other => return err(format!("h264: pic_order_cnt_type {other} is not defined by the standard")),
    }
    let max_num_ref_frames = r.ue()?;
    let gaps_in_frame_num_allowed = r.flag()?;
    let pic_width_in_mbs = r.ue()? as usize + 1;
    let pic_height_in_map_units = r.ue()? as usize + 1;
    let frame_mbs_only = r.flag()?;
    if !frame_mbs_only {
        return err("h264: frame_mbs_only_flag is 0, so the stream is interlaced, and this build decodes progressive frames only");
    }
    let direct_8x8_inference = r.flag()?;
    let crop = if r.flag()? {
        (r.ue()? as usize, r.ue()? as usize, r.ue()? as usize, r.ue()? as usize)
    } else {
        (0, 0, 0, 0)
    };
    
    let (crop_w, crop_h) = (2 * (crop.0 + crop.1), 2 * (crop.2 + crop.3));
    if crop_w >= pic_width_in_mbs * 16 || crop_h >= pic_height_in_map_units * 16 {
        return err(format!(
            "h264: the crop removes {crop_w}x{crop_h} from a {0}x{1} macroblock grid, so the frame has no size",
            pic_width_in_mbs * 16,
            pic_height_in_map_units * 16
        ));
    }
    let mut matrix_coefficients = None;
    let mut full_range = false;
    let mut has_video_signal_type = false;
    let mut has_vui_colour = false;
    if r.flag()? {
        
        if r.flag()? {
            let aspect_ratio_idc = u8::try_from(r.u(8)?).map_err(|_| {
                MediaError("h264: aspect_ratio_idc wider than a byte".into())
            })?;
            if aspect_ratio_idc == 255 {
                let _sar_width = r.u(16)?;
                let _sar_height = r.u(16)?;
            }
        }
        if r.flag()? { let _overscan_appropriate = r.flag()?; }
        if r.flag()? {
            let _video_format = r.u(3)?;
            has_video_signal_type = true;
            full_range = r.flag()?;
            if r.flag()? {
                let _colour_primaries = r.u(8)?;
                let _transfer_characteristics = r.u(8)?;
                matrix_coefficients = Some(u8::try_from(r.u(8)?).map_err(|_| {
                    MediaError("h264: matrix_coefficients wider than a byte".into())
                })?);
                has_vui_colour = true;
            }
        }
    }
    Ok(Sps {
        profile_idc, constraint_flags, level_idc, id, log2_max_frame_num, pic_order_cnt_type,
        log2_max_pic_order_cnt_lsb, delta_pic_order_always_zero, offset_for_non_ref_pic,
        offset_for_top_to_bottom_field, offsets_for_ref_frame, max_num_ref_frames,
        gaps_in_frame_num_allowed, pic_width_in_mbs, pic_height_in_map_units,
        direct_8x8_inference, crop, matrix_coefficients, full_range, has_video_signal_type,
        has_vui_colour, scaling,
    })
}

/// The test build's zero value: an SPS with every field at its smallest. It is
/// `#[cfg(test)]` and not a derived `Default` on purpose - a zero SPS is not a
/// valid SPS, and a production caller that reached for one would be reaching
/// for a trap.
#[cfg(test)]
impl Default for Sps {
    /// no-claim: it writes zero into every field and reads nothing, and it exists only
    /// in the test build; what it holds is the shape of the struct, not a fact about the
    /// format, so there is nothing here a stream could refute.
    fn default() -> Self {
        Sps {
            profile_idc: 0,
            constraint_flags: 0,
            level_idc: 0,
            id: 0,
            log2_max_frame_num: 0,
            pic_order_cnt_type: 0,
            log2_max_pic_order_cnt_lsb: 0,
            delta_pic_order_always_zero: false,
            offset_for_non_ref_pic: 0,
            offset_for_top_to_bottom_field: 0,
            offsets_for_ref_frame: Vec::new(),
            max_num_ref_frames: 0,
            gaps_in_frame_num_allowed: false,
            pic_width_in_mbs: 0,
            pic_height_in_map_units: 0,
            direct_8x8_inference: false,
            crop: (0, 0, 0, 0),
            matrix_coefficients: None,
            full_range: false,
            has_video_signal_type: false,
            has_vui_colour: false,
            scaling: None,
        }
    }
}
