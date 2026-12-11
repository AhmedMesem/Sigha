use crate::pix::{L8, Pix, Rgb8};

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

type Res<T> = Result<T, Error>;

fn err<T>(msg: impl Into<String>) -> Res<T> {
    Err(Error(msg.into()))
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    acc: u32,
    marker_hit: bool,
    
    padded: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], pos: usize) -> Bits<'a> {
        Bits {
            data,
            pos,
            bit: 0,
            acc: 0,
            marker_hit: false,
            padded: 0,
        }
    }

    fn starved(&self) -> bool {
        self.padded > 16
    }

    fn fill(&mut self) {
        while self.bit <= 24 {
            let b = match self.data.get(self.pos) {
                Some(b) => *b,
                None => {
                    self.acc |= 0u32 << (24 - self.bit);
                    self.padded += 1;
                    self.bit += 8;
                    continue;
                }
            };
            if b == 0xff {
                match self.data.get(self.pos + 1) {
                    Some(0x00) => {
                        self.pos += 2;
                        self.acc |= 0xffu32 << (24 - self.bit);
                        self.bit += 8;
                        continue;
                    }
                    Some(_) => {
                        self.marker_hit = true;
                        self.acc |= 0u32 << (24 - self.bit);
                        self.padded += 1;
                        self.bit += 8;
                        continue;
                    }
                    None => {
                        self.marker_hit = true;
                        self.acc |= 0u32 << (24 - self.bit);
                        self.padded += 1;
                        self.bit += 8;
                        continue;
                    }
                }
            }
            self.pos += 1;
            self.acc |= (b as u32) << (24 - self.bit);
            self.bit += 8;
        }
    }

    fn get(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.bit < n {
            self.fill();
        }
        let v = self.acc >> (32 - n);
        self.acc <<= n;
        self.bit -= n;
        v
    }

    fn get_bit(&mut self) -> u32 {
        self.get(1)
    }

    fn reset(&mut self, pos: usize) {
        self.pos = pos;
        self.bit = 0;
        self.acc = 0;
        self.marker_hit = false;
    }
}

#[derive(Clone)]
struct Huff {
    symbols: Vec<u8>,
    min_code: [i32; 17],
    max_code: [i32; 17],
    val_ptr: [i32; 17],
    
    look: Vec<(u8, u8)>,
}

impl Huff {
    fn new(counts_in: &[u8; 16], symbols: &[u8]) -> Huff {
        let mut counts = [0i32; 17];
        for i in 0..16 {
            counts[i + 1] = counts_in[i] as i32;
        }
        let mut code = 0i32;
        let mut min_code = [0i32; 17];
        let mut max_code = [-1i32; 17];
        let mut val_ptr = [0i32; 17];
        let mut k = 0i32;
        for l in 1..=16 {
            val_ptr[l] = k;
            min_code[l] = code;
            code += counts[l];
            k += counts[l];
            max_code[l] = code - 1;
            
            code <<= 1;
        }
        let mut look = vec![(0u8, 0u8); 1 << 9];
        let mut code = 0i32;
        let mut idx = 0usize;
        for (l, &n) in counts.iter().enumerate().take(17).skip(1) {
            for _ in 0..n {
                let sym = *symbols.get(idx).unwrap_or(&0);
                if l <= 9 {
                    let shift = 9 - l;
                    let base = (code as usize) << shift;
                    for i in 0..(1usize << shift) {
                        if base + i < look.len() {
                            look[base + i] = (sym, l as u8);
                        }
                    }
                }
                code += 1;
                idx += 1;
            }
            code <<= 1;
        }
        Huff {
            symbols: symbols.to_vec(),
            min_code,
            max_code,
            val_ptr,
            look,
        }
    }

    fn decode(&self, bits: &mut Bits) -> Res<u8> {
        if bits.bit < 16 {
            bits.fill();
        }
        let peek = bits.acc >> (32 - 9);
        let (sym, len) = self.look[peek as usize];
        if len != 0 {
            bits.acc <<= len as u32;
            bits.bit -= len as u32;
            return Ok(sym);
        }
        
        let mut code = 0i32;
        for l in 1..=16usize {
            code = (code << 1) | bits.get_bit() as i32;
            if self.max_code[l] >= 0 && code <= self.max_code[l] && code >= self.min_code[l] {
                let idx = (self.val_ptr[l] + (code - self.min_code[l])) as usize;
                return Ok(*self.symbols.get(idx).unwrap_or(&0));
            }
        }
        err("jpeg: bad Huffman code")
    }
}

#[derive(Clone, Default)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    td: usize,
    ta: usize,
    blocks_per_line: usize,
    blocks_per_col: usize,
    coeffs: Vec<i16>,
    width: usize,
    height: usize,
}

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

fn read_u16(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at + 2)?;
    Some(((b[0] as usize) << 8) | b[1] as usize)
}

pub fn sniff(data: &[u8]) -> bool {
    data.len() >= 3 && data[0] == 0xff && data[1] == 0xd8 && data[2] == 0xff
}

pub fn is_complete(data: &[u8]) -> bool {
    
    let mut pos = 2usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xff {
            return false;
        }
        let marker = data[pos + 1];
        if marker == 0xff {
            pos += 1;
            continue;
        }
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            pos += 2;
            continue;
        }
        let len = ((data[pos + 2] as usize) << 8) | data[pos + 3] as usize;
        pos += 2 + len;
        if marker == 0xda {
            
            return data[pos.min(data.len())..].windows(2).any(|w| w == [0xff, 0xd9]);
        }
    }
    false
}

pub fn is_progressive(data: &[u8]) -> bool {
    let mut pos = 2usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xff {
            return false;
        }
        let marker = data[pos + 1];
        if marker == 0xff {
            pos += 1;
            continue;
        }
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            pos += 2;
            continue;
        }
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return marker == 0xc2;
        }
        if marker == 0xda || marker == 0xd9 {
            return false;
        }
        let Some(len) = read_u16(data, pos + 2) else { return false };
        pos += 2 + len;
    }
    false
}

pub fn frame_shape(data: &[u8]) -> Option<(usize, Option<u8>)> {
    let mut pos = 2usize;
    let mut comps: Option<usize> = None;
    let mut adobe: Option<u8> = None;
    while pos + 4 <= data.len() {
        if data[pos] != 0xff {
            pos += 1;
            continue;
        }
        let marker = data[pos + 1];
        if marker == 0xd8 || marker == 0x01 || marker == 0x00 || (0xd0..=0xd7).contains(&marker) {
            pos += 2;
            continue;
        }
        if marker == 0xd9 || marker == 0xda {
            break;
        }
        
        let len = ((data[pos + 2] as usize) << 8) | data[pos + 3] as usize;
        let body = pos + 4;
        let end = pos + 2 + len;
        if len < 2 || end > data.len() {
            break;
        }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) && end >= body + 6 {
            comps = Some(data[body + 5] as usize);
        }
        if marker == 0xee && end >= body + 12 && &data[body..body + 5] == b"Adobe" {
            adobe = Some(data[body + 11]);
        }
        pos = end;
    }
    comps.map(|c| (c, adobe))
}

pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let mut pos = 2usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xff {
            pos += 1;
            continue;
        }
        let marker = data[pos + 1];
        if marker == 0xd8 || marker == 0x01 || marker == 0x00 || (0xd0..=0xd7).contains(&marker) {
            pos += 2;
            continue;
        }
        if marker == 0xd9 || marker == 0xda {
            return None;
        }
        let len = ((data[pos + 2] as usize) << 8) | data[pos + 3] as usize;
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            
            if pos + 9 > data.len() {
                return None;
            }
            let h = ((data[pos + 5] as u32) << 8) | data[pos + 6] as u32;
            let w = ((data[pos + 7] as u32) << 8) | data[pos + 8] as u32;
            return Some((w, h));
        }
        pos += 2 + len;
    }
    None
}

pub fn decode(data: &[u8]) -> Res<Pix> {
    if data.get(0..2) != Some(&[0xff, 0xd8]) {
        return err("jpeg: missing SOI");
    }
    if let Some((w, h)) = dimensions(data) {
        crate::util::check_pixels("jpeg", w, h).or_else(|m| err(m))?;
    }
    let mut pos = 2usize;
    let mut qt = [[0u16; 64]; 4];
    let mut dc_tables: Vec<Option<Huff>> = vec![None; 4];
    let mut ac_tables: Vec<Option<Huff>> = vec![None; 4];
    let mut comps: Vec<Component> = Vec::new();
    let mut width = 0usize;
    let mut height = 0usize;
    let mut progressive = false;
    let mut restart_interval = 0usize;
    let mut hmax = 1usize;
    let mut vmax = 1usize;
    let mut adobe_transform: Option<u8> = None;
    let mut frame_components = 0usize;
    let mut scan_count = 0usize;

    loop {
        
        while data.get(pos).copied() != Some(0xff) {
            pos += 1;
            if pos >= data.len() {
                break;
            }
        }
        while data.get(pos).copied() == Some(0xff) {
            pos += 1;
        }
        let marker = match data.get(pos) {
            Some(m) => *m,
            None => break,
        };
        pos += 1;
        match marker {
            
            0xd8 | 0x01 | 0x00 | 0xd0..=0xd7 => continue,
            0xd9 => break,
            _ => {}
        }
        let len = match read_u16(data, pos) {
            Some(l) => l,
            None => return err("jpeg: truncated segment"),
        };
        let body = pos + 2;
        let end = pos + len;
        if end > data.len() {
            return err("jpeg: segment runs past end of file");
        }
        match marker {
            0xdb => {
                
                let mut p = body;
                while p < end {
                    let pq_tq = data[p];
                    let precision = pq_tq >> 4;
                    let tq = (pq_tq & 15) as usize;
                    p += 1;
                    if tq >= 4 {
                        return err("jpeg: quantisation table index out of range");
                    }
                    for i in 0..64 {
                        let v = if precision == 0 {
                            let v = *data.get(p).ok_or(Error("jpeg: short DQT".into()))? as u16;
                            p += 1;
                            v
                        } else {
                            let v = read_u16(data, p).ok_or(Error("jpeg: short DQT".into()))? as u16;
                            p += 2;
                            v
                        };
                        qt[tq][ZIGZAG[i]] = v;
                    }
                }
            }
            0xc4 => {
                
                let mut p = body;
                while p < end {
                    let tc_th = data[p];
                    p += 1;
                    let mut counts = [0u8; 16];
                    let mut total = 0usize;
                    for slot in counts.iter_mut() {
                        *slot = *data.get(p).ok_or(Error("jpeg: short DHT".into()))?;
                        total += *slot as usize;
                        p += 1;
                    }
                    let symbols = data
                        .get(p..p + total)
                        .ok_or(Error("jpeg: short DHT symbols".into()))?
                        .to_vec();
                    p += total;
                    let table = Huff::new(&counts, &symbols);
                    let idx = (tc_th & 15) as usize;
                    if idx >= 4 {
                        return err("jpeg: Huffman table index out of range");
                    }
                    if tc_th >> 4 == 0 {
                        dc_tables[idx] = Some(table);
                    } else {
                        ac_tables[idx] = Some(table);
                    }
                }
            }
            0xc0 | 0xc1 | 0xc2 => {
                progressive = marker == 0xc2;
                
                if end < body + 6 {
                    return err("jpeg: frame segment shorter than its header");
                }
                let precision = data[body];
                if precision != 8 {
                    return err(format!("jpeg: unsupported sample precision {precision}"));
                }
                height = read_u16(data, body + 1).ok_or(Error("jpeg: short SOF".into()))?;
                width = read_u16(data, body + 3).ok_or(Error("jpeg: short SOF".into()))?;
                let n = data[body + 5] as usize;
                if end < body + 6 + 3 * n {
                    return err("jpeg: frame segment names components it does not carry");
                }
                frame_components = n;
                comps.clear();
                for i in 0..n {
                    let at = body + 6 + i * 3;
                    let h = (data[at + 1] >> 4) as usize;
                    let v = (data[at + 1] & 15) as usize;
                    if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                        return err(format!(
                            "jpeg: component {} names a sampling factor of {h} by {v}, and the format allows 1 to 4",
                            data[at]
                        ));
                    }
                    let c = Component {
                        id: data[at],
                        h,
                        v,
                        tq: (data[at + 2] & 3) as usize,
                        ..Default::default()
                    };
                    hmax = hmax.max(c.h);
                    vmax = vmax.max(c.v);
                    comps.push(c);
                }
                for c in comps.iter_mut() {
                    c.blocks_per_line = (width * c.h).div_ceil(8 * hmax);
                    c.blocks_per_col = (height * c.v).div_ceil(8 * vmax);
                    c.width = c.blocks_per_line * 8;
                    c.height = c.blocks_per_col * 8;
                    c.coeffs = vec![0i16; c.width * c.height];
                }
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return err(format!("jpeg: unsupported SOF marker 0x{marker:02x}"))
            }
            0xdd => {
                restart_interval = read_u16(data, body).ok_or(Error("jpeg: short DRI".into()))?;
            }
            0xee => {
                
                if end >= body + 12 && &data[body..body + 5] == b"Adobe" {
                    adobe_transform = Some(data[body + 11]);
                }
            }
            0xda => {
                
                if end < body + 1 {
                    return err("jpeg: scan segment shorter than its header");
                }
                let n = data[body] as usize;
                if end < body + 4 + 2 * n {
                    return err("jpeg: scan segment names components it does not carry");
                }
                let mut scan: Vec<usize> = Vec::new();
                for i in 0..n {
                    let at = body + 1 + i * 2;
                    let id = data[at];
                    let tables = data[at + 1];
                    let idx = comps
                        .iter()
                        .position(|c| c.id == id)
                        .ok_or(Error("jpeg: scan names an unknown component".into()))?;
                    comps[idx].td = (tables >> 4) as usize;
                    comps[idx].ta = (tables & 15) as usize;
                    scan.push(idx);
                }
                let ss = data[body + 1 + n * 2] as usize;
                let se = data[body + 2 + n * 2] as usize;
                let ah = data[body + 3 + n * 2] >> 4;
                let al = data[body + 3 + n * 2] & 15;
                let scan_start = end;
                let next = if progressive {
                    decode_progressive_scan(
                        Entropy { data, start: scan_start, dc: &dc_tables, ac: &ac_tables, restart_interval },
                        Refine { ss, se, ah, al },
                        &scan,
                        &mut comps,
                    )?
                } else {
                    decode_baseline_scan(
                        Entropy { data, start: scan_start, dc: &dc_tables, ac: &ac_tables, restart_interval },
                        &scan,
                        &mut comps,
                    )?
                };
                pos = next;
                scan_count += 1;
                
                continue;
            }
            0xe0..=0xef | 0xfe => {}
            _ => {}
        }
        pos = end;
    }

    if comps.is_empty() || width == 0 || height == 0 {
        return err("jpeg: no frame");
    }
    let _ = (frame_components, scan_count);

    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(comps.len());
    for c in comps.iter() {
        let mut plane = vec![0u8; c.width * c.height];
        let q = &qt[c.tq];
        let mut block = [0i32; 64];
        for by in 0..c.blocks_per_col {
            for bx in 0..c.blocks_per_line {
                let base = by * 8 * c.width + bx * 8;
                for i in 0..64 {
                    block[i] = c.coeffs[base + (i / 8) * c.width + (i % 8)] as i32 * q[i] as i32;
                }
                idct_8x8(&mut block);
                for y in 0..8 {
                    for x in 0..8 {
                        
                        let v = (block[y * 8 + x] + 128).clamp(0, 255) as u8;
                        plane[(by * 8 + y) * c.width + bx * 8 + x] = v;
                    }
                }
            }
        }
        planes.push(plane);
    }

    assemble(&planes, &comps, width, height, hmax, vmax, adobe_transform)
}

/// The entropy-coded scan every MCU of a scan is read from: the bytes, where the
/// scan starts, the tables it decodes through, and how often it restarts. These
/// five were positional parameters of both scan decoders and are one thing.
struct Entropy<'a> {
    data: &'a [u8],
    start: usize,
    dc: &'a [Option<Huff>],
    ac: &'a [Option<Huff>],
    restart_interval: usize,
}

/// The band a progressive scan refines and how far the previous scan got: the
/// four numbers a refinement carries, which the sequential scan does not have.
struct Refine {
    ss: usize,
    se: usize,
    ah: u8,
    al: u8,
}

/// A plane being upsampled: its samples, the stride they are laid out at, and
/// the width and height that are actually written. The stride and the width
/// differ whenever the plane is cropped, which is the pair this used to take as
/// two positional parameters.
struct Plane<'a> {
    p: &'a [u8],
    stride: usize,
    w: usize,
    h: usize,
}

/// How a component is sampled against the frame: its own factors and the
/// frame's maximum. The ratio of the two is the upsampling, so a wrong one here
/// stretches the chroma across the picture.
struct Sampling {
    h: usize,
    v: usize,
    hmax: usize,
    vmax: usize,
}

fn decode_baseline_scan(
    entropy: Entropy<'_>,
    scan: &[usize],
    comps: &mut [Component],
) -> Res<usize> {
    let Entropy { data, start, dc, ac, restart_interval } = entropy;
    let mut bits = Bits::new(data, start);
    
    let (mcu_cols, mcu_rows) = if scan.len() == 1 {
        let c = &comps[scan[0]];
        (c.blocks_per_line, c.blocks_per_col)
    } else {
        (
            comps.iter().map(|c| (c.blocks_per_line + c.h - 1) / c.h.max(1)).max().unwrap_or(1),
            comps.iter().map(|c| (c.blocks_per_col + c.v - 1) / c.v.max(1)).max().unwrap_or(1),
        )
    };
    let mut dc_pred = vec![0i32; comps.len()];
    let mut mcu_count = 0usize;
    for my in 0..mcu_rows {
        for mx in 0..mcu_cols {
            if restart_interval > 0 && mcu_count > 0 && mcu_count.is_multiple_of(restart_interval) {
                
                bits.reset(bits.pos);
                while bits.pos + 1 < data.len() {
                    if data[bits.pos] == 0xff && (0xd0..=0xd7).contains(&data[bits.pos + 1]) {
                        bits.pos += 2;
                        break;
                    }
                    bits.pos += 1;
                }
                bits.reset(bits.pos);
                for p in dc_pred.iter_mut() {
                    *p = 0;
                }
            }
            mcu_count += 1;
            for &ci in scan {
                
                if ci >= comps.len() {
                    return err("jpeg: scan names a component the frame does not carry");
                }
                
                let (h, v) = if scan.len() == 1 { (1, 1) } else { (comps[ci].h, comps[ci].v) };
                let (td, ta) = (comps[ci].td, comps[ci].ta);
                let (bpl, bpc, cw) = (comps[ci].blocks_per_line, comps[ci].blocks_per_col, comps[ci].width);
                
                let dct = dc.get(td).and_then(|t| t.as_ref()).ok_or(Error("jpeg: missing DC table".into()))?;
                let act = ac.get(ta).and_then(|t| t.as_ref()).ok_or(Error("jpeg: missing AC table".into()))?;
                for by in 0..v {
                    for bx in 0..h {
                        let blk_x = mx * h + bx;
                        let blk_y = my * v + by;
                        if blk_x >= bpl || blk_y >= bpc {
                            
                            decode_block(&mut bits, dct, act, &mut dc_pred[ci], |_, _| {})?;
                            continue;
                        }
                        let base = blk_y * 8 * cw + blk_x * 8;
                        decode_block(&mut bits, dct, act, &mut dc_pred[ci], |i, val| {
                            comps[ci].coeffs[base + (i / 8) * comps[ci].width + (i % 8)] = val;
                        })?;
                    }
                }
            }
        }
    }
    Ok(bits.pos)
}

fn decode_block<F: FnMut(usize, i16)>(
    bits: &mut Bits,
    dc: &Huff,
    ac: &Huff,
    pred: &mut i32,
    mut put: F,
) -> Res<()> {
    let t = dc.decode(bits)? as u32;
    
    if t > 11 {
        return err(format!(
            "jpeg: a DC Huffman symbol of {t} bits, and the most a coefficient may take is 11"
        ));
    }
    let diff = if t == 0 {
        0
    } else {
        let v = bits.get(t) as i32;
        if v < (1 << (t - 1)) {
            v - (1 << t) + 1
        } else {
            v
        }
    };
    *pred += diff;
    put(0, *pred as i16);
    let mut k = 1usize;
    while k < 64 {
        let rs = ac.decode(bits)?;
        let r = (rs >> 4) as usize;
        let s = (rs & 15) as u32;
        if s == 0 {
            if r == 15 {
                k += 16;
                continue;
            }
            break;
        }
        k += r;
        if k > 63 {
            break;
        }
        let v = bits.get(s) as i32;
        let v = if v < (1 << (s - 1)) {
            v - (1 << s) + 1
        } else {
            v
        };
        put(ZIGZAG[k], v as i16);
        k += 1;
    }
    Ok(())
}

fn decode_progressive_scan(
    entropy: Entropy<'_>,
    refine: Refine,
    scan: &[usize],
    comps: &mut [Component],
) -> Res<usize> {
    let Entropy { data, start, dc, ac, restart_interval } = entropy;
    let Refine { ss, se, ah, al } = refine;
    let mut bits = Bits::new(data, start);
    let (mcu_cols, mcu_rows) = if scan.len() == 1 {
        let c = &comps[scan[0]];
        (c.blocks_per_line, c.blocks_per_col)
    } else {
        (
            comps.iter().map(|c| (c.blocks_per_line + c.h - 1) / c.h.max(1)).max().unwrap_or(1),
            comps.iter().map(|c| (c.blocks_per_col + c.v - 1) / c.v.max(1)).max().unwrap_or(1),
        )
    };
    let mut dc_pred = vec![0i32; comps.len()];
    let mut mcu = 0usize;
    let mut eob_run = 0i32;
    for my in 0..mcu_rows {
        for mx in 0..mcu_cols {
            if restart_interval > 0 && mcu > 0 && mcu.is_multiple_of(restart_interval) {
                while bits.pos + 1 < data.len() {
                    if data[bits.pos] == 0xff && (0xd0..=0xd7).contains(&data[bits.pos + 1]) {
                        bits.pos += 2;
                        break;
                    }
                    bits.pos += 1;
                }
                bits.reset(bits.pos);
                for p in dc_pred.iter_mut() {
                    *p = 0;
                }
                eob_run = 0;
            }
            if bits.starved() {
                return err("jpeg: truncated entropy data");
            }
            mcu += 1;
            for &ci in scan {
                let (h, v) = (comps[ci].h, comps[ci].v);
                let (td, ta) = (comps[ci].td, comps[ci].ta);
                let (bpl, bpc) = (comps[ci].blocks_per_line, comps[ci].blocks_per_col);
                
                let blocks = if scan.len() == 1 { 1 } else { h * v };
                for b in 0..blocks {
                    let (bx, by) = if scan.len() == 1 {
                        (mx, my)
                    } else {
                        (mx * h + b % h, my * v + b / h)
                    };
                    
                    let in_range = bx < bpl && by < bpc;
                    let base = by * 8 * comps[ci].width + bx * 8;
                    if ss == 0 {
                        
                        let dct = dc.get(td).and_then(|t| t.as_ref()).ok_or(Error("jpeg: missing DC table".into()))?;
                        if ah == 0 {
                            let t = dct.decode(&mut bits)? as u32;
                            let diff = if t == 0 {
                                0
                            } else {
                                let v = bits.get(t) as i32;
                                if v < (1 << (t - 1)) {
                                    v - (1 << t) + 1
                                } else {
                                    v
                                }
                            };
                            
                            dc_pred[ci] += diff;
                            if in_range {
                                comps[ci].coeffs[base] = (dc_pred[ci] as i16) << al;
                            }
                        } else if bits.get_bit() == 1
                            && in_range {
                                comps[ci].coeffs[base] |= (1i16) << al;
                            }
                    } else {
                        if !in_range {
                            continue;
                        }
                        let act = ac.get(ta).and_then(|t| t.as_ref()).ok_or(Error("jpeg: missing AC table".into()))?;
                        if ah == 0 {
                            let mut k = ss;
                            while k <= se && k < 64 {
                                if eob_run > 0 {
                                    eob_run -= 1;
                                    break;
                                }
                                let rs = act.decode(&mut bits)?;
                                let r = (rs >> 4) as usize;
                                let s = (rs & 15) as u32;
                                if s == 0 {
                                    if r == 15 {
                                        k += 16;
                                        continue;
                                    }
                                    eob_run = (1 << r) - 1;
                                    if r > 0 {
                                        eob_run += bits.get(r as u32) as i32;
                                    }
                                    break;
                                }
                                k += r;
                                if k > 63 {
                                    break;
                                }
                                let v = bits.get(s) as i32;
                                let v = if v < (1 << (s - 1)) {
                                    v - (1 << s) + 1
                                } else {
                                    v
                                };
                                comps[ci].coeffs[base + (ZIGZAG[k] / 8) * comps[ci].width
                                    + (ZIGZAG[k] % 8)] = (v as i16) << al;
                                k += 1;
                            }
                        } else {
                            
                            let p1: i16 = 1i16 << al;
                            let m1: i16 = -1i16 << al;
                            let width = comps[ci].width;
                            let mut k = ss;
                            let mut eob = eob_run;
                            if eob == 0 {
                                while k <= se && k < 64 {
                                    let rs = act.decode(&mut bits)?;
                                    let mut r = (rs >> 4) as i32;
                                    let mut s: i16 = (rs & 15) as i16;
                                    if s != 0 {
                                        if s != 1 {
                                            return err("jpeg: bad refinement code");
                                        }
                                        s = if bits.get_bit() == 1 { p1 } else { m1 };
                                    } else if r != 15 {
                                        eob = 1 << r;
                                        if r > 0 {
                                            eob += bits.get(r as u32) as i32;
                                        }
                                        break;
                                    }
                                    loop {
                                        let idx = ZIGZAG[k.min(63)];
                                        let at = base + (idx / 8) * width + (idx % 8);
                                        let coef = comps[ci].coeffs[at];
                                        if coef != 0 {
                                            if bits.get_bit() == 1 && (coef & p1) == 0 {
                                                comps[ci].coeffs[at] =
                                                    if coef >= 0 { coef + p1 } else { coef + m1 };
                                            }
                                        } else {
                                            r -= 1;
                                            if r < 0 {
                                                break;
                                            }
                                        }
                                        k += 1;
                                        if k > se || k >= 64 {
                                            break;
                                        }
                                    }
                                    if s != 0 && k < 64 {
                                        let idx = ZIGZAG[k];
                                        let at = base + (idx / 8) * width + (idx % 8);
                                        comps[ci].coeffs[at] = s;
                                    }
                                    k += 1;
                                }
                            }
                            if eob > 0 {
                                while k <= se && k < 64 {
                                    let idx = ZIGZAG[k];
                                    let at = base + (idx / 8) * width + (idx % 8);
                                    let coef = comps[ci].coeffs[at];
                                    if coef != 0 && bits.get_bit() == 1 && (coef & p1) == 0 {
                                        comps[ci].coeffs[at] = if coef >= 0 { coef + p1 } else { coef + m1 };
                                    }
                                    k += 1;
                                }
                                eob -= 1;
                            }
                            eob_run = eob;
                        }
                    }
                }
            }
        }
    }
    Ok(bits.pos)
}

fn assemble(
    planes: &[Vec<u8>],
    comps: &[Component],
    width: usize,
    height: usize,
    hmax: usize,
    vmax: usize,
    adobe_transform: Option<u8>,
) -> Res<Pix> {
    if planes.len() == 1 {
        let c = &comps[0];
        let mut out = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                out.push(planes[0][y * c.width + x]);
            }
        }
        return Ok(Pix::L8(
            L8::from_raw(width as u32, height as u32, out)
                .ok_or(Error("jpeg: buffer size".into()))?,
        ));
    }
    if planes.len() == 4 {
        return assemble_cmyk(planes, comps, width, height, hmax, vmax, adobe_transform);
    }
    if planes.len() != 3 {
        return err(format!("jpeg: unsupported channel count {}", planes.len()));
    }
    let rgb_out = adobe_transform == Some(0);
    let mut out = vec![0u8; width * height * 3];
    let mut rows: Vec<Vec<u8>> = Vec::with_capacity(3);
    for (i, c) in comps.iter().enumerate() {
        let cw = (width * c.h).div_ceil(hmax);
        let ch = (height * c.v).div_ceil(vmax);
        rows.push(upsample_rows(
            Plane { p: &planes[i], stride: c.width, w: cw, h: ch },
            (width, height),
            Sampling { h: c.h, v: c.v, hmax, vmax },
        ));
    }
    for y in 0..height {
        for x in 0..width {
            let p = y * width + x;
            let (r, g, b) = if rgb_out {
                (rows[0][p], rows[1][p], rows[2][p])
            } else {
                ycbcr_to_rgb(rows[0][p], rows[1][p], rows[2][p])
            };
            out[p * 3] = r;
            out[p * 3 + 1] = g;
            out[p * 3 + 2] = b;
        }
    }
    Ok(Pix::Rgb8(
        Rgb8::from_raw(width as u32, height as u32, out)
            .ok_or(Error("jpeg: buffer size".into()))?,
    ))
}

fn assemble_cmyk(
    planes: &[Vec<u8>],
    comps: &[Component],
    width: usize,
    height: usize,
    hmax: usize,
    vmax: usize,
    adobe_transform: Option<u8>,
) -> Res<Pix> {
    let mut rows: Vec<Vec<u8>> = Vec::with_capacity(4);
    for (i, c) in comps.iter().enumerate() {
        let cw = (width * c.h).div_ceil(hmax);
        let ch = (height * c.v).div_ceil(vmax);
        rows.push(upsample_rows(
            Plane { p: &planes[i], stride: c.width, w: cw, h: ch },
            (width, height),
            Sampling { h: c.h, v: c.v, hmax, vmax },
        ));
    }
    let ycck = adobe_transform == Some(2);
    
    let invert = ycck || adobe_transform == Some(0);
    let mut out = vec![0u8; width * height * 3];
    for p in 0..width * height {
        let (c, m, y, k) = if ycck {
            let (r, g, b) = ycbcr_to_rgb(rows[0][p], rows[1][p], rows[2][p]);
            (r, g, b, 255 - rows[3][p])
        } else if invert {
            (255 - rows[0][p], 255 - rows[1][p], 255 - rows[2][p], 255 - rows[3][p])
        } else {
            (rows[0][p], rows[1][p], rows[2][p], rows[3][p])
        };
        let mix = |v: u8| -> u8 {
            let t = (255 - v as u32) * (255 - k as u32);
            ((t + 127) / 255) as u8
        };
        out[p * 3] = mix(c);
        out[p * 3 + 1] = mix(m);
        out[p * 3 + 2] = mix(y);
    }
    Ok(Pix::Rgb8(
        Rgb8::from_raw(width as u32, height as u32, out)
            .ok_or(Error("jpeg: buffer size".into()))?,
    ))
}

fn upsample_rows(plane: Plane<'_>, out: (usize, usize), sampling: Sampling) -> Vec<u8> {
    let Plane { p: plane, stride: plane_width, w: plane_w, h: plane_h } = plane;
    let (out_width, out_height) = out;
    let Sampling { h, v, hmax, vmax } = sampling;
    let hx = hmax / h;
    let vx = vmax / v;
    
    let plane_height = plane_h.min((plane.len() / plane_width.max(1)).max(1));
    let plane_w = plane_w.min(plane_width).max(1);
    let s = |row: usize, x: usize| -> i32 {
        plane[row.min(plane_height - 1) * plane_width + x.min(plane_w - 1)] as i32
    };
    if hx == 1 && vx == 1 {
        let mut out = Vec::with_capacity(out_width * out_height);
        for y in 0..out_height {
            let row = &plane[(y.min(plane_height - 1)) * plane_width..];
            let take = out_width.min(plane_w).min(row.len());
            out.extend_from_slice(&row[..take]);
            let last = *row.get(take.saturating_sub(1)).unwrap_or(&0);
            for _ in take..out_width {
                out.push(last);
            }
        }
        return out;
    }
    let mut out = vec![0u8; out_width * out_height];
    if hx == 2 && vx == 2 {
        
        for r in 0..plane_height {
            let prev = r.saturating_sub(1);
            let next = (r + 1).min(plane_height - 1);
            let (y0, y1) = (2 * r, 2 * r + 1);
            for c in 0..plane_w {
                let left = c.saturating_sub(1);
                let right = (c + 1).min(plane_w - 1);
                let tl = 3 * s(r, c) + s(r, left);
                let tr = 3 * s(r, c) + s(r, right);
                let pl = 3 * s(prev, c) + s(prev, left);
                let pr = 3 * s(prev, c) + s(prev, right);
                let nl = 3 * s(next, c) + s(next, left);
                let nr = 3 * s(next, c) + s(next, right);
                let blend = |a: i32, b: i32, round: i32| -> u8 {
                    (((3 * a + b + round) >> 4).clamp(0, 255)) as u8
                };
                let (x0, x1) = (2 * c, 2 * c + 1);
                if y0 < out_height {
                    if x0 < out_width {
                        out[y0 * out_width + x0] = blend(tl, pl, 8);
                    }
                    if x1 < out_width {
                        out[y0 * out_width + x1] = blend(tr, pr, 7);
                    }
                }
                if y1 < out_height {
                    if x0 < out_width {
                        out[y1 * out_width + x0] = blend(tl, nl, 8);
                    }
                    if x1 < out_width {
                        out[y1 * out_width + x1] = blend(tr, nr, 7);
                    }
                }
            }
        }
        return out;
    }
    
    let mut mid = vec![0u8; out_width * plane_height];
    for r in 0..plane_height {
        for x in 0..out_width {
            let v = if hx == 2 {
                let ix = x / 2;
                
                if x % 2 == 0 {
                    (3 * s(r, ix) + s(r, ix.saturating_sub(1)) + 1) >> 2
                } else {
                    (3 * s(r, ix) + s(r, (ix + 1).min(plane_w - 1)) + 2) >> 2
                }
            } else {
                // Any ratio other than two falls back to the sample the column
                // stands over. Without the division every column of the
                // picture read the plane one for one, so a plane four times
                // narrower was painted into the left quarter of the row and
                // then repeated from its last sample across the rest.
                s(r, x / hx)
            };
            mid[r * out_width + x] = v.clamp(0, 255) as u8;
        }
    }
    for y in 0..out_height {
        let r = (y / vx).min(plane_height - 1);
        for x in 0..out_width {
            let v = if vx == 2 {
                let a = mid[r * out_width + x] as i32;
                let b = if y % 2 == 0 {
                    mid[r.saturating_sub(1) * out_width + x] as i32
                } else {
                    mid[(r + 1).min(plane_height - 1) * out_width + x] as i32
                };
                if y % 2 == 0 {
                    (3 * a + b + 1) >> 2
                } else {
                    (3 * a + b + 2) >> 2
                }
            } else {
                mid[r * out_width + x] as i32
            };
            out[y * out_width + x] = v.clamp(0, 255) as u8;
        }
    }
    out
}

fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
    const SCALEBITS: u32 = 16;
    const ONE_HALF: i32 = 1 << (SCALEBITS - 1);
    const FIX_1_40200: i32 = 91881;
    const FIX_0_34414: i32 = 22554;
    const FIX_0_71414: i32 = 46802;
    const FIX_1_77200: i32 = 116130;
    let y = y as i32;
    let cb = cb as i32 - 128;
    let cr = cr as i32 - 128;
    let r = y + ((FIX_1_40200 * cr + ONE_HALF) >> SCALEBITS);
    let g = y - ((FIX_0_34414 * cb + FIX_0_71414 * cr + ONE_HALF) >> SCALEBITS);
    let b = y + ((FIX_1_77200 * cb + ONE_HALF) >> SCALEBITS);
    (
        r.clamp(0, 255) as u8,
        g.clamp(0, 255) as u8,
        b.clamp(0, 255) as u8,
    )
}

const ISLOW_TRUSTED: bool = true;

fn idct_8x8(block: &mut [i32; 64]) {
    
    if !ISLOW_TRUSTED {
        return idct_ref_impl(block);
    }
    let mut work = [0i64; 64];
    for col in 0..8 {
        let mut v = [0i64; 8];
        for k in 0..8 {
            v[k] = block[k * 8 + col] as i64;
        }
        let out = idct_1d(&v, 11, true);
        for k in 0..8 {
            work[k * 8 + col] = out[k];
        }
    }
    for row in 0..8 {
        let mut v = [0i64; 8];
        v.copy_from_slice(&work[row * 8..row * 8 + 8]);
        let out = idct_1d(&v, 18, false);
        for x in 0..8 {
            block[row * 8 + x] = out[x] as i32;
        }
    }
}

fn idct_1d(v: &[i64; 8], shift: u32, first_pass: bool) -> [i64; 8] {
    const CONST_BITS: u32 = 13;
    const FIX_0_298631336: i64 = 2446;
    const FIX_0_390180644: i64 = 3196;
    const FIX_0_541196100: i64 = 4433;
    const FIX_0_765366865: i64 = 6270;
    const FIX_0_899976223: i64 = 7373;
    const FIX_1_175875602: i64 = 9633;
    const FIX_1_501321110: i64 = 12299;
    const FIX_1_847759065: i64 = 15137;
    const FIX_1_961570560: i64 = 16069;
    const FIX_2_053119869: i64 = 16819;
    const FIX_2_562915447: i64 = 20995;
    const FIX_3_072711026: i64 = 25172;
    let round = 1i64 << (shift - 1);
    if v[1] == 0 && v[2] == 0 && v[3] == 0 && v[4] == 0 && v[5] == 0 && v[6] == 0 && v[7] == 0 {
        
        let dc = if first_pass { v[0] << 2 } else { (v[0] + 16) >> 5 };
        return [dc; 8];
    }
    let z1 = (v[2] + v[6]) * FIX_0_541196100;
    let tmp2 = z1 + v[6] * (-FIX_1_847759065);
    let tmp3 = z1 + v[2] * FIX_0_765366865;
    let tmp0 = (v[0] + v[4]) << CONST_BITS;
    let tmp1 = (v[0] - v[4]) << CONST_BITS;
    let tmp10 = tmp0 + tmp3;
    let tmp13 = tmp0 - tmp3;
    let tmp11 = tmp1 + tmp2;
    let tmp12 = tmp1 - tmp2;
    
    let (i0, i1, i2, i3) = (v[7], v[5], v[3], v[1]);
    let z1 = i0 + i3;
    let z2 = i1 + i2;
    let z3 = i0 + i2;
    let z4 = i1 + i3;
    let z5 = (z3 + z4) * FIX_1_175875602;
    let mut t0 = i0 * FIX_0_298631336;
    let mut t1 = i1 * FIX_2_053119869;
    let mut t2 = i2 * FIX_3_072711026;
    let mut t3 = i3 * FIX_1_501321110;
    let zz1 = z1 * (-FIX_0_899976223);
    let zz2 = z2 * (-FIX_2_562915447);
    let zz3 = z3 * (-FIX_1_961570560) + z5;
    let zz4 = z4 * (-FIX_0_390180644) + z5;
    t0 += zz1 + zz3;
    t1 += zz2 + zz4;
    t2 += zz2 + zz3;
    t3 += zz1 + zz4;
    [
        (tmp10 + t3 + round) >> shift,
        (tmp11 + t2 + round) >> shift,
        (tmp12 + t1 + round) >> shift,
        (tmp13 + t0 + round) >> shift,
        (tmp13 - t0 + round) >> shift,
        (tmp12 - t1 + round) >> shift,
        (tmp11 - t2 + round) >> shift,
        (tmp10 - t3 + round) >> shift,
    ]
}

pub fn idct_8x8_reference(block: &mut [i32; 64]) {
    idct_ref_impl(block)
}

fn idct_ref_impl(block: &mut [i32; 64]) {
    const PI: f64 = std::f64::consts::PI;
    let mut cos = [[0f64; 8]; 8];
    for (k, row) in cos.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            *v = (((2 * x + 1) as f64) * k as f64 * PI / 16.0).cos();
        }
    }
    let c = |k: usize| if k == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let mut mid = [0f64; 64];
    
    for y in 0..8 {
        for x in 0..8 {
            let mut sum = 0f64;
            for k in 0..8 {
                sum += c(k) * block[y * 8 + k] as f64 * cos[k][x];
            }
            mid[y * 8 + x] = sum / 2.0;
        }
    }
    
    for x in 0..8 {
        for y in 0..8 {
            let mut sum = 0f64;
            for k in 0..8 {
                sum += c(k) * mid[k * 8 + x] * cos[k][y];
            }
            block[y * 8 + x] = (sum / 2.0).round() as i32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{upsample_rows, Plane, Sampling};

    /// A chroma plane four times narrower than the picture, which is what a
    /// 4:1:1 file carries: every column of the picture takes the sample it
    /// falls under. The vertical direction divides the row index by the ratio
    /// and the horizontal direction has to divide the column index by it too.
    #[test]
    fn a_chroma_plane_four_times_narrower_than_the_picture_repeats_each_sample_four_wide() {
        let plane: Vec<u8> = vec![10, 60, 110, 160];
        let out = upsample_rows(
            Plane { p: &plane, stride: 4, w: 4, h: 1 },
            (16, 1),
            Sampling { h: 1, v: 1, hmax: 4, vmax: 1 },
        );
        let want: Vec<u8> = vec![
            10, 10, 10, 10, 60, 60, 60, 60, 110, 110, 110, 110, 160, 160, 160, 160,
        ];
        assert_eq!(out, want, "the chroma row is not repeated four columns wide");
    }
}
