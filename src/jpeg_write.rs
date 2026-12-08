










use crate::pix::{L8, Pix, Rgb8};

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];





















const MPEG_INTRA_QUANT: [u8; 64] = [
    8, 16, 19, 22, 26, 27, 29, 34, 16, 16, 22, 24, 27, 29, 34, 37, 19, 22, 26, 27, 29, 34, 34, 38,
    22, 22, 26, 27, 29, 34, 37, 40, 22, 26, 27, 29, 32, 35, 40, 48, 26, 27, 29, 32, 35, 40, 48, 51,
    26, 27, 29, 34, 38, 46, 56, 58, 27, 29, 35, 38, 46, 56, 58, 63,
];

const BITS_DC_LUM: [u8; 17] = [0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];

const VAL_DC_LUM: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const BITS_DC_CHROM: [u8; 17] = [0, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];

const VAL_DC_CHROM: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const BITS_AC_LUM: [u8; 17] = [0, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];

const VAL_AC_LUM: [u8; 162] = [
    1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35,
    66, 177, 193, 21, 82, 209, 240, 36, 51, 98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39,
    40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87,
    88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122,
    131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163,
    164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196,
    197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228,
    229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];

const BITS_AC_CHROM: [u8; 17] = [0, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119];

const VAL_AC_CHROM: [u8; 162] = [
    0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161,
    177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26,
    38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86,
    87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122,
    130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162,
    163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195,
    196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228,
    229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];



fn quality_scale(quality: u8) -> u32 {
    let q = quality.clamp(1, 100) as u32;
    if q < 50 {
        5000 / q
    } else {
        200 - q * 2
    }
}



fn quant_table(base: &[u8; 64], quality: u8) -> [u16; 64] {
    let scale = quality_scale(quality);
    let mut out = [0u16; 64];
    for i in 0..64 {
        let mut t = (base[i] as u32 * scale + 50) / 100;
        if t == 0 {
            t = 1;
        }
        if t > 255 {
            t = 255;
        }
        out[i] = t as u16;
    }
    out
}



fn huff_codes(bits: &[u8], vals: &[u8]) -> (Vec<u32>, Vec<u8>) {
    let mut code: u32 = 0;
    let mut k = 0usize;
    let mut codes = vec![0u32; 256];
    let mut sizes = vec![0u8; 256];
    for len in 1..=16u8 {
        for _ in 0..bits[len as usize] {
            let sym = vals[k] as usize;
            codes[sym] = code;
            sizes[sym] = len;
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    (codes, sizes)
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter {
    fn new() -> Self {
        BitWriter { out: Vec::new(), acc: 0, n: 0 }
    }
    fn put(&mut self, code: u32, size: u8) {
        for i in (0..size).rev() {
            self.acc = (self.acc << 1) | ((code >> i) & 1);
            self.n += 1;
            if self.n == 8 {
                let b = (self.acc & 0xff) as u8;
                self.out.push(b);
                if b == 0xff {
                    self.out.push(0x00); 
                }
                self.acc = 0;
                self.n = 0;
            }
        }
    }
    fn flush(&mut self) {
        while self.n != 0 {
            self.put(1, 1);
        }
    }
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.push((v >> 8) as u8);
    out.push((v & 0xff) as u8);
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.push(0xff);
    out.push(marker);
    put_u16(out, (body.len() + 2) as u16);
    out.extend_from_slice(body);
}





const CONST_BITS: i32 = 13;
const PASS1_BITS: i32 = 2;

const FIX_0_298631336: i32 = 2446;
const FIX_0_390180644: i32 = 3196;
const FIX_0_541196100: i32 = 4433;
const FIX_0_765366865: i32 = 6270;
const FIX_0_899976223: i32 = 7373;
const FIX_1_175875602: i32 = 9633;
const FIX_1_501321110: i32 = 12299;
const FIX_1_847759065: i32 = 15137;
const FIX_1_961570560: i32 = 16069;
const FIX_2_053119869: i32 = 16819;
const FIX_2_562915447: i32 = 20995;
const FIX_3_072711026: i32 = 25172;


#[inline]
fn descale(x: i32, n: i32) -> i32 {
    (x + (1 << (n - 1))) >> n
}

fn fdct_islow(d: &mut [i32; 64]) {
    
    for row in 0..8 {
        let p = row * 8;
        let tmp0 = d[p] + d[p + 7];
        let mut tmp7 = d[p] - d[p + 7];
        let tmp1 = d[p + 1] + d[p + 6];
        let mut tmp6 = d[p + 1] - d[p + 6];
        let tmp2 = d[p + 2] + d[p + 5];
        let mut tmp5 = d[p + 2] - d[p + 5];
        let tmp3 = d[p + 3] + d[p + 4];
        let mut tmp4 = d[p + 3] - d[p + 4];

        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;

        d[p] = (tmp10 + tmp11) << PASS1_BITS;
        d[p + 4] = (tmp10 - tmp11) << PASS1_BITS;

        let z1 = (tmp12 + tmp13) * FIX_0_541196100;
        d[p + 2] = descale(z1 + tmp13 * FIX_0_765366865, CONST_BITS - PASS1_BITS);
        d[p + 6] = descale(z1 + tmp12 * -FIX_1_847759065, CONST_BITS - PASS1_BITS);

        let z1 = tmp4 + tmp7;
        let z2 = tmp5 + tmp6;
        let z3 = tmp4 + tmp6;
        let z4 = tmp5 + tmp7;
        let z5 = (z3 + z4) * FIX_1_175875602;

        tmp4 *= FIX_0_298631336;
        tmp5 *= FIX_2_053119869;
        tmp6 *= FIX_3_072711026;
        tmp7 *= FIX_1_501321110;
        let z1 = z1 * -FIX_0_899976223;
        let z2 = z2 * -FIX_2_562915447;
        let z3 = z3 * -FIX_1_961570560;
        let z4 = z4 * -FIX_0_390180644;

        let z3 = z3 + z5;
        let z4 = z4 + z5;

        d[p + 7] = descale(tmp4 + z1 + z3, CONST_BITS - PASS1_BITS);
        d[p + 5] = descale(tmp5 + z2 + z4, CONST_BITS - PASS1_BITS);
        d[p + 3] = descale(tmp6 + z2 + z3, CONST_BITS - PASS1_BITS);
        d[p + 1] = descale(tmp7 + z1 + z4, CONST_BITS - PASS1_BITS);
    }

    
    for col in 0..8 {
        let tmp0 = d[col] + d[col + 56];
        let mut tmp7 = d[col] - d[col + 56];
        let tmp1 = d[col + 8] + d[col + 48];
        let mut tmp6 = d[col + 8] - d[col + 48];
        let tmp2 = d[col + 16] + d[col + 40];
        let mut tmp5 = d[col + 16] - d[col + 40];
        let tmp3 = d[col + 24] + d[col + 32];
        let mut tmp4 = d[col + 24] - d[col + 32];

        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;

        d[col] = descale(tmp10 + tmp11, PASS1_BITS);
        d[col + 32] = descale(tmp10 - tmp11, PASS1_BITS);

        let z1 = (tmp12 + tmp13) * FIX_0_541196100;
        d[col + 16] = descale(z1 + tmp13 * FIX_0_765366865, CONST_BITS + PASS1_BITS);
        d[col + 48] = descale(z1 + tmp12 * -FIX_1_847759065, CONST_BITS + PASS1_BITS);

        let z1 = tmp4 + tmp7;
        let z2 = tmp5 + tmp6;
        let z3 = tmp4 + tmp6;
        let z4 = tmp5 + tmp7;
        let z5 = (z3 + z4) * FIX_1_175875602;

        tmp4 *= FIX_0_298631336;
        tmp5 *= FIX_2_053119869;
        tmp6 *= FIX_3_072711026;
        tmp7 *= FIX_1_501321110;
        let z1 = z1 * -FIX_0_899976223;
        let z2 = z2 * -FIX_2_562915447;
        let z3 = z3 * -FIX_1_961570560;
        let z4 = z4 * -FIX_0_390180644;

        let z3 = z3 + z5;
        let z4 = z4 + z5;

        d[col + 56] = descale(tmp4 + z1 + z3, CONST_BITS + PASS1_BITS);
        d[col + 40] = descale(tmp5 + z2 + z4, CONST_BITS + PASS1_BITS);
        d[col + 24] = descale(tmp6 + z2 + z3, CONST_BITS + PASS1_BITS);
        d[col + 8] = descale(tmp7 + z1 + z4, CONST_BITS + PASS1_BITS);
    }
}




struct Recip {
    recip: u64,
    corr: u64,
    shift: i32,
}

fn compute_reciprocal(divisor: u32) -> Recip {
    if divisor <= 1 {
        return Recip { recip: 1, corr: 0, shift: -16 };
    }
    let b = 31 - divisor.leading_zeros() as i32; 
    let mut r = 16 + b;
    let mut fq = (1u64 << r) / divisor as u64;
    let fr = (1u64 << r) % divisor as u64;
    let mut c = (divisor / 2) as u64;
    if fr == 0 {
        fq >>= 1;
        r -= 1;
    } else if fr <= (divisor / 2) as u64 {
        c += 1;
    } else {
        fq += 1;
    }
    Recip { recip: fq, corr: c, shift: r - 16 }
}



fn divisors(q: &[u16; 64]) -> [Recip; 64] {
    std::array::from_fn(|i| compute_reciprocal((q[i] as u32) << 3))
}

fn quantize(ws: &[i32; 64], div: &[Recip; 64]) -> [i32; 64] {
    std::array::from_fn(|i| {
        let v = ws[i];
        let neg = v < 0;
        let t = v.unsigned_abs() as u64;
        let prod = ((t + div[i].corr) * div[i].recip) >> ((div[i].shift + 16) as u32);
        let out = prod as i32;
        if neg { -out } else { out }
    })
}




#[derive(Clone, Copy)]
enum Sym {
    Dc,
    Ac,
}






fn block_codes(block: &[i32; 64], pred: &mut i32, mut emit: impl FnMut(Sym, u8, u8, u32)) {
    let dcval = block[0];
    let diff = dcval - *pred;
    *pred = dcval;
    let mut t = diff.unsigned_abs();
    let mut size = 0u8;
    while t != 0 {
        size += 1;
        t >>= 1;
    }
    let v = if diff < 0 { diff - 1 } else { diff };
    let mask = if size == 0 { 0 } else { (1u32 << size) - 1 };
    emit(Sym::Dc, size, size, (v as u32) & mask);
    let mut run = 0usize;
    for k in 1..64 {
        let v = block[ZIGZAG[k]];
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            emit(Sym::Ac, 0xf0, 0, 0);
            run -= 16;
        }
        let mut t = v.unsigned_abs();
        let mut size = 0u8;
        while t != 0 {
            size += 1;
            t >>= 1;
        }
        let bits = if v < 0 { v - 1 } else { v };
        emit(Sym::Ac, ((run as u8) << 4) | size, size, (bits as u32) & ((1u32 << size) - 1));
        run = 0;
    }
    if run > 0 {
        emit(Sym::Ac, 0x00, 0, 0);
    }
}

fn encode_block(
    bw: &mut BitWriter,
    pred: &mut i32,
    block: &[i32; 64],
    dc: &(Vec<u32>, Vec<u8>),
    ac: &(Vec<u32>, Vec<u8>),
) {
    block_codes(block, pred, |kind, sym, size, bits| {
        let (codes, sizes) = match kind {
            Sym::Dc => dc,
            Sym::Ac => ac,
        };
        bw.put(codes[sym as usize], sizes[sym as usize]);
        if size > 0 {
            bw.put(bits, size);
        }
    });
}



#[derive(Clone, Debug)]
pub struct Options {
    
    
    
    
    
    
    
    
    
    
    
    pub quality: u8,
    
    pub subsample: bool,
    
    pub restart_interval: u16,
    
    
    
    pub icc: Option<Vec<u8>>,
    
    
    
    pub exif: Option<Vec<u8>>,
}

impl Default for Options {
    fn default() -> Self {
        Options { quality: 75, subsample: true, restart_interval: 0, icc: None, exif: None }
    }
}

struct Comp {
    data: Vec<u8>,
    w: usize,
    h: usize,
    hs: usize,
    vs: usize,
    
    tbl: usize,
}


fn color_planes(img: &Rgb8, subsample: bool) -> Vec<Comp> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut y = vec![0u8; w * h];
    let mut cb = vec![0u8; w * h];
    let mut cr = vec![0u8; w * h];
    for j in 0..h {
        for i in 0..w {
            let p = img.get_pixel(i as u32, j as u32);
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            
            let yy = (19595 * r + 38470 * g + 7471 * b + 32768) >> 16;
            let cbb = (-11059 * r - 21709 * g + 32768 * b + 8421375) >> 16;
            let crr = (32768 * r - 27439 * g - 5329 * b + 8421375) >> 16;
            y[j * w + i] = yy.clamp(0, 255) as u8;
            cb[j * w + i] = cbb.clamp(0, 255) as u8;
            cr[j * w + i] = crr.clamp(0, 255) as u8;
        }
    }
    let (cw, ch) = if subsample { (w.div_ceil(2), h.div_ceil(2)) } else { (w, h) };
    let cw_full = cw.div_ceil(8) * 8;
    let ch_full = ch.div_ceil(8) * 8;
    let mut cbs = vec![0u8; cw_full * ch_full];
    let mut crs = vec![0u8; cw_full * ch_full];
    let ds = |p: &[u8], i: usize, j: usize, bias: u32| -> u8 {
        let x0 = (2 * i).min(w - 1);
        let y0 = (2 * j).min(h - 1);
        let x1 = (2 * i + 1).min(w - 1);
        let y1 = (2 * j + 1).min(h - 1);
        ((p[y0 * w + x0] as u32 + p[y0 * w + x1] as u32 + p[y1 * w + x0] as u32
            + p[y1 * w + x1] as u32
            + bias)
            >> 2) as u8
    };
    for j in 0..ch {
        let mut bias = 1u32;
        for i in 0..cw {
            if subsample {
                cbs[j * cw_full + i] = ds(&cb, i, j, bias);
                crs[j * cw_full + i] = ds(&cr, i, j, bias);
                bias ^= 3;
            } else {
                cbs[j * cw_full + i] = cb[j * w + i];
                crs[j * cw_full + i] = cr[j * w + i];
            }
        }
    }
    
    
    
    
    
    for j in ch..ch_full {
        for i in 0..cw_full {
            if subsample {
                let (v, v2) = (
                    cbs[(ch - 1) * cw_full + i.min(cw - 1)],
                    crs[(ch - 1) * cw_full + i.min(cw - 1)],
                );
                cbs[j * cw_full + i] = v;
                crs[j * cw_full + i] = v2;
            } else {
                let x = i.min(w - 1);
                let y = j.min(h - 1);
                cbs[j * cw_full + i] = cb[y * w + x];
                crs[j * cw_full + i] = cr[y * w + x];
            }
        }
    }
    for j in 0..ch {
        for i in cw..cw_full {
            if subsample {
                let (v, v2) = (ds(&cb, i, j, 1), ds(&cr, i, j, 1));
                cbs[j * cw_full + i] = v;
                crs[j * cw_full + i] = v2;
            } else {
                cbs[j * cw_full + i] = cb[j * w + (w - 1)];
                crs[j * cw_full + i] = cr[j * w + (w - 1)];
            }
        }
    }
    let (hs, vs) = if subsample { (2, 2) } else { (1, 1) };
    vec![
        Comp { data: y, w, h, hs, vs, tbl: 0 },
        Comp { data: cbs, w: cw_full, h: ch_full, hs: 1, vs: 1, tbl: 1 },
        Comp { data: crs, w: cw_full, h: ch_full, hs: 1, vs: 1, tbl: 1 },
    ]
}

fn gray_planes(img: &L8) -> Vec<Comp> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    vec![Comp { data: img.as_raw().to_vec(), w, h, hs: 1, vs: 1, tbl: 0 }]
}







fn quant_block(c: &Comp, blk_x: usize, blk_y: usize, div: &[Recip; 64]) -> Option<[i32; 64]> {
    let bpl = c.w.div_ceil(8);
    let bpc = c.h.div_ceil(8);
    if blk_x >= bpl || blk_y >= bpc {
        return None;
    }
    let sx = blk_x.min(bpl - 1);
    let sy = blk_y.min(bpc - 1);
    let mut ws = [0i32; 64];
    for y in 0..8 {
        let py = (sy * 8 + y).min(c.h - 1);
        for x in 0..8 {
            let px = (sx * 8 + x).min(c.w - 1);
            ws[y * 8 + x] = c.data[py * c.w + px] as i32 - 128;
        }
    }
    fdct_islow(&mut ws);
    Some(quantize(&ws, div))
}







static FALLBACKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn fallback_count() -> u64 {
    FALLBACKS.load(std::sync::atomic::Ordering::Relaxed)
}



fn optimal_table(freq_in: &[u64; 256], std_bits: &[u8], std_vals: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut freq = [0u64; 257];
    freq[..256].copy_from_slice(freq_in);
    freq[256] = 1;
    let mut codesize = [0u8; 257];
    let mut others = [-1i32; 257];
    loop {
        let (mut c1, mut v1, mut c2, mut v2) = (-1i32, u64::MAX, -1i32, u64::MAX);
        for i in 0..257 {
            let f = freq[i];
            if f == 0 {
                continue;
            }
            if f <= v1 {
                v2 = v1;
                c2 = c1;
                v1 = f;
                c1 = i as i32;
            } else if f < v2 {
                v2 = f;
                c2 = i as i32;
            }
        }
        if c2 < 0 {
            break;
        }
        freq[c1 as usize] += freq[c2 as usize];
        freq[c2 as usize] = 0;
        let mut a = c1;
        codesize[a as usize] += 1;
        while others[a as usize] >= 0 {
            a = others[a as usize];
            codesize[a as usize] += 1;
        }
        others[a as usize] = c2;
        let mut b = c2;
        codesize[b as usize] += 1;
        while others[b as usize] >= 0 {
            b = others[b as usize];
            codesize[b as usize] += 1;
        }
    }
    
    
    let mut bits = [0i32; 258];
    for i in 0..257 {
        let n = codesize[i];
        if n > 0 {
            bits[n as usize] += 1;
        }
    }
    let mut i = 257;
    while i > 16 {
        while bits[i] > 0 {
            let mut j = i - 2;
            while j > 0 && bits[j] == 0 {
                j -= 1;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
        i -= 1;
    }
    
    
    
    
    
    
    
    let mut longest = 16;
    while longest > 0 && bits[longest] == 0 {
        longest -= 1;
    }
    if longest > 0 {
        bits[longest] -= 1;
    }
    let mut out_bits = vec![0u8; 17];
    for k in 1..=16 {
        out_bits[k] = bits[k] as u8;
    }
    
    
    
    let mut vals = Vec::new();
    for len in 1..=257u16 {
        for sym in 0..256usize {
            if codesize[sym] as u16 == len {
                vals.push(sym as u8);
            }
        }
    }
    
    
    
    let used: usize = out_bits[1..].iter().map(|b| *b as usize).sum();
    let forced = false;
    if forced || used != vals.len() {
        
        
        
        
        
        FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return (std_bits.to_vec(), std_vals.to_vec());
    }
    (out_bits, vals)
}













const LUMA_DC_CEILING: u16 = 16;

fn encode_planes(comps: &[Comp], w: usize, h: usize, opt: &Options) -> Vec<u8> {
    let mut qy = quant_table(&MPEG_INTRA_QUANT, opt.quality);
    qy[0] = qy[0].min(LUMA_DC_CEILING);
    let qc = quant_table(&MPEG_INTRA_QUANT, opt.quality);
    let color = comps.len() == 3;

    let mut out = Vec::new();
    out.extend_from_slice(&[0xff, 0xd8]); 
    
    let mut app0 = Vec::new();
    app0.extend_from_slice(b"JFIF\0");
    app0.extend_from_slice(&[1, 1, 0, 0, 1, 0, 1, 0, 0]);
    segment(&mut out, 0xe0, &app0);

    
    
    if let Some(block) = &opt.exif {
        if let Some(body) = crate::meta::jpeg_app1(block) {
            segment(&mut out, 0xe1, &body);
        }
    }

    
    
    
    if let Some(profile) = &opt.icc {
        for body in crate::meta::jpeg_icc_segments(profile) {
            segment(&mut out, 0xe2, &body);
        }
    }

    
    
    
    
    let divs: Vec<[Recip; 64]> = comps
        .iter()
        .map(|c| if c.tbl == 0 { divisors(&qy) } else { divisors(&qc) })
        .collect();
    let mut dc_freq = [[0u64; 256]; 2];
    let mut ac_freq = [[0u64; 256]; 2];
    {
        let mut pred = vec![0i32; comps.len()];
        let hmax = comps.iter().map(|c| c.hs).max().unwrap_or(1);
        let vmax = comps.iter().map(|c| c.vs).max().unwrap_or(1);
        let mx = w.div_ceil(8 * hmax);
        let my = h.div_ceil(8 * vmax);
        let mut mcu_count = 0usize;
        for by in 0..my {
            for bx in 0..mx {
                if opt.restart_interval > 0
                    && mcu_count > 0
                    && mcu_count % opt.restart_interval as usize == 0
                {
                    for p in pred.iter_mut() {
                        *p = 0;
                    }
                }
                mcu_count += 1;
                for (ci, c) in comps.iter().enumerate() {
                    let tbl = c.tbl as usize;
                    for vy in 0..c.vs {
                        for hx in 0..c.hs {
                            let mut flat = [0i32; 64];
                            let block = match quant_block(c, bx * c.hs + hx, by * c.vs + vy, &divs[ci]) {
                                Some(q) => q,
                                None => {
                                    
                                    flat[0] = pred[ci];
                                    flat
                                }
                            };
                            block_codes(&block, &mut pred[ci], |kind, sym, _, _| match kind {
                                Sym::Dc => dc_freq[tbl][sym as usize] += 1,
                                Sym::Ac => ac_freq[tbl][sym as usize] += 1,
                            });
                        }
                    }
                }
            }
        }
    }
    let (bits_dc_lum, val_dc_lum) = optimal_table(&dc_freq[0], &BITS_DC_LUM, &VAL_DC_LUM);
    let (bits_ac_lum, val_ac_lum) = optimal_table(&ac_freq[0], &BITS_AC_LUM, &VAL_AC_LUM);
    let (bits_dc_chrom, val_dc_chrom) = optimal_table(&dc_freq[1], &BITS_DC_CHROM, &VAL_DC_CHROM);
    let (bits_ac_chrom, val_ac_chrom) = optimal_table(&ac_freq[1], &BITS_AC_CHROM, &VAL_AC_CHROM);
    let dc_lum = huff_codes(&bits_dc_lum, &val_dc_lum);
    let ac_lum = huff_codes(&bits_ac_lum, &val_ac_lum);
    let dc_chrom = huff_codes(&bits_dc_chrom, &val_dc_chrom);
    let ac_chrom = huff_codes(&bits_ac_chrom, &val_ac_chrom);

    
    let mut dqt = Vec::new();
    dqt.push(0);
    for k in 0..64 {
        dqt.push(qy[ZIGZAG[k]] as u8);
    }
    if color {
        dqt.push(1);
        for k in 0..64 {
            dqt.push(qc[ZIGZAG[k]] as u8);
        }
    }
    segment(&mut out, 0xdb, &dqt);

    
    let mut sof = Vec::new();
    sof.push(8);
    put_u16(&mut sof, h as u16);
    put_u16(&mut sof, w as u16);
    sof.push(comps.len() as u8);
    for (i, c) in comps.iter().enumerate() {
        sof.push((i + 1) as u8);
        sof.push((((c.hs as u8) << 4) | c.vs as u8) as u8);
        sof.push(c.tbl as u8);
    }
    segment(&mut out, 0xc0, &sof);

    
    let mut dht = Vec::new();
    let mut table_set: Vec<(u8, u8, &[u8], &[u8])> = vec![
        (0, 0, &bits_dc_lum, &val_dc_lum),
        (1, 0, &bits_ac_lum, &val_ac_lum),
    ];
    if color {
        table_set.push((0, 1, &bits_dc_chrom, &val_dc_chrom));
        table_set.push((1, 1, &bits_ac_chrom, &val_ac_chrom));
    }
    for (cls, id, bits, vals) in table_set {
        dht.push((cls << 4) | id);
        dht.extend_from_slice(&bits[1..17]);
        dht.extend_from_slice(vals);
    }
    segment(&mut out, 0xc4, &dht);

    
    if opt.restart_interval > 0 {
        let mut dri = Vec::new();
        put_u16(&mut dri, opt.restart_interval);
        segment(&mut out, 0xdd, &dri);
    }

    
    let mut sos = Vec::new();
    sos.push(comps.len() as u8);
    for (i, c) in comps.iter().enumerate() {
        sos.push((i + 1) as u8);
        sos.push(((c.tbl as u8) << 4) | c.tbl as u8); 
    }
    sos.extend_from_slice(&[0, 63, 0]);
    segment(&mut out, 0xda, &sos);

    let hmax = comps.iter().map(|c| c.hs).max().unwrap_or(1);
    let vmax = comps.iter().map(|c| c.vs).max().unwrap_or(1);
    let mx = w.div_ceil(8 * hmax);
    let my = h.div_ceil(8 * vmax);

    let mut bw = BitWriter::new();
    let mut pred = vec![0i32; comps.len()];
    let mut rst = 0u8;
    let mut mcu_count = 0usize;

    for by in 0..my {
        for bx in 0..mx {
            if opt.restart_interval > 0
                && mcu_count > 0
                && mcu_count % opt.restart_interval as usize == 0
            {
                
                
                bw.flush();
                bw.out.push(0xff);
                bw.out.push(0xd0 | rst);
                rst = (rst + 1) & 7;
                for p in pred.iter_mut() {
                    *p = 0;
                }
            }
            mcu_count += 1;
            for (ci, c) in comps.iter().enumerate() {
                let (dc, ac) = if c.tbl == 0 {
                    (&dc_lum, &ac_lum)
                } else {
                    (&dc_chrom, &ac_chrom)
                };
                for vy in 0..c.vs {
                    for hx in 0..c.hs {
                        let blk_x = bx * c.hs + hx;
                        let blk_y = by * c.vs + vy;
                        
                        
                        
                        let bpl = c.w.div_ceil(8);
                        let bpc = c.h.div_ceil(8);
                        if blk_x >= bpl || blk_y >= bpc {
                            
                            
                            
                            let mut flat = [0i32; 64];
                            flat[0] = pred[ci];
                            encode_block(&mut bw, &mut pred[ci], &flat, dc, ac);
                            continue;
                        }
                        let q = quant_block(c, blk_x, blk_y, &divs[ci]).expect("checked above");
                        encode_block(&mut bw, &mut pred[ci], &q, dc, ac);
                    }
                }
            }
        }
    }
    bw.flush();
    out.extend_from_slice(&bw.out);
    out.extend_from_slice(&[0xff, 0xd9]); 
    out
}



pub fn encode(img: &Rgb8, quality: u8, subsample: bool) -> Vec<u8> {
    let opt = Options { quality, subsample, ..Options::default() };
    encode_rgb(img, &opt)
}

pub fn encode_rgb(img: &Rgb8, opt: &Options) -> Vec<u8> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    encode_planes(&color_planes(img, opt.subsample), w, h, opt)
}


pub fn encode_gray(img: &L8, opt: &Options) -> Vec<u8> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    encode_planes(&gray_planes(img), w, h, opt)
}







pub fn encode_image(img: &Pix, opt: &Options) -> Result<Vec<u8>, String> {
    if img.width() == 0 || img.height() == 0 {
        return Err(format!("a {} x {} picture has no pixels to write", img.width(), img.height()));
    }
    
    
    let flat = img.flatten_on_white();
    let bytes = match &flat {
        Pix::L8(g) => encode_gray(g, opt),
        other => encode_rgb(&other.to_rgb8(), opt),
    };
    if bytes.is_empty() {
        return Err("the encoder produced no bytes".to_string());
    }
    Ok(bytes)
}

