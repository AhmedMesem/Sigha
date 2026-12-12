use crate::pix::Pix;

const TAG_WIDTH: u16 = 256;
const TAG_HEIGHT: u16 = 257;
const TAG_BITS: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_SAMPLES: u16 = 277;
const TAG_ROWS_PER_STRIP: u16 = 278;
const TAG_STRIP_COUNTS: u16 = 279;
const TAG_PLANAR: u16 = 284;
const TAG_EXTRA_SAMPLES: u16 = 338;
const TAG_SAMPLE_FORMAT: u16 = 339;

const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;

const COMPRESSION_DEFLATE: u16 = 8;

const PHOTOMETRIC_BLACK_IS_ZERO: u16 = 1;
const PHOTOMETRIC_RGB: u16 = 2;

/// Write a picture as a TIFF.
///
/// The pictures this writer carries are L8, L16, RGB8, RGB16 and RGBA8. The
/// other three `Pix` variants hold an alpha sample that none of those layouts
/// has, so they are refused rather than written without it: a file that reads
/// back as a different picture is worse than a conversion that says it cannot
/// do the job, and `imgconv` hands this function any `Pix` a reader produced.
pub fn encode(img: &Pix) -> Result<Vec<u8>, String> {
    // A picture with no pixels has no rows to put in a strip, and the file that
    // came out of this writer for one was a header with an empty strip table
    // that the reader refuses ("tiff: empty image"). The writer refuses it here
    // instead, where the caller can still do something about it, rather than
    // leaving a file behind that nothing can open.
    if img.width() == 0 || img.height() == 0 {
        return Err(format!(
            "tiff: a {} x {} picture has no pixels to write",
            img.width(),
            img.height()
        ));
    }
    let (w, h, samples, bits, photometric, bytes, extra) = samples_of(img)?;
    let row_bytes = w as usize * samples as usize * (bits as usize / 8);
    let rows_per_strip = h.clamp(1, 64);
    let strip_count = h.div_ceil(rows_per_strip) as usize;

    let mut strips: Vec<Vec<u8>> = Vec::with_capacity(strip_count);
    for i in 0..strip_count {
        let y0 = i as u32 * rows_per_strip;
        let y1 = (y0 + rows_per_strip).min(h);
        let start = y0 as usize * row_bytes;
        let end = y1 as usize * row_bytes;
        strips.push(sigha_compress::deflate::zlib::compress(&bytes[start..end.min(bytes.len())]));
    }
    let compression = COMPRESSION_DEFLATE;

    let mut tags: Vec<(u16, u16, u32, Vec<u32>)> = Vec::new();
    tags.push((TAG_WIDTH, TYPE_LONG, 1, vec![w]));
    tags.push((TAG_HEIGHT, TYPE_LONG, 1, vec![h]));
    tags.push((TAG_BITS, TYPE_SHORT, samples as u32, vec![bits as u32; samples as usize]));
    tags.push((TAG_COMPRESSION, TYPE_SHORT, 1, vec![compression as u32]));
    tags.push((TAG_PHOTOMETRIC, TYPE_SHORT, 1, vec![photometric as u32]));
    tags.push((TAG_STRIP_OFFSETS, TYPE_LONG, strip_count as u32, vec![0; strip_count]));
    tags.push((TAG_SAMPLES, TYPE_SHORT, 1, vec![samples as u32]));
    tags.push((TAG_ROWS_PER_STRIP, TYPE_LONG, 1, vec![rows_per_strip]));
    tags.push((TAG_STRIP_COUNTS, TYPE_LONG, strip_count as u32, vec![0; strip_count]));
    tags.push((TAG_PLANAR, TYPE_SHORT, 1, vec![1]));
    if extra > 0 {
        tags.push((TAG_EXTRA_SAMPLES, TYPE_SHORT, 1, vec![extra as u32]));
    }
    tags.push((TAG_SAMPLE_FORMAT, TYPE_SHORT, samples as u32, vec![1; samples as usize]));
    tags.sort_by_key(|t| t.0);

    let mut data = Vec::new();
    data.extend_from_slice(b"II");
    data.extend_from_slice(&42u16.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes()); 
    let mut offsets = Vec::with_capacity(strip_count);
    let mut counts = Vec::with_capacity(strip_count);
    for s in &strips {
        offsets.push(data.len() as u32);
        counts.push(s.len() as u32);
        data.extend_from_slice(s);
    }

    let mut arrays: Vec<(u16, u32)> = Vec::new();
    let mut arrays_bytes: Vec<u8> = Vec::new();
    for (tag, typ, count, values) in tags.iter_mut() {
        match *tag {
            TAG_STRIP_OFFSETS => *values = offsets.clone(),
            TAG_STRIP_COUNTS => *values = counts.clone(),
            _ => {}
        }
        let size = match *typ {
            TYPE_SHORT => 2,
            _ => 4,
        };
        if (*count as usize) * size > 4 {
            let at = data.len() + arrays_bytes.len();
            arrays.push((*tag, at as u32));
            for v in values.iter() {
                if *typ == TYPE_SHORT {
                    arrays_bytes.extend_from_slice(&(*v as u16).to_le_bytes());
                } else {
                    arrays_bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
    }
    data.extend_from_slice(&arrays_bytes);

    let ifd_off = data.len() as u32;
    data[4..8].copy_from_slice(&ifd_off.to_le_bytes());
    data.extend_from_slice(&(tags.len() as u16).to_le_bytes());
    for (tag, typ, count, values) in &tags {
        data.extend_from_slice(&tag.to_le_bytes());
        data.extend_from_slice(&typ.to_le_bytes());
        data.extend_from_slice(&count.to_le_bytes());
        let size = if *typ == TYPE_SHORT { 2 } else { 4 };
        if (*count as usize) * size > 4 {
            let at = arrays
                .iter()
                .find(|(t, _)| t == tag)
                .map(|(_, at)| *at)
                .unwrap_or(0);
            data.extend_from_slice(&at.to_le_bytes());
        } else {
            
            let mut inline = [0u8; 4];
            for (i, v) in values.iter().take(2).enumerate() {
                if *typ == TYPE_SHORT {
                    inline[i * 2..i * 2 + 2].copy_from_slice(&(*v as u16).to_le_bytes());
                } else {
                    inline[0..4].copy_from_slice(&v.to_le_bytes());
                    break;
                }
            }
            data.extend_from_slice(&inline);
        }
    }
    data.extend_from_slice(&0u32.to_le_bytes()); 
    Ok(data)
}

/// The samples, the bits, the photometric, the bytes and the extra a layout carries.
/// A tuple this wide is unreadable at every call site, and clippy says so.
type Layout = (u32, u32, u16, u16, u16, Vec<u8>, u16);

/// The layout a picture is written with, or why it has none here.
fn samples_of(img: &Pix) -> Result<Layout, String> {
    let (w, h) = (img.width(), img.height());
    Ok(match img {
        Pix::L8(b) => (w, h, 1, 8, PHOTOMETRIC_BLACK_IS_ZERO, b.as_raw().to_vec(), 0),
        Pix::L16(b) => {
            let mut bytes = Vec::with_capacity(b.as_raw().len() * 2);
            for v in b.as_raw() {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            (w, h, 1, 16, PHOTOMETRIC_BLACK_IS_ZERO, bytes, 0)
        }
        Pix::Rgb8(b) => (w, h, 3, 8, PHOTOMETRIC_RGB, b.as_raw().to_vec(), 0),
        Pix::Rgb16(b) => {
            let mut bytes = Vec::with_capacity(b.as_raw().len() * 2);
            for v in b.as_raw() {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            (w, h, 3, 16, PHOTOMETRIC_RGB, bytes, 0)
        }
        Pix::Rgba8(b) => (w, h, 4, 8, PHOTOMETRIC_RGB, b.as_raw().to_vec(), 2),
        Pix::La8(_) | Pix::La16(_) | Pix::Rgba16(_) => {
            let k = kind(img);
            return Err(format!(
                "tiff: the writer does not carry a {k} picture yet: it writes L8, L16, RGB8, RGB16 and \
                 RGBA8, and a {k} holds an alpha sample that none of those layouts has. The picture is \
                 refused rather than written without it"
            ));
        }
    })
}

/// The name a refusal uses for the picture it will not write.
fn kind(img: &Pix) -> &'static str {
    match img {
        Pix::L8(_) => "L8",
        Pix::La8(_) => "La8",
        Pix::L16(_) => "L16",
        Pix::La16(_) => "La16",
        Pix::Rgb8(_) => "Rgb8",
        Pix::Rgba8(_) => "Rgba8",
        Pix::Rgb16(_) => "Rgb16",
        Pix::Rgba16(_) => "Rgba16",
    }
}

pub fn save(img: &Pix, path: &str) -> Result<(), String> {
    let data = encode(img)?;
    crate::util::write_new(path, &data)
}
