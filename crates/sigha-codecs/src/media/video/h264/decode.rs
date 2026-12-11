use super::frame::Frame;
use super::nal::Rbsp;
use super::{cabac_i, deblock, mb, nal, pps, reconstruct, slice, sps};
use crate::media::util::{err, Result};

#[derive(Debug, Clone)]
pub struct Decoded {
    pub frame: Frame,
    pub sps: sps::Sps,
    pub pps: pps::Pps,
    pub slice: slice::SliceHeader,
    pub macroblocks: usize,
    
    pub qp_y: Vec<i32>,
}

pub fn decode_idr(stream: &[u8]) -> Result<Decoded> {
    decode_intra(stream, true)
}

pub fn decode_i_picture(stream: &[u8]) -> Result<Decoded> {
    decode_intra(stream, false)
}

fn decode_intra(stream: &[u8], require_idr: bool) -> Result<Decoded> {
    let nals = nal::split_annex_b(stream);
    if nals.is_empty() {
        return err("h264: the stream has no NAL units");
    }

    let mut sps_opt: Option<sps::Sps> = None;
    let mut pps_opt: Option<pps::Pps> = None;
    for n in &nals {
        match n.kind {
            7 => sps_opt = Some(sps::parse(&n.rbsp())?),
            8 => pps_opt = Some(pps::parse(&n.rbsp())?),
            _ => {}
        }
    }
    let sps = match sps_opt {
        Some(s) => s,
        None => return err("h264: the stream has no sequence parameter set"),
    };
    let pps = match pps_opt {
        Some(p) => p,
        None => return err("h264: the stream has no picture parameter set"),
    };
    let mut pps = pps;
    
    // The lists a picture parameter set leaves out belong to the sequence it
    // names, and the two records are parsed independently, so they are joined
    // here, before any macroblock is reconstructed.
    pps.inherit_from(&sps);

    // An arithmetic-coded picture that allows the 8x8 transform carries a
    // transform_size_8x8_flag in every I_NxN macroblock, and the CABAC reader
    // does not read it yet: from the first such macroblock on, the slice would
    // be read as something else. That path is refused by name rather than
    // guessed at, and the variable-length path below reads the flag itself.
    if pps.cabac && pps.transform_8x8_mode {
        return err(
            "h264: transform_8x8_mode_flag is set and this picture's slices are arithmetic-coded (CABAC); this build reads transform_size_8x8_flag in the variable-length (CAVLC) path only, so the macroblocks of this picture would be read out of step",
        );
    }

    let mut frame: Option<Frame> = None;
    let mut header_out: Option<slice::SliceHeader> = None;
    let mut decoded_mbs = 0usize;
    let mut qp_grid: Vec<i32> = Vec::new();
    
    let mut next_mb = 0usize;

    for n in &nals {
        if n.kind != 5 && n.kind != 1 {
            continue;
        }
        let rbsp = n.rbsp();
        let header = slice::parse(&rbsp, &sps, &pps, n.kind, n.nal_ref_idc)?;
        if !header.slice_type.is_intra() {
            return err(format!(
                "h264: this build decodes intra slices only; this slice is {}",
                header.slice_type.name()
            ));
        }
        if header.list_modification {
            return err("h264: this slice reorders a reference list, and this build does not apply reordering");
        }
        if header.first_mb_in_slice as usize != next_mb {
            return err(format!(
                "h264: a slice of this picture starts at macroblock {} and the slices before it cover {next_mb} macroblock(s); the slices of a picture have to be consecutive and in order",
                header.first_mb_in_slice
            ));
        }
        if require_idr && header.nal_unit_type != 5 {
            return err("h264: the first picture decoded here must be an IDR picture");
        }

        let width_mbs = sps.pic_width_in_mbs;
        let height_mbs = sps.pic_height_in_map_units;
        // The ceiling in `video/source.rs` is asked about the picture the user
        // sees, and the crop can make that two pixels wide while the grid this
        // decoder walks is millions of macroblocks. `qp_grid`, `Counts` and
        // `Modes` below are sized by the grid, not by the cropped size, so the
        // same rule is asked about the grid before any of them is allocated.
        crate::media::video::source::picture_guard(
            width_mbs.saturating_mul(16),
            height_mbs.saturating_mul(16),
        )
        .map_err(|e| crate::media::util::MediaError(format!("h264: {e}")))?;
        let f = frame.get_or_insert_with(|| Frame::new(sps.width(), sps.height()));
        let total_mbs = width_mbs * height_mbs;
        if qp_grid.is_empty() {
            qp_grid = vec![0i32; total_mbs];
        }
        
        let mut counts = reconstruct::Counts::new(width_mbs, height_mbs);
        let mut modes = reconstruct::Modes::new(width_mbs, height_mbs);
        
        let mut rbsp_reader = Rbsp::new(&rbsp);
        
        for _ in 0..header.header_bits {
            rbsp_reader.u(1)?;
        }

        let start = header.first_mb_in_slice as usize;
        let mut qp = -1i32;
        let mut addr = start;

        // An entropy-coded slice takes the other syntax reader and then the
        // same reconstruction: the levels the CABAC reader decodes are the
        // levels the CAVLC reader would have handed over, in the same shape.
        if pps.cabac {
            let mbs = {
                let mut ci = cabac_i::CabacI::new(rbsp_reader, &sps, &pps, &header)?;
                ci.decode_slice(start)?
            };
            let slice_base = pps.pic_init_qp + header.slice_qp_delta;
            let slice_start = reconstruct::SliceStart { first_mb: start, width_mbs };
            for (i, m) in mbs.iter().enumerate() {
                let a = start + i;
                if a >= total_mbs {
                    return err(format!(
                        "h264: the slice carries more macroblocks than the picture holds ({total_mbs})"
                    ));
                }
                let mb_x = a % width_mbs;
                let mb_y = a / width_mbs;
                let next_qp = reconstruct::mb_qp(qp, m.qp_delta, slice_base);
                qp = next_qp;
                qp_grid[a] = next_qp;
                let kind = match m.kind {
                    cabac_i::MbKind::I16x16 => mb::MbKind::Intra16x16 {
                        pred_mode: m.pred_mode,
                        chroma_cbp: m.chroma_cbp,
                        luma_cbp: m.luma_cbp,
                    },
                    cabac_i::MbKind::NxN => mb::MbKind::Intra4x4,
                };
                let parsed = mb::Macroblock {
                    kind,
                    intra4x4_modes: m.modes.iter().map(|v| u32::from(*v)).collect(),
                    chroma_pred_mode: m.chroma_pred,
                    qp_delta: m.qp_delta,
                    cbp_luma: m.luma_cbp,
                    cbp_chroma: m.chroma_cbp,
                };
                reconstruct::reconstruct_intra(
                    &parsed,
                    &m.residuals,
                    f,
                    mb_x,
                    mb_y,
                    next_qp,
                    &sps,
                    &pps,
                    &mut modes,
                    slice_start,
                )
                .map_err(|e| {
                    crate::media::util::MediaError(format!("{} (macroblock {})", e, a))
                })?;
                decoded_mbs += 1;
                addr = a + 1;
            }
            next_mb = addr;
            header_out = Some(header);
            continue;
        }
        
        while addr < total_mbs && rbsp_reader.more_rbsp_data() {
            let mb_x = addr % width_mbs;
            let mb_y = addr / width_mbs;
            let parsed = mb::parse_i(&mut rbsp_reader, 1, pps.transform_8x8_mode)
                .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {} at bit {})", e, addr, rbsp_reader.tell())))?;
            
            let slice_base = pps.pic_init_qp + header.slice_qp_delta;
            let next_qp = reconstruct::mb_qp(qp, parsed.qp_delta, slice_base);
            qp = next_qp;
            qp_grid[addr] = next_qp;
            let slice_start = reconstruct::SliceStart { first_mb: start, width_mbs };
            let residuals = reconstruct::parse_residuals_cavlc(
                &mut rbsp_reader,
                &parsed,
                mb_x,
                mb_y,
                &mut counts,
                slice_start,
            )
            .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
            let recon = reconstruct::reconstruct_intra(
                &parsed,
                &residuals,
                f,
                mb_x,
                mb_y,
                next_qp,
                &sps,
                &pps,
                &mut modes,
                slice_start,
            );
            recon.map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
            decoded_mbs += 1;
            addr += 1;
        }
        
        if rbsp_reader.more_rbsp_data() {
            return err(format!(
                "h264: the slice data does not end with the last macroblock of the picture - {} of {} bits are left over, so this stream is coded with something this build does not decode",
                rbsp_reader.len_bits() - rbsp_reader.tell(),
                rbsp_reader.len_bits()
            ));
        }
        next_mb = addr;
        header_out = Some(header);
    }

    if header_out.is_some() {
        let total_mbs = sps.pic_width_in_mbs * sps.pic_height_in_map_units;
        if next_mb != total_mbs {
            return err(format!(
                "h264: the slices of this intra picture cover {next_mb} of {total_mbs} macroblocks, so the picture is truncated"
            ));
        }
    }

    match (frame, header_out) {
        (Some(frame), Some(slice)) => Ok(Decoded {
            frame,
            sps,
            pps,
            slice,
            macroblocks: decoded_mbs,
            qp_y: qp_grid,
        }),
        _ => err("h264: the stream has no IDR picture this build can decode"),
    }
}

pub fn decode_idr_deblocked(stream: &[u8]) -> Result<Decoded> {
    deblock_intra(decode_idr(stream)?)
}

pub fn decode_i_picture_deblocked(stream: &[u8]) -> Result<Decoded> {
    deblock_intra(decode_i_picture(stream)?)
}

fn deblock_intra(mut decoded: Decoded) -> Result<Decoded> {
    
    if decoded.slice.disable_deblocking_filter_idc == 1 {
        return Ok(decoded);
    }
    let params = deblock::LoopFilterParams {
        alpha_c0_offset_div2: decoded.slice.slice_alpha_c0_offset_div2,
        beta_offset_div2: decoded.slice.slice_beta_offset_div2,
        chroma_qp_offset: [
            decoded.pps.chroma_qp_index_offset,
            decoded.pps.second_chroma_qp_index_offset,
        ],
        vertical_only: false,
    };
    
    let mbs = vec![
        deblock::MbFilter::all_intra();
        decoded.sps.pic_width_in_mbs * decoded.sps.pic_height_in_map_units
    ];
    deblock::filter_picture(
        &mut decoded.frame,
        &decoded.qp_y,
        &mbs,
        decoded.sps.pic_width_in_mbs,
        decoded.sps.pic_height_in_map_units,
        &params,
    )?;
    Ok(decoded)
}
