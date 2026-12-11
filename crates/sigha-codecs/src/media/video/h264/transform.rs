use super::nal::Rbsp;
use crate::media::util::Result;

pub const FLAT_4X4_16: [i32; 16] = [16; 16];

/// The scaling lists a picture resolves to.
///
/// The syntax numbers them: 0 Intra Y, 1 Inter Y, 2 Intra Cb, 3 Intra Cr,
/// 4 Inter Cb, 5 Inter Cr for the 4x4 lists, then 0 and 1 for the 8x8 luma
/// lists. A factor of 16 is one: the default lists are flat, and a picture
/// that states none decodes exactly as it did before this type existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scaling {
    pub list4: [[i32; 16]; 6],
    pub list8: [[i32; 64]; 2],
}

impl Scaling {
    pub const FLAT: Scaling = Scaling { list4: [[16; 16]; 6], list8: [[16; 64]; 2] };
}

/// `scaling_list()`, 7.3.2.1.1.1.
///
/// A list is a run of deltas, each applied to the value before it, and a delta
/// that lands on zero ends the run: every entry after it repeats the last
/// value. A run whose *first* delta lands on zero is the default list, which
/// the standard states separately (`useDefaultScalingMatrixFlag`) and which is
/// flat in this representation, so it is filled with 16 rather than with the
/// 8 the loop would leave behind.
pub fn parse_scaling_list(r: &mut Rbsp, size: usize, out: &mut [i32]) -> Result<()> {
    let mut last = 8i32;
    let mut next = 8i32;
    let mut default = false;
    for (j, slot) in out.iter_mut().enumerate().take(size) {
        if next != 0 {
            let delta = r.se()?;
            next = (last + delta + 256) % 256;
            if j == 0 && next == 0 {
                default = true;
            }
        }
        *slot = if next == 0 { last } else { next };
        last = *slot;
    }
    if default {
        out.fill(16);
    }
    Ok(())
}

const ZIGZAG_4X4: [(usize, usize); 16] = [
    (0, 0),
    (0, 1),
    (1, 0),
    (2, 0),
    (1, 1),
    (0, 2),
    (0, 3),
    (1, 2),
    (2, 1),
    (3, 0),
    (3, 1),
    (2, 2),
    (1, 3),
    (2, 3),
    (3, 2),
    (3, 3),
];

pub fn inverse_scan_4x4(levels: &[i32; 16]) -> [i32; 16] {
    let mut out = [0i32; 16];
    for (scan, &(row, column)) in ZIGZAG_4X4.iter().enumerate() {
        out[row * 4 + column] = levels[scan];
    }
    out
}

pub fn inverse_scan_4x4_ac(levels: &[i32; 16]) -> [i32; 16] {
    let mut out = [0i32; 16];
    for scan in 1..16 {
        let (row, column) = ZIGZAG_4X4[scan];
        out[row * 4 + column] = levels[scan - 1];
    }
    out
}

fn norm_adjust_4x4(m: usize, pos: usize) -> i32 {
    
    const V: [[i32; 4]; 6] = [
        [10, 16, 13, 11],
        [11, 18, 14, 13],
        [13, 20, 16, 14],
        [14, 23, 18, 16],
        [16, 25, 20, 18],
        [18, 29, 23, 20],
    ];
    V[m][pos]
}

fn pos_class(i: usize) -> usize {
    let (x, y) = (i % 4, i / 4);
    match (x % 2, y % 2) {
        (0, 0) => 0,
        (1, 1) => 1,
        _ => 2,
    }
}

pub fn chroma_qp(qpi: i32, offset: i32) -> i32 {
    let qpi = (qpi + offset).clamp(0, 51);
    if qpi < 30 {
        qpi
    } else {
        
        const TABLE: [i32; 22] = [
            29, 30, 31, 32, 32, 33, 34, 34, 35, 35, 36, 36, 37, 37, 37, 38, 38, 38, 39, 39, 39, 39,
        ];
        let idx = (qpi - 30) as usize;
        TABLE[idx.min(TABLE.len() - 1)]
    }
}

pub fn dequantise(levels: &mut [i32; 16], q_p: i32, scaling: &[i32; 16]) {
    let q_p = q_p.clamp(0, 51);
    let m = (q_p % 6) as usize;
    let shift = q_p / 6;
    for i in 0..16 {
        let scale = scaling[i] * norm_adjust_4x4(m, pos_class(i));
        
        let value = levels[i] * scale;
        levels[i] = if q_p >= 24 {
            value << (shift - 4)
        } else {
            (value + (1 << (3 - shift))) >> (4 - shift)
        };
    }
}

pub fn dequantise_ac(levels: &mut [i32; 16], q_p: i32, scaling: &[i32; 16]) {
    let dc = levels[0];
    dequantise(levels, q_p, scaling);
    levels[0] = dc;
}

pub fn hadamard_luma_dc(dc: &mut [i32; 16]) {
    for y in 0..4 {
        let d = [dc[y * 4], dc[y * 4 + 1], dc[y * 4 + 2], dc[y * 4 + 3]];
        let e = [d[0] + d[2], d[0] - d[2], d[1] - d[3], d[1] + d[3]];
        let f = [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]];
        for x in 0..4 {
            dc[y * 4 + x] = f[x];
        }
    }
    for x in 0..4 {
        let d = [dc[x], dc[4 + x], dc[8 + x], dc[12 + x]];
        let e = [d[0] + d[2], d[0] - d[2], d[1] - d[3], d[1] + d[3]];
        let f = [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]];
        for y in 0..4 {
            dc[y * 4 + x] = f[y];
        }
    }
}

pub fn hadamard_chroma_dc(dc: &mut [i32; 4]) {
    let (c00, c01, c10, c11) = (dc[0], dc[1], dc[2], dc[3]);
    let (t00, t01, t10, t11) = (c00 + c10, c01 + c11, c00 - c10, c01 - c11);
    dc[0] = t00 + t01;
    dc[1] = t00 - t01;
    dc[2] = t10 + t11;
    dc[3] = t10 - t11;
}

pub fn scale_dc(values: &mut [i32], q_p: i32, scaling0: i32, shift: u32) {
    
    debug_assert!(
        shift == 5 || shift == 6,
        "the DC rescale is defined for the luma block (shift 6) and the chroma block (shift 5) only"
    );
    let q_p = q_p.clamp(0, 51);
    let m = (q_p % 6) as usize;
    let scale = scaling0 * norm_adjust_4x4(m, 0);
    let q = q_p / 6;
    let left = shift as i32;
    if q >= left {
        for v in values.iter_mut() {
            *v = (*v * scale) << (q - left);
        }
    } else {
        let down = (left - q) as u32;
        let round = shift == 6;
        for v in values.iter_mut() {
            let scaled = *v * scale;
            *v = if round {
                (scaled + (1 << (down - 1))) >> down
            } else {
                scaled >> down
            };
        }
    }
}

pub fn inverse_transform(block: &mut [i32; 16]) {
    
    for y in 0..4 {
        let d = [
            block[y * 4],
            block[y * 4 + 1],
            block[y * 4 + 2],
            block[y * 4 + 3],
        ];
        let e = [
            d[0] + d[2],
            d[0] - d[2],
            (d[1] >> 1) - d[3],
            d[1] + (d[3] >> 1),
        ];
        let f = [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]];
        for x in 0..4 {
            block[y * 4 + x] = f[x];
        }
    }
    
    for x in 0..4 {
        let d = [block[x], block[4 + x], block[8 + x], block[12 + x]];
        let e = [
            d[0] + d[2],
            d[0] - d[2],
            (d[1] >> 1) - d[3],
            d[1] + (d[3] >> 1),
        ];
        let f = [e[0] + e[3], e[1] + e[2], e[1] - e[2], e[0] - e[3]];
        for y in 0..4 {
            block[y * 4 + x] = (f[y] + 32) >> 6;
        }
    }
}

pub fn scaling_for(intra: bool) -> [i32; 16] {
    
    let _ = intra;
    
    FLAT_4X4_16
}
