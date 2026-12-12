use super::cavlc_tables as t;
use super::nal::Rbsp;
use crate::media::util::{err, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    
    Luma4x4,
    
    LumaAc,
    
    Chroma4x4,
    
    ChromaDc420,
    
    LumaDc420,
}

impl BlockKind {
    fn max_num_coeff(self) -> usize {
        match self {
            BlockKind::Luma4x4 | BlockKind::LumaDc420 => 16,
            BlockKind::LumaAc | BlockKind::Chroma4x4 => 15,
            BlockKind::ChromaDc420 => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Residual {
    pub coeffs: [i32; 16],
    pub total_coeff: usize,
}

/// The most zero bits a CAVLC `level_prefix` may run before the stream is called
/// misaligned.
///
/// The reader shifts by `level_prefix - 3`, so this is the number the shift is
/// safe at: a prefix of 32 shifts a one by 29, and the widest suffix the reader
/// grows to is [`CAVLC_MAX_SUFFIX_LENGTH`]. `cavlc::level` refuses a prefix past
/// it, and `crates/burhan/tests/bounds.rs` proves at this number that the power
/// the shift multiplies by stays inside an `i64`.
pub const CAVLC_MAX_LEVEL_PREFIX: u32 = 32;

/// The widest `suffix_length` a CAVLC coefficient level carries.
///
/// The reader grows the suffix while a level needs it and stops here, so the
/// level code's first term is `15 << suffix_length`, at most `15 * 64`.
pub const CAVLC_MAX_SUFFIX_LENGTH: u32 = 6;

const _: () = assert!(CAVLC_MAX_LEVEL_PREFIX == 32);
const _: () = assert!(CAVLC_MAX_SUFFIX_LENGTH == 6);

fn read_vlc(rbsp: &mut Rbsp, table: &[(u32, u8, u32)]) -> Result<u32> {
    let mut acc = 0u32;
    for len in 1..=16u8 {
        acc = (acc << 1) | rbsp.u(1)?;
        for &(bits, blen, value) in table {
            if blen == len && bits == acc {
                return Ok(value);
            }
        }
    }
    err("h264: no CAVLC codeword matched in 16 bits, so the stream is corrupt or misaligned")
}

pub fn coeff_token(rbsp: &mut Rbsp, n_c: i32) -> Result<(usize, usize)> {
    let table: &[(u32, u8, (u32, u32))] = match n_c {
        -1 => &t::TABLE_9_5_COL_NC_M1,
        -2 => &t::TABLE_9_5_COL_NC_M2,
        0..=1 => &t::TABLE_9_5_COL0,
        2..=3 => &t::TABLE_9_5_COL1,
        4..=7 => &t::TABLE_9_5_COL2,
        _ => &t::TABLE_9_5_COL3,
    };
    let mut acc = 0u32;
    for len in 1..=16u8 {
        acc = (acc << 1) | rbsp.u(1)?;
        for &(bits, blen, value) in table {
            if blen == len && bits == acc {
                return Ok((value.0 as usize, value.1 as usize));
            }
        }
    }
    err("h264: no coeff_token codeword matched in 16 bits")
}

fn level(
    rbsp: &mut Rbsp,
    level_prefix: u32,
    suffix_length: &mut u32,
) -> Result<i32> {
    // The two bounds the arithmetic below needs, checked here rather than
    // assumed from the caller: `level_prefix - 3` is a shift count and
    // `suffix_length` is another, so a value past either bound is a shift the
    // i64 does not take. The caller's loop stops at the same numbers, and the
    // numbers live in `sigha_limits` so a proof can name them
    // (`crates/burhan/tests/bounds.rs`).
    if level_prefix > CAVLC_MAX_LEVEL_PREFIX {
        return err("h264: level_prefix is past the range the level arithmetic is proved for");
    }
    if *suffix_length > CAVLC_MAX_SUFFIX_LENGTH {
        return err("h264: suffix_length is past the range the level arithmetic is proved for");
    }

    let suffix_size = if level_prefix == 14 && *suffix_length == 0 {
        4
    } else if level_prefix >= 15 {
        level_prefix - 3
    } else {
        *suffix_length
    };
    let suffix = if suffix_size > 0 { rbsp.u(suffix_size)? } else { 0 };

    let mut level_code: i64 =
        ((level_prefix.min(15) as i64) << *suffix_length) + suffix as i64;
    if level_prefix >= 15 && *suffix_length == 0 {
        level_code += 15;
    }
    if level_prefix >= 16 {
        // The spec subtracts 4096 from the span a long prefix states. At a
        // prefix of 16 the span is 8192, so the subtraction never borrows; the
        // refusal says so instead of leaving it to be read off the shift.
        let span = 1i64 << (level_prefix - 3);
        if span < 4096 {
            return err("h264: the level prefix span is under the 4096 the spec subtracts");
        }
        level_code += span - 4096;
    }
    i32::try_from(level_code)
        .map_err(|_| crate::media::util::MediaError(format!("h264: coefficient level {level_code} does not fit i32")))
}

const MAX_COEFF_LEVEL: u32 = 1 << 15;

fn level_from_code(level_code: i64) -> Result<i32> {
    // The range check on the result happens after this returns, so the value has
    // to survive the conversion first: a truncated level would pass a comparison
    // against MAX_COEFF_LEVEL and then be written into the block.
    let v = if level_code % 2 == 0 {
        (level_code + 2) / 2
    } else {
        -(level_code + 1) / 2
    };
    i32::try_from(v)
        .map_err(|_| crate::media::util::MediaError(format!("h264: coefficient level {v} does not fit i32")))
}

pub fn residual_block(rbsp: &mut Rbsp, kind: BlockKind, n_c: i32) -> Result<Residual> {
    let max_num_coeff = kind.max_num_coeff();
    let (total_coeff, trailing_ones) = coeff_token(rbsp, n_c)?;
    if total_coeff > max_num_coeff {
        return err(format!(
            "h264: coeff_token gives {} coefficients in a block that holds {}",
            total_coeff, max_num_coeff
        ));
    }
    let mut out = Residual { coeffs: [0; 16], total_coeff };
    if total_coeff == 0 {
        return Ok(out);
    }

    for c in out.coeffs.iter_mut().take(trailing_ones) {
        let negative = rbsp.u(1)? == 1;
        *c = if negative { -1 } else { 1 };
    }

    let mut suffix_length: u32 = if total_coeff > 10 && trailing_ones < 3 { 1 } else { 0 };
    for (i, c) in out.coeffs.iter_mut().enumerate().take(total_coeff).skip(trailing_ones) {
        
        let mut level_prefix = 0u32;
        while rbsp.u(1)? == 0 {
            level_prefix += 1;
            if level_prefix > CAVLC_MAX_LEVEL_PREFIX {
                return err("h264: level_prefix ran past 32 zeros, so the stream is misaligned");
            }
        }
        let mut level_code = level(rbsp, level_prefix, &mut suffix_length)? as i64;
        
        if i == trailing_ones && trailing_ones < 3 {
            level_code += 2;
        }
        *c = level_from_code(level_code)?;
        
        if c.unsigned_abs() > MAX_COEFF_LEVEL {
            return err(format!(
                "h264: coefficient level {} is past the {MAX_COEFF_LEVEL} the transform can carry, so the stream is malformed",
                c
            ));
        }
        if suffix_length == 0 {
            suffix_length = 1;
        }
        if c.unsigned_abs() > (3 << (suffix_length - 1))
            && suffix_length < CAVLC_MAX_SUFFIX_LENGTH
        {
            suffix_length += 1;
        }
    }

    let levels = out.coeffs;

    let total_zeros = if total_coeff < max_num_coeff {
        let table: &[(u32, u8, u32)] = match kind {
            BlockKind::ChromaDc420 => match total_coeff {
                1 => &t::TZ_CHROMA_420_TZVLC_1,
                2 => &t::TZ_CHROMA_420_TZVLC_2,
                3 => &t::TZ_CHROMA_420_TZVLC_3,
                _ => return err("h264: chroma DC total_zeros index out of range"),
            },
            BlockKind::Luma4x4 | BlockKind::LumaAc | BlockKind::Chroma4x4 | BlockKind::LumaDc420 => {
                match total_coeff {
                    1 => &t::TZ_LUMA_TZVLC_1,
                    2 => &t::TZ_LUMA_TZVLC_2,
                    3 => &t::TZ_LUMA_TZVLC_3,
                    4 => &t::TZ_LUMA_TZVLC_4,
                    5 => &t::TZ_LUMA_TZVLC_5,
                    6 => &t::TZ_LUMA_TZVLC_6,
                    7 => &t::TZ_LUMA_TZVLC_7,
                    8 => &t::TZ_LUMA_TZVLC_8,
                    9 => &t::TZ_LUMA_TZVLC_9,
                    10 => &t::TZ_LUMA_TZVLC_10,
                    11 => &t::TZ_LUMA_TZVLC_11,
                    12 => &t::TZ_LUMA_TZVLC_12,
                    13 => &t::TZ_LUMA_TZVLC_13,
                    14 => &t::TZ_LUMA_TZVLC_14,
                    15 => &t::TZ_LUMA_TZVLC_15,
                    _ => return err("h264: luma total_zeros index out of range"),
                }
            }
        };
        read_vlc(rbsp, table)? as usize
    } else {
        0
    };
    if total_zeros > max_num_coeff - total_coeff {
        return err(format!(
            "h264: total_zeros {} cannot fit in {} coefficients",
            total_zeros, total_coeff
        ));
    }

    let mut runs = [0usize; 16];
    let mut zeros_left = total_zeros;
    for r in runs.iter_mut().take(total_coeff.saturating_sub(1)) {
        let run = if zeros_left > 0 {
            let table: &[(u32, u8, u32)] = match zeros_left {
                1 => &t::RB_ZL_1,
                2 => &t::RB_ZL_2,
                3 => &t::RB_ZL_3,
                4 => &t::RB_ZL_4,
                5 => &t::RB_ZL_5,
                6 => &t::RB_ZL_6,
                _ => &t::RB_ZL_GT_6,
            };
            read_vlc(rbsp, table)? as usize
        } else {
            0
        };
        if run > zeros_left {
            return err("h264: run_before exceeds the zeros left in the block");
        }
        zeros_left -= run;
        *r = run;
    }
    runs[total_coeff - 1] = zeros_left;

    out.coeffs = [0i32; 16];
    let mut coeff_num: i64 = -1;
    for j in 0..total_coeff {
        let i = total_coeff - 1 - j;
        coeff_num += runs[i] as i64 + 1;
        if coeff_num < 0 || coeff_num >= max_num_coeff as i64 {
            return err("h264: coefficient landed outside the block");
        }
        // The bounds check two lines above keeps this in 0..max_num_coeff.
        let at = usize::try_from(coeff_num)
            .expect("coeff_num was checked to be inside the block");
        out.coeffs[at] = levels[i];
    }
    Ok(out)
}
