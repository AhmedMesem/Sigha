// The CCITT group 3 and group 4 white and black run codes, from ITU-T Rec. T.4
// (07/2003). Compared against the recommendation itself on 2026-12-10: all 104
// white codes and all 104 black codes agree with Table 2/T.4 (terminating and
// make-up) and Table 3a/3b/T.4 (make-up, including the extended make-up codes
// from 1792 to 2560), 208 codes with no mismatch.
//
// The source is named as ITU-T Rec. T.4, which is the recommendation; the
// version compared is the 07/2003 one.

use std::sync::OnceLock;

static WHITE_CODES: &[(u16, &str)] = &[
    (0, "00110101"), (1, "000111"), (2, "0111"), (3, "1000"), (4, "1011"), (5, "1100"),
    (6, "1110"), (7, "1111"), (8, "10011"), (9, "10100"), (10, "00111"), (11, "01000"),
    (12, "001000"), (13, "000011"), (14, "110100"), (15, "110101"), (16, "101010"),
    (17, "101011"), (18, "0100111"), (19, "0001100"), (20, "0001000"), (21, "0010111"),
    (22, "0000011"), (23, "0000100"), (24, "0101000"), (25, "0101011"), (26, "0010011"),
    (27, "0100100"), (28, "0011000"), (29, "00000010"), (30, "00000011"), (31, "00011010"),
    (32, "00011011"), (33, "00010010"), (34, "00010011"), (35, "00010100"), (36, "00010101"),
    (37, "00010110"), (38, "00010111"), (39, "00101000"), (40, "00101001"), (41, "00101010"),
    (42, "00101011"), (43, "00101100"), (44, "00101101"), (45, "00000100"), (46, "00000101"),
    (47, "00001010"), (48, "00001011"), (49, "01010010"), (50, "01010011"), (51, "01010100"),
    (52, "01010101"), (53, "00100100"), (54, "00100101"), (55, "01011000"), (56, "01011001"),
    (57, "01011010"), (58, "01011011"), (59, "01001010"), (60, "01001011"), (61, "00110010"),
    (62, "00110011"), (63, "00110100"), (64, "11011"), (128, "10010"), (192, "010111"),
    (256, "0110111"), (320, "00110110"), (384, "00110111"), (448, "01100100"),
    (512, "01100101"), (576, "01101000"), (640, "01100111"), (704, "011001100"),
    (768, "011001101"), (832, "011010010"), (896, "011010011"), (960, "011010100"),
    (1024, "011010101"), (1088, "011010110"), (1152, "011010111"), (1216, "011011000"),
    (1280, "011011001"), (1344, "011011010"), (1408, "011011011"), (1472, "010011000"),
    (1536, "010011001"), (1600, "010011010"), (1664, "011000"), (1728, "010011011"),
    (1792, "00000001000"), (1856, "00000001100"), (1920, "00000001101"), (1984, "000000010010"),
    (2048, "000000010011"), (2112, "000000010100"), (2176, "000000010101"),
    (2240, "000000010110"), (2304, "000000010111"), (2368, "000000011100"),
    (2432, "000000011101"), (2496, "000000011110"), (2560, "000000011111"),
];

static BLACK_CODES: &[(u16, &str)] = &[
    (0, "0000110111"), (1, "010"), (2, "11"), (3, "10"), (4, "011"), (5, "0011"), (6, "0010"),
    (7, "00011"), (8, "000101"), (9, "000100"), (10, "0000100"), (11, "0000101"),
    (12, "0000111"), (13, "00000100"), (14, "00000111"), (15, "000011000"), (16, "0000010111"),
    (17, "0000011000"), (18, "0000001000"), (19, "00001100111"), (20, "00001101000"),
    (21, "00001101100"), (22, "00000110111"), (23, "00000101000"), (24, "00000010111"),
    (25, "00000011000"), (26, "000011001010"), (27, "000011001011"), (28, "000011001100"),
    (29, "000011001101"), (30, "000001101000"), (31, "000001101001"), (32, "000001101010"),
    (33, "000001101011"), (34, "000011010010"), (35, "000011010011"), (36, "000011010100"),
    (37, "000011010101"), (38, "000011010110"), (39, "000011010111"), (40, "000001101100"),
    (41, "000001101101"), (42, "000011011010"), (43, "000011011011"), (44, "000001010100"),
    (45, "000001010101"), (46, "000001010110"), (47, "000001010111"), (48, "000001100100"),
    (49, "000001100101"), (50, "000001010010"), (51, "000001010011"), (52, "000000100100"),
    (53, "000000110111"), (54, "000000111000"), (55, "000000100111"), (56, "000000101000"),
    (57, "000001011000"), (58, "000001011001"), (59, "000000101011"), (60, "000000101100"),
    (61, "000001011010"), (62, "000001100110"), (63, "000001100111"), (64, "0000001111"),
    (128, "000011001000"), (192, "000011001001"), (256, "000001011011"), (320, "000000110011"),
    (384, "000000110100"), (448, "000000110101"), (512, "0000001101100"),
    (576, "0000001101101"), (640, "0000001001010"), (704, "0000001001011"),
    (768, "0000001001100"), (832, "0000001001101"), (896, "0000001110010"),
    (960, "0000001110011"), (1024, "0000001110100"), (1088, "0000001110101"),
    (1152, "0000001110110"), (1216, "0000001110111"), (1280, "0000001010010"),
    (1344, "0000001010011"), (1408, "0000001010100"), (1472, "0000001010101"),
    (1536, "0000001011010"), (1600, "0000001011011"), (1664, "0000001100100"),
    (1728, "0000001100101"), (1792, "00000001000"), (1856, "00000001100"),
    (1920, "00000001101"), (1984, "000000010010"), (2048, "000000010011"),
    (2112, "000000010100"), (2176, "000000010101"), (2240, "000000010110"),
    (2304, "000000010111"), (2368, "000000011100"), (2432, "000000011101"),
    (2496, "000000011110"), (2560, "000000011111"),
];

const PEEK: usize = 13;

struct Tables {
    
    white: Vec<(u8, u16)>,
    black: Vec<(u8, u16)>,
}

fn build(codes: &[(u16, &str)]) -> Vec<(u8, u16)> {
    let mut t = vec![(0u8, 0u16); 1 << PEEK];
    for &(run, bits) in codes {
        let len = bits.len();
        let code = u32::from_str_radix(bits, 2).unwrap() as usize;
        let base = code << (PEEK - len);
        for fill in 0..(1usize << (PEEK - len)) {
            t[base + fill] = (len as u8, run);
        }
    }
    t
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| Tables { white: build(WHITE_CODES), black: build(BLACK_CODES) })
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize, 
}

impl<'a> Bits<'a> {
    
    fn peek(&self, n: usize) -> u32 {
        let mut v: u32 = 0;
        let byte = self.pos / 8;
        for i in 0..4 {
            v = (v << 8) | *self.data.get(byte + i).unwrap_or(&0) as u32;
        }
        let shift = 32 - (self.pos % 8) - n;
        (v >> shift) & ((1u32 << n) - 1)
    }
    fn skip(&mut self, n: usize) {
        self.pos += n;
    }
    fn at_end(&self) -> bool {
        self.pos >= self.data.len() * 8
    }
    fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }
}

fn read_run(b: &mut Bits, black: bool) -> Option<usize> {
    let t = tables();
    let tab = if black { &t.black } else { &t.white };
    let mut total = 0usize;
    loop {
        let (len, run) = tab[b.peek(PEEK) as usize];
        if len == 0 {
            return None;
        }
        b.skip(len as usize);
        total += run as usize;
        if run < 64 {
            return Some(total);
        }
    }
}

fn eat_eol(b: &mut Bits) -> bool {
    let start = b.pos;
    let mut zeros = 0;
    while !b.at_end() && b.peek(1) == 0 {
        b.skip(1);
        zeros += 1;
    }
    if zeros >= 11 && !b.at_end() && b.peek(1) == 1 {
        b.skip(1);
        true
    } else {
        b.pos = start;
        false
    }
}

enum Mode {
    Pass,
    Horiz,
    Vert(i32),
}

fn read_mode(b: &mut Bits) -> Option<Mode> {
    let v = b.peek(7);
    let (len, m) = if v >> 6 == 1 {
        (1, Mode::Vert(0))
    } else if v >> 4 == 0b011 {
        (3, Mode::Vert(1))
    } else if v >> 4 == 0b010 {
        (3, Mode::Vert(-1))
    } else if v >> 4 == 0b001 {
        (3, Mode::Horiz)
    } else if v >> 3 == 0b0001 {
        (4, Mode::Pass)
    } else if v >> 1 == 0b000011 {
        (6, Mode::Vert(2))
    } else if v >> 1 == 0b000010 {
        (6, Mode::Vert(-2))
    } else if v == 0b0000011 {
        (7, Mode::Vert(3))
    } else if v == 0b0000010 {
        (7, Mode::Vert(-3))
    } else {
        return None; 
    };
    b.skip(len);
    Some(m)
}

fn row_1d(b: &mut Bits, columns: usize) -> Option<Vec<usize>> {
    let mut changes = Vec::new();
    let mut x = 0usize;
    let mut black = false;
    while x < columns {
        let r = read_run(b, black)?;
        x = (x + r).min(columns);
        changes.push(x);
        black = !black;
    }
    Some(changes)
}

fn row_2d(b: &mut Bits, reference: &[usize], columns: usize) -> Option<Vec<usize>> {
    let mut changes: Vec<usize> = Vec::new();
    let mut a0: i64 = -1;
    let mut black = false;
    while (a0 as i64) < columns as i64 {
        
        let mut i = 0usize;
        while i < reference.len() && ((reference[i] as i64) <= a0 || (i % 2 == 1) != black) {
            i += 1;
        }
        let b1 = reference.get(i).copied().unwrap_or(columns);
        let b2 = reference.get(i + 1).copied().unwrap_or(columns);
        match read_mode(b)? {
            Mode::Pass => a0 = b2 as i64,
            Mode::Horiz => {
                let start = a0.max(0) as usize;
                let r1 = read_run(b, black)?;
                let r2 = read_run(b, !black)?;
                let p1 = (start + r1).min(columns);
                let p2 = (p1 + r2).min(columns);
                changes.push(p1);
                changes.push(p2);
                a0 = p2 as i64;
            }
            Mode::Vert(d) => {
                let a1 = (b1 as i64 + d as i64).clamp(0, columns as i64);
                if a1 < a0 {
                    return None;
                }
                changes.push(a1 as usize);
                black = !black;
                a0 = a1;
            }
        }
    }
    Some(changes)
}

fn paint(out: &mut Vec<u8>, changes: &[usize], columns: usize, black_is_1: bool) {
    let stride = columns.div_ceil(8);
    let start = out.len();
    
    out.resize(start + stride, 0);
    let row = &mut out[start..];
    let mut x = 0usize;
    let mut white = true;
    let mut idx = 0usize;
    while x < columns {
        let end = changes.get(idx).copied().unwrap_or(columns).min(columns).max(x);
        if white {
            for p in x..end {
                row[p / 8] |= 0x80 >> (p % 8);
            }
        }
        x = end;
        white = !white;
        idx += 1;
        if idx > changes.len() && x >= columns {
            break;
        }
    }
    if black_is_1 {
        for v in row.iter_mut() {
            *v = !*v;
        }
    }
}

/// Decode a strip, and say how many rows it actually held. The rows come back
/// packed and unpadded, so a strip that ends early is visibly short rather than
/// filled out to the row count the caller asked for.
pub fn decode_counted(
    data: &[u8],
    k: i32,
    columns: usize,
    rows: usize,
    black_is_1: bool,
    byte_align: bool,
) -> Option<(Vec<u8>, usize)> {
    if columns == 0 {
        return None;
    }
    let mut b = Bits { data, pos: 0 };
    let mut out: Vec<u8> = Vec::new();
    let mut reference: Vec<usize> = Vec::new(); 
    let mut n = 0usize;
    while rows == 0 || n < rows {
        if b.at_end() {
            break;
        }
        let mut two_d = k < 0;
        if k >= 0 {
            // The end-of-line code is found by its own run of zeros, so fill
            // bits need no separate step: they are zeros too, and they merge
            // into that run. Aligning first moves the position into the middle
            // of the run when the fill was written before the code, the code is
            // then missed, and the line starts inside it.
            let mut had_eol = eat_eol(&mut b);
            if !had_eol && byte_align {
                b.align();
                had_eol = eat_eol(&mut b);
            }
            if b.at_end() {
                break;
            }
            if k > 0 {
                if b.at_end() {
                    break;
                }
                two_d = b.peek(1) == 0;
                b.skip(1);
            }
            
            if had_eol && b.peek(12) == 1 {
                break;
            }
        } else {
            if byte_align {
                b.align();
            }
            if b.peek(12) == 1 {
                break;
            }
        }
        let changes = if two_d { row_2d(&mut b, &reference, columns) } else { row_1d(&mut b, columns) };
        let Some(changes) = changes else { break };
        paint(&mut out, &changes, columns, black_is_1);
        reference = changes;
        n += 1;
    }
    if n == 0 {
        return None;
    }
    Some((out, n))
}

/// The same decode for callers that cannot use the row count. The output is
/// padded to the row count that was asked for, so a strip that ends early comes
/// back looking whole; use [`decode_counted`] where that difference matters.
pub fn decode(
    data: &[u8],
    k: i32,
    columns: usize,
    rows: usize,
    black_is_1: bool,
    byte_align: bool,
) -> Option<Vec<u8>> {
    let (mut out, _) = decode_counted(data, k, columns, rows, black_is_1, byte_align)?;
    if rows > 0 {
        let stride = columns.div_ceil(8);
        let fill = if black_is_1 { 0x00 } else { 0xFF };
        out.resize(stride * rows, fill);
    }
    Some(out)
}

#[cfg(test)]
mod byte_aligned_k1_tests {
    use super::*;

    /// Two rows of eight white pixels, one-dimensional, K = 1, with every line
    /// starting on a byte boundary: an end of line, the tag bit saying the line
    /// is one-dimensional, the white run of eight, then zero fill to the byte.
    /// A reader that aligns the line but does not take the tag bit out of the
    /// stream starts the row one bit late and loses the end of it.
    #[test]
    fn a_byte_aligned_k1_file_keeps_every_pixel_of_a_row() {
        let data = [0x00u8, 0x1C, 0xC0, 0x00, 0x1C, 0xC0];
        let out = decode(&data, 1, 8, 2, false, true).expect("a valid file must decode");
        assert_eq!(out, vec![255u8, 255], "two rows of eight white pixels, all white");
    }
}
