


















use crate::pix::{Color, Pix};
use crate::base::deflate::crc::Crc32;
use crate::base::deflate::enc::Effort;
use crate::base::deflate::zlib::compress;
use crate::base::deflate::zlib::compress_with_effort;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];


fn color_type(c: Color) -> u8 {
    match c {
        Color::L8 | Color::L16 => 0,
        Color::Rgb8 | Color::Rgb16 => 2,
        Color::La8 | Color::La16 => 4,
        Color::Rgba8 | Color::Rgba16 => 6,
    }
}



fn sample_bytes(img: &Pix) -> Vec<u8> {
    match img {
        Pix::L8(b) => b.as_raw().to_vec(),
        Pix::La8(b) => b.as_raw().to_vec(),
        Pix::Rgb8(b) => b.as_raw().to_vec(),
        Pix::Rgba8(b) => b.as_raw().to_vec(),
        Pix::L16(b) => b.as_raw().iter().flat_map(|s| s.to_be_bytes()).collect(),
        Pix::La16(b) => b.as_raw().iter().flat_map(|s| s.to_be_bytes()).collect(),
        Pix::Rgb16(b) => b.as_raw().iter().flat_map(|s| s.to_be_bytes()).collect(),
        Pix::Rgba16(b) => b.as_raw().iter().flat_map(|s| s.to_be_bytes()).collect(),
    }
}



pub fn encode(img: &Pix) -> Vec<u8> {
    encode_full(img, None, None, Effort::Default)
}



pub fn encode_with_icc(img: &Pix, icc: Option<&[u8]>) -> Vec<u8> {
    encode_full(img, None, icc, Effort::Default)
}




pub fn encode_with_effort(img: &Pix, icc: Option<&[u8]>, effort: Effort) -> Vec<u8> {
    encode_full(img, None, icc, effort)
}




pub fn encode_with_filter(img: &Pix, filter: Option<u8>) -> Vec<u8> {
    encode_full(img, filter, None, Effort::Default)
}

fn encode_full(img: &Pix, filter: Option<u8>, icc: Option<&[u8]>, effort: Effort) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let color = img.color();
    let depth = if matches!(color, Color::L16 | Color::La16 | Color::Rgb16 | Color::Rgba16) { 16 } else { 8 };
    let bytes = sample_bytes(img);
    let bpp = color.channels() * (depth as usize / 8);
    let filtered = filter_rows(&bytes, w as usize, h as usize, bpp, filter);

    let mut out = Vec::with_capacity(filtered.len() / 2 + 128);
    out.extend_from_slice(&SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.push(depth);
    ihdr.push(color_type(color));
    ihdr.push(0); 
    ihdr.push(0); 
    ihdr.push(0); 
    chunk(&mut out, b"IHDR", &ihdr);
    if let Some(profile) = icc {
        
        
        
        let mut body = Vec::with_capacity(profile.len() / 2 + 16);
        body.extend_from_slice(b"ICC Profile\0");
        body.push(0);
        body.extend_from_slice(&compress(profile));
        chunk(&mut out, b"iCCP", &body);
    }
    chunk(&mut out, b"IDAT", &compress_with_effort(&filtered, &mut crate::base::deflate::Scratch::new(), effort));
    chunk(&mut out, b"IEND", &[]);
    out
}


pub fn save(img: &Pix, path: &str) -> Result<(), String> {
    let data = encode(img);
    crate::util::write_atomic(path, &data)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    let mut h = Crc32::new();
    h.update(kind);
    h.update(body);
    out.extend_from_slice(&h.finalize().to_be_bytes());
}


fn filter_rows(bytes: &[u8], w: usize, h: usize, bpp: usize, forced: Option<u8>) -> Vec<u8> {
    let row = w * bpp;
    let mut out = Vec::with_capacity((row + 1) * h);
    let zeros = vec![0u8; row];
    let mut prev: &[u8] = &zeros;
    let mut scratch = vec![0u8; row];
    for y in 0..h {
        let start = y * row;
        let cur = &bytes[start..start + row];
        let kind = match forced {
            Some(k) => {
                apply(k, cur, prev, bpp, &mut scratch);
                k
            }
            None => choose_filter(cur, prev, bpp, &mut scratch),
        };
        out.push(kind);
        out.extend_from_slice(&scratch);
        prev = cur;
    }
    out
}




fn choose_filter(cur: &[u8], prev: &[u8], bpp: usize, out: &mut [u8]) -> u8 {
    let mut best_cost = u64::MAX;
    let mut best = 0u8;
    for kind in [2u8, 1, 3, 4] {
        apply(kind, cur, prev, bpp, out);
        let cost = cost(out);
        if cost <= best_cost {
            best_cost = cost;
            best = kind;
            if cost == 0 {
                return best;
            }
        }
    }
    if best != 4 {
        apply(best, cur, prev, bpp, out);
    }
    best
}

fn cost(row: &[u8]) -> u64 {
    row.iter().map(|&b| (b as i8).unsigned_abs() as u64).sum()
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let pa = (p - a as i16).abs();
    let pb = (p - b as i16).abs();
    let pc = (p - c as i16).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}


fn apply(kind: u8, cur: &[u8], prev: &[u8], bpp: usize, out: &mut [u8]) {
    for i in 0..cur.len() {
        let a = if i >= bpp { cur[i - bpp] } else { 0 };
        let b = prev[i];
        let c = if i >= bpp { prev[i - bpp] } else { 0 };
        out[i] = cur[i].wrapping_sub(match kind {
            0 => 0,
            1 => a,
            2 => b,
            3 => ((a as u16 + b as u16) / 2) as u8,
            _ => paeth(a, b, c),
        });
    }
}

