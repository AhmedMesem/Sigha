use crate::pix::{Pix, Rgb8, Rgba8};

pub fn is_bmp(data: &[u8]) -> bool {
    data.len() >= 18 && &data[0..2] == b"BM"
}

pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if !is_bmp(data) || data.len() < 26 {
        return None;
    }
    // The twelve-byte header that OS/2 1.x wrote holds two sixteen-bit sizes,
    // and the forty-byte header every other bitmap carries holds two
    // thirty-two-bit ones. Reading the short layout as the long one takes the
    // plane count and the bit depth for the picture's size, which turns a valid
    // forty by twenty-four file into one claiming fifteen million pixels.
    if u32_at(data, 14)? == 12 {
        let w = u16_at(data, 18)? as u32;
        let h = u16_at(data, 20)? as u32;
        return (w > 0 && h > 0).then_some((w, h));
    }
    let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]);
    let h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
    (w > 0 && h != 0).then_some((w as u32, h.unsigned_abs()))
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    let b = d.get(at..at + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn i32_at(d: &[u8], at: usize) -> Option<i32> {
    u32_at(d, at).map(|v| v as i32)
}

fn channel(v: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    let raw = (v & mask) >> shift;
    ((raw as u64 * 255 + max as u64 / 2) / max as u64) as u8
}

pub fn decode(data: &[u8]) -> Result<Pix, String> {
    if !is_bmp(data) {
        return Err("bmp: the file does not start with BM".into());
    }
    let offset = u32_at(data, 10).ok_or("bmp: the file header is cut short")? as usize;
    let dib = u32_at(data, 14).ok_or("bmp: the header size is missing")? as usize;
    let (width, height, top_down, bpp, compression, colors_used) = if dib == 12 {
        let w = u16_at(data, 18).ok_or("bmp: the core header is cut short")? as u32;
        let h = u16_at(data, 20).ok_or("bmp: the core header is cut short")? as u32;
        let bpp = u16_at(data, 24).ok_or("bmp: the core header is cut short")?;
        (w, h, false, bpp, 0u32, 0u32)
    } else if dib >= 40 {
        let w = i32_at(data, 18).ok_or("bmp: the info header is cut short")?;
        let h = i32_at(data, 22).ok_or("bmp: the info header is cut short")?;
        if w <= 0 {
            return Err(format!("bmp: width {w} is not a picture"));
        }
        if h == 0 {
            return Err("bmp: height 0 is not a picture".into());
        }
        let bpp = u16_at(data, 28).ok_or("bmp: the info header is cut short")?;
        let compression = u32_at(data, 30).ok_or("bmp: the info header is cut short")?;
        let colors_used = u32_at(data, 46).unwrap_or(0);
        (w as u32, h.unsigned_abs(), h < 0, bpp, compression, colors_used)
    } else {
        return Err(format!("bmp: a {dib}-byte header is not one this reader knows"));
    };
    if !matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32) {
        return Err(format!("bmp: {bpp} bits per pixel is not one this reader knows"));
    }
    match compression {
        0 => {}
        1 | 2 => {
            return Err(format!(
                "bmp: compression {compression} is RLE, which this reader does not do"
            ))
        }
        3 => {
            if !matches!(bpp, 16 | 32) {
                return Err(format!("bmp: bit fields with {bpp} bits per pixel is not a BMP layout"));
            }
        }
        4 | 5 => {
            return Err(format!(
                "bmp: compression {compression} is an embedded JPEG or PNG, which this reader does not do"
            ))
        }
        other => return Err(format!("bmp: compression {other} is not one this reader knows")),
    }
    if width > 1 << 20 || height > 1 << 20 {
        return Err(format!("bmp: {width} by {height} is larger than this reader accepts"));
    }

    let entry = if dib == 12 { 3 } else { 4 };
    let palette_at = 14 + dib;
    let palette_len = if bpp <= 8 {
        let n = if colors_used > 0 { colors_used as usize } else { 1usize << bpp };
        n.min(256)
    } else {
        0
    };
    let mut palette: Vec<[u8; 3]> = Vec::with_capacity(palette_len);
    for i in 0..palette_len {
        let at = palette_at + i * entry;
        let b = data.get(at).copied().ok_or("bmp: the palette is cut short")?;
        let g = data.get(at + 1).copied().ok_or("bmp: the palette is cut short")?;
        let r = data.get(at + 2).copied().ok_or("bmp: the palette is cut short")?;
        palette.push([r, g, b]);
    }
    if bpp <= 8 && palette.is_empty() {
        return Err(format!("bmp: {bpp} bits per pixel with no palette"));
    }

    let (mask_r, mask_g, mask_b, mask_a) = if bpp == 16 || bpp == 32 {
        if compression == 3 {
            let at = 14 + 40;
            (
                u32_at(data, at).ok_or("bmp: the bit fields are cut short")?,
                u32_at(data, at + 4).ok_or("bmp: the bit fields are cut short")?,
                u32_at(data, at + 8).ok_or("bmp: the bit fields are cut short")?,
                if dib >= 56 { u32_at(data, at + 12).unwrap_or(0) } else { 0 },
            )
        } else if bpp == 16 {
            (0x7c00, 0x03e0, 0x001f, 0)
        } else {
            (0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000)
        }
    } else {
        (0, 0, 0, 0)
    };

    let stride = (width as usize * bpp as usize).div_ceil(32) * 4;
    let body = data.get(offset..).ok_or("bmp: the pixel data starts past the end of the file")?;
    if body.len() < stride * height as usize {
        return Err(format!(
            "bmp: the pixel data is {} bytes, {width} by {height} at {bpp} bits needs {}",
            body.len(),
            stride * height as usize
        ));
    }

    let mut rgb = Rgb8::new(width, height);
    let mut alpha = vec![0u8; width as usize * height as usize];
    for y in 0..height as usize {
        let src = if top_down { y } else { height as usize - 1 - y };
        let row = &body[src * stride..(src + 1) * stride];
        for x in 0..width as usize {
            let (r, g, b, a) = match bpp {
                1 | 4 | 8 => {
                    let per_byte = 8 / bpp as usize;
                    let byte = row[x / per_byte];
                    let shift = 8 - bpp as usize * (x % per_byte + 1);
                    let index = ((byte >> shift) as usize) & ((1 << bpp) - 1);
                    let e = palette.get(index).ok_or_else(|| {
                        format!("bmp: palette index {index} but the palette holds {}", palette.len())
                    })?;
                    (e[0], e[1], e[2], 255u8)
                }
                16 => {
                    let v = u16_at(row, x * 2).ok_or("bmp: a row is cut short")? as u32;
                    (channel(v, mask_r), channel(v, mask_g), channel(v, mask_b), 255)
                }
                24 => {
                    let at = x * 3;
                    (row[at + 2], row[at + 1], row[at], 255)
                }
                _ => {
                    let v = u32_at(row, x * 4).ok_or("bmp: a row is cut short")?;
                    let a = if mask_a == 0 { 255 } else { channel(v, mask_a) };
                    (channel(v, mask_r), channel(v, mask_g), channel(v, mask_b), a)
                }
            };
            rgb.put_pixel(x as u32, y as u32, [r, g, b]);
            alpha[y * width as usize + x] = a;
        }
    }
    
    if bpp == 32 && alpha.iter().any(|&a| a != 0) {
        let mut out = Rgba8::new(width, height);
        for (i, p) in rgb.pixels().enumerate() {
            out.put_pixel(
                (i % width as usize) as u32,
                (i / width as usize) as u32,
                [p[0], p[1], p[2], alpha[i]],
            );
        }
        return Ok(Pix::Rgba8(out));
    }
    Ok(Pix::Rgb8(rgb))
}
