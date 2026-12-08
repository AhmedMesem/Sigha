


























pub mod encode;
pub use encode::{encode_lossless, encode_lossless_tuned, encode_lossless_with_icc, encode_lossless_with_meta};
pub mod lossless;
pub mod lossy;
pub mod vp8_tables;



#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    
    pub rgba: Vec<u8>,
    
    pub alpha: bool,
}

impl Picture {
    
    
    pub fn to_pix(self) -> crate::pix::Pix {
        if self.alpha {
            crate::pix::Pix::Rgba8(
                crate::pix::Rgba8::from_raw(self.width, self.height, self.rgba).expect("rgba length"),
            )
        } else {
            let mut rgb = Vec::with_capacity(self.width as usize * self.height as usize * 3);
            for pixel in self.rgba.as_chunks::<4>().0 {
                rgb.extend_from_slice(&pixel[..3]);
            }
            crate::pix::Pix::Rgb8(
                crate::pix::Rgb8::from_raw(self.width, self.height, rgb).expect("rgb length"),
            )
        }
    }
}



pub fn is_animated(data: &[u8]) -> bool {
    match chunks(data) {
        Ok(list) => list
            .iter()
            .any(|(chunk, _)| matches!(chunk, Chunk::Other(f) if f == b"ANIM" || f == b"ANMF")),
        Err(_) => false,
    }
}


pub fn pixels(data: &[u8]) -> Result<Picture, String> {
    if !is_webp(data) {
        return Err("webp: not a RIFF/WEBP file".to_string());
    }
    if is_animated(data) {
        return Err("webp: the file is animated; this reader decodes still pictures only".to_string());
    }
    for (chunk, body) in chunks(data)? {
        match chunk {
            Chunk::Vp8l => return lossless::decode(body),
            
            
            
            Chunk::Vp8 => return lossy::decode_file(data),
            _ => {}
        }
    }
    Err("webp: the file carries no picture bitstream".to_string())
}


pub fn is_webp(data: &[u8]) -> bool {
    data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP"
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    
    Lossy,
    
    Lossless,
}



#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chunk {
    
    Extended,
    
    Vp8,
    
    Vp8l,
    
    Alpha,
    
    Other([u8; 4]),
}

impl Chunk {
    fn of(fourcc: [u8; 4]) -> Chunk {
        match &fourcc {
            b"VP8X" => Chunk::Extended,
            b"VP8 " => Chunk::Vp8,
            b"VP8L" => Chunk::Vp8l,
            b"ALPH" => Chunk::Alpha,
            _ => Chunk::Other(fourcc),
        }
    }
}


pub fn chunks(data: &[u8]) -> Result<Vec<(Chunk, &[u8])>, String> {
    if !is_webp(data) {
        return Err("webp: not a RIFF/WEBP file".to_string());
    }
    let declared = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let end = (8 + declared).min(data.len());
    let mut out = Vec::new();
    let mut at = 12usize;
    while at + 8 <= end {
        let fourcc = [data[at], data[at + 1], data[at + 2], data[at + 3]];
        let len = u32::from_le_bytes([data[at + 4], data[at + 5], data[at + 6], data[at + 7]]) as usize;
        let start = at + 8;
        let stop = start.checked_add(len).ok_or("webp: chunk length overflows")?;
        if stop > data.len() {
            return Err(format!(
                "webp: {} claims {} bytes, the file holds {}",
                String::from_utf8_lossy(&fourcc),
                len,
                data.len() - start
            ));
        }
        out.push((Chunk::of(fourcc), &data[start..stop]));
        
        
        at = stop + (len & 1);
    }
    if out.is_empty() {
        return Err("webp: no chunks".to_string());
    }
    Ok(out)
}



pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let chunks = chunks(data).ok()?;
    for (kind, body) in &chunks {
        match kind {
            Chunk::Extended => {
                if body.len() < 10 {
                    return None;
                }
                let w = u32::from_le_bytes([body[4], body[5], body[6], 0]) + 1;
                let h = u32::from_le_bytes([body[7], body[8], body[9], 0]) + 1;
                return Some((w, h));
            }
            Chunk::Vp8l => return lossless_size(body),
            Chunk::Vp8 => return lossy_size(body),
            _ => {}
        }
    }
    None
}


pub fn stream(data: &[u8]) -> Option<(Stream, bool)> {
    let chunks = chunks(data).ok()?;
    
    
    
    let mut alpha = false;
    let mut kind = None;
    for (chunk, body) in &chunks {
        match chunk {
            Chunk::Vp8l => kind = Some((Stream::Lossless, lossless_flags(body)?.1)),
            Chunk::Vp8 => kind = Some((Stream::Lossy, false)),
            Chunk::Alpha => alpha = true,
            _ => {}
        }
    }
    kind.map(|(s, own_alpha)| (s, alpha || own_alpha))
}



fn lossless_header(body: &[u8]) -> Option<(u32, u32, bool)> {
    if body.len() < 5 || body[0] != 0x2f {
        return None;
    }
    let bits = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
    let w = (bits & 0x3FFF) + 1;
    let h = ((bits >> 14) & 0x3FFF) + 1;
    let alpha = (bits >> 28) & 1 == 1;
    Some((w, h, alpha))
}

fn lossless_size(body: &[u8]) -> Option<(u32, u32)> {
    lossless_header(body).map(|(w, h, _)| (w, h))
}

fn lossless_flags(body: &[u8]) -> Option<(u32, bool)> {
    lossless_header(body).map(|(_, _, a)| (0, a))
}




fn lossy_size(body: &[u8]) -> Option<(u32, u32)> {
    if body.len() < 10 {
        return None;
    }
    let tag = u32::from_le_bytes([body[0], body[1], body[2], 0]);
    if tag & 1 != 0 {
        return None; 
    }
    if body[3] != 0x9d || body[4] != 0x01 || body[5] != 0x2a {
        return None;
    }
    let w = u16::from_le_bytes([body[6], body[7]]) & 0x3FFF;
    let h = u16::from_le_bytes([body[8], body[9]]) & 0x3FFF;
    (w > 0 && h > 0).then_some((w as u32, h as u32))
}

