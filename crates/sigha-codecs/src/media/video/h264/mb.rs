use super::nal::Rbsp;
use crate::media::util::{err, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MbKind {
    
    Intra4x4,
    
    Intra16x16 { pred_mode: u32, chroma_cbp: u32, luma_cbp: u32 },
    
    Inter {
        partition: PPartition,
        mvd: Vec<(i32, i32)>,
        ref_idx: Vec<u32>,
        sub_types: Vec<u8>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PPartition {
    
    P16x16,
    
    P16x8,
    
    P8x16,
    
    P8x8,
}

impl PPartition {
    
    pub fn parts(self) -> usize {
        match self {
            PPartition::P16x16 => 1,
            PPartition::P16x8 | PPartition::P8x16 => 2,
            PPartition::P8x8 => 4,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            PPartition::P16x16 => "P_L0_16x16",
            PPartition::P16x8 => "P_L0_L0_16x8",
            PPartition::P8x16 => "P_L0_L0_8x16",
            PPartition::P8x8 => "P_8x8",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubPartition {
    pub x: usize,
    pub y: usize,
    pub across: usize,
    pub down: usize,
}

pub fn partition_rects(partition: PPartition, sub_types: &[u8]) -> Result<Vec<SubPartition>> {
    Ok(match partition {
        PPartition::P16x16 => vec![SubPartition { x: 0, y: 0, across: 4, down: 4 }],
        PPartition::P16x8 => vec![
            SubPartition { x: 0, y: 0, across: 4, down: 2 },
            SubPartition { x: 0, y: 2, across: 4, down: 2 },
        ],
        PPartition::P8x16 => vec![
            SubPartition { x: 0, y: 0, across: 2, down: 4 },
            SubPartition { x: 2, y: 0, across: 2, down: 4 },
        ],
        PPartition::P8x8 => {
            if sub_types.len() != 4 {
                return err(format!(
                    "h264: a P_8x8 macroblock carries four sub_mb_type values; this one carries {}",
                    sub_types.len()
                ));
            }
            let mut out = Vec::new();
            for (quadrant, st) in sub_types.iter().enumerate() {
                let (qx, qy) = ((quadrant % 2) * 2, (quadrant / 2) * 2);
                
                let (cols, rows) = match st {
                    0 => (1usize, 1usize),
                    1 => (1, 2),
                    2 => (2, 1),
                    3 => (2, 2),
                    other => {
                        return err(format!("h264: sub_mb_type {other} is outside Table 7-14 for 4:2:0"))
                    }
                };
                for ry in 0..rows {
                    for rx in 0..cols {
                        out.push(SubPartition {
                            x: qx + rx * (2 / cols),
                            y: qy + ry * (2 / rows),
                            across: 2 / cols,
                            down: 2 / rows,
                        });
                    }
                }
            }
            out
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Macroblock {
    pub kind: MbKind,
    
    pub intra4x4_modes: Vec<u32>,
    
    pub chroma_pred_mode: u32,
    
    pub qp_delta: i32,
    
    pub cbp_luma: u32,
    
    pub cbp_chroma: u32,
}

pub fn i_mb_type(mb_type: u32) -> Option<(u32, u32, u32)> {
    if mb_type == 0 {
        return None; 
    }
    let t = mb_type - 1;
    if t >= 24 {
        return None;
    }
    
    let pred_mode = t % 4;
    let chroma_cbp = (t / 4) % 3;
    let luma_cbp = (t / 12) * 15;
    Some((pred_mode, chroma_cbp, luma_cbp))
}

pub fn i_pcm_refused() -> String {
    "h264: this macroblock is I_PCM, which this build does not implement".to_string()
}

const ME_INTRA_420: [u8; 48] = [
    47, 31, 15, 0, 23, 27, 29, 30, 7, 11, 13, 14, 39, 43, 45, 46, 16, 3, 5, 10, 12, 19, 21, 26,
    28, 35, 37, 42, 44, 1, 2, 4, 8, 17, 18, 20, 24, 6, 9, 22, 25, 32, 33, 34, 36, 40, 38, 41,
];

const ME_INTER_420: [u8; 48] = [
    0, 16, 1, 2, 4, 8, 32, 3, 5, 10, 12, 15, 47, 7, 11, 13, 14, 6, 9, 31, 35, 37, 42, 44, 33, 34,
    36, 40, 39, 43, 45, 46, 17, 18, 20, 24, 19, 21, 26, 28, 23, 27, 29, 30, 22, 25, 38, 41,
];

fn cbp_me(code_num: u32, intra: bool) -> Result<u32> {
    let idx = code_num as usize;
    let table = if intra { &ME_INTRA_420[..] } else { &ME_INTER_420[..] };
    match table.get(idx) {
        Some(&v) => Ok(v as u32),
        None => err(format!(
            "h264: coded_block_pattern code {} is outside Table 9-4 for a {} macroblock",
            code_num,
            if intra { "intra" } else { "inter" }
        )),
    }
}

pub(crate) fn cbp_code(cbp: u32, intra: bool) -> Option<u32> {
    let table = if intra { &ME_INTRA_420[..] } else { &ME_INTER_420[..] };
    table
        .iter()
        .position(|&v| v as u32 == cbp)
        // The table is a fixed 52-entry lookup, so its index fits a u32.
        .map(|i| u32::try_from(i).expect("the cbp table has 52 entries"))
}

pub fn p_mb_type(mb_type: u32) -> Option<PPartition> {
    match mb_type {
        0 => Some(PPartition::P16x16),
        1 => Some(PPartition::P16x8),
        2 => Some(PPartition::P8x16),
        3 | 4 => Some(PPartition::P8x8),
        _ => None,
    }
}

fn sub_partitions(sub_mb_type: u8) -> Option<usize> {
    match sub_mb_type {
        0 => Some(1), 
        1 => Some(2), 
        2 => Some(2), 
        3 => Some(4), 
        _ => None,
    }
}

pub fn parse_i(rbsp: &mut Rbsp, chroma_array_type: u32, transform_8x8_mode: bool) -> Result<Macroblock> {
    let mb_type = rbsp.ue()?;
    
    if mb_type == 25 {
        return err(i_pcm_refused());
    }
    if mb_type > 25 {
        return err(format!(
            "h264: mb_type {} is outside the I-slice table, so this slice is not an I slice this build decodes",
            mb_type
        ));
    }
    parse_i_body(rbsp, mb_type, chroma_array_type, transform_8x8_mode)
}

fn parse_i_body(
    rbsp: &mut Rbsp,
    mb_type: u32,
    chroma_array_type: u32,
    transform_8x8_mode: bool,
) -> Result<Macroblock> {
    if mb_type == 25 {
        return err(i_pcm_refused());
    }
    if chroma_array_type != 1 {
        return err("h264: this build decodes 4:2:0 only, so a macroblock's chroma syntax is 4:2:0 syntax");
    }

    let mut intra4x4_modes = Vec::new();
    let (kind, chroma_pred_mode, cbp_luma, cbp_chroma) = if mb_type == 0 {
        // transform_size_8x8_flag comes before the prediction modes, because
        // it decides how many of them there are: an 8x8 luma transform states
        // four 8x8 modes and a 4x4 one states sixteen 4x4 modes. Reading it
        // late would read the modes out of step, so it is read here, and a
        // macroblock that sets it is refused at the bit that says so rather
        // than three syntax elements later.
        if transform_8x8_mode && rbsp.flag()? {
            return err(
                "h264: this macroblock codes an 8x8 luma transform (transform_size_8x8_flag is 1), and this build reconstructs the 4x4 transform only",
            );
        }
        for _ in 0..16 {
            let prev_flag = rbsp.flag()?;
            let mode = if prev_flag {
                
                255
            } else {
                rbsp.u(3)?
            };
            intra4x4_modes.push(mode);
        }
        let chroma = rbsp.ue()?;
        if chroma > 3 {
            return err(format!("h264: intra_chroma_pred_mode {} is outside 0..=3", chroma));
        }
        
        let cbp = cbp_me(rbsp.ue()?, true)?;
        (MbKind::Intra4x4, chroma, cbp & 0x0F, (cbp >> 4) & 0x03)
    } else {
        let (pred_mode, chroma_cbp, luma_cbp) = match i_mb_type(mb_type) {
            Some(v) => v,
            None => return err("h264: mb_type is outside the I-slice table"),
        };
        let chroma = rbsp.ue()?;
        if chroma > 3 {
            return err(format!("h264: intra_chroma_pred_mode {} is outside 0..=3", chroma));
        }
        (
            MbKind::Intra16x16 { pred_mode, chroma_cbp, luma_cbp },
            chroma,
            luma_cbp,
            chroma_cbp,
        )
    };

    let qp_delta = if cbp_luma != 0 || cbp_chroma != 0 || matches!(kind, MbKind::Intra16x16 { .. }) {
        rbsp.se()?
    } else {
        0
    };

    Ok(Macroblock { kind, intra4x4_modes, chroma_pred_mode, cbp_luma, cbp_chroma, qp_delta })
}

pub fn parse_p(
    rbsp: &mut Rbsp,
    chroma_array_type: u32,
    num_ref_idx_l0_active: u32,
) -> Result<Macroblock> {
    let mb_type = rbsp.ue()?;
    if chroma_array_type != 1 {
        return err("h264: this build decodes 4:2:0 only, so a macroblock's chroma syntax is 4:2:0 syntax");
    }
    
    if mb_type == 5 {
        return parse_i_body(rbsp, 0, chroma_array_type, false);
    }
    if (6..=30).contains(&mb_type) {
        // A P picture whose parameter set allows the 8x8 transform is refused
        // before its macroblocks are read (pps::check_supported), so the flag
        // is known to be clear here.
        return parse_i_body(rbsp, mb_type - 5, chroma_array_type, false);
    }
    let partition = match p_mb_type(mb_type) {
        Some(p) => p,
        None => {
            return err(format!(
                "h264: mb_type {} is outside the P-slice table this build decodes",
                mb_type
            ))
        }
    };

    let mut sub_types: Vec<u8> = Vec::new();
    if partition == PPartition::P8x8 {
        for _ in 0..4 {
            let st = rbsp.ue()?;
            if st > 3 {
                return err(format!(
                    "h264: sub_mb_type {} is outside Table 7-14 for 4:2:0",
                    st
                ));
            }
            sub_types.push(super::byte(st, "sub_mb_type")?);
        }
    }

    let n_parts = partition.parts();
    let mut ref_idx = vec![0u32; n_parts];
    if num_ref_idx_l0_active > 1 && mb_type != 4 {
        for r in ref_idx.iter_mut() {
            
            *r = rbsp.te(num_ref_idx_l0_active - 1)?;
        }
    }

    let mut mvd: Vec<(i32, i32)> = Vec::new();
    if partition == PPartition::P8x8 {
        for &st in &sub_types {
            let n = match sub_partitions(st) {
                Some(n) => n,
                None => return err(format!("h264: sub_mb_type {} is outside Table 7-14", st)),
            };
            for _ in 0..n {
                let x = rbsp.se()?;
                let y = rbsp.se()?;
                mvd.push((x, y));
            }
        }
    } else {
        for _ in 0..n_parts {
            let x = rbsp.se()?;
            let y = rbsp.se()?;
            mvd.push((x, y));
        }
    }

    let cbp = cbp_me(rbsp.ue()?, false)?;
    let cbp_luma = cbp & 0x0F;
    let cbp_chroma = (cbp >> 4) & 0x03;
    let qp_delta = if cbp_luma != 0 || cbp_chroma != 0 {
        rbsp.se()?
    } else {
        0
    };

    Ok(Macroblock {
        kind: MbKind::Inter { partition, mvd, ref_idx, sub_types },
        intra4x4_modes: Vec::new(),
        
        chroma_pred_mode: 0,
        cbp_luma,
        cbp_chroma,
        qp_delta,
    })
}
