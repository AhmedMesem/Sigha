//! The picture writers, read back and compared with arithmetic.
//!
//! Every expectation in this file is computed from the coordinates of a pixel,
//! not from a file this tree wrote earlier. A round trip that compares our
//! encoder with our decoder passes when both are wrong the same way, which is
//! the failure these exist to catch.
//!
//! PNG and BMP are exact: both carry the samples they were given.
//!
//! JPEG is not exact, and the tolerance is not a number picked until the test
//! went green. A baseline JPEG stores each 8x8 block's coefficients divided by
//! the quantisation steps the file itself declares, so a coefficient comes back
//! wrong by at most half a step, and that half step spreads over the block by
//! the cosine basis the format defines. The bound below is computed from the
//! tables parsed out of the file we just wrote, plus the rounding of the two
//! colour conversions, which are also arithmetic the format fixes. The test
//! prints the worst error it actually saw beside the bound, so the gap between
//! them stays visible instead of becoming a magic number.

use fileconv::pix::{Pix, Rgb8};

const W: u32 = 24;
const H: u32 = 17;

/// The picture, from its coordinates alone. Three incommensurate slopes, so no
/// two rows repeat and the edges land in different places in different blocks.
fn pixel(x: u32, y: u32) -> [u8; 3] {
    [
        ((x * 11 + y * 3) % 256) as u8,
        ((x * 5 + y * 13) % 256) as u8,
        ((x * 7 + y * 9 + 40) % 256) as u8,
    ]
}

fn source() -> Rgb8 {
    Rgb8::from_fn(W, H, pixel)
}

/// Every pixel, compared with the formula. Returns the first mismatch as a
/// sentence, so a failure names the pixel instead of printing two buffers.
fn compare_exactly(back: &Pix) -> Result<(), String> {
    if back.dimensions() != (W, H) {
        return Err(format!("the picture is {:?}, not {:?}", back.dimensions(), (W, H)));
    }
    let got = back.to_rgba8();
    for y in 0..H {
        for x in 0..W {
            let want = pixel(x, y);
            let p = got.get_pixel(x, y);
            let have = [p[0], p[1], p[2]];
            if have != want {
                return Err(format!("pixel ({x},{y}) came back as {have:?}, not {want:?}"));
            }
        }
    }
    Ok(())
}

#[test]
fn a_png_keeps_the_pixels_it_was_given() {
    let bytes = fileconv::png_write::encode(&Pix::Rgb8(source()));
    let back = fileconv::png_read::decode(&bytes).expect("the png this tree wrote does not read back");
    compare_exactly(&back).expect("a png does not change the pixels it was given");
}

#[test]
fn a_bmp_keeps_the_pixels_it_was_given() {
    let bytes = fileconv::bmp_write::encode(&Pix::Rgb8(source())).expect("the bmp writer refused the picture");
    let back = fileconv::bmp_read::decode(&bytes).expect("the bmp this tree wrote does not read back");
    compare_exactly(&back).expect("a bmp does not change the pixels it was given");
}

/// Zigzag position to natural position, from the format's own definition: the
/// coefficients are stored along the diagonals and the basis is not.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
    20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58,
    59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

struct Tables {
    luma: [u16; 64],
    chroma: [u16; 64],
    /// Sampling factors per component, in the order the frame header lists them.
    sampling: Vec<(u8, u8)>,
}

/// Read the quantisation tables and the sampling factors out of the file. The
/// tolerance is whatever this file says governs its own reconstruction, which
/// is the only honest source for it.
fn tables(bytes: &[u8]) -> Result<Tables, String> {
    let mut luma: Option<[u16; 64]> = None;
    let mut chroma: Option<[u16; 64]> = None;
    let mut sampling = Vec::new();
    let mut at = 2usize;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return Err(format!("no marker at {at}"));
        }
        let marker = bytes[at + 1];
        // Everything this reads comes before the scan: after its header the
        // bytes are entropy-coded samples, not markers.
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        let len = ((bytes[at + 2] as usize) << 8) | bytes[at + 3] as usize;
        let body = &bytes[at + 4..(at + 2 + len).min(bytes.len())];
        if marker == 0xDB {
            let mut i = 0usize;
            while i < body.len() {
                let wide = body[i] >> 4 == 1;
                let id = body[i] & 0x0F;
                i += 1;
                let mut table = [0u16; 64];
                for slot in table.iter_mut() {
                    *slot = if wide {
                        let v = ((body[i] as u16) << 8) | body[i + 1] as u16;
                        i += 2;
                        v
                    } else {
                        let v = body[i] as u16;
                        i += 1;
                        v
                    };
                }
                if id == 0 {
                    luma = Some(table);
                } else {
                    chroma = Some(table);
                }
            }
        } else if marker == 0xC0 || marker == 0xC1 || marker == 0xC2 {
            let n = body[5] as usize;
            for c in 0..n {
                let s = body[7 + c * 3];
                sampling.push((s >> 4, s & 0x0F));
            }
        }
        at += 2 + len;
    }
    Ok(Tables {
        luma: luma.ok_or("the file declares no luma table")?,
        chroma: chroma.ok_or("the file declares no chroma table")?,
        sampling,
    })
}

/// The most a sample can move, at (x,y) inside its block, given a table.
///
/// A coefficient comes back within half a quantisation step of the one the
/// encoder computed, and the pixel is the sum of each coefficient times the
/// cosine basis at that position, so the halves add up with their weights.
fn bound_at(table: &[u16; 64], x: usize, y: usize) -> f64 {
    let mut total = 0.0f64;
    for (k, &natural) in ZIGZAG.iter().enumerate() {
        let u = natural / 8;
        let v = natural % 8;
        let su = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        let sv = if v == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        let cu = (((2 * x + 1) as f64) * u as f64 * std::f64::consts::PI / 16.0).cos();
        let cv = (((2 * y + 1) as f64) * v as f64 * std::f64::consts::PI / 16.0).cos();
        let basis = 0.25 * su * sv * cu * cv;
        total += (table[k] as f64 / 2.0) * basis.abs();
    }
    total
}

#[test]
fn a_jpeg_stays_inside_what_the_format_allows() {
    let picture = source();
    let bytes = fileconv::jpeg_write::encode_rgb(
        &picture,
        &fileconv::jpeg_write::Options { quality: 90, subsample: false, ..Default::default() },
    );
    let tables = tables(&bytes).expect("the jpeg this tree wrote declares no tables");
    assert_eq!(
        tables.sampling,
        vec![(1, 1), (1, 1), (1, 1)],
        "the tolerance below is for a file that keeps chroma at full resolution, and this file does not"
    );

    let back = fileconv::jpeg_read::decode(&bytes).expect("the jpeg this tree wrote does not read back");
    assert_eq!(back.dimensions(), (W, H), "the picture came back a different size");
    let got = back.to_rgba8();

    // The two colour conversions each round to the nearest integer: the forward
    // one puts at most half a level into Y, Cb and Cr, and the reverse puts at
    // most half a level into each of R, G and B. With the weights the format
    // fixes (R takes 1.402 of Cr, G takes 0.344 of Cb and 0.714 of Cr, B takes
    // 1.772 of Cb) that comes to under two levels, so the slack is two.
    const SLACK: f64 = 2.0;

    let mut worst = [0i32; 3];
    let mut worst_at = [(0u32, 0u32); 3];
    let mut room = [0i32; 3];
    for y in 0..H {
        for x in 0..W {
            let want = pixel(x, y);
            let p = got.get_pixel(x, y);
            let have = [p[0], p[1], p[2]];
            let luma = bound_at(&tables.luma, (x % 8) as usize, (y % 8) as usize);
            let chroma = bound_at(&tables.chroma, (x % 8) as usize, (y % 8) as usize);
            let bounds = [
                luma + 1.402 * chroma + SLACK,
                luma + (0.344 + 0.714) * chroma + SLACK,
                luma + 1.772 * chroma + SLACK,
            ];
            for c in 0..3 {
                let off = (have[c] as i32 - want[c] as i32).abs();
                let allowed = bounds[c].ceil() as i32;
                if off > worst[c] {
                    worst[c] = off;
                    worst_at[c] = (x, y);
                }
                if allowed > room[c] {
                    room[c] = allowed;
                }
                assert!(
                    off <= allowed,
                    "channel {c} at ({x},{y}) moved {off} levels, more than the {allowed} the file's own \
                     quantisation allows; the format's tables are {} and {}",
                    fmt_table(&tables.luma),
                    fmt_table(&tables.chroma)
                );
            }
        }
    }
    println!(
        "jpeg at quality 90, 4:4:4: worst error red {} at {:?}, green {} at {:?}, blue {} at {:?}; \
         the format allows up to {room:?}",
        worst[0], worst_at[0], worst[1], worst_at[1], worst[2], worst_at[2]
    );
}

/// A picture of two flat blocks of known colour, which is where the format
/// makes an exact promise it can keep: a block whose samples are all the same
/// has no AC coefficients to lose, so only the DC step can move it, and that
/// step is in the file's own table.
fn flat_blocks() -> Rgb8 {
    Rgb8::from_fn(16, 8, |x, _| if x < 8 { [200, 30, 40] } else { [10, 220, 60] })
}

#[test]
fn a_jpeg_keeps_a_flat_block_within_its_dc_step() {
    let bytes = fileconv::jpeg_write::encode_rgb(
        &flat_blocks(),
        &fileconv::jpeg_write::Options { quality: 90, subsample: false, ..Default::default() },
    );
    let tables = tables(&bytes).expect("the jpeg this tree wrote declares no tables");
    let back = fileconv::jpeg_read::decode(&bytes).expect("the jpeg this tree wrote does not read back");
    let got = back.to_rgba8();

    // One coefficient, one basis value: the DC basis is 0.25 * (1/sqrt 2)^2,
    // an eighth. Half a step of it, plus the two colour conversions' rounding
    // (two levels, as in the test above), is everything a flat block can move.
    let luma = (tables.luma[0] as f64 / 2.0) * 0.125;
    let chroma = (tables.chroma[0] as f64 / 2.0) * 0.125;
    let allowed = [
        (luma + 1.402 * chroma + 2.0).ceil() as i32,
        (luma + (0.344 + 0.714) * chroma + 2.0).ceil() as i32,
        (luma + 1.772 * chroma + 2.0).ceil() as i32,
    ];

    let mut worst = [0i32; 3];
    for y in 0..8u32 {
        for x in 0..16u32 {
            let want = if x < 8 { [200u8, 30, 40] } else { [10, 220, 60] };
            let p = got.get_pixel(x, y);
            let have = [p[0], p[1], p[2]];
            for c in 0..3 {
                let off = (have[c] as i32 - want[c] as i32).abs();
                worst[c] = worst[c].max(off);
                assert!(
                    off <= allowed[c],
                    "channel {c} at ({x},{y}) of a flat {} block came back {} levels off ({}, wanted {}), \
                     more than the {} the DC step in the file's table allows",
                    if x < 8 { "red" } else { "green" },
                    off,
                    have[c],
                    want[c],
                    allowed[c]
                );
            }
        }
    }
    println!(
        "jpeg flat blocks at quality 90: worst error {worst:?}, the DC step allows {allowed:?}          (luma step {}, chroma step {})",
        tables.luma[0], tables.chroma[0]
    );
}

fn fmt_table(t: &[u16; 64]) -> String {
    t.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
}

/// Six colours, chosen so a picture built from them has nothing to quantise:
/// a gif's palette can hold them all exactly, so any difference afterwards is
/// a defect rather than a loss the format imposed.
const SWATCHES: [[u8; 3]; 6] = [
    [0, 0, 0],
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [255, 255, 0],
    [0, 255, 255],
];

/// Which swatch a pixel takes, from its coordinates: 3 by 2 blocks, so every
/// colour lands in more than one place and no run of one colour hides another.
fn swatch(x: u32, y: u32) -> [u8; 3] {
    SWATCHES[((x / 3 + 2 * (y / 2)) % 6) as usize]
}

/// The colours the file itself declares, when it declares a global table.
fn gif_palette(bytes: &[u8]) -> Option<Vec<[u8; 3]>> {
    if bytes.len() < 13 || bytes[10] & 0x80 == 0 {
        return None;
    }
    let entries = 2usize << (bytes[10] & 0x07);
    let table = bytes.get(13..13 + 3 * entries)?;
    Some(table.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect())
}

#[test]
fn a_gif_keeps_a_picture_with_few_colours() {
    let picture = Rgb8::from_fn(18, 12, swatch);
    let bytes = fileconv::gif_write::encode(&Pix::Rgb8(picture)).expect("the gif writer refused the picture");
    let read = fileconv::gif_read::decode(&bytes).expect("the gif this tree wrote does not read back");

    // Which side is at fault is the first question a mismatch asks, so the
    // palette is checked before the pixels: if the colours the file declares
    // are the six that went in, the pixels are the reader's business; if they
    // are not, the quantiser chose them.
    let mut declared = gif_palette(&bytes).unwrap_or_default();
    declared.sort_unstable();
    declared.dedup();
    let mut wanted: Vec<[u8; 3]> = SWATCHES.to_vec();
    wanted.sort_unstable();
    let palette_right = declared == wanted;

    assert_eq!(read.pix.dimensions(), (18, 12), "the picture came back a different size");
    let got = read.pix.to_rgba8();
    for y in 0..12u32 {
        for x in 0..18u32 {
            let want = swatch(x, y);
            let p = got.get_pixel(x, y);
            let have = [p[0], p[1], p[2]];
            assert_eq!(
                have, want,
                "pixel ({x},{y}) came back as {have:?}, not {want:?}; the file's palette is \
                 {declared:?}, so the {} is at fault",
                if palette_right { "reader" } else { "quantiser" }
            );
        }
    }
    assert!(palette_right, "the palette is not the six colours that went in, though every pixel matched");
}
