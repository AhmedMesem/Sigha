use super::cabac_p;
use super::deblock::{self, MbFilter};
use super::decode;
use super::dpb::{Dpb, Picture as Buffered};
use super::frame::Frame;
use super::inter_recon;
use super::mb::{self, MbKind, PPartition};
use super::motion::{self, Mv, Neighbour};
use super::nal::{self, Rbsp};
use super::pps::{self, Pps};
use super::reconstruct::{self, Counts, Modes};
use super::slice;
use super::sps::{self, Sps};
use crate::media::util::{err, Result};

pub(crate) struct Picture {
    pub frame: Frame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopFilter {
    Off,
    On,
    /// Filter the vertical edges of every picture and stop before the
    /// horizontal ones. Intra pictures are filtered fully, because they are
    /// what later pictures predict from; an inter picture is left in the state
    /// its horizontal pass would have read. Use it to compare one decoder's
    /// pre-horizontal picture against another decoder's finished one.
    VerticalOnly,
}

pub fn decode_stream(stream: &[u8], filter: LoopFilter) -> Result<Vec<Frame>> {
    Ok(decode_pictures(stream, filter)?.into_iter().map(|p| p.frame).collect())
}

/// One picture at a time, out of a stream that stays where it is.
///
/// This decoder used to be one function that walked every NAL unit and returned
/// every picture it found, so the only way to answer "what does this file hold"
/// was to hold all of it. That is why a 4K stream was refused at 43 pictures:
/// 43 pictures was what the ceiling could pay for, so the ceiling had become a
/// limit on how long a video may be, and a raw Annex-B stream was decoded in
/// full before anything could refuse it at all - on a machine that cannot hold
/// the result, the process died before it could say why.
///
/// The state that walk builds is what this struct holds: the parameter sets, the
/// decoded picture buffer, the picture order count, and the index the walk
/// stopped at. So the same walk can stop after one picture and pick up where it
/// left off. The decode is untouched: every arm of `decode_next` is the arm the
/// loop held, with its state moved from a local into a field.
pub(crate) struct Session {
    /// One entry per NAL unit: its reference idc, its type, and its payload.
    /// The payload is copied out of the stream so that a decode step can hold
    /// one unit while it mutates the buffer the picture is predicted from.
    units: Vec<(u8, u8, Vec<u8>)>,
    /// The unit the next call reads. Also where a multi-slice picture leaves
    /// off, which is why it is a field and not a loop variable.
    next: usize,
    filter: LoopFilter,
    sps_raw: Vec<u8>,
    pps_raw: Vec<u8>,
    sps: Option<Sps>,
    pps: Option<Pps>,
    dpb: Option<Dpb<Frame>>,
    poc_state: slice::PocState,
    saw_idr: bool,
}

impl Session {
    pub(crate) fn new(stream: &[u8], filter: LoopFilter) -> Result<Session> {
        let nals = nal::split_annex_b(stream);
        if nals.is_empty() {
            return err("h264: the stream has no NAL units");
        }
        let units: Vec<(u8, u8, Vec<u8>)> = nals
            .iter()
            .map(|n| (n.nal_ref_idc, n.kind, n.payload.to_vec()))
            .collect();
        Ok(Session {
            units,
            next: 0,
            filter,
            sps_raw: Vec::new(),
            pps_raw: Vec::new(),
            sps: None,
            pps: None,
            dpb: None,
            poc_state: slice::PocState::new(),
            saw_idr: false,
        })
    }

    /// Decode the next picture, or report that the stream has no more.
    pub(crate) fn decode_next(&mut self) -> Result<Option<Picture>> {
        while self.next < self.units.len() {
            let idx = self.next;
            let (nal_ref_idc, kind, payload) = {
                let u = &self.units[idx];
                (u.0, u.1, u.2.clone())
            };
            let n = nal::Nal { nal_ref_idc, kind, payload: &payload };
            self.next = idx + 1;
            match n.kind {
                7 => {
                    self.sps_raw =
                        [&[0u8, 0, 1, (n.nal_ref_idc << 5) | n.kind][..], n.payload].concat();
                    self.sps = Some(sps::parse(&n.rbsp())?);
                }
                8 => {
                    self.pps_raw =
                        [&[0u8, 0, 1, (n.nal_ref_idc << 5) | n.kind][..], n.payload].concat();
                    self.pps = Some(pps::parse(&n.rbsp())?);
                }
                1 | 5 => {
                    let (sps, pps) = match (&self.sps, &self.pps) {
                        (Some(s), Some(p)) => (s, p),
                        _ => {
                            return err(
                                "h264: this stream carries a slice before its parameter sets, so nothing in the file says what the slice data means",
                            )
                        }
                    };
                    let header = slice::parse(&n.rbsp(), sps, pps, n.kind, n.nal_ref_idc)?;

                    let mut one = self.sps_raw.clone();
                    one.extend_from_slice(&self.pps_raw);
                    let mut picture_slices: Vec<(Vec<u8>, slice::SliceHeader)> = Vec::new();
                    let mut j = idx;
                    while j < self.units.len() {
                        let (m_ref_idc, m_kind, m_payload) = {
                            let u = &self.units[j];
                            (u.0, u.1, &u.2)
                        };
                        let m = nal::Nal { nal_ref_idc: m_ref_idc, kind: m_kind, payload: m_payload };
                        if !matches!(m.kind, 1 | 5) {
                            break;
                        }
                        let rbsp = m.rbsp();
                        let h = slice::parse(&rbsp, sps, pps, m.kind, m.nal_ref_idc)?;
                        if h.nal_unit_type != header.nal_unit_type
                            || h.frame_num != header.frame_num
                            || h.pps_id != header.pps_id
                            || h.idr_pic_id != header.idr_pic_id
                        {
                            break;
                        }
                        one.extend_from_slice(&[0, 0, 1, (m.nal_ref_idc << 5) | m.kind]);
                        one.extend_from_slice(m.payload);
                        picture_slices.push((rbsp, h));
                        j += 1;
                    }
                    // Everything the picture needed is decoded below; the next
                    // call starts after the slices this one consumed, which is
                    // what the loop's skip counter used to do.
                    self.next = j;
                    if n.kind == 5 {
                        let first = match self.filter {
                            LoopFilter::On | LoopFilter::VerticalOnly => {
                                decode::decode_idr_deblocked(&one)?
                            }
                            LoopFilter::Off => decode::decode_idr(&one)?,
                        };

                        self.poc_state = slice::PocState::new();
                        let (top, bottom) =
                            self.poc_state.picture_order_count(&first.slice, &first.sps)?;
                        let poc = top.min(bottom);
                        let buffer = self.dpb.get_or_insert_with(|| {
                            Dpb::new(
                                first.sps.max_num_ref_frames as usize,
                                first.sps.log2_max_frame_num,
                            )
                        });
                        buffer.max_refs = (first.sps.max_num_ref_frames as usize).max(1);

                        buffer.insert(
                            Buffered {
                                frame_num: first.slice.frame_num,
                                poc,
                                idr: true,
                                reference: true,
                                long_term: None,
                                payload: first.frame.clone(),
                            },
                            first.slice.marking.as_ref(),
                        )?;

                        self.saw_idr = true;
                        return Ok(Some(Picture { frame: first.frame }));
                    } else if matches!(header.slice_type, slice::SliceType::I) {
                        let pic = match self.filter {
                            LoopFilter::On | LoopFilter::VerticalOnly => {
                                decode::decode_i_picture_deblocked(&one)?
                            }
                            LoopFilter::Off => decode::decode_i_picture(&one)?,
                        };
                        let (top, bottom) =
                            self.poc_state.picture_order_count(&pic.slice, sps)?;
                        let poc = top.min(bottom);
                        if let Some(buffer) = self.dpb.as_mut() {
                            buffer.insert(
                                Buffered {
                                    frame_num: pic.slice.frame_num,
                                    poc,
                                    idr: false,
                                    reference: n.nal_ref_idc != 0,
                                    long_term: None,
                                    payload: pic.frame.clone(),
                                },
                                pic.slice.marking.as_ref(),
                            )?;
                        }
                        return Ok(Some(Picture { frame: pic.frame }));
                    } else {
                        let buffer = match self.dpb.as_ref() {
                            Some(b) => b,
                            None => {
                                return err("h264: a P picture comes before the stream's first IDR picture, so there is no picture to predict it from")
                            }
                        };
                        let (top, bottom) =
                            self.poc_state.picture_order_count(&header, sps)?;

                        let poc = top.min(bottom);
                        let picture = {
                            decode_picture(&picture_slices, sps, pps, buffer, self.filter)?
                        };
                        if let Some(buffer) = self.dpb.as_mut() {
                            buffer.insert(
                                Buffered {
                                    frame_num: header.frame_num,
                                    poc,
                                    idr: false,
                                    reference: n.nal_ref_idc != 0,
                                    long_term: None,
                                    payload: picture.frame.clone(),
                                },
                                header.marking.as_ref(),
                            )?;
                        }
                        return Ok(Some(Picture { frame: picture.frame }));
                    }
                }
                _ => {}
            }
        }
        if !self.saw_idr {
            return err("h264: the stream has no IDR picture");
        }
        Ok(None)
    }
}

/// Every picture in the stream. Kept for the callers that want the whole
/// sequence at once - the reference comparisons and the tests - and written as
/// the session's own loop so that there is one decoder and not two.
pub(crate) fn decode_pictures(stream: &[u8], filter: LoopFilter) -> Result<Vec<Picture>> {
    let mut session = Session::new(stream, filter)?;
    let mut out: Vec<Picture> = Vec::new();
    while let Some(picture) = session.decode_next()? {
        out.push(picture);
    }
    Ok(out)
}

fn decode_picture(
    slices: &[(Vec<u8>, slice::SliceHeader)],
    sps: &Sps,
    pps: &Pps,
    buffer: &Dpb<Frame>,
    filter: LoopFilter,
) -> Result<Picture> {
    
    pps::check_supported(pps)?;
    let width_mbs = sps.pic_width_in_mbs;
    let height_mbs = sps.pic_height_in_map_units;
    let total = width_mbs * height_mbs;
    
    let (w4, h4) = (width_mbs * 4, height_mbs * 4);
    let mut frame = Frame::new(sps.width(), sps.height());
    let mut qp_y = vec![0i32; total];
    
    let mut mbs = vec![MbFilter::all_intra(); total];

    let mut first_header: Option<slice::SliceHeader> = None;
    let mut count = 0usize;
    let mut next_mb = 0usize;
    for (index, (rbsp, header)) in slices.iter().enumerate() {
        let header = header.clone();
        
        let end = slices
            .get(index + 1)
            .map(|s| s.1.first_mb_in_slice as usize)
            .unwrap_or(total);
        if header.slice_type != slice::SliceType::P {
            return err(format!(
                "h264: this build decodes I and P slices; this slice is {}",
                header.slice_type.name()
            ));
        }
        if header.first_mb_in_slice as usize != next_mb || end < next_mb || end > total {
            return err(format!(
                "h264: a slice of this picture starts at macroblock {} and the slices before it cover {next_mb} macroblock(s); the slices of a picture have to be consecutive and in order",
                header.first_mb_in_slice
            ));
        }
        
        let refs = reference_list(
            buffer,
            header.num_ref_idx_l0,
            &header.list_mod_l0,
            header.frame_num,
            sps.log2_max_frame_num,
        )?;
        
        let mut counts = Counts::new(width_mbs, height_mbs);
        let mut modes = Modes::new(width_mbs, height_mbs);
        let mut grid = vec![Neighbour::UNAVAILABLE; w4 * h4];

        let slice_base = pps.pic_init_qp + header.slice_qp_delta;
        let start = header.first_mb_in_slice as usize;
        
        let slice_start = reconstruct::SliceStart { first_mb: start, width_mbs };

        // A CABAC slice's macroblock layer is the arithmetic reader's, not this
        // one's: there is no mb_skip_run in it, every macroblock carries its own
        // mb_skip_flag, and the levels come back already decoded. Reading a
        // CABAC slice as CAVLC does not fail loudly, it fails on the first
        // Exp-Golomb value it invents out of arithmetic-coded bytes.
        if pps.cabac {
            let parsed = {
                let mut reader = Rbsp::new(rbsp);
                for _ in 0..header.header_bits {
                    reader.u(1)?;
                }
                let mut cabac = cabac_p::CabacP::new(reader, sps, pps, &header)?;
                cabac.decode_slice(start, end - start)?
            };
            let mut qp = -1i32;
            for (i, mb) in parsed.iter().enumerate() {
                let addr = start + i;
                let (mb_x, mb_y) = (addr % width_mbs, addr / width_mbs);
                let mb_qp = reconstruct::mb_qp(qp, mb.qp_delta, slice_base);
                qp = mb_qp;
                qp_y[addr] = mb_qp;
                match mb.kind {
                    cabac_p::Kind::Skip => {
                        let mv = skip_vector(&grid, mb_x, mb_y, w4, h4);
                        copy_prediction(&mut frame, &refs, header.weights.as_ref(), mb_x, mb_y, mv)?;
                        fill_cells(&mut grid, w4, h4, mb_x * 4, mb_y * 4, 4, 4, Neighbour::inter(0, mv));
                        mbs[addr] = MbFilter {
                            intra: false,
                            coeff: 0,
                            ref_idx: [0; 16],
                            mv: [mv; 16],
                        };
                    }
                    cabac_p::Kind::Inter => {
                        let cells = mb::partition_rects(mb.partition, &mb.sub_types)?;
                        let mut mvs: Vec<Mv> = Vec::with_capacity(cells.len());
                        let mut ref_idxs: Vec<u32> = Vec::with_capacity(cells.len());
                        for (cell, d) in cells.iter().zip(&mb.mvd) {
                            let (cx0, cy0) = (mb_x * 4 + cell.x, mb_y * 4 + cell.y);
                            let (a, b, c, diag) = neighbours_at(&grid, w4, h4, cx0, cy0, cell.across);
                            let want = partition_ref_index(mb.partition, cell, &mb.ref_idx);
                            let pred = predict_partition(mb.partition, cell, a, b, c, diag, want);
                            let mv = Mv::new(pred.x + d.0, pred.y + d.1);
                            fill_cells(&mut grid, w4, h4, cx0, cy0, cell.across, cell.down, Neighbour::inter(want, mv));
                            mvs.push(mv);
                            ref_idxs.push(want);
                        }
                        let parsed_mb = mb::Macroblock {
                            kind: MbKind::Inter {
                                partition: mb.partition,
                                mvd: mb.mvd.clone(),
                                ref_idx: mb.ref_idx.clone(),
                                sub_types: mb.sub_types.clone(),
                            },
                            intra4x4_modes: Vec::new(),
                            chroma_pred_mode: 0,
                            qp_delta: mb.qp_delta,
                            cbp_luma: mb.luma_cbp,
                            cbp_chroma: mb.chroma_cbp,
                        };
                        inter_recon::reconstruct_inter_decoded(
                            &parsed_mb,
                            &mb.residuals,
                            &mut frame,
                            &refs,
                            mb_x,
                            mb_y,
                            qp,
                            pps,
                            header.weights.as_ref(),
                            &cells,
                            &mvs,
                            &ref_idxs,
                        )
                        .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
                        let mut record_mv = [Mv::ZERO; 16];
                        let mut record_ref = [-1i8; 16];
                        for ((cell, mv), r) in cells.iter().zip(&mvs).zip(&ref_idxs) {
                            for y in 0..cell.down {
                                for x in 0..cell.across {
                                    let k = (cell.y + y) * 4 + cell.x + x;
                                    record_mv[k] = *mv;
                                    record_ref[k] = i8::try_from(*r).map_err(|_| {
                                        crate::media::util::MediaError(
                                            "h264: reference index does not fit a signed byte".into(),
                                        )
                                    })?;
                                }
                            }
                        }
                        let coeff = luma_coeff_mask(&mb.residuals);
                        mbs[addr] = MbFilter { intra: false, coeff, ref_idx: record_ref, mv: record_mv };
                    }
                    cabac_p::Kind::Intra16x16 | cabac_p::Kind::Intra4x4 => {
                        let kind = if mb.kind == cabac_p::Kind::Intra16x16 {
                            MbKind::Intra16x16 {
                                pred_mode: mb.pred_mode,
                                chroma_cbp: mb.chroma_cbp,
                                luma_cbp: mb.luma_cbp,
                            }
                        } else {
                            MbKind::Intra4x4
                        };
                        let parsed_mb = mb::Macroblock {
                            kind,
                            intra4x4_modes: mb.modes.iter().map(|v| u32::from(*v)).collect(),
                            chroma_pred_mode: mb.chroma_pred,
                            qp_delta: mb.qp_delta,
                            cbp_luma: mb.luma_cbp,
                            cbp_chroma: mb.chroma_cbp,
                        };
                        reconstruct::reconstruct_intra(
                            &parsed_mb,
                            &mb.residuals,
                            &mut frame,
                            mb_x,
                            mb_y,
                            qp,
                            sps,
                            pps,
                            &mut modes,
                            slice_start,
                        )
                        .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
                        fill_cells(&mut grid, w4, h4, mb_x * 4, mb_y * 4, 4, 4, Neighbour::no_prediction());
                        mbs[addr] = MbFilter::all_intra();
                    }
                }
            }
            next_mb = end;
            count += 1;
            if first_header.is_none() {
                first_header = Some(header);
            }
            continue;
        }

        let mut reader = Rbsp::new(rbsp);
        for _ in 0..header.header_bits {
            reader.u(1)?;
        }
        let mut qp = -1i32;
        let mut addr = start;
        while addr < end {
        let skip_run = reader.ue()? as usize;
        for _ in 0..skip_run {
            if addr >= total {
                return err(format!(
                    "h264: mb_skip_run runs past the last macroblock ({total})"
                ));
            }
            let (mb_x, mb_y) = (addr % width_mbs, addr / width_mbs);
            let mv = skip_vector(&grid, mb_x, mb_y, w4, h4);
            copy_prediction(&mut frame, &refs, header.weights.as_ref(), mb_x, mb_y, mv)?;
            
            let mb_qp = if qp < 0 { slice_base } else { qp };
            qp_y[addr] = mb_qp;
            fill_cells(&mut grid, w4, h4, mb_x * 4, mb_y * 4, 4, 4, Neighbour::inter(0, mv));
            mbs[addr] = MbFilter {
                intra: false,
                coeff: 0,
                ref_idx: [0; 16],
                mv: [mv; 16],
            };
            addr += 1;
        }
        if addr >= end {
            break;
        }
        let (mb_x, mb_y) = (addr % width_mbs, addr / width_mbs);
        let parsed = mb::parse_p(&mut reader, 1, header.num_ref_idx_l0).map_err(|e| {
            
            crate::media::util::MediaError(format!(
                "h264: this build does not decode something in the macroblock syntax of this slice, which runs from macroblock {start} to {end} (stopped at {addr}): {e}"
            ))
        })?;
        qp = reconstruct::mb_qp(qp, parsed.qp_delta, slice_base);
        qp_y[addr] = qp;
        match &parsed.kind {
            MbKind::Inter { partition, mvd, ref_idx, sub_types } => {
                
                let cells = mb::partition_rects(*partition, sub_types)?;
                if cells.len() != mvd.len() {
                    return err(format!(
                        "h264: a {} macroblock codes {} motion vector(s); this one carries {}",
                        partition.name(),
                        cells.len(),
                        mvd.len()
                    ));
                }
                let mut mvs: Vec<Mv> = Vec::with_capacity(cells.len());
                
                let mut ref_idxs: Vec<u32> = Vec::with_capacity(cells.len());
                for (cell, d) in cells.iter().zip(mvd) {
                    let (cx, cy) = (mb_x * 4 + cell.x, mb_y * 4 + cell.y);
                    let (a, b, c, diag) = neighbours_at(&grid, w4, h4, cx, cy, cell.across);
                    let want = partition_ref_index(*partition, cell, ref_idx);
                    let pred = predict_partition(*partition, cell, a, b, c, diag, want);
                    let mv = Mv::new(pred.x + d.0, pred.y + d.1);
                    fill_cells(&mut grid, w4, h4, cx, cy, cell.across, cell.down, Neighbour::inter(want, mv));
                    mvs.push(mv);
                    ref_idxs.push(want);
                }
                inter_recon::reconstruct_inter(
                    &mut reader,
                    &parsed,
                    &mut frame,
                    &refs,
                    mb_x,
                    mb_y,
                    qp,
                    pps,
                    header.weights.as_ref(),
                    &mut counts,
                    &cells,
                    &mvs,
                    &ref_idxs,
                    slice_start,
                )
                .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
                
                let mut record_mv = [Mv::ZERO; 16];
                let mut record_ref = [-1i8; 16];
                
                // The map returns a Result so a reference index that does not fit
                // the signed byte the record holds is refused, not truncated.
                let canonical: Vec<i8> = ref_idxs
                    .iter()
                    .map(|&i| -> Result<i8> {
                        let at = match refs.get(i as usize).copied() {
                            Some(pic) => refs
                                .iter()
                                .position(|r| std::ptr::eq(*r, pic))
                                .unwrap_or(i as usize),
                            None => i as usize,
                        };
                        i8::try_from(at).map_err(|_| {
                            crate::media::util::MediaError(
                                "h264: reference index does not fit a signed byte".into(),
                            )
                        })
                    })
                    .collect::<Result<Vec<i8>>>()?;
                for ((cell, mv), r) in cells.iter().zip(&mvs).zip(&canonical) {
                    let r = *r;
                    for y in 0..cell.down {
                        for x in 0..cell.across {
                            let i = (cell.y + y) * 4 + cell.x + x;
                            record_mv[i] = *mv;
                            record_ref[i] = r;
                        }
                    }
                }
                
                let mut coeff = 0u16;
                for by in 0..4usize {
                    for bx in 0..4usize {
                        if counts.get(0, mb_x * 4 + bx, mb_y * 4 + by).unwrap_or(0) != 0 {
                            coeff |= 1 << (by * 4 + bx);
                        }
                    }
                }
                mbs[addr] = MbFilter { intra: false, coeff, ref_idx: record_ref, mv: record_mv };
            }
            MbKind::Intra4x4 | MbKind::Intra16x16 { .. } => {
                let residuals = reconstruct::parse_residuals_cavlc(
                    &mut reader,
                    &parsed,
                    mb_x,
                    mb_y,
                    &mut counts,
                    slice_start,
                )
                .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
                reconstruct::reconstruct_intra(
                    &parsed,
                    &residuals,
                    &mut frame,
                    mb_x,
                    mb_y,
                    qp,
                    sps,
                    pps,
                    &mut modes,
                    slice_start,
                )
                .map_err(|e| crate::media::util::MediaError(format!("{} (macroblock {})", e, addr)))?;
                fill_cells(&mut grid, w4, h4, mb_x * 4, mb_y * 4, 4, 4, Neighbour::no_prediction());
                
                mbs[addr] = MbFilter::all_intra();
            }
        }
        addr += 1;
        }
        if reader.more_rbsp_data() {
            return err(format!(
                "h264: the slice data does not end with the last macroblock of the slice - {} of {} bits are left over, so this stream is coded with something this build does not decode",
                reader.len_bits() - reader.tell(),
                reader.len_bits()
            ));
        }
        if addr != end {
            return err(format!(
                "h264: this slice is declared to end at macroblock {end} and this build decoded to {addr}, so it does not decode something in that slice's macroblock syntax"
            ));
        }
        next_mb = addr;
        count += 1;
        if first_header.is_none() {
            first_header = Some(header);
        }
    }

    let header = match first_header {
        Some(h) => h,
        None => return err("h264: this P picture carries no slice this build can read"),
    };
    if next_mb != total {
        return err(format!(
            "h264: the slices of this P picture cover {next_mb} of {total} macroblocks, so the picture is truncated"
        ));
    }

    if filter != LoopFilter::Off && header.disable_deblocking_filter_idc == 2 && count > 1 {
        return err("h264: this picture asks for the loop filter everywhere except across its slice boundaries, and this build filters a whole picture");
    }
    
    if filter != LoopFilter::Off && header.disable_deblocking_filter_idc != 1 {
        let params = deblock::LoopFilterParams {
            alpha_c0_offset_div2: header.slice_alpha_c0_offset_div2,
            beta_offset_div2: header.slice_beta_offset_div2,
            chroma_qp_offset: [pps.chroma_qp_index_offset, pps.second_chroma_qp_index_offset],
            vertical_only: filter == LoopFilter::VerticalOnly,
        };
        deblock::filter_picture(&mut frame, &qp_y, &mbs, width_mbs, height_mbs, &params)?;
    }
    Ok(Picture { frame })
}

/// The 4x4 blocks of a macroblock that carry a non-zero coefficient level.
///
/// The deblocking filter reads this to decide boundary strength 2, and 8.7.2.1
/// asks whether the block has non-zero coefficients - not whether the coded
/// block pattern had a bit set. The pattern is coarser: one bit covers a whole
/// 8x8 group, and an encoder may set it while every level under it is zero.
/// The critic's 16x16 CABAC P twin does exactly that (luma_cbp 0b1100 with the
/// blocks of one of those two groups empty), and the difference showed up as a
/// filtered edge ffmpeg leaves alone. The CAVLC reader has always counted
/// levels here; the CABAC reader asked the pattern, and the two readers then
/// filtered the same picture differently.
fn luma_coeff_mask(residuals: &reconstruct::Residuals) -> u16 {
    let mut coeff = 0u16;
    for by in 0..4usize {
        for bx in 0..4usize {
            let g = 2 * (by / 2) + (bx / 2);
            let i = 2 * (by % 2) + (bx % 2);
            if residuals.luma_4x4(g * 4 + i).iter().any(|&v| v != 0) {
                coeff |= 1 << (by * 4 + bx);
            }
        }
    }
    coeff
}

fn cell_at(grid: &[Neighbour], x: i32, y: i32, w4: usize, h4: usize) -> Neighbour {
    if x < 0 || y < 0 || x as usize >= w4 || y as usize >= h4 {
        Neighbour::UNAVAILABLE
    } else {
        grid[(y as usize) * w4 + (x as usize)]
    }
}

fn neighbours_at(
    grid: &[Neighbour],
    w4: usize,
    h4: usize,
    x: usize,
    y: usize,
    across: usize,
) -> (Neighbour, Neighbour, Neighbour, Neighbour) {
    // A macroblock grid is far below i32::MAX in both directions.
    let (x, y, across) = (
        i32::try_from(x).expect("a grid column is far below i32::MAX"),
        i32::try_from(y).expect("a grid row is far below i32::MAX"),
        i32::try_from(across).expect("a cell is at most four columns wide"),
    );
    let a = cell_at(grid, x - 1, y, w4, h4);
    let b = cell_at(grid, x, y - 1, w4, h4);
    let c = cell_at(grid, x + across, y - 1, w4, h4);
    let d = cell_at(grid, x - 1, y - 1, w4, h4);
    (a, b, c, d)
}

fn fill_cells(
    grid: &mut [Neighbour],
    w4: usize,
    h4: usize,
    x0: usize,
    y0: usize,
    across: usize,
    down: usize,
    n: Neighbour,
) {
    for y in 0..down {
        for x in 0..across {
            let (gx, gy) = (x0 + x, y0 + y);
            if gx < w4 && gy < h4 {
                grid[gy * w4 + gx] = n;
            }
        }
    }
}

fn skip_vector(grid: &[Neighbour], mb_x: usize, mb_y: usize, w4: usize, h4: usize) -> Mv {
    let (a, b, mut c, d) = neighbours_at(grid, w4, h4, mb_x * 4, mb_y * 4, 4);
    
    if !c.available && d.available {
        c = d;
    }
    motion::skip(a, b, c)
}

fn partition_ref_index(partition: PPartition, cell: &mb::SubPartition, ref_idx: &[u32]) -> u32 {
    let index = match partition {
        PPartition::P16x16 => 0,
        PPartition::P16x8 => cell.y / 2,
        PPartition::P8x16 => cell.x / 2,
        PPartition::P8x8 => (cell.y / 2) * 2 + cell.x / 2,
    };
    *ref_idx.get(index).unwrap_or(&0)
}

fn predict_partition(
    partition: PPartition,
    cell: &mb::SubPartition,
    a: Neighbour,
    b: Neighbour,
    c: Neighbour,
    diag: Neighbour,
    want: u32,
) -> Mv {
    
    let c_eff = if !c.available && diag.available { diag } else { c };
    let matches = |n: Neighbour| n.available && n.ref_idx == want as i32;
    let preferred = match partition {
        PPartition::P16x8 => Some(if cell.y == 0 { b } else { a }),
        PPartition::P8x16 => Some(if cell.x == 0 { a } else { c_eff }),
        PPartition::P16x16 | PPartition::P8x8 => None,
    };
    match preferred {
        
        None => motion::predict(a, b, c_eff, want),
        Some(n) if matches(n) => n.mv,
        Some(_) => motion::predict(a, b, c_eff, want),
    }
}

fn copy_prediction(
    frame: &mut Frame,
    refs: &[&Frame],
    weights: Option<&slice::PredWeights>,
    mb_x: usize,
    mb_y: usize,
    mv: Mv,
) -> Result<()> {
    
    let reference = inter_recon::pick(refs, 0)?;
    let (px, py) = (mb_x * 16, mb_y * 16);
    let (cx, cy) = (mb_x * 8, mb_y * 8);
    let mut luma = motion::luma_block(
        reference,
        super::coord(px, "luma x")?,
        super::coord(py, "luma y")?,
        16,
        16,
        mv,
    );
    
    inter_recon::weight_block(&mut luma, weights, 0, 0)?;
    for y in 0..16usize {
        for x in 0..16usize {
            frame.set_sample(0, px + x, py + y, luma[y * 16 + x].clamp(0, 255) as u8);
        }
    }
    for plane in 1..3usize {
        let mut block = motion::chroma_block(
            reference,
            plane,
            super::coord(cx, "chroma x")?,
            super::coord(cy, "chroma y")?,
            8,
            8,
            mv,
        );
        inter_recon::weight_block(&mut block, weights, 0, plane)?;
        for y in 0..8usize {
            for x in 0..8usize {
                frame.set_sample(plane, cx + x, cy + y, block[y * 8 + x].clamp(0, 255) as u8);
            }
        }
    }
    Ok(())
}

fn reference_list<'a>(
    dpb: &'a Dpb<Frame>,
    active: u32,
    ops: &[slice::ListMod],
    current_frame_num: u32,
    log2_max_frame_num: u32,
) -> Result<Vec<&'a Frame>> {
    let max_pic_num = 1i64 << log2_max_frame_num;
    let curr = current_frame_num as i64;
    
    let wrap = |frame_num: u32| -> i64 {
        let f = frame_num as i64;
        if f > curr {
            f - max_pic_num
        } else {
            f
        }
    };
    let held = dpb.held();
    let mut entries: Vec<(i64, Option<u32>, &Frame)> = held
        .iter()
        .filter(|p| p.is_short_term())
        .map(|p| (wrap(p.frame_num), None, &p.payload))
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut long: Vec<(i64, Option<u32>, &Frame)> = held
        .iter()
        .filter(|p| p.long_term.is_some())
        .map(|p| (0, p.long_term, &p.payload))
        .collect();
    long.sort_by_key(|e| e.1.unwrap_or(0));
    entries.extend(long);
    if entries.is_empty() {
        return err(
            "h264: this P slice has no reference picture in the buffer, so it has nothing to predict from",
        );
    }
    while u32::try_from(entries.len()).map_err(|_| {
        crate::media::util::MediaError("h264: reference list longer than a u32 can count".into())
    })? < active
    {
        let last = *entries.last().expect("the list is not empty");
        entries.push(last);
    }
    entries.truncate(active as usize);

    let filler = *entries.last().expect("the list is not empty");
    entries.push(filler);
    let mut pred = curr;
    let mut place_at = 0usize;
    for op in ops {
        let key: (i64, Option<u32>) = match *op {
            slice::ListMod::Sub { abs_diff_pic_num_minus1 } => {
                let mut no_wrap = pred - (abs_diff_pic_num_minus1 as i64 + 1);
                if no_wrap < 0 {
                    no_wrap += max_pic_num;
                }
                pred = no_wrap;
                let pic_num = if no_wrap > curr { no_wrap - max_pic_num } else { no_wrap };
                (pic_num, None)
            }
            slice::ListMod::Add { abs_diff_pic_num_minus1 } => {
                let mut no_wrap = pred + (abs_diff_pic_num_minus1 as i64 + 1);
                if no_wrap >= max_pic_num {
                    no_wrap -= max_pic_num;
                }
                pred = no_wrap;
                let pic_num = if no_wrap > curr { no_wrap - max_pic_num } else { no_wrap };
                (pic_num, None)
            }
            slice::ListMod::LongTerm { long_term_pic_num } => (0, Some(long_term_pic_num)),
        };
        let source = match entries.iter().position(|e| (e.0, e.1) == key) {
            Some(i) => i,
            None => {
                return err(format!(
                    "h264: this slice reorders its reference list onto {} picture {}, which is not in the buffer",
                    if key.1.is_some() { "long-term" } else { "short-term" },
                    if key.1.is_some() { key.1.unwrap() as i64 } else { key.0 }
                ))
            }
        };
        let pic = entries[source];
        let at = place_at.min(entries.len());
        entries.insert(at, pic);
        
        let mut i = at + 1;
        while i < entries.len() {
            if (entries[i].0, entries[i].1) == key {
                entries.remove(i);
            } else {
                i += 1;
            }
        }
        place_at += 1;
    }
    entries.truncate(active as usize);
    Ok(entries.into_iter().map(|e| e.2).collect())
}

pub const REFUSALS: &[(&str, &str)] = &[
    (
        "a fourth clause for the diagonal neighbour",
        "tried: picture 3 of inter_p_multi_ref_128x96 diverged in macroblock (0,2). The right half of a P_8x16 there has A on reference 1, B and C on reference 2 and D on reference 0, and a rule that handed D the prediction because it was the only neighbour naming the current reference gave its (0,-3) where the median of A, B and C is (0,12). It cost every picture from 2 on",
    ),
    ("reference list reordering", "one list in output order, and no modification syntax"),
    ("more than one slice per picture", "a picture is decoded as one slice"),
    ("a slice that starts at a macroblock other than zero", "the macroblock loop starts at address zero"),
    ("B slices and SP slices", "the P macroblock layer is the only inter syntax here"),
    (
        "a missing neighbour C contributing a zero vector",
        "tried: frame 5 of the measured stream diverged from ffmpeg by 62 luma samples at macroblock (10,6); §8.4.1.3.1 makes D stand in for C, and that number is zero",
    ),
    (
        "chroma edges taking the luma normal-filter rule",
        "tried: frame 0's chroma went from 0 differing samples to 212 Cb and 255 Cr",
    ),
    (
        "chroma edges taking their own coefficient blocks",
        "tried: frame 1's chroma went from 34 Cb and 54 Cr differing samples to 106 and 141",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A residual block whose levels are all zero is not a coded block, whatever
    /// the coded block pattern said about the 8x8 group it sits in.
    ///
    /// The mask is numbered the way the loop filter reads it - raster order,
    /// block `by * 4 + bx` - and not the way 6.4.3 numbers luma blocks, which
    /// puts the 8x8 group first. Spec block `s` lives at raster block `by * 4 + bx`
    /// where `by = 2 * (s / 8) + (s % 4) / 2` and `bx = 2 * ((s / 4) % 2) + (s % 2)`.
    /// The residual array is indexed by spec number, so a mask built straight
    /// from it names the wrong block: a block that carries levels is reported
    /// clean and a clean one reported coded, and the filter then skips an edge
    /// it should filter and filters one it should not. That is the defect this
    /// test was rewritten for - do not "fix" the numbering back.
    #[test]
    fn the_coefficient_mask_names_blocks_with_levels_not_groups_with_a_pattern_bit() {
        let mut residuals = reconstruct::Residuals::zero();
        // The twin's shape: pattern bits for groups 2 and 3, levels only in
        // group 3 - spec blocks 10, 11, 14 and 15.
        for blk in [10usize, 11, 14, 15] {
            residuals.set_luma_ac_scan(blk, &[3, -1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        }
        let mask = luma_coeff_mask(&residuals);
        // Spec blocks 10, 11, 14 and 15 are raster blocks 12, 13, 14 and 15.
        assert_eq!(
            mask,
            (1 << 12) | (1 << 13) | (1 << 14) | (1 << 15),
            "the mask is read in raster order, so spec blocks 10, 11, 14 and 15 must appear at raster 12, 13, 14 and 15: {mask:016b}"
        );
    }

    #[test]
    fn a_macroblock_with_no_levels_anywhere_has_no_blocks_in_the_mask() {
        let residuals = reconstruct::Residuals::zero();
        assert_eq!(luma_coeff_mask(&residuals), 0);
    }

    /// A bit writer, big-endian, for the fields a minimal stream needs.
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

        fn se(&mut self, v: i32) {
            let coded = if v <= 0 { (-v as u32) * 2 } else { (v as u32) * 2 - 1 };
            self.ue(coded);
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

    /// A 16x16, 4:2:0, baseline sequence: one macroblock per picture.
    fn sps_bytes() -> Vec<u8> {
        let mut w = W::new();
        w.u(66, 8); // profile_idc, baseline
        w.u(0, 8); // constraint flags
        w.u(30, 8); // level_idc
        w.ue(0); // sps id
        w.ue(0); // log2_max_frame_num_minus4
        w.ue(0); // pic_order_cnt_type
        w.ue(0); // log2_max_pic_order_cnt_lsb_minus4
        w.ue(1); // max_num_ref_frames
        w.bit(0); // gaps_in_frame_num_value_allowed_flag
        w.ue(0); // pic_width_in_mbs_minus1
        w.ue(0); // pic_height_in_map_units_minus1
        w.bit(1); // frame_mbs_only_flag
        w.bit(1); // direct_8x8_inference_flag
        w.bit(0); // frame_cropping_flag
        w.bit(0); // vui_parameters_present_flag
        w.rbsp()
    }

    fn pps_bytes() -> Vec<u8> {
        let mut w = W::new();
        w.ue(0); // pps id
        w.ue(0); // sps id
        w.bit(0); // entropy_coding_mode_flag, CAVLC
        w.bit(0); // bottom_field_pic_order_in_frame_present_flag
        w.ue(0); // num_slice_groups_minus1
        w.ue(0); // num_ref_idx_l0_default_active_minus1
        w.ue(0); // num_ref_idx_l1_default_active_minus1
        w.bit(0); // weighted_pred_flag
        w.u(0, 2); // weighted_bipred_idc
        w.se(0); // pic_init_qp_minus26
        w.se(0); // pic_init_qs_minus26
        w.se(0); // chroma_qp_index_offset
        w.bit(0); // deblocking_filter_control_present_flag
        w.bit(0); // constrained_intra_pred_flag
        w.bit(0); // redundant_pic_cnt_present_flag
        w.rbsp()
    }

    /// A P slice header followed by `mb_skip_run` and nothing else.
    fn p_slice_bytes(skip_run: u32) -> Vec<u8> {
        let mut w = W::new();
        w.ue(0); // first_mb_in_slice
        w.ue(0); // slice_type, P
        w.ue(0); // pps id
        w.u(1, 4); // frame_num, log2_max_frame_num = 4
        w.u(2, 4); // pic_order_cnt_lsb, log2_max_pic_order_cnt_lsb = 4
        w.bit(0); // num_ref_idx_active_override_flag
        w.bit(0); // ref_pic_list_modification_flag_l0
        w.bit(0); // adaptive_ref_pic_marking_mode_flag, nal_ref_idc = 2
        w.se(0); // slice_qp_delta
        w.ue(skip_run);
        w.rbsp()
    }

    #[test]
    fn a_skip_run_past_the_picture_is_refused_not_walked() {
        let sps = sps::parse(&sps_bytes()).expect("the sps parses");
        let pps = pps::parse(&pps_bytes()).expect("the pps parses");
        let rbsp = p_slice_bytes(1_000_000);
        let header = slice::parse(&rbsp, &sps, &pps, 1, 2).expect("the slice header parses");
        let mut dpb: Dpb<Frame> = Dpb::new(1, sps.log2_max_frame_num);
        dpb.insert(
            Buffered {
                frame_num: 0,
                poc: 0,
                idr: true,
                reference: true,
                long_term: None,
                payload: Frame::new(16, 16),
            },
            None,
        )
        .expect("the reference picture goes in");

        let e = decode_picture(&[(rbsp, header)], &sps, &pps, &dpb, LoopFilter::Off)
            .err()
            .expect("a skip run of a million macroblocks in a one-macroblock picture is refused");
        let text = e.to_string();
        assert!(
            text.contains("mb_skip_run runs past the last macroblock (1)"),
            "the guard inside the loop is what stops it: {text}"
        );
    }
}
