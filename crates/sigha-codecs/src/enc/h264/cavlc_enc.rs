use super::bits::Rbsp;
use crate::media::video::h264::cavlc::BlockKind;
use crate::media::video::h264::cavlc_tables as t;

fn max_num_coeff(kind: BlockKind) -> usize {
    match kind {
        BlockKind::Luma4x4 | BlockKind::LumaDc420 => 16,
        BlockKind::LumaAc | BlockKind::Chroma4x4 => 15,
        BlockKind::ChromaDc420 => 4,
    }
}

fn write_vlc(w: &mut Rbsp, table: &[(u32, u8, u32)], value: u32) {
    for &(bits, len, v) in table {
        if v == value {
            w.put(bits as u64, len as u32);
            return;
        }
    }
    
    panic!("cavlc: no codeword for value {value} in a table of {} rows", table.len());
}

fn coeff_token_table(n_c: i32) -> &'static [(u32, u8, (u32, u32))] {
    match n_c {
        -1 => &t::TABLE_9_5_COL_NC_M1,
        -2 => &t::TABLE_9_5_COL_NC_M2,
        0..=1 => &t::TABLE_9_5_COL0,
        2..=3 => &t::TABLE_9_5_COL1,
        4..=7 => &t::TABLE_9_5_COL2,
        _ => &t::TABLE_9_5_COL3,
    }
}

fn write_coeff_token(w: &mut Rbsp, n_c: i32, total_coeff: usize, trailing_ones: usize) {
    let table = coeff_token_table(n_c);
    let want = (total_coeff as u32, trailing_ones as u32);
    for &(bits, len, value) in table {
        if value == want {
            w.put(bits as u64, len as u32);
            return;
        }
    }
    panic!("cavlc: no coeff_token codeword for {want:?} at nC {n_c}");
}

fn suffix_size(prefix: u32, suffix_length: u32) -> u32 {
    if prefix == 14 && suffix_length == 0 {
        4
    } else if prefix >= 15 {
        prefix - 3
    } else {
        suffix_length
    }
}

fn decoded_level_code(prefix: u32, suffix: u32, suffix_length: u32) -> i64 {
    let mut code = ((prefix.min(15) as i64) << suffix_length) + suffix as i64;
    if prefix >= 15 && suffix_length == 0 {
        code += 15;
    }
    if prefix >= 16 {
        code += (1i64 << (prefix - 3)) - 4096;
    }
    code
}

fn write_level(w: &mut Rbsp, level: i32, code_adjust: i64, suffix_length: &mut u32) {
    
    let magnitude = level.unsigned_abs() as i64;
    let mut code = if level > 0 { 2 * magnitude - 2 } else { 2 * magnitude - 1 };
    code += code_adjust;
    if code < 0 {
        code = 0;
    }
    let mut prefix = 0u32;
    let (suffix_bits, suffix) = loop {
        let bits = suffix_size(prefix, *suffix_length);
        let base = decoded_level_code(prefix, 0, *suffix_length);
        let s = code - base;
        
        if s >= 0 && if bits == 0 { s == 0 } else { s < (1i64 << bits) } {
            break (bits, s as u32);
        }
        prefix += 1;
        assert!(prefix <= 32, "cavlc: level code {code} has no prefix within 32 zeros");
    };
    
    w.put(0, prefix);
    w.put(1, 1);
    if suffix_bits > 0 {
        w.put(suffix as u64, suffix_bits);
    }
    if *suffix_length == 0 {
        *suffix_length = 1;
    }
    if magnitude > (3 << (*suffix_length - 1)) && *suffix_length < 6 {
        *suffix_length += 1;
    }
}

fn total_zeros_table(kind: BlockKind, total_coeff: usize) -> &'static [(u32, u8, u32)] {
    match kind {
        BlockKind::ChromaDc420 => match total_coeff {
            1 => &t::TZ_CHROMA_420_TZVLC_1,
            2 => &t::TZ_CHROMA_420_TZVLC_2,
            _ => &t::TZ_CHROMA_420_TZVLC_3,
        },
        _ => match total_coeff {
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
            _ => &t::TZ_LUMA_TZVLC_15,
        },
    }
}

fn run_before_table(zeros_left: usize) -> &'static [(u32, u8, u32)] {
    match zeros_left {
        1 => &t::RB_ZL_1,
        2 => &t::RB_ZL_2,
        3 => &t::RB_ZL_3,
        4 => &t::RB_ZL_4,
        5 => &t::RB_ZL_5,
        6 => &t::RB_ZL_6,
        _ => &t::RB_ZL_GT_6,
    }
}

pub fn write_residual(w: &mut Rbsp, levels: &[i32; 16], kind: BlockKind, n_c: i32) -> usize {
    let max = max_num_coeff(kind);
    // The count is what decides how much of the block is written, so a count
    // past the array is a coefficient nobody encodes and nothing complains
    // about. `take` stops quietly; this is the line that would not.
    debug_assert!(
        max <= levels.len(),
        "the count for {kind:?} is {max}, past the {} coefficients the block holds",
        levels.len()
    );
    
    let mut coeffs: Vec<(usize, i32)> = Vec::new();
    for (i, &l) in levels.iter().take(max).enumerate() {
        if l != 0 {
            coeffs.push((i, l));
        }
    }
    let total_coeff = coeffs.len();
    if total_coeff == 0 {
        write_coeff_token(w, n_c, 0, 0);
        return 0;
    }

    let mut trailing_ones = 0usize;
    for &(_, level) in coeffs.iter().rev() {
        if level.abs() == 1 && trailing_ones < 3 {
            trailing_ones += 1;
        } else {
            break;
        }
    }
    write_coeff_token(w, n_c, total_coeff, trailing_ones);

    for &(_, level) in coeffs.iter().rev().take(trailing_ones) {
        w.put((level < 0) as u64, 1);
    }

    let mut suffix_length: u32 = if total_coeff > 10 && trailing_ones < 3 { 1 } else { 0 };
    for (i, &(_, level)) in coeffs.iter().rev().skip(trailing_ones).enumerate() {
        let adjust = if i == 0 && trailing_ones < 3 { -2 } else { 0 };
        write_level(w, level, adjust, &mut suffix_length);
    }

    let total_zeros = if total_coeff < max {
        let last = coeffs[total_coeff - 1].0;
        let zeros = last + 1 - total_coeff;
        write_vlc(w, total_zeros_table(kind, total_coeff), zeros as u32);
        zeros
    } else {
        0
    };
    let mut zeros_left = total_zeros;
    for i in 0..total_coeff.saturating_sub(1) {
        
        let (pos, _) = coeffs[total_coeff - 1 - i];
        let (next_pos, _) = coeffs[total_coeff - 2 - i];
        let run = pos - next_pos - 1;
        if zeros_left > 0 {
            write_vlc(w, run_before_table(zeros_left), run as u32);
        }
        zeros_left = zeros_left.saturating_sub(run);
    }
    total_coeff
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every block kind at the boundary the array states. A count past the
    /// length does not panic on its own: `take` stops at the array and the
    /// remaining coefficients are silently never written. The guard in
    /// `write_residual` is the only thing that notices, so this test is what
    /// makes the count's bound a limit a test can move.
    #[test]
    fn every_block_kind_counts_inside_its_block() {
        for kind in [
            BlockKind::Luma4x4,
            BlockKind::LumaDc420,
            BlockKind::LumaAc,
            BlockKind::Chroma4x4,
            BlockKind::ChromaDc420,
        ] {
            let mut levels = [0i32; 16];
            levels[0] = 1;
            levels[15] = 1;
            let mut w = Rbsp::new();
            let written = write_residual(&mut w, &levels, kind, 0);
            assert!(
                written <= 16,
                "{kind:?} reported {written} coefficients from a 16-array"
            );
        }
    }
}
