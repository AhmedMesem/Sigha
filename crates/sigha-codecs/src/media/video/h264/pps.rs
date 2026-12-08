use crate::media::util::{err, Result};
use crate::media::video::h264::nal::Rbsp;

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
    let num_ref_idx_l0_default = r.ue()? + 1;
    let num_ref_idx_l1_default = r.ue()? + 1;
    let weighted_pred = r.flag()?;
    let weighted_bipred_idc = r.u(2)?;
    let pic_init_qp = 26 + r.se()?;
    let pic_init_qs = 26 + r.se()?;
    let chroma_qp_index_offset = r.se()?;
    let deblocking_filter_control_present = r.flag()?;
    let constrained_intra_pred = r.flag()?;
    let redundant_pic_cnt_present = r.flag()?;
    let mut transform_8x8_mode = false;
    let mut second_chroma_qp_index_offset = chroma_qp_index_offset;
    if r.more_rbsp_data() {
        transform_8x8_mode = r.flag()?;
        let scaling = r.flag()?;
        if scaling {
            return err("h264: a picture scaling matrix is present, and this build does not apply scaling lists yet");
        }
        second_chroma_qp_index_offset = r.se()?;
    }
    Ok(Pps {
        id, sps_id, cabac, bottom_field_pic_order_in_frame_present, num_ref_idx_l0_default,
        num_ref_idx_l1_default, weighted_pred, weighted_bipred_idc, pic_init_qp, pic_init_qs,
        chroma_qp_index_offset, deblocking_filter_control_present, constrained_intra_pred,
        redundant_pic_cnt_present, transform_8x8_mode, second_chroma_qp_index_offset,
    })
}

pub fn check_supported(p: &Pps) -> Result<()> {
    
    // Every CABAC stream stops here, and the entropy decoder that would read
    // one is already in this module tree, in cabac_res, cabac_p and cabac_i,
    // with nothing calling it: the syntax path and the reconstruction still take
    // the CAVLC reader only. A CABAC file refused at this line is refused for a
    // missing path, not for a missing decoder.
    if p.cabac {
        return err(
            "h264: this stream is entropy-coded with CABAC; this build decodes the CAVLC syntax only",
        );
    }
    
    if p.transform_8x8_mode {
        return err(
            "h264: transform_8x8_mode_flag is set, so the picture codes 8x8 luma transforms, and this build decodes the 4x4 transform only",
        );
    }
    Ok(())
}
