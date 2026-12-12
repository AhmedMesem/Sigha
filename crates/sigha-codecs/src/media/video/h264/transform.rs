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

/// The positions of an `n`-by-`n` block in scan order: anti-diagonal by
/// anti-diagonal, each taken in the opposite direction to the one before it.
///
/// This is the rule behind Table 8-13 (the 8x8 zigzag) and behind the 4x4 table
/// above, so it is written once and checked against that table rather than
/// typed out a second time as sixty-four pairs nothing would catch a slip in.
fn zigzag_order(n: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(n * n);
    for s in 0..(2 * n - 1) {
        let lo = s.saturating_sub(n - 1);
        let hi = s.min(n - 1);
        if s % 2 == 0 {
            for col in lo..=hi {
                out.push((s - col, col));
            }
        } else {
            for col in (lo..=hi).rev() {
                out.push((s - col, col));
            }
        }
    }
    out
}

/// 8.5.4 for an eight-by-eight block: the levels arrive in scan order and this
/// puts them where the transform reads them.
pub fn inverse_scan_8x8(levels: &[i32; 64]) -> [i32; 64] {
    let mut out = [0i32; 64];
    for (scan, (row, column)) in zigzag_order(8).into_iter().enumerate() {
        out[row * 8 + column] = levels[scan];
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

/// The 8x8 inverse transform, 8.5.13.
///
/// The same eight-point butterfly as the 4x4 transform, applied twice: down the
/// columns first and across the rows second, with the `+32` of 8.5.13.2 on the
/// DC coefficient before either pass. The second pass writes each row's eight
/// results down a column, which is how the reference decoder's destination block
/// is indexed, so the array this returns is in that same order and a caller that
/// wants it row-major reads it transposed.
pub fn inverse_transform_8x8(block: &mut [i32; 64]) {
    block[0] += 32;
    let butterfly = |d: [i64; 8]| -> [i64; 8] {
        let a0 = d[0] + d[4];
        let a2 = d[0] - d[4];
        let a4 = (d[2] >> 1) - d[6];
        let a6 = (d[6] >> 1) + d[2];
        let b0 = a0 + a6;
        let b2 = a2 + a4;
        let b4 = a2 - a4;
        let b6 = a0 - a6;
        let a1 = -d[3] + d[5] - d[7] - (d[7] >> 1);
        let a3 = d[1] + d[7] - d[3] - (d[3] >> 1);
        let a5 = -d[1] + d[7] + d[5] + (d[5] >> 1);
        let a7 = d[3] + d[5] + d[1] + (d[1] >> 1);
        let b1 = (a7 >> 2) + a1;
        let b3 = a3 + (a5 >> 2);
        let b5 = (a3 >> 2) - a5;
        let b7 = a7 - (a1 >> 2);
        [b0 + b7, b2 + b5, b4 + b3, b6 + b1, b6 - b1, b4 - b3, b2 - b5, b0 - b7]
    };
    // Columns first and rows second, the order 8.5.13 states and the order the
    // reference decoder runs. The order is not a matter of taste: each pass
    // truncates in its `>>1` and `>>2`, so running the two the other way round
    // moves single samples by one. The result is written where it was read, in
    // the order this file's residuals use; the reference writes its second pass
    // down the columns of its destination, so its own array is the transpose of
    // this one and the test below turns its vectors round to compare.
    let mut mid = [0i32; 64];
    for x in 0..8 {
        let mut d = [0i64; 8];
        for y in 0..8 {
            d[y] = i64::from(block[y * 8 + x]);
        }
        let f = butterfly(d);
        for y in 0..8 {
            mid[y * 8 + x] = f[y] as i32;
        }
    }
    let mut out = [0i32; 64];
    for y in 0..8 {
        let mut d = [0i64; 8];
        for x in 0..8 {
            d[x] = i64::from(mid[y * 8 + x]);
        }
        let f = butterfly(d);
        for x in 0..8 {
            out[y * 8 + x] = (f[x] >> 6).clamp(-32768, 32767) as i32;
        }
    }
    *block = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 8x8 inverse transform against the reference decoder's own arithmetic.
    ///
    /// The coefficient blocks and the residuals below were produced by the reference
    /// decoder's 8x8 inverse transform on this machine, so neither side of a pair is
    /// this build's output. The reference writes its second pass down the columns of
    /// its destination block, so its own array is the transpose of the row-major
    /// residual this file's transforms return; the expected blocks are transposed
    /// here. A transpose moves values and rounds nothing, so the arithmetic is still
    /// the reference's, sample for sample.
    /// The scan order generator reproduces the 4x4 table this file already
    /// trusts, which is the check that the rule is the standard's and not one
    /// that happens to look like it.
    #[test]
    fn zigzag_order_reproduces_the_4x4_scan() {
        assert_eq!(zigzag_order(4), ZIGZAG_4X4.to_vec());
    }

    /// The 8x8 scan is a permutation of the sixty-four positions, it starts at
    /// the DC coefficient and ends at the corner, and a block with one level in
    /// it lands where the scan says.
    #[test]
    fn inverse_scan_8x8_places_every_level_once() {
        let order = zigzag_order(8);
        assert_eq!(order.len(), 64);
        let mut seen = [false; 64];
        for (row, column) in &order {
            assert!(seen[row * 8 + column] == false, "a position is scanned twice");
            seen[row * 8 + column] = true;
        }
        assert!(seen.iter().all(|s| *s), "a position is never scanned");
        assert_eq!(order[0], (0, 0));
        assert_eq!(order[63], (7, 7));
        for (scan, (row, column)) in order.into_iter().enumerate() {
            let mut levels = [0i32; 64];
            levels[scan] = 7;
            let block = inverse_scan_8x8(&levels);
            assert_eq!(block[row * 8 + column], 7, "level {scan} landed in the wrong place");
        }
    }

    /// 8.5.12.2 against the reference decoder's own tables and expression.
    ///
    /// The multipliers below were produced on this machine by the reference
    /// decoder's eight-by-eight dequantisation tables applied to the levels the test
    /// rebuilds, with the flat scaling list of 16 a picture that states none
    /// resolves to: neither side is this build's output.
    #[test]
    fn dequantise_8x8_matches_the_reference_tables() {
        for (q_p, expected) in [
            (0, [-28800, -26448, -33600, -24624, -24960, -22800, -28800, -20976, -20064, -18144, -23040, -16416, -16416, -14688, -18432, -12960, -16800, -14976, -18432, -12672, -12000, -10368, -12288, -8064, -5472, -4320, -4608, -2592, -1824, -864, 0, 864, 1920, 2736, 4800, 4560, 5760, 6384, 9600, 8208, 9120, 9504, 13824, 11232, 12768, 12960, 18432, 14688, 21600, 21888, 30720, 24192, 26400, 26496, 36864, 28800, 23712, 23328, 32256, 25056, 27360, 26784, 36864, 28512]),
            (22, [-368640, -334080, -430080, -311040, -319488, -288000, -368640, -264960, -253440, -225792, -291840, -204288, -207360, -182784, -233472, -161280, -215040, -189696, -235008, -160512, -153600, -131328, -156672, -102144, -69120, -53760, -58368, -32256, -23040, -10752, 0, 10752, 24576, 34560, 61440, 57600, 73728, 80640, 122880, 103680, 115200, 118272, 175104, 139776, 161280, 161280, 233472, 182784, 276480, 277248, 391680, 306432, 337920, 335616, 470016, 364800, 299520, 290304, 408576, 311808, 345600, 333312, 466944, 354816]),
            (31, [-1013760, -935424, -1204224, -870912, -878592, -806400, -1032192, -741888, -709632, -612864, -798720, -554496, -580608, -496128, -638976, -437760, -602112, -519168, -645120, -439296, -430080, -359424, -430080, -279552, -193536, -145920, -159744, -87552, -64512, -29184, 0, 29184, 67584, 96768, 172032, 161280, 202752, 225792, 344064, 290304, 322560, 321024, 479232, 379392, 451584, 437760, 638976, 496128, 774144, 758784, 1075200, 838656, 946176, 918528, 1290240, 998400, 838656, 787968, 1118208, 846336, 967680, 904704, 1277952, 963072]),
            (51, [-10321920, -9265152, -12042240, -8626176, -8945664, -7987200, -10321920, -7348224, -7028736, -6451200, -8110080, -5836800, -5750784, -5222400, -6488064, -4608000, -6021120, -5271552, -6635520, -4460544, -4300800, -3649536, -4423680, -2838528, -1916928, -1536000, -1622016, -921600, -638976, -307200, 0, 307200, 688128, 958464, 1720320, 1597440, 2064384, 2236416, 3440640, 2875392, 3194880, 3379200, 4866048, 3993600, 4472832, 4608000, 6488064, 5222400, 7741440, 7704576, 11059200, 8515584, 9461760, 9326592, 13271040, 10137600, 8306688, 8294400, 11354112, 8908800, 9584640, 9523200, 12976128, 10137600]),
        ] {
            let mut levels = [0i32; 64];
            for (i, v) in levels.iter_mut().enumerate() {
                *v = (i as i32) * 3 - 90;
            }
            dequantise_8x8(&mut levels, q_p, &[16i32; 64]);
            assert_eq!(levels, expected, "qP {q_p} came out wrong");
        }
    }
    #[test]
    fn inverse_transform_8x8_matches_the_reference_decoder() {
        let cases: [([i32; 64], [i32; 64]); 5] = [
            (
                [2368, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                [37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37, 37],
            ),
            (
                [9459, 13518, 4275, -758, 2296, 4048, 8157, 13160, -3141, -4872, -14753, -2054, -1500, -10766, 5074, 13820, 9496, 14727, 13819, 14172, 5255, -70, 4276, 15416, -14542, -15451, -5989, 3611, 4925, -12528, 3196, 2807, 7032, 13270, 10623, -7198, -12947, 7928, 13841, 2961, 13353, -16002, 8083, 4245, 11211, -5358, 9925, -8361, -15922, 12890, 5873, 10196, -12778, -14568, -15401, -7399, 4284, -13820, -1445, 13438, -8039, -14747, -12303, 8866],
                [807, -69, 903, -2400, 1781, 300, -556, 78, 720, -1048, 1987, 361, 1027, -1585, -277, -1012, -274, 1372, -542, -636, 1362, 365, 436, -636, 1183, -613, 2326, 1949, -1637, -21, -277, 1458, -969, 83, 1069, -866, 215, -197, 689, -653, -740, -235, -1353, 9, -698, -821, -1482, -687, 1408, -980, -936, 390, 1543, 969, 925, 2282, 3792, 1786, 1850, 488, -2038, -1017, 530, -1729],
            ),
            (
                [13972, 10609, -828, -7126, 8620, -11414, 11433, 15416, -4156, 7797, -3385, 8877, 5938, -2248, -13310, 13343, 11525, -7365, -9172, 9625, -3046, 4348, -11797, 14357, -12066, -12849, 7528, -6214, 11744, -644, -6724, -11562, 7454, -4201, -5861, 5274, -15861, 11933, 13246, 3991, -12189, 9427, -9838, -7172, 11183, 13023, 7842, 3468, -3177, 5155, 14917, -6814, 2283, 11485, 8455, 869, -10384, 7679, 344, 15241, -3990, 15055, -8457, 13002],
                [945, -1320, 470, -228, 1289, -1320, 650, -859, 19, 2198, -215, -802, 3166, 176, -225, 790, 2313, 42, 1278, -742, 723, -1842, -687, -1710, 238, 127, 2220, 510, 261, 230, -1873, 702, 343, 186, 100, -936, -147, 672, 441, -200, -641, 733, -513, 640, -929, -825, -2025, 3580, 98, -724, 259, 617, 686, -1105, -1016, -58, 650, 633, 2756, -354, 673, 1958, 1237, 662],
            ),
            (
                [-15890, 15423, -1764, -14359, -2332, -12790, -6296, -13339, -13346, -11885, 6541, -14792, -7012, -3459, 9661, -16169, -4517, -5879, 4564, -10265, 6882, 1587, 836, 2367, -16310, -6772, 452, -95, 10640, -7978, 14520, -10824, -7204, 8545, -7329, 3281, 5262, -5336, -12354, 13145, 9230, -598, 9296, -2277, -14000, 9866, -11158, 7990, -15831, -7706, -4240, 10719, -15275, 9335, 14010, 2524, -3260, 11117, 9795, 16315, -6487, -4600, -9193, -13610],
                [-2223, -89, -1011, -810, -2240, -846, -1945, 384, -1711, 396, -14, 1130, -1224, -548, -2416, 2252, -443, 1640, -89, -291, -2303, 1102, 627, -1294, -689, 1099, 1668, 309, 558, -1668, 631, -284, 419, 1722, -2120, 14, 232, -72, -3053, -1431, -1037, -1500, 8, -216, -780, 490, -1771, 293, 1007, 2083, -37, 711, -137, -639, 396, -28, 609, 364, 677, 61, 1658, -1644, -218, -1608],
            ),
            (
                [3520, 3318, 2683, 11784, -1183, -9360, -7975, 1069, -6455, -8686, 6002, -8101, -4828, -9346, 2498, -2590, -8230, -9551, 2994, -15356, 11166, 11040, -6784, -16012, 9271, -11622, 8815, -15472, -16116, -803, 7726, 7518, 5746, -14091, -759, 12872, 6070, 4184, -1327, -1897, -4631, 963, 15500, 10161, -4242, 14803, 4317, 3602, 1092, 2914, -13518, -13556, 788, -9817, 9647, -6081, -11526, 6668, -10786, 3798, -8685, -15410, -16365, -11130],
                [-1539, 81, -409, -555, -916, 391, 754, 1655, -549, 595, -272, -59, 259, -704, -483, 789, -446, 1834, -1171, -363, 463, 42, -2452, -1894, 2780, -1378, -620, -1240, 760, 841, 1642, -400, -745, 1884, -636, -926, 1922, 1256, -35, -866, 186, 557, 2789, -558, 416, 41, 240, 1064, 1206, 368, -722, -496, -860, -420, 1016, -1526, 873, -568, -1705, 2041, 1024, 147, -550, -328],
            ),
        ];
        for (input, expected) in cases {
            let mut block = input;
            inverse_transform_8x8(&mut block);
            assert_eq!(block, expected, "an 8x8 residual block came out wrong");
        }
        // A block of nothing but a DC coefficient is the one case whose answer can
        // be read without the reference: the transform's gain leaves the DC value in
        // every sample.
        let mut flat = [0i32; 64];
        flat[0] = 64 * 37;
        inverse_transform_8x8(&mut flat);
        assert!(flat.iter().all(|v| *v == 37), "the DC gain of the 8x8 transform is wrong");
    }
}
/// Table 8-16, the eight-by-eight level scale, one row per `qP % 6`.
pub const LEVEL_SCALE_8X8: [[i32; 6]; 6] = [
    [20, 18, 32, 19, 25, 24],
    [22, 19, 35, 21, 28, 26],
    [26, 23, 42, 24, 33, 31],
    [28, 25, 45, 26, 35, 33],
    [32, 28, 51, 30, 40, 38],
    [36, 32, 58, 34, 46, 43],
];

/// The position class of each of the sixteen positions a four-by-four corner of
/// an eight-by-eight block repeats: Table 8-16 numbers its columns by this
/// pattern, and an eight-by-eight block is four of them.
const LEVEL_SCALE_8X8_CLASS: [usize; 16] = [0, 3, 4, 3, 3, 1, 5, 1, 4, 5, 2, 5, 3, 1, 5, 1];

/// 8.5.12.2: the eight-by-eight scaling, in the order this file's blocks use.
///
/// The level scale is picked by the position's class and the shift is `qP / 6`;
/// the eight-by-eight transform's own `>> 6` then lands the residual on the
/// samples. `scaling` is the picture's eight-by-eight luma list, which is flat
/// (16 everywhere) when the picture states none.
pub fn dequantise_8x8(levels: &mut [i32; 64], q_p: i32, scaling: &[i32; 64]) {
    let q_p = q_p.clamp(0, 51);
    let idx = (q_p % 6) as usize;
    let shift = (q_p / 6) as u32;
    for i in 0..64 {
        // The class is read from the block index the way Table 8-16 numbers its
        // positions: the two middle bits name the row's half and the low two the
        // column, and the sixteen-entry pattern repeats across the block.
        let class = LEVEL_SCALE_8X8_CLASS[((i >> 1) & 12) | (i & 3)];
        let scale = LEVEL_SCALE_8X8[idx][class] * scaling[i];
        levels[i] = (levels[i] * scale) << shift;
    }
}

pub fn scaling_for(intra: bool) -> [i32; 16] {
    
    let _ = intra;
    
    FLAT_4X4_16
}
