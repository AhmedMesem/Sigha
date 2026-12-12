use crate::pix::{L16, L8, Pix, Rgb16, Rgb8, Rgba8};
use sigha_base::buf::Reader;
use sigha_formats::warn::Warning;

const TAG_WIDTH: u16 = 256;
const TAG_HEIGHT: u16 = 257;
const TAG_BITS: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_FILL_ORDER: u16 = 266;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_SAMPLES: u16 = 277;
const TAG_ROWS_PER_STRIP: u16 = 278;
const TAG_STRIP_COUNTS: u16 = 279;
const TAG_PLANAR: u16 = 284;
const TAG_PREDICTOR: u16 = 317;
const TAG_COLORMAP: u16 = 320;
const TAG_TILE_WIDTH: u16 = 322;
const TAG_TILE_LENGTH: u16 = 323;
const TAG_TILE_OFFSETS: u16 = 324;
const TAG_TILE_COUNTS: u16 = 325;
const TAG_EXTRA_SAMPLES: u16 = 338;
const TAG_SAMPLE_FORMAT: u16 = 339;
const TAG_REF_BW: u16 = 532;
const TAG_YCBCR_COEFF: u16 = 529;
const TAG_YCBCR_SUBSAMPLING: u16 = 530;

fn u16_at(d: &[u8], off: usize, le: bool) -> Option<u16> {
    let mut r = Reader::new(d);
    r.seek(off).ok()?;
    if le { r.read_le_u16() } else { r.read_be_u16() }.ok()
}

fn u32_at(d: &[u8], off: usize, le: bool) -> Option<u32> {
    let mut r = Reader::new(d);
    r.seek(off).ok()?;
    if le { r.read_le_u32() } else { r.read_be_u32() }.ok()
}

fn type_size(t: u16) -> Option<usize> {
    match t {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

struct Ifd {
    le: bool,
    entries: Vec<(u16, u16, u32, u32)>, 
}

impl Ifd {
    fn parse(d: &[u8], le: bool, off: u32) -> Option<Ifd> {
        let off = off as usize;
        let n = u16_at(d, off, le)? as usize;
        let mut entries = Vec::with_capacity(n);
        for i in 0..n {
            let e = off + 2 + i * 12;
            let tag = u16_at(d, e, le)?;
            let typ = u16_at(d, e + 2, le)?;
            let count = u32_at(d, e + 4, le)?;
            let val = u32_at(d, e + 8, le)?;
            entries.push((tag, typ, count, val));
        }
        Some(Ifd { le, entries })
    }

    fn entry(&self, tag: u16) -> Option<(u16, u32, u32)> {
        self.entries
            .iter()
            .find(|e| e.0 == tag)
            .map(|e| (e.1, e.2, e.3))
    }

    fn ints(&self, d: &[u8], tag: u16) -> Option<Vec<u64>> {
        let (typ, count, val) = self.entry(tag)?;
        let size = type_size(typ)?;
        let count = count as usize;
        let bytes = count.checked_mul(size)?;
        let at = if bytes <= 4 { None } else { Some(val as usize) };
        
        let count = match at {
            None => count,
            Some(base) => {
                let room = d.len().checked_sub(base)?;
                count.min(room / size)
            },
        };
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let v = match at {
                None => inline_value(d, self.le, val, typ, i)?,
                Some(base) => {
                    let off = base.checked_add(i.checked_mul(size)?)?;
                    match typ {
                        1 | 6 | 7 => *d.get(off)? as u64,
                        2 => *d.get(off)? as u64,
                        3 | 8 => u16_at(d, off, self.le)? as u64,
                        4 | 9 | 11 => u32_at(d, off, self.le)? as u64,
                        _ => return None,
                    }
                }
            };
            out.push(v);
        }
        Some(out)
    }

    fn rationals(&self, d: &[u8], tag: u16) -> Option<Vec<f32>> {
        let (typ, count, val) = self.entry(tag)?;
        if typ != 5 && typ != 10 {
            return None;
        }
        let base = val as usize;
        let count = (count as usize).min(d.len().checked_sub(base)? / 8);
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let at = base.checked_add(i.checked_mul(8)?)?;
            let num = u32_at(d, at, self.le)?;
            let den = u32_at(d, at + 4, self.le)?;
            let (num, den) = if typ == 10 {
                (num as i32 as f32, den as i32 as f32)
            } else {
                (num as f32, den as f32)
            };
            out.push(if den == 0.0 { 0.0 } else { num / den });
        }
        Some(out)
    }

    fn int(&self, d: &[u8], tag: u16) -> Option<u64> {
        self.ints(d, tag)?.first().copied()
    }

    fn int_or(&self, d: &[u8], tag: u16, default: u64) -> u64 {
        self.int(d, tag).unwrap_or(default)
    }
}

fn inline_value(d: &[u8], le: bool, val: u32, typ: u16, i: usize) -> Option<u64> {
    // The four bytes of the value field as they lie in the file. `val` was read
    // in the file's byte order, so put it back in that order; before this it was
    // always put back little endian, which turned every inline value of a
    // big-endian file into the wrong bytes.
    let bytes = if le { val.to_le_bytes() } else { val.to_be_bytes() };
    let _ = d;
    let mut r = Reader::new(&bytes);
    match typ {
        1 | 2 | 6 | 7 => {
            r.seek(i).ok()?;
            r.read_u8().ok().map(u64::from)
        }
        3 | 8 => {
            r.seek(i.checked_mul(2)?).ok()?;
            let v = if le { r.read_le_u16() } else { r.read_be_u16() }.ok()?;
            Some(u64::from(v))
        }
        4 | 9 | 11 => {
            r.seek(i.checked_mul(4)?).ok()?;
            let v = if le { r.read_le_u32() } else { r.read_be_u32() }.ok()?;
            Some(u64::from(v))
        }
        _ => None,
    }
}

pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let (le, ifd_off) = header(data)?;
    let ifd = Ifd::parse(data, le, ifd_off)?;
    let w = ifd.int(data, TAG_WIDTH)? as u32;
    let h = ifd.int(data, TAG_HEIGHT)? as u32;
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

pub fn page_count(data: &[u8]) -> usize {
    let Some((le, mut off)) = header(data) else { return 0 };
    let mut seen: Vec<u32> = Vec::new();
    while off != 0 && !seen.contains(&off) && seen.len() < 100_000 {
        let Some(n) = u16_at(data, off as usize, le) else { break };
        seen.push(off);
        match u32_at(data, off as usize + 2 + n as usize * 12, le) {
            Some(next) => off = next,
            None => break,
        }
    }
    seen.len()
}

fn header(data: &[u8]) -> Option<(bool, u32)> {
    let le = match data.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    match u16_at(data, 2, le)? {
        42 => Some((le, u32_at(data, 4, le)?)),
        43 => None, 
        _ => None,
    }
}

pub fn sniff(data: &[u8]) -> bool {
    matches!(data.get(0..4), Some(b"II\x2a\x00") | Some(b"MM\x00\x2a"))
}

struct Layout {
    width: u32,
    height: u32,
    bits: u32,
    samples: u32,
    photometric: u32,
    compression: u32,
    predictor: u32,
    planar: u32,
    fill_order: u32,
    rows_per_strip: u32,
    colormap: Vec<u16>,
    extra_samples: u32,
    ycbcr_sub: (u32, u32),
    black_white: [(f32, f32); 3],
    luma: (f32, f32, f32),
    sample_format: u32,
    
    chunks: Vec<(usize, usize)>,
    tile: Option<(u32, u32)>,
}

fn layout(d: &[u8], ifd: &Ifd) -> Result<Layout, String> {
    let width = ifd.int(d, TAG_WIDTH).ok_or("tiff: no ImageWidth")? as u32;
    let height = ifd.int(d, TAG_HEIGHT).ok_or("tiff: no ImageLength")? as u32;
    if width == 0 || height == 0 {
        return Err("tiff: empty image".into());
    }
    let bits_tag = ifd.ints(d, TAG_BITS);
    let bits_v = bits_tag.clone().unwrap_or_else(|| vec![1]);
    
    let Some(first_bit) = bits_v.first().copied() else {
        return Err("tiff: BitsPerSample has no values".into());
    };
    let bits = first_bit as u32;
    let samples = ifd.int_or(d, TAG_SAMPLES, 1) as u32;
    // A file that states no samples per pixel asks for rows of no bytes at all, and
    // the predictor then walks a zero-length row. That is refused here, where the
    // value is read, so no loop downstream has to be the thing that catches a
    // header field that cannot be true: a 138-byte file with SamplesPerPixel 0
    // used to panic the reader with "chunk size must be non-zero".
    if samples == 0 {
        return Err("tiff: SamplesPerPixel is 0, and an image has at least one sample per pixel".into());
    }
    // The other end of the same field. `samples` multiplies the row at `:607` and
    // that row sizes the buffer at `:624`, so a header is free to pick a number the
    // file never has to justify: 80,000,000 by 1 at compression 2 passes the pixel
    // ceiling, skips the supplied-bytes check (that one only runs where the
    // expansion is known), and reaches `with_capacity` with 6.9e17 bytes. TIFF
    // states one bit width per sample, so a file that names more samples than
    // widths it lists is a header that disagrees with itself, and it is refused
    // here, where both fields have just been read.
    if let Some(list) = &bits_tag
        && samples as usize > list.len().max(4)
    {
        return Err(format!(
            "tiff: SamplesPerPixel is {samples}, and BitsPerSample names {} value(s); \
             a file states one bit width for each of its samples, and past the four the \
             widest colour model needs, a header that names more samples than bit widths is \
             refused rather than sized by",
            list.len()
        ));
    }
    let photometric = ifd.int_or(d, TAG_PHOTOMETRIC, 1) as u32;
    let compression = ifd.int_or(d, TAG_COMPRESSION, 1) as u32;
    let predictor = ifd.int_or(d, TAG_PREDICTOR, 1) as u32;
    let planar = ifd.int_or(d, TAG_PLANAR, 1) as u32;
    let fill_order = ifd.int_or(d, TAG_FILL_ORDER, 1) as u32;
    let extra_samples = ifd.int_or(d, TAG_EXTRA_SAMPLES, 0) as u32;
    let sample_format = ifd.int_or(d, TAG_SAMPLE_FORMAT, 1) as u32;
    if bits_v.iter().any(|b| *b as u32 != bits) {
        return Err("tiff: differing BitsPerSample per channel".into());
    }
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return Err(format!("tiff: unsupported BitsPerSample {bits}"));
    }
    if planar != 1 && planar != 2 {
        return Err(format!("tiff: unsupported PlanarConfiguration {planar}"));
    }
    let colormap = ifd
        .ints(d, TAG_COLORMAP)
        .map(|v| v.into_iter().map(|x| x as u16).collect())
        .unwrap_or_default();
    let sub = ifd.ints(d, TAG_YCBCR_SUBSAMPLING).unwrap_or_default();
    let ycbcr_sub = if sub.len() >= 2 {
        (sub[0] as u32, sub[1] as u32)
    } else {
        (2, 2)
    };

    let mut black_white = if photometric == 6 {
        [(0.0f32, 255.0f32), (128.0, 255.0), (128.0, 255.0)]
    } else {
        [(0.0f32, 255.0f32), (0.0, 255.0), (0.0, 255.0)]
    };
    if let Some(v) = ifd.rationals(d, TAG_REF_BW) {
        for (i, pair) in v.chunks(2).take(3).enumerate() {
            if pair.len() == 2 && pair[1] > pair[0] {
                black_white[i] = (pair[0], pair[1]);
            }
        }
    }
    let luma = match ifd.rationals(d, TAG_YCBCR_COEFF) {
        Some(v) if v.len() >= 3 && v[1] > 0.0 => (v[0], v[1], v[2]),
        _ => (0.299, 0.587, 0.114),
    };

    let mut chunks = Vec::new();
    let mut tile = None;
    if let (Some(offs), Some(counts)) = (ifd.ints(d, TAG_TILE_OFFSETS), ifd.ints(d, TAG_TILE_COUNTS))
    {
        let tw = ifd.int(d, TAG_TILE_WIDTH).ok_or("tiff: no TileWidth")? as u32;
        let tl = ifd.int(d, TAG_TILE_LENGTH).ok_or("tiff: no TileLength")? as u32;
        if tw == 0 || tl == 0 {
            return Err("tiff: zero tile size".into());
        }
        tile = Some((tw, tl));
        for (o, c) in offs.iter().zip(counts.iter()) {
            chunks.push((*o as usize, *c as usize));
        }
    } else if let (Some(offs), Some(counts)) = (
        ifd.ints(d, TAG_STRIP_OFFSETS),
        ifd.ints(d, TAG_STRIP_COUNTS),
    ) {
        for (o, c) in offs.iter().zip(counts.iter()) {
            chunks.push((*o as usize, *c as usize));
        }
    } else {
        return Err("tiff: no strip or tile offsets".into());
    }
    if chunks.is_empty() {
        return Err("tiff: no strips".into());
    }

    let rows_per_strip = ifd.int_or(d, TAG_ROWS_PER_STRIP, height as u64) as u32;
    Ok(Layout {
        width,
        height,
        bits,
        samples,
        photometric,
        compression,
        predictor,
        planar,
        fill_order,
        rows_per_strip: if rows_per_strip == 0 { height } else { rows_per_strip },
        colormap,
        extra_samples,
        ycbcr_sub,
        black_white,
        luma,
        sample_format,
        chunks,
        tile,
    })
}

/// The pixel bytes the strips or tiles can actually hand over, cut to the file
/// they live in: a chunk that points past the end supplies nothing.
fn supplied_bytes(l: &Layout, data: &[u8]) -> u64 {
    l.chunks
        .iter()
        .map(|(off, count)| {
            let start = (*off).min(data.len());
            (data.len() - start).min(*count) as u64
        })
        .sum()
}

/// The most a compression can make of one byte of its input. `None` where the
/// worst case is not known here, which is every compression this function has no
/// bound for: a check that guessed would refuse files that read.
fn max_expansion(compression: u32) -> Option<u64> {
    match compression {
        1 => Some(1),
        5 => Some(2),
        8 | 32946 => Some(1032),
        32773 => Some(128),
        _ => None,
    }
}

fn unpack_bits(row: &[u8], count: usize, bits: u32, lsb_first: bool) -> Result<Vec<u16>, String> {
    let mut out = Vec::with_capacity(count);
    match bits {
        1 | 2 | 4 => {
            let per = 8 / bits as usize;
            let mask = (1u16 << bits) - 1;
            for i in 0..count {
                let byte = row.get(i / per).copied().unwrap_or(0);
                let shift = if lsb_first {
                    (i % per) * bits as usize
                } else {
                    8 - bits as usize * ((i % per) + 1)
                };
                out.push(((byte as u16) >> shift) & mask);
            }
        }
        8 => {
            for i in 0..count {
                out.push(row.get(i).copied().unwrap_or(0) as u16);
            }
        }
        16 => {
            for i in 0..count {
                let b = [row.get(i * 2).copied().unwrap_or(0), row.get(i * 2 + 1).copied().unwrap_or(0)];
                out.push(u16::from_le_bytes(b));
            }
        }
        _ => return Err(format!("tiff: unsupported BitsPerSample {bits}")),
    }
    Ok(out)
}

fn decompress(chunk: &[u8], comp: u32, expected: usize, l: &Layout) -> Result<Vec<u8>, String> {
    match comp {
        1 => Ok(chunk.to_vec()),
        5 => {
            
            sigha_base::law!(lzw);
            let mut out = crate::base::lzw::lzw_decode(chunk, true, Some(expected.max(1) * 4 + 4096))
                .map_err(|e| format!("tiff: LZW: {e:?}"))?;
            out.truncate(expected);
            Ok(out)
        }
        8 | 32946 => {
            let mut out = crate::base::deflate::inflate::flate_decode(chunk, Some(expected.max(1) * 4 + 4096))
                .map_err(|e| format!("tiff: DEFLATE: {e:?}"))?;
            out.truncate(expected);
            Ok(out)
        }
        32773 => Ok(packbits(chunk, expected)),
        2..=4 => {
            let (k, align) = match comp {
                2 => (0, false),
                3 => {
                    
                    (0, false)
                }
                _ => (-1, false),
            };
            let columns = l.width as usize;
            let rows = expected / columns.div_ceil(8).max(1);
            
            let black_is_1 = l.photometric == 1;
            let mut data = chunk.to_vec();
            if l.fill_order == 2 {
                for b in data.iter_mut() {
                    *b = b.reverse_bits();
                }
            }
            crate::ccitt::decode(&data, k, columns, rows, black_is_1, align)
                .ok_or_else(|| "tiff: damaged CCITT data".to_string())
        }
        6 | 7 => Err("tiff: JPEG-in-TIFF is not supported yet".into()),
        other => Err(format!("tiff: unsupported compression {other}")),
    }
}

fn packbits(src: &[u8], expected: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected);
    let mut i = 0usize;
    while i < src.len() && out.len() < expected {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let count = n as usize + 1;
            let end = (i + count).min(src.len());
            out.extend_from_slice(&src[i..end]);
            i = end;
        } else if n != -128 {
            let count = (1 - n as i32) as usize;
            if let Some(&b) = src.get(i) {
                for _ in 0..count {
                    if out.len() >= expected {
                        break;
                    }
                    out.push(b);
                }
            }
            i += 1;
        }
    }
    out.truncate(expected);
    out
}

/// Bits inside a byte are stored high-to-low unless the fill order tag says
/// otherwise. The fax arms of `decompress` already reverse the encoded bytes,
/// because for those the order applies to the codes themselves; for every other
/// compression it applies to the samples, and nothing reversed them, so a file
/// that set the tag came back with each byte's bits mirrored.
fn undo_fill_order(raw: &mut [u8], l: &Layout) {
    if l.fill_order != 2 || l.bits >= 8 || matches!(l.compression, 2..=4) {
        return;
    }
    for b in raw.iter_mut() {
        *b = b.reverse_bits();
    }
}

fn undo_predictor(rows: &mut [u8], row_len: usize, l: &Layout) {
    if l.predictor != 2 {
        return;
    }
    let stride = match l.bits {
        16 => 2,
        _ => 1,
    };
    let width_samples = (row_len / stride).max(1);
    for row in rows.chunks_mut(row_len) {
        if stride == 1 {
            for i in l.samples as usize..width_samples {
                row[i] = row[i].wrapping_add(row[i - l.samples as usize]);
            }
        } else {
            for i in l.samples as usize..width_samples {
                let prev = u16::from_le_bytes([row[(i - l.samples as usize) * 2], row[(i - l.samples as usize) * 2 + 1]]);
                let cur = u16::from_le_bytes([row[i * 2], row[i * 2 + 1]]);
                let v = cur.wrapping_add(prev).to_le_bytes();
                row[i * 2] = v[0];
                row[i * 2 + 1] = v[1];
            }
        }
    }
}

/// Read a TIFF together with the notes it raised on the way: padding and
/// repairs that change what the picture looks like but do not stop the read.
pub fn decode_with_notes(data: &[u8]) -> Result<(Pix, Vec<Warning>), String> {
    let mut notes: Vec<Warning> = Vec::new();
    let pix = decode_inner(data, &mut notes)?;
    Ok((pix, notes))
}

/// Read a TIFF for callers that want pixels only, such as thumbnail icons.
pub fn decode(data: &[u8]) -> Result<Pix, String> {
    decode_with_notes(data).map(|(pix, _)| pix)
}

fn decode_inner(data: &[u8], notes: &mut Vec<Warning>) -> Result<Pix, String> {
    let (le, ifd_off) = header(data).ok_or("tiff: not a TIFF (bad header or BigTIFF)")?;
    let ifd = Ifd::parse(data, le, ifd_off).ok_or("tiff: damaged IFD")?;
    if let Some((w, h)) = dimensions(data) {
        crate::util::check_pixels("tiff", w, h)?;
    }
    let l = layout(data, &ifd)?;
    if l.sample_format != 1 && l.sample_format != 4 {
        return Err(format!("tiff: unsupported SampleFormat {}", l.sample_format));
    }
    // A picture is only opened when the file carries at least one whole row of
    // it. `check_pixels` above bounds the claim; this bounds the claim by the
    // bytes the file actually carries, and that is the only number a corrupt
    // header cannot inflate. 355 bytes that declare 8323081 by 7 pass every size
    // check and then ask for a row of 33292324 bytes, 455 MB and eight seconds
    // to return a picture that is all padding. The row is the smallest complete
    // thing any chunk has to produce, so a file that cannot supply one has no
    // pixels to read at all, and it is refused here rather than allocated for.
    if let Some(expansion) = max_expansion(l.compression) {
        let row = match l.planar {
            2 => (l.width as u64 * l.bits as u64).div_ceil(8),
            _ => (l.width as u64 * l.samples as u64 * l.bits as u64).div_ceil(8),
        };
        let supplied = supplied_bytes(&l, data);
        let reachable = supplied.saturating_mul(expansion);
        if reachable < row {
            return Err(format!(
                "tiff: the picture declares {} x {} pixels and one row of it is {row} bytes, \
                 but the file supplies {supplied} bytes of pixel data, at the most {reachable} \
                 once this compression is undone; a picture with no complete row of its own \
                 data is refused rather than allocated",
                l.width, l.height
            ));
        }
    }
    if l.photometric == 8 {
        return Err("tiff: CIELab is not supported".into());
    }
    if l.compression == 3
        
        && let Some(v) = ifd.int(data, 292) {
            let two_d = v & 1 != 0;
            let align = v & 4 != 0;
            if two_d || align {
                return decode_g3(data, &ifd, &l, two_d, align, notes);
            }
        }

    if l.photometric == 6 {
        let (sx, sy) = (l.ycbcr_sub.0.max(1), l.ycbcr_sub.1.max(1));
        if sx > 1 || sy > 1 {
            if l.tile.is_some() {
                return Err("tiff: tiled subsampled colour is not supported".into());
            }
            if l.planar != 1 {
                return Err("tiff: separate-plane subsampled colour is not supported".into());
            }
            if l.predictor == 2 {
                return Err("tiff: a predictor with subsampled colour is not supported".into());
            }
            return ycbcr_subsampled(data, &l, notes);
        }
    }

    if l.tile.is_some() && l.planar == 2 {
        // A separate-plane file carries one set of tiles per plane, and the
        // stitch walks the chunk list as if there were one plane's worth: it
        // would read the first plane's tiles as chunky samples, find them
        // short, and paint a picture out of them with the other planes never
        // read. Refusing is the honest answer until the stitch learns planes.
        return Err("tiff: tiled files with separate planes are not supported".into());
    }
    if let Some((tw, tl)) = l.tile {
        return stitch_tiles(data, &ifd, &l, tw, tl, le, notes);
    }

    let row_samples = l.width as usize * l.samples as usize;
    let row_bytes = (row_samples * l.bits as usize).div_ceil(8);
    // One row per strip row, and `height` of them is the buffer below. The pixel
    // ceiling above bounds width times height and says nothing about the samples
    // field, so the product is asked against the budget a picture may take before
    // it is allocated: a file at compression 2 never reaches the supplied-bytes
    // check, and this is the check it cannot get past.
    let picture_bytes = (row_bytes as u64).saturating_mul(l.height as u64);
    if picture_bytes > sigha_limits::MAX_RENDER_BYTES {
        return Err(format!(
            "tiff: {} x {} pixels at {} bits and {} samples per pixel is a row of {row_bytes} \
             bytes, {picture_bytes} bytes of picture data, and a picture may take {} MiB; \
             a header that asks for more than that is refused rather than allocated for",
            l.width,
            l.height,
            l.bits,
            l.samples,
            sigha_limits::MAX_RENDER_BYTES / (1024 * 1024)
        ));
    }

    if l.planar == 2 && l.bits < 8 && l.samples > 1 {
        // Each plane would hold packed samples, and the interleave below moves
        // whole bytes: at one, two or four bits a sample is not a byte, so the
        // copy would spread a byte across the planes instead of a sample.
        return Err(format!(
            "tiff: separate planes at {} bits per sample is not supported",
            l.bits
        ));
    }
    let planes = if l.planar == 2 { l.samples as usize } else { 1 };
    let mut plane_rows: Vec<Vec<u8>> = Vec::with_capacity(planes);

    let chunk_rows = l.rows_per_strip;
    for plane in 0..planes {
        let mut rows: Vec<u8> = Vec::with_capacity(row_bytes * l.height as usize);
        let mut chunk_index = plane * chunks_for_plane(&l);
        let mut y = 0u32;
        while y < l.height {
            let (off, count) = *l
                .chunks
                .get(chunk_index)
                .ok_or("tiff: fewer chunks than rows")?;
            let slice = data
                .get(off..off.saturating_add(count))
                .ok_or("tiff: strip runs past end of file")?;
            let this_rows = chunk_rows.min(l.height - y) as usize;
            let expected = row_bytes * this_rows;
            let mut raw = decompress(slice, l.compression, expected, &l)?;
            if raw.len() < expected {
                notes.push(Warning::ImageIncomplete);
            }
            raw.resize(expected, 0);
            undo_fill_order(&mut raw, &l);
            undo_predictor(&mut raw, row_bytes, &l);
            let take = row_bytes * this_rows;
            rows.extend_from_slice(&raw[..take.min(raw.len())]);
            chunk_index += 1;
            y += this_rows as u32;
        }
        plane_rows.push(rows);
    }

    let chunky = if l.planar == 1 {
        plane_rows.remove(0)
    } else {
        interleave(&plane_rows, l.width as usize, l.height as usize, l.bits, l.samples as usize)
    };

    to_image(&chunky, &l, row_bytes)
}

fn chunks_for_plane(l: &Layout) -> usize {
    match l.tile {
        Some((tw, tl)) => {
            let across = l.width.div_ceil(tw);
            let down = l.height.div_ceil(tl);
            (across * down) as usize
        }
        None => l.height.div_ceil(l.rows_per_strip) as usize,
    }
}

#[cfg(test)]
mod short_strip_tests {
    use super::*;

    /// A 4x4 eight-bit grey TIFF whose one strip claims to be half the length
    /// the picture needs, which is what a file cut short inside its last strip
    /// looks like when the header still describes the whole picture.
    fn short_strip_tiff() -> Vec<u8> {
        let tags: [(u16, u16, u32); 10] = [
            (256, 4, 4),
            (257, 4, 4),
            (258, 3, 8),
            (259, 3, 1),
            (262, 3, 1),
            (273, 4, 134),
            (277, 3, 1),
            (278, 4, 4),
            (279, 4, 8),
            (284, 3, 1),
        ];
        let mut out = Vec::new();
        out.extend_from_slice(b"II");
        out.extend_from_slice(&42u16.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(tags.len() as u16).to_le_bytes());
        for (id, ty, val) in tags {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
            if ty == 3 {
                let mut v = [0u8; 4];
                v[0..2].copy_from_slice(&(val as u16).to_le_bytes());
                out.extend_from_slice(&v);
            } else {
                out.extend_from_slice(&val.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(out.len(), 134, "strip data must start where the tag says");
        out.extend_from_slice(&[0x40; 8]);
        out
    }

    #[test]
    fn a_strip_that_runs_out_is_reported_not_padded_in_silence() {
        let data = short_strip_tiff();
        let (_pix, notes) = decode_with_notes(&data).expect("the short strip still reads");
        assert!(
            notes.contains(&Warning::ImageIncomplete),
            "a strip that ran out before the picture did must raise a note, got {:?}",
            notes
        );
    }
}


fn decode_g3(
    data: &[u8],
    _ifd: &Ifd,
    l: &Layout,
    two_d: bool,
    align: bool,
    notes: &mut Vec<Warning>,
) -> Result<Pix, String> {
    let columns = l.width as usize;
    let stride = columns.div_ceil(8);
    let mut out = Vec::with_capacity(stride * l.height as usize);
    let mut k = if two_d { 1 } else { 0 };
    if !two_d {
        k = 0;
    }
    for (off, count) in &l.chunks {
        let slice = data
            .get(*off..off.saturating_add(*count))
            .ok_or("tiff: strip runs past end of file")?;
        let reversed;
        let slice = if l.fill_order == 2 {
            reversed = slice.iter().map(|b| b.reverse_bits()).collect::<Vec<u8>>();
            &reversed[..]
        } else {
            slice
        };
        let rows = l.rows_per_strip.min(l.height) as usize;
        let black_is_1 = l.photometric == 1;
        match crate::ccitt::decode_counted(slice, k, columns, rows, black_is_1, align) {
            Some((v, got)) => {
                if got < rows {
                    notes.push(Warning::ImageIncomplete);
                }
                out.extend_from_slice(&v);
            }
            None => return Err("tiff: damaged CCITT G3 data".into()),
        }
    }
    let need = stride * l.height as usize;
    if out.len() < need {
        notes.push(Warning::ImageIncomplete);
    }
    out.resize(need, 0xff);
    let gray = bits_to_gray(&out, columns, l.height as usize, 1, l.photometric == 0)?;
    Ok(Pix::L8(
        L8::from_raw(l.width, l.height, gray).ok_or("tiff: buffer size")?,
    ))
}

fn interleave(planes: &[Vec<u8>], width: usize, height: usize, bits: u32, samples: usize) -> Vec<u8> {
    // A plane holds one sample per pixel and the picture holds all of them, so
    // the two rows are not the same length: reading a plane at the picture's
    // stride, or writing the picture at a plane's, lands every row after the
    // first one in the wrong place.
    let plane_row = (width * bits as usize).div_ceil(8);
    let row_bytes = (width * samples * bits as usize).div_ceil(8);
    let mut out = vec![0u8; row_bytes * height];
    for (p, plane) in planes.iter().enumerate() {
        let step = (bits as usize).div_ceil(8);
        for y in 0..height {
            for x in 0..width {
                let src = y * plane_row + x * step;
                let dst = y * row_bytes + (x * samples + p) * step;
                for b in 0..step {
                    if let (Some(s), Some(d)) = (plane.get(src + b), out.get_mut(dst + b)) {
                        *d = *s;
                    }
                }
            }
        }
    }
    out
}

fn stitch_tiles(
    data: &[u8],
    ifd: &Ifd,
    l: &Layout,
    tw: u32,
    tl: u32,
    _le: bool,
    notes: &mut Vec<Warning>,
) -> Result<Pix, String> {
    let _ = ifd;
    let row_samples = l.width as usize * l.samples as usize;
    let row_bytes = (row_samples * l.bits as usize).div_ceil(8);
    let mut out = vec![0u8; row_bytes * l.height as usize];
    let across = l.width.div_ceil(tw);
    let tile_row_bytes =
        (tw as usize * l.samples as usize * l.bits as usize).div_ceil(8);
    let step = (l.samples as usize * l.bits as usize).div_ceil(8);
    for (i, (off, count)) in l.chunks.iter().enumerate() {
        let slice = data
            .get(*off..off.saturating_add(*count))
            .ok_or("tiff: tile runs past end of file")?;
        let expected = tile_row_bytes * tl as usize;
        let mut raw = decompress(slice, l.compression, expected, l)?;
        if raw.len() < expected {
            notes.push(Warning::ImageIncomplete);
        }
        raw.resize(expected, 0);
        undo_fill_order(&mut raw, l);
        undo_predictor(&mut raw, tile_row_bytes, l);
        let tx = (i as u32 % across) * tw;
        let ty = (i as u32 / across) * tl;
        for row in 0..tl {
            let y = ty + row;
            if y >= l.height {
                break;
            }
            for x in 0..tw {
                let dx = tx + x;
                if dx >= l.width {
                    break;
                }
                let src = row as usize * tile_row_bytes + x as usize * step;
                let dst = y as usize * row_bytes + dx as usize * step;
                for b in 0..step {
                    if let (Some(s), Some(d)) = (raw.get(src + b), out.get_mut(dst + b)) {
                        *d = *s;
                    }
                }
            }
        }
    }
    to_image(&out, l, row_bytes)
}

fn bits_to_gray(
    raw: &[u8],
    width: usize,
    height: usize,
    bits: u32,
    invert: bool,
) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; width * height];
    for y in 0..height {
        let row = raw.get(y * (width * bits as usize).div_ceil(8)..).unwrap_or(&[]);
        let vals = unpack_bits(row, width, bits, false)?;
        let scale = match bits {
            1 => 255,
            2 => 85,
            4 => 17,
            _ => 1,
        };
        for x in 0..width {
            let v = *vals.get(x).unwrap_or(&0) as u32;
            let mut g = (v * scale).min(255) as u8;
            if invert {
                g = 255 - g;
            }
            out[y * width + x] = g;
        }
    }
    Ok(out)
}

fn to_image(raw: &[u8], l: &Layout, row_bytes: usize) -> Result<Pix, String> {
    let (w, h) = (l.width as usize, l.height as usize);
    match l.photometric {
        0 | 1 => {
            let invert = l.photometric == 0;
            if l.bits == 16 {
                let mut buf: Vec<u16> = Vec::with_capacity(w * h);
                for y in 0..h {
                    let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                    for x in 0..w {
                        let b = [
                            row.get(x * 2).copied().unwrap_or(0),
                            row.get(x * 2 + 1).copied().unwrap_or(0),
                        ];
                        let mut v = u16::from_le_bytes(b);
                        if invert {
                            v = 65535 - v;
                        }
                        buf.push(v);
                    }
                }
                let img: L16 =
                    L16::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?;
                return Ok(Pix::L16(img));
            }
            Ok(Pix::L8(
                L8::from_raw(l.width, l.height, bits_to_gray(raw, w, h, l.bits, invert)?)
                    .ok_or("tiff: buffer size")?,
            ))
        }
        2 => {
            if l.bits == 16 {
                let mut buf: Vec<u16> = Vec::with_capacity(w * h * 3);
                for y in 0..h {
                    let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                    for i in 0..w * 3 {
                        let b = [
                            row.get(i * 2).copied().unwrap_or(0),
                            row.get(i * 2 + 1).copied().unwrap_or(0),
                        ];
                        buf.push(u16::from_le_bytes(b));
                    }
                }
                let img: Rgb16 =
                    Rgb16::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?;
                return Ok(Pix::Rgb16(img));
            }
            if l.samples >= 4 && l.extra_samples > 0 {
                let mut buf = Vec::with_capacity(w * h * 4);
                for y in 0..h {
                    let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                    for x in 0..w {
                        
                        let start = (x * 4).min(row.len());
                        let p = &row[start..(x * 4 + 4).min(row.len())];
                        buf.extend_from_slice(&[
                            expand(p.first().copied().unwrap_or(0), l.black_white[0]),
                            expand(p.get(1).copied().unwrap_or(0), l.black_white[1]),
                            expand(p.get(2).copied().unwrap_or(0), l.black_white[2]),
                            p.get(3).copied().unwrap_or(255),
                        ]);
                    }
                }
                return Ok(Pix::Rgba8(
                    Rgba8::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?,
                ));
            }
            let mut buf = Vec::with_capacity(w * h * 3);
            for y in 0..h {
                let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                for x in 0..w {
                    
                    let start = (x * 3).min(row.len());
                    let p = &row[start..(x * 3 + 3).min(row.len())];
                    buf.extend_from_slice(&[
                        expand(p.first().copied().unwrap_or(0), l.black_white[0]),
                        expand(p.get(1).copied().unwrap_or(0), l.black_white[1]),
                        expand(p.get(2).copied().unwrap_or(0), l.black_white[2]),
                    ]);
                }
            }
            Ok(Pix::Rgb8(
                Rgb8::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?,
            ))
        }
        3 => {
            let entries = 1usize << l.bits.min(8);
            if l.colormap.len() < entries * 3 {
                return Err("tiff: palette shorter than 2^BitsPerSample".into());
            }
            let mut buf = Vec::with_capacity(w * h * 3);
            for y in 0..h {
                let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                let vals = unpack_bits(row, w, l.bits, false)?;
                for x in 0..w {
                    let i = (*vals.get(x).unwrap_or(&0) as usize).min(entries - 1);
                    let r = (l.colormap[i] >> 8) as u8;
                    let g = (l.colormap[entries + i] >> 8) as u8;
                    let b = (l.colormap[2 * entries + i] >> 8) as u8;
                    buf.extend_from_slice(&[r, g, b]);
                }
            }
            Ok(Pix::Rgb8(
                Rgb8::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?,
            ))
        }
        5 => {
            
            if l.bits == 16 {
                let mut buf: Vec<u16> = Vec::with_capacity(w * h * 3);
                for y in 0..h {
                    let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                    for x in 0..w {
                        let start = (x * 8).min(row.len());
                    let p = &row[start..(x * 8 + 8).min(row.len())];
                        let mut v = [0u16; 4];
                        for (i, slot) in v.iter_mut().enumerate() {
                            let b = [
                                p.get(i * 2).copied().unwrap_or(0),
                                p.get(i * 2 + 1).copied().unwrap_or(0),
                            ];
                            *slot = u16::from_le_bytes(b);
                        }
                        let kf = 1.0 - v[3] as f32 / 65535.0;
                        for &x in &v[..3] {
                            buf.push(((65535.0 - x as f32) * kf) as u16);
                        }
                    }
                }
                let img: Rgb16 =
                    Rgb16::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?;
                return Ok(Pix::Rgb16(img));
            }
            let mut buf = Vec::with_capacity(w * h * 3);
            for y in 0..h {
                let row = raw.get(y * row_bytes..).unwrap_or(&[]);
                for x in 0..w {
                    let start = (x * 4).min(row.len());
                    let p = &row[start..(x * 4 + 4).min(row.len())];
                    let kf = 1.0 - p.get(3).copied().unwrap_or(0) as f32 / 255.0;
                    for i in 0..3 {
                        buf.push(((255.0 - p.get(i).copied().unwrap_or(0) as f32) * kf) as u8);
                    }
                }
            }
            Ok(Pix::Rgb8(
                Rgb8::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?,
            ))
        }
        6 => ycbcr_to_rgb(raw, l, row_bytes),
        other => Err(format!("tiff: unsupported PhotometricInterpretation {other}")),
    }
}

/// A YCbCr picture whose chroma is subsampled and whose samples are
/// interleaved is stored as data units, not as pixels: each unit holds the
/// luma samples of one chroma block in reading order, then one Cb and one Cr
/// sample, and the units run across the picture and then down it. A row of
/// such a picture is not a whole number of bytes, so the strip cannot be
/// walked a row at a time; the units are walked instead.
fn ycbcr_subsampled(data: &[u8], l: &Layout, notes: &mut Vec<Warning>) -> Result<Pix, String> {
    let (w, h) = (l.width as usize, l.height as usize);
    let (sx, sy) = (
        l.ycbcr_sub.0.max(1) as usize,
        l.ycbcr_sub.1.max(1) as usize,
    );
    let unit_bytes = sx * sy + 2;
    let units_across = w.div_ceil(sx);
    let row_bytes = units_across * unit_bytes;
    let mut buf = vec![0u8; w * h * 3];
    let mut y = 0usize;
    let mut chunk = 0usize;
    while y < h {
        let (off, count) = *l.chunks.get(chunk).ok_or("tiff: fewer chunks than rows")?;
        let slice = data
            .get(off..off.saturating_add(count))
            .ok_or("tiff: strip runs past end of file")?;
        let this_rows = (l.rows_per_strip as usize).min(h - y);
        let unit_rows = this_rows.div_ceil(sy);
        let expected = row_bytes * unit_rows;
        let mut raw = decompress(slice, l.compression, expected, l)?;
        if raw.len() < expected {
            notes.push(Warning::ImageIncomplete);
        }
        raw.resize(expected, 0);
        for uy in 0..unit_rows {
            for ux in 0..units_across {
                let base = uy * row_bytes + ux * unit_bytes;
                let cb = raw.get(base + sx * sy).copied().unwrap_or(128);
                let cr = raw.get(base + sx * sy + 1).copied().unwrap_or(128);
                for dy in 0..sy {
                    for dx in 0..sx {
                        let (px, py) = (ux * sx + dx, y + uy * sy + dy);
                        if px >= w || py >= h {
                            continue;
                        }
                        let luma = raw.get(base + dy * sx + dx).copied().unwrap_or(0);
                        let (r, g, b) = ycbcr_px(luma, cb, cr, l);
                        let at = (py * w + px) * 3;
                        buf[at] = r;
                        buf[at + 1] = g;
                        buf[at + 2] = b;
                    }
                }
            }
        }
        y += this_rows;
        chunk += 1;
    }
    Ok(Pix::Rgb8(
        Rgb8::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?,
    ))
}

fn ycbcr_to_rgb(raw: &[u8], l: &Layout, row_bytes: usize) -> Result<Pix, String> {
    let (w, h) = (l.width as usize, l.height as usize);
    let (sx, sy) = l.ycbcr_sub;
    let (sx, sy) = (sx.max(1) as usize, sy.max(1) as usize);
    let mut buf = Vec::with_capacity(w * h * 3);
    if sx == 1 && sy == 1 {
        for y in 0..h {
            let row = raw.get(y * row_bytes..).unwrap_or(&[]);
            for x in 0..w {
                let start = (x * 3).min(row.len());
                    let p = &row[start..(x * 3 + 3).min(row.len())];
                let (r, g, b) = ycbcr_px(
                    p.first().copied().unwrap_or(0),
                    p.get(1).copied().unwrap_or(128),
                    p.get(2).copied().unwrap_or(128),
                    l,
                );
                buf.extend_from_slice(&[r, g, b]);
            }
        }
    } else {
        
        let luma_row = row_bytes;
        for y in 0..h {
            for x in 0..w {
                let luma = raw
                    .get(y * luma_row + x)
                    .copied()
                    .unwrap_or(0);
                let blocks_across = w.div_ceil(sx);
                let chroma_base = luma_row * h;
                let cx = x / sx;
                let cy = y / sy;
                let idx = (cy * blocks_across + cx) * 2;
                let cb = raw.get(chroma_base + idx).copied().unwrap_or(128);
                let cr = raw.get(chroma_base + idx + 1).copied().unwrap_or(128);
                let (r, g, b) = ycbcr_px(luma, cb, cr, l);
                buf.extend_from_slice(&[r, g, b]);
            }
        }
    }
    Ok(Pix::Rgb8(
        Rgb8::from_raw(l.width, l.height, buf).ok_or("tiff: buffer size")?,
    ))
}

/// Expand one component's coding range onto the full eight-bit range: the
/// declared black point becomes zero and the declared white point becomes the
/// top. With the defaults this changes nothing.
fn expand(code: u8, (black, white): (f32, f32)) -> u8 {
    if white <= black {
        return code;
    }
    let v = (code as f32 - black) * 255.0 / (white - black);
    v.round().clamp(0.0, 255.0) as u8
}

/// The declared black and white points expand each component's coding range
/// onto the full range, and the declared coefficients pick the matrix that is
/// inverted. The defaults are the values an ordinary file carries, and with
/// them this is the arithmetic the reader always did.
fn ycbcr_px(y: u8, cb: u8, cr: u8, l: &Layout) -> (u8, u8, u8) {
    let full = |code: u8, (black, white): (f32, f32), coding: f32| {
        let code = code as f32;
        if white <= black {
            code
        } else {
            (code - black) * coding / (white - black)
        }
    };
    let yf = full(y, l.black_white[0], 255.0);
    let cbf = full(cb, l.black_white[1], 127.0);
    let crf = full(cr, l.black_white[2], 127.0);
    let (luma_red, luma_green, luma_blue) = l.luma;
    let r = yf + (2.0 - 2.0 * luma_red) * crf;
    let b = yf + (2.0 - 2.0 * luma_blue) * cbf;
    let g = (yf - luma_red * r - luma_blue * b) / luma_green;
    (
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod subsampled_ycbcr_tests {
    use super::*;

    fn put16(v: &mut Vec<u8>, x: u16) {
        v.extend_from_slice(&x.to_le_bytes());
    }
    fn put32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    /// An uncompressed TIFF: three eight-bit samples per pixel, one strip, the
    /// given photometric reading and chroma subsampling, and the strip written
    /// the way the format stores it, as data units: the luma samples of one
    /// chroma block in reading order, then one Cb and one Cr sample, units
    /// running across the picture and then down it. With no subsampling a data
    /// unit is one pixel and the same order is Y, Cb, Cr per pixel.
    fn tiff(w: u32, h: u32, photometric: u16, sub: Option<(u16, u16)>, data: &[u8]) -> Vec<u8> {
        tiff_with(w, h, photometric, sub, &[], data)
    }

    /// The same file with further tags whose values are rationals, given as
    /// numerator and denominator pairs.
    fn tiff_with(
        w: u32,
        h: u32,
        photometric: u16,
        sub: Option<(u16, u16)>,
        extra: &[(u16, &[(u32, u32)])],
        data: &[u8],
    ) -> Vec<u8> {
        let entries = 10 + sub.is_some() as usize + extra.len();
        let ifd_end = 8 + 2 + entries * 12 + 4;
        let bits_off = ifd_end as u32;
        let mut next = bits_off + 6;
        let mut placed: Vec<(u16, u32, u32)> = Vec::new();
        for (tag, vals) in extra {
            placed.push((*tag, next, vals.len() as u32));
            next += (vals.len() * 8) as u32;
        }
        let data_off = next;
        let mut rows: Vec<(u16, u16, u32, u32)> = vec![
            (256, 3, 1, w),
            (257, 3, 1, h),
            (258, 3, 3, bits_off),
            (259, 3, 1, 1),
            (262, 3, 1, photometric as u32),
            (273, 4, 1, data_off),
            (277, 3, 1, 3),
            (278, 3, 1, h),
            (279, 4, 1, data.len() as u32),
            (284, 3, 1, 1),
        ];
        if let Some((sx, sy)) = sub {
            rows.push((530, 3, 2, sx as u32 | (sy as u32) << 16));
        }
        for (tag, off, count) in &placed {
            rows.push((*tag, 5, *count, *off));
        }
        rows.sort_by_key(|r| r.0);
        let mut out = Vec::new();
        out.extend_from_slice(b"II");
        put16(&mut out, 42);
        put32(&mut out, 8);
        put16(&mut out, rows.len() as u16);
        for (tag, ty, count, val) in rows {
            put16(&mut out, tag);
            put16(&mut out, ty);
            put32(&mut out, count);
            if ty == 3 && count == 1 {
                put16(&mut out, val as u16);
                put16(&mut out, 0);
            } else {
                put32(&mut out, val);
            }
        }
        put32(&mut out, 0);
        for _ in 0..3 {
            put16(&mut out, 8);
        }
        for ((_, vals), (_, off, _)) in extra.iter().zip(placed.iter()) {
            assert_eq!(
                out.len(),
                *off as usize,
                "a tag value must start where its entry says"
            );
            for (num, den) in *vals {
                put32(&mut out, *num);
                put32(&mut out, *den);
            }
        }
        assert_eq!(out.len(), data_off as usize, "the strip starts where the tag says");
        out.extend_from_slice(data);
        out
    }

    /// Y, Cb, Cr as the format's own coefficients give them for an eight-bit
    /// red, green, blue sample.
    fn ycbcr(r: f32, g: f32, b: f32) -> (u8, u8, u8) {
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        let cb = 128.0 - 0.168_736 * r - 0.331_264 * g + 0.5 * b;
        let cr = 128.0 + 0.5 * r - 0.418_688 * g - 0.081_312 * b;
        (
            y.round().clamp(0.0, 255.0) as u8,
            cb.round().clamp(0.0, 255.0) as u8,
            cr.round().clamp(0.0, 255.0) as u8,
        )
    }

    fn rgb_pixels(file: &[u8]) -> Vec<(u8, u8, u8)> {
        let (pix, notes) = decode_with_notes(file).expect("the picture reads");
        assert!(
            !notes.contains(&Warning::ImageIncomplete),
            "a complete picture must not be reported as ending early, got {:?}",
            notes
        );
        match pix {
            Pix::Rgb8(b) => b.as_raw().chunks(3).map(|c| (c[0], c[1], c[2])).collect(),
            other => panic!("expected eight-bit colour, got {:?}", other),
        }
    }

    fn close(got: (u8, u8, u8), want: (u8, u8, u8)) -> bool {
        (got.0 as i32 - want.0 as i32).abs() <= 2
            && (got.1 as i32 - want.1 as i32).abs() <= 2
            && (got.2 as i32 - want.2 as i32).abs() <= 2
    }

    /// Four blocks of one colour each: every chroma sample describes four
    /// pixels of the same colour, so nothing is lost to the subsampling and the
    /// picture must come back as the colours it holds.
    #[test]
    fn a_subsampled_picture_comes_back_as_the_colours_it_holds() {
        let blocks = [(255.0, 0.0, 0.0), (0.0, 255.0, 0.0), (0.0, 0.0, 255.0), (200.0, 200.0, 0.0)];
        let mut data = Vec::new();
        for (r, g, b) in blocks {
            let (y, cb, cr) = ycbcr(r, g, b);
            data.extend_from_slice(&[y, y, y, y, cb, cr]);
        }
        let file = tiff(4, 4, 6, Some((2, 2)), &data);
        let got = rgb_pixels(&file);
        for (i, (r, g, b)) in blocks.iter().enumerate() {
            let want = (*r as u8, *g as u8, *b as u8);
            for dy in 0..2 {
                for dx in 0..2 {
                    let at = (i / 2 * 2 + dy) * 4 + i % 2 * 2 + dx;
                    assert!(
                        close(got[at], want),
                        "block {} pixel {}: wanted {:?}, got {:?} (all {:?})",
                        i,
                        at,
                        want,
                        got[at],
                        got
                    );
                }
            }
        }
    }

    /// The luma of each pixel sits in its own place inside the data unit, so a
    /// grey ramp with no colour in it must keep its steps.
    #[test]
    fn a_subsampled_grey_ramp_keeps_a_step_per_pixel() {
        let luma: Vec<u8> = (0..16u32).map(|i| (16 + 14 * i) as u8).collect();
        let mut data = Vec::new();
        for uy in 0..2 {
            for ux in 0..2 {
                for dy in 0..2 {
                    for dx in 0..2 {
                        data.push(luma[(uy * 2 + dy) * 4 + ux * 2 + dx]);
                    }
                }
                data.push(128);
                data.push(128);
            }
        }
        let file = tiff(4, 4, 6, Some((2, 2)), &data);
        let got = rgb_pixels(&file);
        for (i, want) in luma.iter().enumerate() {
            let want = (*want, *want, *want);
            assert!(
                close(got[i], want),
                "pixel {}: wanted {:?}, got {:?} (all {:?})",
                i,
                want,
                got[i],
                got
            );
        }
    }

    /// A plain red-green-blue picture and a colour picture with no subsampling
    /// take the read they took before: neither may be caught by the reroute
    /// that now handles subsampled chroma.
    #[test]
    fn a_plain_colour_picture_is_still_read_the_way_it_was() {
        let cols = [
            (255u8, 0u8, 0u8),
            (0, 255, 0),
            (0, 0, 255),
            (120, 120, 120),
        ];
        let mut plain = Vec::new();
        let mut colour = Vec::new();
        for (r, g, b) in cols {
            plain.extend_from_slice(&[r, g, b]);
            let (y, cb, cr) = ycbcr(r as f32, g as f32, b as f32);
            colour.extend_from_slice(&[y, cb, cr]);
        }
        let got = rgb_pixels(&tiff(2, 2, 2, None, &plain));
        assert_eq!(got, cols.to_vec(), "a plain colour picture must come back untouched");
        let got = rgb_pixels(&tiff(2, 2, 6, Some((1, 1)), &colour));
        for (i, want) in cols.iter().enumerate() {
            assert!(
                close(got[i], *want),
                "pixel {}: wanted {:?}, got {:?} (all {:?})",
                i,
                want,
                got[i],
                got
            );
        }
    }

    /// A width and a height that the chroma blocks do not divide must not read
    /// or write past the picture.
    #[test]
    fn a_subsampled_picture_of_odd_size_stays_inside_itself() {
        let (y, cb, cr) = ycbcr(40.0, 90.0, 160.0);
        let mut data = Vec::new();
        for _ in 0..9 {
            data.extend_from_slice(&[y, y, y, y, cb, cr]);
        }
        let file = tiff(5, 5, 6, Some((2, 2)), &data);
        let got = rgb_pixels(&file);
        assert_eq!(got.len(), 25);
        for (i, px) in got.iter().enumerate() {
            assert!(
                close(*px, (40, 90, 160)),
                "pixel {}: wanted (40, 90, 160), got {:?}",
                i,
                px
            );
        }
    }

    /// Four colours far enough from mid-grey that a reader ignoring a declared
    /// range or a declared matrix could not land near them by accident.
    const COLOURS: [(u8, u8, u8); 4] = [(220, 20, 30), (20, 200, 40), (30, 40, 220), (200, 190, 20)];

    /// A colour as full-range luma and the two colour differences, with the
    /// coefficients the format gives as its default.
    fn full_range(rgb: (u8, u8, u8)) -> (f32, f32, f32) {
        let (r, g, b) = (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32);
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        let cb = (b - y) / (2.0 * (1.0 - 0.114));
        let cr = (r - y) / (2.0 * (1.0 - 0.299));
        (y, cb, cr)
    }

    fn as_code(v: f32) -> u8 {
        v.round().clamp(0.0, 255.0) as u8
    }

    /// The file declares black and white points for each component instead of
    /// the full range, with the values the format lists for a picture that
    /// carries head and foot room. The reader has to expand the coding range
    /// before it inverts anything.
    #[test]
    fn a_picture_that_declares_its_own_range_comes_back_as_its_colours() {
        let range = [(16u32, 1u32), (235, 1), (128, 1), (240, 1), (128, 1), (240, 1)];
        let mut data = Vec::new();
        for rgb in COLOURS {
            let (y, cb, cr) = full_range(rgb);
            data.extend_from_slice(&[
                as_code(16.0 + y * 219.0 / 255.0),
                as_code(128.0 + cb * 112.0 / 127.0),
                as_code(128.0 + cr * 112.0 / 127.0),
            ]);
        }
        let file = tiff_with(2, 2, 6, Some((1, 1)), &[(532, &range)], &data);
        let got = rgb_pixels(&file);
        for (i, want) in COLOURS.iter().enumerate() {
            assert!(
                close(got[i], *want),
                "pixel {}: wanted {:?}, got {:?} (all {:?})",
                i,
                want,
                got[i],
                got
            );
        }
    }

    /// The file declares its own coefficients, so the reader has to invert the
    /// matrix those describe rather than the one it would otherwise assume.
    #[test]
    fn a_picture_that_declares_its_own_matrix_comes_back_as_its_colours() {
        let coeff = [(2126u32, 10000u32), (7152, 10000), (722, 10000)];
        let (luma_red, luma_green, luma_blue) = (0.2126f32, 0.7152, 0.0722);
        let mut data = Vec::new();
        for rgb in COLOURS {
            let (r, g, b) = (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32);
            let y = luma_red * r + luma_green * g + luma_blue * b;
            let cb = (b - y) / (2.0 * (1.0 - luma_blue));
            let cr = (r - y) / (2.0 * (1.0 - luma_red));
            data.extend_from_slice(&[as_code(y), as_code(128.0 + cb), as_code(128.0 + cr)]);
        }
        let file = tiff_with(2, 2, 6, Some((1, 1)), &[(529, &coeff)], &data);
        let got = rgb_pixels(&file);
        for (i, want) in COLOURS.iter().enumerate() {
            assert!(
                close(got[i], *want),
                "pixel {}: wanted {:?}, got {:?} (all {:?})",
                i,
                want,
                got[i],
                got
            );
        }
    }

    /// The same tag applies to a plain colour picture: this one declares 16 and
    /// 235 for each of its three components, so every colour is coded into the
    /// narrower range and the reader has to expand it back.
    #[test]
    fn a_plain_colour_picture_that_declares_its_own_range_comes_back_as_its_colours() {
        let range = [(16u32, 1u32), (235, 1), (16, 1), (235, 1), (16, 1), (235, 1)];
        let mut data = Vec::new();
        for rgb in COLOURS {
            for c in [rgb.0, rgb.1, rgb.2] {
                data.push(as_code(16.0 + c as f32 * 219.0 / 255.0));
            }
        }
        let file = tiff_with(2, 2, 2, None, &[(532, &range)], &data);
        let got = rgb_pixels(&file);
        for (i, want) in COLOURS.iter().enumerate() {
            assert!(
                close(got[i], *want),
                "pixel {}: wanted {:?}, got {:?} (all {:?})",
                i,
                want,
                got[i],
                got
            );
        }
    }

    /// A file that states the defaults must read exactly as one that states
    /// nothing, so that honouring the tags cannot move an ordinary picture.
    #[test]
    fn a_picture_that_declares_the_defaults_reads_as_one_that_declares_nothing() {
        let range = [(0u32, 1u32), (255, 1), (128, 1), (255, 1), (128, 1), (255, 1)];
        let coeff = [(299u32, 1000u32), (587, 1000), (114, 1000)];
        let mut data = Vec::new();
        for rgb in COLOURS {
            let (y, cb, cr) = full_range(rgb);
            data.extend_from_slice(&[as_code(y), as_code(128.0 + cb), as_code(128.0 + cr)]);
        }
        let bare = rgb_pixels(&tiff(2, 2, 6, Some((1, 1)), &data));
        let declared = rgb_pixels(&tiff_with(
            2,
            2,
            6,
            Some((1, 1)),
            &[(532, &range), (529, &coeff)],
            &data,
        ));
        assert_eq!(bare, declared, "a declared default must change nothing");
        let rgb_defaults = [(0u32, 1u32), (255, 1), (0, 1), (255, 1), (0, 1), (255, 1)];
        let mut plain = Vec::new();
        for rgb in COLOURS {
            plain.extend_from_slice(&[rgb.0, rgb.1, rgb.2]);
        }
        let plain_bare = rgb_pixels(&tiff(2, 2, 2, None, &plain));
        let plain_declared = rgb_pixels(&tiff_with(
            2,
            2,
            2,
            None,
            &[(532, &rgb_defaults)],
            &plain,
        ));
        assert_eq!(
            plain_bare, plain_declared,
            "a declared default must change nothing on the plain path either"
        );
        assert_eq!(plain_bare, COLOURS.to_vec(), "and the plain picture is untouched");
        for (i, want) in COLOURS.iter().enumerate() {
            assert!(
                close(bare[i], *want),
                "pixel {}: wanted {:?}, got {:?} (all {:?})",
                i,
                want,
                bare[i],
                bare
            );
        }
    }

    /// Photometric 5 (separated) reads four samples a pixel, but a file that
    /// declares three samples has only three bytes a pixel on disk. On the last
    /// row the reader asked for bytes past the end and panicked.
    #[test]
    fn a_separated_picture_that_declares_too_few_samples_does_not_panic() {
        for w in [2u32, 5, 8, 13] {
            let data = vec![0x55u8; (w * 3) as usize];
            let file = tiff(w, 1, 5, None, &data);
            let got = std::panic::catch_unwind(|| decode_with_notes(&file).map(|_| ()));
            assert!(got.is_ok(), "photometric 5, {w}x1, three declared samples panicked");
        }
    }

}
