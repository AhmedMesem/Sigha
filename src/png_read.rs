use crate::pix::{La16, La8, L16, L8, Pix, Rgb16, Rgb8, Rgba16, Rgba8};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

const PASSES: [(u32, u32, u32, u32); 7] =
    [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];

pub fn is_png(data: &[u8]) -> bool {
    data.len() >= 8 && data[..8] == SIGNATURE
}

pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if !is_png(data) || data.len() < 24 || &data[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    (w > 0 && h > 0).then_some((w, h))
}

struct Ihdr {
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    interlace: u8,
}

struct Pass {
    x0: u32,
    y0: u32,
    dx: u32,
    dy: u32,
    width: u32,
    height: u32,
    row_bytes: usize,
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn chunk_name(ty: &[u8]) -> String {
    ty.iter().map(|&b| if b.is_ascii_graphic() { b as char } else { '?' }).collect()
}

fn channels_of(color_type: u8) -> Option<usize> {
    match color_type {
        0 | 3 => Some(1),
        2 => Some(3),
        4 => Some(2),
        6 => Some(4),
        _ => None,
    }
}

fn depth_allowed(color_type: u8, bit_depth: u8) -> bool {
    match color_type {
        0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(bit_depth, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(bit_depth, 8 | 16),
        _ => false,
    }
}

fn scale_sample(v: u16, bit_depth: u8) -> u16 {
    match bit_depth {
        1 => if v & 1 == 0 { 0 } else { 255 },
        2 => (v & 3) * 85,
        4 => (v & 15) * 17,
        _ => v,
    }
}

fn sample_at(row: &[u8], index: usize, bit_depth: u8, palette: bool) -> u16 {
    match bit_depth {
        8 => row.get(index).copied().unwrap_or(0) as u16,
        16 => {
            let i = index * 2;
            match row.get(i..i + 2) {
                Some(b) => u16::from_be_bytes([b[0], b[1]]),
                None => 0,
            }
        }
        bits => {
            let per_byte = 8 / bits as usize;
            let byte = row.get(index / per_byte).copied().unwrap_or(0) as u16;
            let shift = 8 - bits as usize * (index % per_byte + 1);
            let mask = (1u16 << bits) - 1;
            let v = (byte >> shift) & mask;
            if palette { v } else { scale_sample(v, bits) }
        }
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn unfilter(filter: u8, cur: &mut [u8], prev: &[u8], bpp: usize) -> Result<(), String> {
    match filter {
        0 => {}
        1 => {
            for i in bpp..cur.len() {
                cur[i] = cur[i].wrapping_add(cur[i - bpp]);
            }
        }
        2 => {
            for (i, slot) in cur.iter_mut().enumerate() {
                *slot = slot.wrapping_add(prev.get(i).copied().unwrap_or(0));
            }
        }
        3 => {
            for i in 0..cur.len() {
                let a = if i >= bpp { cur[i - bpp] as u16 } else { 0 };
                let b = prev.get(i).copied().unwrap_or(0) as u16;
                cur[i] = cur[i].wrapping_add(((a + b) / 2) as u8);
            }
        }
        4 => {
            for i in 0..cur.len() {
                let a = if i >= bpp { cur[i - bpp] } else { 0 };
                let b = prev.get(i).copied().unwrap_or(0);
                let c = if i >= bpp { prev.get(i - bpp).copied().unwrap_or(0) } else { 0 };
                cur[i] = cur[i].wrapping_add(paeth(a, b, c));
            }
        }
        other => return Err(format!("png: filter type {other} is not one the spec defines")),
    }
    Ok(())
}

pub fn decode(data: &[u8]) -> Result<Pix, String> {
    if !is_png(data) {
        return Err("png: the file does not start with the PNG signature".into());
    }
    let mut ihdr: Option<Ihdr> = None;
    let mut plte: Option<Vec<[u8; 3]>> = None;
    let mut trns: Option<Vec<u8>> = None;
    let mut idat: Vec<u8> = Vec::new();
    let mut pos = 8usize;
    loop {
        let len = match be32(data, pos) {
            Some(v) => v as usize,
            None => return Err("png: a chunk header runs past the end of the file".into()),
        };
        let ty = match data.get(pos + 4..pos + 8) {
            Some(t) => t,
            None => return Err("png: a chunk header runs past the end of the file".into()),
        };
        let name = chunk_name(ty);
        if ty[2].is_ascii_lowercase() {
            return Err(format!(
                "png: chunk {name} has its reserved bit set, which the spec says must be zero"
            ));
        }
        let body = match data.get(pos + 8..pos + 8 + len) {
            Some(b) => b,
            None => {
                return Err(format!("png: chunk {name} is {len} bytes and runs past the end of the file"))
            }
        };
        let want = match be32(data, pos + 8 + len) {
            Some(v) => v,
            None => return Err(format!("png: chunk {name} has no crc")),
        };
        let mut hasher = crate::base::deflate::crc::Crc32::new();
        hasher.update(ty);
        hasher.update(body);
        let got = hasher.finalize();
        if got != want {
            return Err(format!("png: chunk {name} carries crc {want:08x}, its bytes give {got:08x}"));
        }
        match ty {
            b"IHDR" => {
                if ihdr.is_some() {
                    return Err("png: a second IHDR chunk".into());
                }
                if body.len() != 13 {
                    return Err(format!("png: IHDR is {} bytes, the spec says 13", body.len()));
                }
                let width = be32(body, 0).unwrap_or(0);
                let height = be32(body, 4).unwrap_or(0);
                if width == 0 || height == 0 {
                    return Err(format!("png: {width} by {height} is not a picture"));
                }
                if body[10] != 0 {
                    return Err(format!("png: compression method {} is not deflate", body[10]));
                }
                if body[11] != 0 {
                    return Err(format!("png: filter method {} is not the adaptive one", body[11]));
                }
                if body[12] > 1 {
                    return Err(format!("png: interlace method {} is not one the spec defines", body[12]));
                }
                ihdr = Some(Ihdr {
                    width,
                    height,
                    bit_depth: body[8],
                    color_type: body[9],
                    interlace: body[12],
                });
            }
            b"PLTE" => {
                if body.len() % 3 != 0 || body.is_empty() {
                    return Err(format!("png: PLTE is {} bytes, which is not a whole number of entries", body.len()));
                }
                plte = Some(body.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect());
            }
            b"tRNS" => trns = Some(body.to_vec()),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {
                if ty[0].is_ascii_uppercase() {
                    return Err(format!("png: chunk {name} is critical and this reader does not know it"));
                }
            }
        }
        pos += 12 + len;
        if pos > data.len() {
            return Err("png: a chunk runs past the end of the file".into());
        }
    }
    let ih = match ihdr {
        Some(h) => h,
        None => return Err("png: no IHDR chunk before the image data".into()),
    };
    
    crate::util::check_pixels("png", ih.width, ih.height)?;
    let ch = match channels_of(ih.color_type) {
        Some(c) => c,
        None => return Err(format!("png: colour type {} is not one the spec defines", ih.color_type)),
    };
    if !depth_allowed(ih.color_type, ih.bit_depth) {
        return Err(format!(
            "png: bit depth {} is not allowed with colour type {}",
            ih.bit_depth, ih.color_type
        ));
    }
    if ih.color_type == 3 && plte.is_none() {
        return Err("png: a palette image with no PLTE chunk".into());
    }
    if idat.is_empty() {
        return Err("png: no IDAT chunk, so there is no image data".into());
    }
    
    let bits = u64::from(ih.bit_depth) * ch as u64;
    let row = 1 + (u64::from(ih.width) * bits).div_ceil(8);
    let most = (row * u64::from(ih.height) + 8 * u64::from(ih.height) + (1 << 20)) as usize;
    let raw = crate::zlib::unzlib_within(&idat, most).map_err(|e| format!("png: image data: {e}"))?;
    
    let expected = row * u64::from(ih.height);
    let allowed = expected + 8 * u64::from(ih.height);
    if raw.len() as u64 > allowed {
        return Err(format!(
            "png: the image data inflates to {} bytes and this {}x{} picture is {} bytes of \
             scanlines, so the file's own size and its own image data disagree",
            raw.len(),
            ih.width,
            ih.height,
            expected
        ));
    }

    let passes: Vec<(u32, u32, u32, u32)> =
        if ih.interlace == 1 { PASSES.to_vec() } else { vec![(0, 0, 1, 1)] };
    let mut geometry: Vec<Pass> = Vec::new();
    let mut need = 0usize;
    for (x0, y0, dx, dy) in passes {
        let width = if ih.width > x0 { (ih.width - x0).div_ceil(dx) } else { 0 };
        let height = if ih.height > y0 { (ih.height - y0).div_ceil(dy) } else { 0 };
        let row_bytes = (width as usize * ch * ih.bit_depth as usize).div_ceil(8);
        if width > 0 && height > 0 {
            need += height as usize * (1 + row_bytes);
        }
        geometry.push(Pass { x0, y0, dx, dy, width, height, row_bytes });
    }
    if raw.len() < need {
        return Err(format!("png: the image data holds {} bytes, the header needs {need}", raw.len()));
    }

    let key: Option<Vec<u16>> = trns.as_ref().and_then(|t| match ih.color_type {
        0 if t.len() >= 2 => Some(vec![scale_sample(u16::from_be_bytes([t[0], t[1]]), ih.bit_depth)]),
        2 if t.len() >= 6 => Some(vec![
            u16::from_be_bytes([t[0], t[1]]),
            u16::from_be_bytes([t[2], t[3]]),
            u16::from_be_bytes([t[4], t[5]]),
        ]),
        _ => None,
    });

    let stride = ih.width as usize * ch;
    let narrow = ih.bit_depth == 8 && key.is_none() && matches!(ih.color_type, 0 | 2 | 4 | 6);
    let mut samples8: Vec<u8> = if narrow { vec![0u8; stride * ih.height as usize] } else { Vec::new() };
    let mut samples: Vec<u16> = if narrow { Vec::new() } else { vec![0u16; stride * ih.height as usize] };
    let mut at = 0usize;
    for pass in &geometry {
        if pass.width == 0 || pass.height == 0 {
            continue;
        }
        let mut prev = vec![0u8; pass.row_bytes];
        let mut cur = vec![0u8; pass.row_bytes];
        for j in 0..pass.height {
            let filter = raw[at];
            at += 1;
            cur.copy_from_slice(&raw[at..at + pass.row_bytes]);
            at += pass.row_bytes;
            unfilter(filter, &mut cur, &prev, (ch * ih.bit_depth as usize).div_ceil(8))?;
            for i in 0..pass.width as usize {
                let x = pass.x0 as usize + i * pass.dx as usize;
                let y = pass.y0 as usize + j as usize * pass.dy as usize;
                for c in 0..ch {
                    let at = y * stride + x * ch + c;
                    if narrow {
                        samples8[at] = cur[i * ch + c];
                    } else {
                        samples[at] = sample_at(&cur, i * ch + c, ih.bit_depth, ih.color_type == 3);
                    }
                }
            }
            std::mem::swap(&mut prev, &mut cur);
        }
    }
    
    drop(raw);

    let (w, h) = (ih.width, ih.height);
    let depth16 = ih.bit_depth == 16;
    match ih.color_type {
        0 => {
            if let Some(key) = key {
                if depth16 {
                    let mut d = Vec::with_capacity(samples.len() * 4);
                    for px in samples.as_chunks::<1>().0 {
                        let a = if px[0] == key[0] { 0u16 } else { 0xffff };
                        d.extend_from_slice(&[px[0], a]);
                    }
                    return La16::from_raw(w, h, d)
                        .map(Pix::La16)
                        .ok_or_else(|| "png: luma with alpha has the wrong length".to_string());
                }
                let mut d = Vec::with_capacity(samples.len() * 2);
                for px in samples.as_chunks::<1>().0 {
                    let a = if px[0] == key[0] { 0u8 } else { 255 };
                    d.extend_from_slice(&[px[0] as u8, a]);
                }
                return La8::from_raw(w, h, d)
                    .map(Pix::La8)
                    .ok_or_else(|| "png: luma with alpha has the wrong length".to_string());
            }
            if depth16 {
                L16::from_raw(w, h, samples)
                    .map(Pix::L16)
                    .ok_or_else(|| "png: luma has the wrong length".to_string())
            } else if narrow {
                L8::from_raw(w, h, samples8)
                    .map(Pix::L8)
                    .ok_or_else(|| "png: luma has the wrong length".to_string())
            } else {
                L8::from_raw(w, h, samples.iter().map(|&s| s as u8).collect())
                    .map(Pix::L8)
                    .ok_or_else(|| "png: luma has the wrong length".to_string())
            }
        }
        2 => {
            if let Some(key) = key {
                if depth16 {
                    let mut d = Vec::with_capacity(samples.len() / 3 * 4);
                    for px in samples.as_chunks::<3>().0 {
                        let a = if px == key.as_slice() { 0u16 } else { 0xffff };
                        d.extend_from_slice(&[px[0], px[1], px[2], a]);
                    }
                    return Rgba16::from_raw(w, h, d)
                        .map(Pix::Rgba16)
                        .ok_or_else(|| "png: RGBA has the wrong length".to_string());
                }
                let mut d = Vec::with_capacity(samples.len() / 3 * 4);
                for px in samples.as_chunks::<3>().0 {
                    let a = if px[0] == key[0] && px[1] == key[1] && px[2] == key[2] { 0u8 } else { 255 };
                    d.extend_from_slice(&[px[0] as u8, px[1] as u8, px[2] as u8, a]);
                }
                return Rgba8::from_raw(w, h, d)
                    .map(Pix::Rgba8)
                    .ok_or_else(|| "png: RGBA has the wrong length".to_string());
            }
            if depth16 {
                Rgb16::from_raw(w, h, samples)
                    .map(Pix::Rgb16)
                    .ok_or_else(|| "png: RGB has the wrong length".to_string())
            } else if narrow {
                Rgb8::from_raw(w, h, samples8)
                    .map(Pix::Rgb8)
                    .ok_or_else(|| "png: RGB has the wrong length".to_string())
            } else {
                Rgb8::from_raw(w, h, samples.iter().map(|&s| s as u8).collect())
                    .map(Pix::Rgb8)
                    .ok_or_else(|| "png: RGB has the wrong length".to_string())
            }
        }
        3 => {
            let palette = plte.as_ref().expect("checked above");
            let alpha = trns.clone().unwrap_or_default();
            let mut d = Vec::with_capacity(samples.len() * 4);
            let mut any_alpha = false;
            for px in samples.as_chunks::<1>().0 {
                let i = px[0] as usize;
                let entry = palette.get(i).ok_or_else(|| {
                    format!("png: palette index {i} but PLTE holds {} entries", palette.len())
                })?;
                let a = alpha.get(i).copied().unwrap_or(255);
                if a != 255 {
                    any_alpha = true;
                }
                d.extend_from_slice(&[entry[0], entry[1], entry[2], a]);
            }
            if any_alpha {
                Rgba8::from_raw(w, h, d)
                    .map(Pix::Rgba8)
                    .ok_or_else(|| "png: RGBA has the wrong length".to_string())
            } else {
                let mut rgb = Vec::with_capacity(samples.len() * 3);
                for px in d.as_chunks::<4>().0 {
                    rgb.extend_from_slice(&px[0..3]);
                }
                Rgb8::from_raw(w, h, rgb)
                    .map(Pix::Rgb8)
                    .ok_or_else(|| "png: RGB has the wrong length".to_string())
            }
        }
        4 => {
            if depth16 {
                La16::from_raw(w, h, samples)
                    .map(Pix::La16)
                    .ok_or_else(|| "png: luma with alpha has the wrong length".to_string())
            } else if narrow {
                La8::from_raw(w, h, samples8)
                    .map(Pix::La8)
                    .ok_or_else(|| "png: luma with alpha has the wrong length".to_string())
            } else {
                La8::from_raw(w, h, samples.iter().map(|&s| s as u8).collect())
                    .map(Pix::La8)
                    .ok_or_else(|| "png: luma with alpha has the wrong length".to_string())
            }
        }
        6 => {
            if depth16 {
                Rgba16::from_raw(w, h, samples)
                    .map(Pix::Rgba16)
                    .ok_or_else(|| "png: RGBA has the wrong length".to_string())
            } else if narrow {
                Rgba8::from_raw(w, h, samples8)
                    .map(Pix::Rgba8)
                    .ok_or_else(|| "png: RGBA has the wrong length".to_string())
            } else {
                Rgba8::from_raw(w, h, samples.iter().map(|&s| s as u8).collect())
                    .map(Pix::Rgba8)
                    .ok_or_else(|| "png: RGBA has the wrong length".to_string())
            }
        }
        other => Err(format!("png: colour type {other} is not one the spec defines")),
    }
}

#[cfg(test)]
mod palette_depth_tests {
    use super::*;

    fn crc32(parts: &[&[u8]]) -> u32 {
        let mut table = [0u32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        let mut c = 0xFFFF_FFFFu32;
        for part in parts {
            for b in *part {
                c = table[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
            }
        }
        c ^ 0xFFFF_FFFF
    }

    fn chunk(out: &mut Vec<u8>, ty: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(ty);
        out.extend_from_slice(body);
        out.extend_from_slice(&crc32(&[ty, body]).to_be_bytes());
    }

    fn stored_zlib(raw: &[u8]) -> Vec<u8> {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in raw {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        let mut z = vec![0x78, 0x01];
        // A stored block's length field is 16 bits, so the data goes out in
        // 65_535-byte blocks and only the last one carries BFINAL. One block
        // carrying more than that used to truncate both fields and produce a
        // stream no decoder accepts.
        let mut rest = raw;
        loop {
            let take = rest.len().min(65_535);
            let last = take == rest.len();
            z.push(u8::from(last));
            let n = u16::try_from(take).expect("a stored block is at most 65_535 bytes");
            z.extend_from_slice(&n.to_le_bytes());
            z.extend_from_slice(&(!n).to_le_bytes());
            z.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if last {
                break;
            }
        }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        z
    }

    #[test]
    fn a_stored_stream_past_one_block_still_round_trips() {
        // 70_000 bytes is past the 65_535 a single stored block can state, so
        // this exercises the split: the old writer truncated the length field
        // and produced a stream the decoder refuses.
        let raw: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
        let z = stored_zlib(&raw);
        let back = sigha_base::deflate::inflate::zlib_inflate(&z, Some(1 << 20))
            .expect("the stream decodes");
        assert_eq!(back, raw, "the bytes come back whole");
    }

    /// A palette picture of two colours, red and blue, with the indices
    /// alternating across every row.
    fn palette_png(width: u32, height: u32, depth: u8, rows: &[Vec<u8>]) -> Vec<u8> {
        let mut raw = Vec::new();
        for row in rows {
            raw.push(0);
            raw.extend_from_slice(row);
        }
        let mut p = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[depth, 3, 0, 0, 0]);
        chunk(&mut p, b"IHDR", &ihdr);
        chunk(&mut p, b"PLTE", &[255, 0, 0, 0, 0, 255]);
        chunk(&mut p, b"IDAT", &stored_zlib(&raw));
        chunk(&mut p, b"IEND", &[]);
        p
    }

    fn colours(png: &[u8]) -> Vec<(u8, u8, u8)> {
        match decode(png).expect("a palette picture must open") {
            Pix::Rgb8(b) => b.as_raw().chunks(3).map(|c| (c[0], c[1], c[2])).collect(),
            other => panic!("expected eight-bit colour, got {:?}", other),
        }
    }

    /// A palette index is an index, not a sample: below eight bits per pixel
    /// several sit in one byte, and scaling them on the way out turns an index
    /// into a number the palette does not have, so the picture is refused.
    #[test]
    fn a_palette_picture_opens_at_one_four_and_eight_bits_per_pixel() {
        let red = (255u8, 0u8, 0u8);
        let blue = (0u8, 0u8, 255u8);
        let one = colours(&palette_png(8, 2, 1, &[vec![0x55], vec![0x55]]));
        assert_eq!(one.len(), 16);
        for (i, px) in one.iter().enumerate() {
            assert_eq!(*px, if i % 2 == 0 { red } else { blue }, "one bit, pixel {i}");
        }
        let four = colours(&palette_png(4, 2, 4, &[vec![0x01, 0x01], vec![0x01, 0x01]]));
        assert_eq!(four.len(), 8);
        for (i, px) in four.iter().enumerate() {
            assert_eq!(*px, if i % 2 == 0 { red } else { blue }, "four bits, pixel {i}");
        }
        let eight = colours(&palette_png(4, 2, 8, &[vec![0, 1, 0, 1], vec![0, 1, 0, 1]]));
        assert_eq!(eight.len(), 8);
        for (i, px) in eight.iter().enumerate() {
            assert_eq!(*px, if i % 2 == 0 { red } else { blue }, "eight bits, pixel {i}");
        }
    }
}
