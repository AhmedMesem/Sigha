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
                #[expect(
                    clippy::disallowed_methods,
                    reason = "law lzw: the GIF reader is one of the three places allowed to decode an LZW stream, and the only one that hands the decoder its own alphabet"
                )]
                let indices = crate::base::lzw::lzw_decode_with(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pix::{Pix, Rgb8};

    /// A 4x3 two-colour gif, made by a program that is not ours and frozen
    /// here as bytes. A reader checked only against our own writer is a mirror:
    /// it agrees with the writer by construction, including where both are
    /// wrong, so this file is the half of the check that can disagree.
    const OUTSIDE: &[u8] = &[0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x04, 0x00, 0x03, 0x00, 0xf0, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0x21, 0xf9, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x03, 0x00, 0x00, 0x02, 0x04, 0x44, 0x7c, 0x67, 0x56, 0x00, 0x3b];

    #[test]
    fn a_gif_that_claims_more_pixels_than_the_limit_is_refused_before_anything_is_allocated() {
        let mut d = OUTSIDE[..13].to_vec();
        d[6..8].copy_from_slice(&60_000u16.to_le_bytes());
        d[8..10].copy_from_slice(&60_000u16.to_le_bytes());
        let e = err_of(&d);
        assert!(e.contains("too large"), "unexpected message: {e}");
    }

    fn err_of(d: &[u8]) -> String {
        match decode(d) {
            Ok(_) => panic!("a gif this reader should refuse was accepted"),
            Err(e) => e,
        }
    }

    fn colours(p: &Pix) -> Vec<(u8, u8, u8)> {
        p.to_rgb8().pixels().map(|q| (q[0], q[1], q[2])).collect()
    }

    #[test]
    fn a_gif_from_a_writer_that_is_not_ours_reads_back_as_the_picture_it_holds() {
        let g = decode(OUTSIDE).expect("an outside gif reads");
        assert_eq!((g.pix.width(), g.pix.height()), (4, 3));
        let (red, blue) = ((255u8, 0u8, 0u8), (0u8, 0u8, 255u8));
        let want: Vec<_> = (0..3)
            .flat_map(|y| (0..4).map(move |x| if (x + y) % 2 == 0 { red } else { blue }))
            .collect();
        assert_eq!(colours(&g.pix), want);
    }

    #[test]
    fn a_gif_this_build_wrote_reads_back_as_the_picture_it_was_given() {
        let data = vec![
            255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 255, 255,
        ];
        let img = Pix::Rgb8(Rgb8::from_raw(4, 2, data).expect("4x2"));
        let bytes = crate::gif_write::encode(&img).expect("our writer writes");
        assert!(is_gif(&bytes));
        let g = decode(&bytes).expect("our own gif reads");
        assert_eq!(colours(&g.pix), colours(&img));
    }

    #[test]
    fn a_file_that_holds_more_than_one_frame_is_refused_with_its_count() {
        let one = Pix::Rgb8(Rgb8::from_raw(2, 2, vec![0; 12]).expect("2x2"));
        let two = Pix::Rgb8(Rgb8::from_raw(2, 2, vec![255; 12]).expect("2x2"));
        let bytes = crate::gif_write::encode_frames(&[one, two], 10).expect("our writer writes");
        let err = err_of(&bytes);
        assert!(err.contains("2 frames"), "{}", err);
    }

    /// The writer's widest side is written and reads back as itself: at the
    /// bound its two `as u16` writes are exact, which is the half of the claim
    /// `burhan::machine::prove_gif_side_is_exact` proves in the kernel. The test
    /// sits here, with the reader, because a call to this module from anywhere
    /// else in `src/` becomes the `readers` row's call site, and a test is not
    /// the path the reader is on.
    #[test]
    fn the_widest_side_the_field_holds_is_written_and_reads_back_as_itself() {
        use crate::gif_write::{encode, MAX_SIDE};
        let edge = Rgb8::from_fn(MAX_SIDE, 1, |x, _| [(x & 0xFF) as u8, 0, 0]);
        let out = encode(&Pix::Rgb8(edge)).expect("the widest side a gif carries");
        assert_eq!(&out[6..8], &(MAX_SIDE as u16).to_le_bytes());
        let back = decode(&out).expect("a file this build wrote reads back");
        assert_eq!(back.pix.width(), MAX_SIDE);
    }

    #[test]
    fn a_cut_gif_is_an_error_and_not_a_panic() {
        for cut in [13, 20, 26, 30] {
            let err = err_of(&OUTSIDE[..cut]);
            assert!(!err.is_empty());
        }
        assert!(decode(&OUTSIDE[..5]).is_err(), "a stub is not a gif");
    }
}
