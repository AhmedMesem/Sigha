






























use crate::pix::Pix;

const FILE_HEADER_SIZE: u32 = 14;
const INFO_HEADER_SIZE: u32 = 40;
const V4_HEADER_SIZE: u32 = 108;
const GREY_ENTRIES: u32 = 256;


fn narrow(v: u16) -> u8 {
    ((v as u32 + 128) / 257) as u8
}


pub fn encode(p: &Pix) -> Result<Vec<u8>, String> {
    let (w, h) = p.dimensions();

    
    
    let (bpp, samples): (u32, Vec<u8>) = match p {
        Pix::L8(b) => (1, b.as_raw().to_vec()),
        Pix::La8(b) => (1, b.as_raw().as_chunks::<2>().0.iter().map(|px| px[0]).collect()),
        Pix::L16(b) => (1, b.as_raw().iter().map(|&v| narrow(v)).collect()),
        Pix::La16(b) => (1, b.as_raw().as_chunks::<2>().0.iter().map(|px| narrow(px[0])).collect()),
        Pix::Rgb8(b) => (3, b.as_raw().to_vec()),
        Pix::Rgba8(b) => (4, b.as_raw().to_vec()),
        Pix::Rgb16(b) => (3, b.as_raw().iter().map(|&v| narrow(v)).collect()),
        Pix::Rgba16(b) => (4, b.as_raw().iter().map(|&v| narrow(v)).collect()),
    };
    let palette_entries = if bpp == 1 { GREY_ENTRIES } else { 0 };
    let header = if bpp == 4 { V4_HEADER_SIZE } else { INFO_HEADER_SIZE };
    let (stride, pixels, offset, total) = layout(w, h, bpp, header, palette_entries)?;

    let mut out: Vec<u8> = Vec::with_capacity(total as usize);

    
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); 
    out.extend_from_slice(&0u16.to_le_bytes()); 
    out.extend_from_slice(&(offset as u32).to_le_bytes());

    
    out.extend_from_slice(&header.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes()); 
    out.extend_from_slice(&1u16.to_le_bytes()); 
    out.extend_from_slice(&((bpp * 8) as u16).to_le_bytes());
    
    out.extend_from_slice(&(if bpp == 4 { 3u32 } else { 0u32 }).to_le_bytes());
    out.extend_from_slice(&(pixels as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes()); 
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&palette_entries.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); 
    if bpp == 4 {
        out.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); 
        out.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); 
        out.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); 
        out.extend_from_slice(&0xFF00_0000u32.to_le_bytes()); 
        out.extend_from_slice(&0x7352_4742u32.to_le_bytes()); 
        out.extend_from_slice(&[0u8; 48]); 
    }

    if palette_entries != 0 {
        
        for i in 0..palette_entries {
            let v = i as u8;
            out.extend_from_slice(&[v, v, v, 0]);
        }
    }

    
    let pad = (stride - w as u64 * bpp as u64) as usize;
    let row_len = w as usize * bpp as usize;
    for y in (0..h as usize).rev() {
        let row = &samples[y * row_len..(y + 1) * row_len];
        match bpp {
            4 => {
                for px in row.as_chunks::<4>().0 {
                    out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
                }
            }
            3 => {
                for px in row.as_chunks::<3>().0 {
                    out.extend_from_slice(&[px[2], px[1], px[0]]);
                }
            }
            _ => out.extend_from_slice(row),
        }
        out.extend(std::iter::repeat(0u8).take(pad));
    }
    debug_assert_eq!(out.len(), total as usize, "{}x{} at {} bytes per pixel", w, h, bpp);
    Ok(out)
}



fn layout(w: u32, h: u32, bpp: u32, header: u32, palette_entries: u32) -> Result<(u64, u64, u64, u64), String> {
    let stride = (w as u64 * bpp as u64).div_ceil(4) * 4;
    let pixels = stride * h as u64;
    let offset = FILE_HEADER_SIZE as u64 + header as u64 + palette_entries as u64 * 4;
    let total = offset + pixels;
    if w > i32::MAX as u32 || h > i32::MAX as u32 || total > u32::MAX as u64 {
        return Err(format!("a BMP cannot hold {w} x {h} pixels"));
    }
    Ok((stride, pixels, offset, total))
}


