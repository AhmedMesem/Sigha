//! A gif reader: one picture, and a refusal for a file that holds more.
//!
//! This build writes gif, so the first fixture is a file it wrote itself. The
//! second is a file from a writer that is not ours, because a reader checked
//! only against its own writer is a mirror: it agrees with the writer by
//! construction, including where both are wrong.
//!
//! A picture conversion carries one picture, so a file with more than one frame
//! is refused with its count rather than converted to the first frame: carrying
//! the first and dropping the rest is the same loss under a nicer name.

use crate::pix::{Pix, Rgb8, Rgba8};

pub struct Gif {
    pub pix: Pix,
}

pub fn is_gif(d: &[u8]) -> bool {
    d.len() >= 13 && (d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a"))
}

fn le16(d: &[u8], at: usize) -> Result<usize, String> {
    let b = d.get(at..at + 2).ok_or("the file ends inside a number")?;
    Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
}

/// A run of length-prefixed blocks, joined, and where it ends.
fn sub_blocks(d: &[u8], mut at: usize) -> Result<(Vec<u8>, usize), String> {
    let mut out = Vec::new();
    loop {
        let len = *d.get(at).ok_or("the file ends inside a block list")? as usize;
        at += 1;
        if len == 0 {
            return Ok((out, at));
        }
        let body = d.get(at..at + len).ok_or("the file ends inside a block")?;
        out.extend_from_slice(body);
        at += len;
    }
}

fn colour_table(d: &[u8], at: usize, size: usize) -> Result<(Vec<[u8; 3]>, usize), String> {
    let table = d.get(at..at + size * 3).ok_or("a colour table is cut short")?;
    let colours = table.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect();
    Ok((colours, at + size * 3))
}

pub fn decode(d: &[u8]) -> Result<Gif, String> {
    if !is_gif(d) {
        return Err("not a gif".to_string());
    }
    let width = le16(d, 6)?;
    let height = le16(d, 8)?;
    if width == 0 || height == 0 {
        return Err(format!("a {}x{} gif has no pixels", width, height));
    }
    crate::util::check_pixels("gif", u32::try_from(width).unwrap_or(u32::MAX), u32::try_from(height).unwrap_or(u32::MAX))?;
    let packed = d[10];
    let mut at = 13;
    let mut global: Option<Vec<[u8; 3]>> = None;
    if packed & 0x80 != 0 {
        let (colours, next) = colour_table(d, at, 2usize << (packed & 7))?;
        global = Some(colours);
        at = next;
    }

    let mut transparent: Option<u8> = None;
    let mut first: Option<(usize, usize, usize, usize, bool, Vec<[u8; 3]>, Vec<u8>)> = None;
    let mut later = 0usize;

    while at < d.len() {
        match d[at] {
            0x3B => break,
            0x21 => {
                let label = *d.get(at + 1).ok_or("the file ends inside an extension")?;
                let (body, next) = sub_blocks(d, at + 2)?;
                // The graphic control extension is where a frame says which of
                // its colours is not a colour but a hole.
                if label == 0xF9 && body.len() >= 4 && body[0] & 1 == 1 {
                    transparent = Some(body[3]);
                }
                at = next;
            }
            0x2C => {
                let left = le16(d, at + 1)?;
                let top = le16(d, at + 3)?;
                let fw = le16(d, at + 5)?;
                let fh = le16(d, at + 7)?;
                let fp = *d.get(at + 9).ok_or("the file ends inside an image descriptor")?;
                at += 10;
                let mut local = None;
                if fp & 0x80 != 0 {
                    let (colours, next) = colour_table(d, at, 2usize << (fp & 7))?;
                    local = Some(colours);
                    at = next;
                }
                let min_code = *d.get(at).ok_or("the file ends before the picture data")?;
                if !(2..=8).contains(&min_code) {
                    return Err(format!(
                        "the picture states {min_code} bits per colour index, which a gif cannot"
                    ));
                }
                let (data, next) = sub_blocks(d, at + 1)?;
                at = next;
                if first.is_some() {
                    later += 1;
                    continue;
                }
                if fw == 0 || fh == 0 {
                    return Err(format!("the first frame is {}x{}", fw, fh));
                }
                sigha_base::law!(lzw);
                let indices = sigha_compress::lzw::lzw_decode_with(
                    &data,
                    1u16 << min_code,
                    true,
                    false,
                    Some(fw * fh),
                )
                .map_err(|e| e.to_string())?;
                if indices.len() < fw * fh {
                    return Err(format!(
                        "the picture data holds {} pixels and the frame is {}x{}",
                        indices.len(),
                        fw,
                        fh
                    ));
                }
                let table = local.or(global.clone()).ok_or("the picture has no colour table")?;
                first = Some((left, top, fw, fh, fp & 0x40 != 0, table, indices));
            }
            other => return Err(format!("an unexpected block 0x{other:02X}")),
        }
    }

    if later > 0 {
        // Choosing a frame for someone is not a decision this reader gets to
        // make quietly, and carrying the first and dropping the rest is the
        // same loss with a nicer name.
        return Err(format!(
            "the file holds {} frames and a picture conversion carries one",
            later + 1
        ));
    }
    let (left, top, fw, fh, interlaced, table, indices) =
        first.ok_or("the file has no picture in it")?;
    let background = if packed & 0x80 != 0 { d[11] } else { 0 };

    // The canvas is the size the file declares, which is not always the size of
    // its first frame: a frame may sit inside it at an offset.
    let hole = transparent.is_some();
    let mut rgba = vec![0u8; width * height * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        let fill = if hole {
            [0, 0, 0, 0]
        } else {
            let c = table.get(background as usize).copied().unwrap_or([0, 0, 0]);
            [c[0], c[1], c[2], 255]
        };
        px.copy_from_slice(&fill);
    }

    let mut rows: Vec<usize> = (0..fh).collect();
    if interlaced {
        rows = (0..fh)
            .step_by(8)
            .chain((4..fh).step_by(8))
            .chain((2..fh).step_by(4))
            .chain((1..fh).step_by(2))
            .collect();
    }
    for (i, y) in rows.into_iter().enumerate() {
        let cy = top + y;
        if cy >= height {
            continue;
        }
        for x in 0..fw {
            let cx = left + x;
            if cx >= width {
                continue;
            }
            let idx = indices[i * fw + x] as usize;
            let dst = (cy * width + cx) * 4;
            if Some(idx as u8) == transparent {
                rgba[dst..dst + 4].copy_from_slice(&[0, 0, 0, 0]);
            } else if let Some(c) = table.get(idx) {
                rgba[dst..dst + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }

    let opaque = rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let pix = if opaque {
        let mut rgb = Vec::with_capacity(width * height * 3);
        for p in rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&p[..3]);
        }
        Pix::Rgb8(Rgb8::from_raw(width as u32, height as u32, rgb).ok_or("the picture is not whole")?)
    } else {
        Pix::Rgba8(
            Rgba8::from_raw(width as u32, height as u32, rgba).ok_or("the picture is not whole")?,
        )
    };
    Ok(Gif { pix })
}
