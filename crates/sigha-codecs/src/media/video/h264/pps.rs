use super::nal::Rbsp;
use super::sps::Sps;
use super::transform;
use crate::media::util::{err, Result};

#[derive(Debug, Clone)]
pub struct Pps {
    pub id: u32,
    pub sps_id: u32,
    pub cabac: bool,
    pub bottom_field_pic_order_in_frame_present: bool,
    pub num_ref_idx_l0_default: u32,
    pub num_ref_idx_l1_default: u32,
    pub weighted_pred: bool,
    pub weighted_bipred_idc: u32,
    pub pic_init_qp: i32,
    pub pic_init_qs: i32,
    pub chroma_qp_index_offset: i32,
    pub deblocking_filter_control_present: bool,
    pub constrained_intra_pred: bool,
    pub redundant_pic_cnt_present: bool,
    pub transform_8x8_mode: bool,
    pub second_chroma_qp_index_offset: i32,
    /// The 4x4 lists this picture parameter set states itself, in the order the
    /// syntax numbers them: 0 Intra Y, 1 Inter Y, 2 Intra Cb, 3 Intra Cr,
    /// 4 Inter Cb, 5 Inter Cr. `scaling4_present` says which of them the
    /// bitstream actually carried; a list it leaves out is the sequence's list
    /// of the same index or the default, and `inherit_from` settles that,
    /// because this record is parsed before the sequence record it names.
    pub scaling4: [[i32; 16]; 6],
    pub scaling4_present: [bool; 6],
    /// The 8x8 luma lists, carried because the bitstream states them and
    /// because a record that skipped them would read every field after them
    /// from the wrong bit. Nothing applies them yet: a macroblock that codes an
    /// 8x8 transform is refused where it is read.
    pub scaling8: [[i32; 64]; 2],
    pub scaling8_present: [bool; 2],
}

impl Pps {
    /// Resolve the lists this record did not state against the sequence it
    /// names (7.4.1.2.1.1): a list that is absent here is the sequence's list
    /// of the same index when the sequence states any, and the flat default
    /// when it does not.
    pub fn inherit_from(&mut self, sps: &Sps) {
        for i in 0..6 {
            if !self.scaling4_present[i] {
                self.scaling4[i] = match sps.scaling {
                    Some(s) => s.list4[i],
                    None => [16; 16],
                };
            }
        }
        for i in 0..2 {
            if !self.scaling8_present[i] {
                self.scaling8[i] = match sps.scaling {
                    Some(s) => s.list8[i],
                    None => [16; 64],
                };
            }
        }
    }
}

pub fn parse(rbsp: &[u8]) -> Result<Pps> {
    let mut r = Rbsp::new(rbsp);
    let id = r.ue()?;
    let sps_id = r.ue()?;
    let cabac = r.flag()?;
    let bottom_field_pic_order_in_frame_present = r.flag()?;
    let groups = r.ue()?;
    if groups > 0 {
        return err(format!(
            "h264: num_slice_groups_minus1 is {groups}, so the picture is split into slice groups (FMO), which this build does not decode"
        ));
    }
    // 7.4.2.2 puts num_ref_idx_l0_default_active_minus1 in 0..=31, and the count
    // it makes is what sizes the reference list and the weight table in
    // `slice.rs`. The field is checked before the one is added, so the Vec there
    // is sized by a number that was refused above 32.
    let num_ref_idx_l0_default = ref_idx_count(r.ue()?, "num_ref_idx_l0_default_active_minus1")?;
    let num_ref_idx_l1_default = ref_idx_count(r.ue()?, "num_ref_idx_l1_default_active_minus1")?;
    let weighted_pred = r.flag()?;
    let weighted_bipred_idc = r.u(2)?;
    // 7.4.2.2 puts pic_init_qp_minus26 and pic_init_qs_minus26 in -26..=25. The
    // addition below is what makes the QP, so the range is checked on the field
    // and not on the sum: `se()` reaches i32::MAX - 1, and `26 + v` overflows
    // before a check on the sum can see it - a panic in a debug build, and in a
    // release build a wrapped value that is a QP inside 0..=51 and reads as a
    // picture that was coded with it.
    let pic_init_qp = qp_from_minus26(r.se()?, "pic_init_qp_minus26")?;
    let pic_init_qs = qp_from_minus26(r.se()?, "pic_init_qs_minus26")?;
    let chroma_qp_index_offset = r.se()?;
    let deblocking_filter_control_present = r.flag()?;
    let constrained_intra_pred = r.flag()?;
    let redundant_pic_cnt_present = r.flag()?;
    let mut transform_8x8_mode = false;
    let mut second_chroma_qp_index_offset = chroma_qp_index_offset;
    let mut scaling4 = [[16i32; 16]; 6];
    let mut scaling4_present = [false; 6];
    let mut scaling8 = [[16i32; 64]; 2];
    let mut scaling8_present = [false; 2];
    if r.more_rbsp_data() {
        transform_8x8_mode = r.flag()?;
        if r.flag()? {
            // Twelve entries for a 4:2:0 picture: six 4x4 lists and six 8x8
            // ones. This build carries the two luma 8x8 lists and the six 4x4
            // lists, and reads the four chroma 8x8 lists only to stay in step
            // with the bitstream: 4:4:4 is refused before a picture is
            // decoded, and a 4:2:0 picture that coded an 8x8 transform is
            // refused where the macroblock is read.
            for i in 0..12 {
                if !r.flag()? {
                    continue;
                }
                if i < 6 {
                    transform::parse_scaling_list(&mut r, 16, &mut scaling4[i])?;
                    scaling4_present[i] = true;
                } else if i < 8 {
                    transform::parse_scaling_list(&mut r, 64, &mut scaling8[i - 6])?;
                    scaling8_present[i - 6] = true;
                } else {
                    let mut chroma8 = [16i32; 64];
                    transform::parse_scaling_list(&mut r, 64, &mut chroma8)?;
                }
            }
        }
        second_chroma_qp_index_offset = r.se()?;
    }
    Ok(Pps {
        id, sps_id, cabac, bottom_field_pic_order_in_frame_present, num_ref_idx_l0_default,
        num_ref_idx_l1_default, weighted_pred, weighted_bipred_idc, pic_init_qp, pic_init_qs,
        chroma_qp_index_offset, deblocking_filter_control_present, constrained_intra_pred,
        redundant_pic_cnt_present, transform_8x8_mode, second_chroma_qp_index_offset,
        scaling4, scaling4_present, scaling8, scaling8_present,
    })
}

/// A reference count from a `*_minus1` field: H.264 7.4.2.2 and 7.4.3 put those
/// in 0..=31, so the count is 1..=32. The bound is here rather than at the Vec it
/// sizes, because `ue()` returns a number up to u32::MAX - 1 and a count that
/// large is a request for gigabytes before the loop that fills it reads a bit.
/// no-claim: it takes a number the caller already read and refuses it outside 0..=31,
/// the range H.264 7.4.2.2 and 7.4.3 give the field. A claim would have to be about
/// that clause, not about a fact this tree can prove.
pub fn ref_idx_count(minus1: u32, field: &str) -> Result<u32> {
    if minus1 > 31 {
        return err(format!(
            "h264: {field} is {minus1}, past the 31 the spec allows, so the reference list it sizes has no length this decoder can hold"
        ));
    }
    Ok(minus1 + 1)
}

/// A quantiser parameter from a `*_minus26` field: H.264 7.4.2.2 puts the field
/// in -26..=25, which makes the QP 0..=51. Checked before the 26 is added.
/// no-claim: a range check on a number already read - -26..=25 is the field's range
/// in H.264 7.4.2.2 - so what a claim would rest on is the spec's table, not code here.
fn qp_from_minus26(minus26: i32, field: &str) -> Result<i32> {
    if !(-26..=25).contains(&minus26) {
        return err(format!(
            "h264: {field} is {minus26}, outside the -26..=25 the spec allows"
        ));
    }
    Ok(26 + minus26)
}

/// The check a P picture makes on its parameter set before it reads a
/// macroblock. The P path does not read `transform_size_8x8_flag`, so a
/// parameter set that allows the 8x8 transform is refused there rather than
/// read as something else; the intra path does read the flag, in
/// `mb::parse_i`, and so does not call this.
pub fn check_supported(p: &Pps) -> Result<()> {
    if p.transform_8x8_mode {
        return err(
            "h264: transform_8x8_mode_flag is set, so a macroblock in this picture may code an 8x8 luma transform; this build reads that flag in intra slices only, and this picture is a P picture, whose macroblocks are read with the 4x4 transform assumed",
        );
    }
    Ok(())
}
