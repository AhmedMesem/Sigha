/// The most one colour profile may cost. Measured rather than chosen: the
/// fifty-five profiles under `/usr/share/color` and `/usr/share/ghostscript` on
/// this machine declare between 416 bytes and 431,756, and every one of them
/// declares exactly the bytes it holds. A press profile with large tables is a
/// few hundred kilobytes, so four megabytes is ten times the largest real one
/// here and still a ceiling rather than a target.
pub const ICC_MAX: usize = 4 << 20;

/// A profile's header is 128 bytes and its first four are its own size, so a
/// declared size under this cannot be a profile.
const ICC_HEADER: usize = 128;

/// Why the colour profile a file carries was not read. A profile that is not
/// read is not a profile that was not there: the picture comes out in the wrong
/// colours, so the reason is carried to the report rather than dropped here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IccRefusal {
    /// It inflates past [`ICC_MAX`], so it was never held whole.
    TooLarge,
    /// Its own header declares more bytes than the file holds.
    CutShort { declared: usize, held: usize },
    /// Its own header declares too few bytes to be a profile.
    NotAProfile { declared: usize },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    
    pub icc: Option<Vec<u8>>,
    
    pub exif: Option<Vec<u8>>,
    
    pub icc_refusal: Option<IccRefusal>,
}

impl Meta {
    
    pub fn is_empty(&self) -> bool {
        self.icc.is_none() && self.exif.is_none()
    }
}

pub fn read(data: &[u8]) -> Meta {
    let (raw, mut icc_refusal) = icc_within(data);
    let icc = match raw {
        Some(raw) => match profile(&raw) {
            Ok(profile) => Some(profile),
            Err(refusal) => {
                icc_refusal = Some(refusal);
                None
            }
        },
        None => None,
    };
    Meta { icc, exif: exif(data), icc_refusal }
}

/// A profile's own size, from its own header: the first four bytes, big-endian,
/// and the ICC specification says everything past that is padding. Reading it
/// is what makes the ceiling above a fixed number rather than the file's own
/// claim, and checking it is what catches a profile that says one size and
/// holds another.
fn profile(raw: &[u8]) -> Result<Vec<u8>, IccRefusal> {
    let Some(head) = raw.get(..4) else {
        return Err(IccRefusal::NotAProfile { declared: 0 });
    };
    let declared = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if declared < ICC_HEADER {
        return Err(IccRefusal::NotAProfile { declared });
    }
    if declared > raw.len() {
        return Err(IccRefusal::CutShort { declared, held: raw.len() });
    }
    Ok(raw[..declared].to_vec())
}

fn icc_within(data: &[u8]) -> (Option<Vec<u8>>, Option<IccRefusal>) {
    if data.starts_with(&[0xFF, 0xD8]) {
        return (jpeg_icc(data), None);
    }
    if crate::webp::is_webp(data) {
        return (webp_icc(data), None);
    }
    if crate::png_read::is_png(data) {
        return png_icc(data);
    }
    (None, None)
}

pub fn exif(data: &[u8]) -> Option<Vec<u8>> {
    if data.starts_with(&[0xFF, 0xD8]) {
        return jpeg_exif(data);
    }
    if crate::webp::is_webp(data) {
        return webp_exif(data);
    }
    if crate::png_read::is_png(data) {
        return png_exif(data);
    }
    None
}

fn jpeg_exif(data: &[u8]) -> Option<Vec<u8>> {
    const HEAD: &[u8] = b"Exif\0\0";
    let mut pos = 2usize;
    loop {
        if pos + 4 > data.len() || data[pos] != 0xFF {
            return None;
        }
        let m = data[pos + 1];
        if m == 0xFF {
            pos += 1;
            continue;
        }
        if m == 0xD8 || m == 0xDA || m == 0xD9 {
            return None;
        }
        let len = ((data[pos + 2] as usize) << 8) | data[pos + 3] as usize;
        if len < 2 {
            return None;
        }
        let body = data.get(pos + 4..pos + 2 + len)?;
        if m == 0xE1 && body.starts_with(HEAD) && body.len() > HEAD.len() {
            return Some(body[HEAD.len()..].to_vec());
        }
        pos += 2 + len;
    }
}

fn webp_exif(data: &[u8]) -> Option<Vec<u8>> {
    let chunks = crate::webp::chunks(data).ok()?;
    chunks.iter().find_map(|(kind, body)| match kind {
        crate::webp::Chunk::Other(tag) if tag == b"EXIF" => Some(body.to_vec()),
        _ => { sigha_base::law!(catchall); None },
    })
}

fn png_exif(data: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 8usize;
    while pos + 8 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let ty = data.get(pos + 4..pos + 8)?;
        let body = data.get(pos + 8..pos + 8 + len)?;
        if ty == b"eXIf" {
            return Some(body.to_vec());
        }
        pos += 12 + len;
    }
    None
}

pub const EXIF_MAX: usize = 65_527;

pub fn jpeg_app1(exif: &[u8]) -> Option<Vec<u8>> {
    if exif.len() > EXIF_MAX {
        return None;
    }
    let mut body = Vec::with_capacity(exif.len() + 6);
    body.extend_from_slice(b"Exif\0\0");
    body.extend_from_slice(exif);
    Some(body)
}

pub fn with_orientation(exif: &[u8], value: u16) -> Option<Vec<u8>> {
    let le = exif.starts_with(b"II");
    let be = exif.starts_with(b"MM");
    if !le && !be {
        return None;
    }
    let rd16 = |b: &[u8], o: usize| -> Option<u16> {
        let s = b.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) })
    };
    let rd32 = |b: &[u8], o: usize| -> Option<usize> {
        let s = b.get(o..o + 4)?;
        Some(if le { u32::from_le_bytes([s[0], s[1], s[2], s[3]]) } else { u32::from_be_bytes([s[0], s[1], s[2], s[3]]) } as usize)
    };
    let ifd = rd32(exif, 4)?;
    let n = rd16(exif, ifd)? as usize;
    for i in 0..n.min(512) {
        let e = ifd + 2 + i * 12;
        if rd16(exif, e)? != 0x0112 {
            continue;
        }
        if e + 10 > exif.len() {
            return None;
        }
        let mut out = exif.to_vec();
        let v = if le { value.to_le_bytes() } else { value.to_be_bytes() };
        out[e + 8] = v[0];
        out[e + 9] = v[1];
        return Some(out);
    }
    None
}

fn jpeg_icc(data: &[u8]) -> Option<Vec<u8>> {
    const HEAD: &[u8] = b"ICC_PROFILE\0";
    let mut pos = 2usize;
    let mut parts: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut count: Option<u8> = None;
    loop {
        if pos + 4 > data.len() || data[pos] != 0xFF {
            break;
        }
        let m = data[pos + 1];
        if m == 0xFF {
            pos += 1;
            continue;
        }
        if m == 0xD8 || m == 0xDA || m == 0xD9 {
            break;
        }
        let len = ((data[pos + 2] as usize) << 8) | data[pos + 3] as usize;
        if len < 2 {
            break;
        }
        let body = data.get(pos + 4..pos + 2 + len)?;
        if m == 0xE2 && body.len() > 14 && body.starts_with(HEAD) {
            let seq = body[12];
            let total = body[13];
            if seq == 0 || total == 0 || seq > total {
                return None;
            }
            match count {
                Some(c) if c != total => return None,
                _ => count = Some(total),
            }
            parts.push((seq, body[14..].to_vec()));
        }
        pos += 2 + len;
    }
    if parts.is_empty() {
        return None;
    }
    if count != Some(parts.len() as u8) {
        return None;
    }
    parts.sort_by_key(|p| p.0);
    for (i, (seq, _)) in parts.iter().enumerate() {
        if *seq as usize != i + 1 {
            return None;
        }
    }
    let mut out = Vec::with_capacity(parts.iter().map(|p| p.1.len()).sum());
    for (_, body) in parts {
        out.extend_from_slice(&body);
    }
    Some(out)
}

fn webp_icc(data: &[u8]) -> Option<Vec<u8>> {
    let chunks = crate::webp::chunks(data).ok()?;
    chunks.iter().find_map(|(kind, body)| match kind {
        crate::webp::Chunk::Other(tag) if tag == b"ICCP" => Some(body.to_vec()),
        _ => { sigha_base::law!(catchall); None },
    })
}

fn png_icc(data: &[u8]) -> (Option<Vec<u8>>, Option<IccRefusal>) {
    let mut pos = 8usize;
    while pos + 8 <= data.len() {
        let Some(len): Option<usize> =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                .try_into()
                .ok()
        else {
            return (None, None);
        };
        let (Some(ty), Some(body)) = (data.get(pos + 4..pos + 8), data.get(pos + 8..pos + 8 + len))
        else {
            return (None, None);
        };
        if ty == b"iCCP" {
            let Some(nul) = body.iter().position(|b| *b == 0) else {
                return (None, None);
            };
            if nul == 0 || nul > 79 {
                return (None, None);
            }
            let Some(0) = body.get(nul + 1).copied() else {
                return (None, None);
            };
            // The ceiling is asked here, before the inflate, and it is a fixed
            // number: `crate::zlib::unzlib` hands every caller a gigabyte
            // whatever it is decompressing, which for a profile a few
            // kilobytes wide is a ceiling that came from nowhere.
            return match sigha_compress::deflate::inflate::zlib_inflate(&body[nul + 2..], Some(ICC_MAX)) {
                Ok(raw) => (Some(raw), None),
                Err(sigha_compress::deflate::inflate::InflateError::TooLarge) => {
                    (None, Some(IccRefusal::TooLarge))
                }
                Err(_) => (None, None),
            };
        }
        pos += 12 + len;
    }
    (None, None)
}

pub fn jpeg_icc_segments(icc: &[u8]) -> Vec<Vec<u8>> {
    const HEAD: &[u8] = b"ICC_PROFILE\0";
    const MAX: usize = 65_519;
    let total = icc.len().div_ceil(MAX);
    let mut out = Vec::with_capacity(total);
    for (i, chunk) in icc.chunks(MAX).enumerate() {
        let mut body = Vec::with_capacity(chunk.len() + 14);
        body.extend_from_slice(HEAD);
        body.push((i + 1) as u8);
        body.push(total as u8);
        body.extend_from_slice(chunk);
        out.push(body);
    }
    out
}
