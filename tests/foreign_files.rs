//! Files from writers that are not this tree, and what our readers make of them.
//!
//! A reader checked only against its own writer is a mirror: it agrees with the
//! writer by construction, including where both are wrong. Everything in
//! `fixtures/foreign` was produced by a program that has never seen this tree,
//! and beside each file is that same program's own decode of it - the pixels
//! the producer says the file holds, or the samples its demuxer hands out. The
//! comparison is against the producer's picture, not against a description of
//! it, and not against our own reading of the same bytes twice.
//!
//! Where the producer's picture cannot be reproduced bit for bit the tolerance
//! is named and the reason is beside it: a JPEG's inverse transform rounds
//! differently in every decoder, and an SVG rasteriser's antialiasing differs
//! along every edge. Lossless formats get no tolerance at all - a byte that
//! differs there is a fault, not a rounding.
//!
//! The last test in this file checks that these comparisons still reject a
//! picture that is not the file's, so a tolerance that quietly grew to cover a
//! drift fails the run instead of passing it.

/// Two decoders' inverse transforms and colour conversion round differently.
/// Measured on this fixture: three, with the chroma at full resolution so no
/// upsampling is involved. A swapped channel is two hundred.
const JPEG_TOLERANCE: i32 = 4;

/// Antialiasing along an edge, on 255. An edge drawn by two rasterisers differs
/// by tens on the one pixel either side of it and by nothing anywhere else, so
/// the mean is held separately and tightly.
const SVG_TOLERANCE: i32 = 24;
const SVG_MEAN_TOLERANCE: i32 = 2;

const JPEG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/photo.jpg"));
const JPEG_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/photo.rgb"));
const BMP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/photo.bmp"));
const TIFF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/photo.tiff"));
const WEBP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/photo.webp"));
const GIF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/flower.gif"));
const GIF_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/flower.rgb"));
const SVG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/combobox.svg"));
const SVG_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/combobox.rgba"));
const FLV: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/clip.flv"));
const FLV_REF: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/clip.samples"));

/// The largest difference between two pictures, and the mean of all of them.
fn distance(ours: &[u8], reference: &[u8]) -> (i32, i32) {
    assert_eq!(ours.len(), reference.len(), "the pictures are not the same size");
    let mut worst = 0i32;
    let mut total = 0i64;
    for (a, b) in ours.iter().zip(reference.iter()) {
        let d = (*a as i32 - *b as i32).abs();
        worst = worst.max(d);
        total += i64::from(d);
    }
    (worst, (total / ours.len() as i64) as i32)
}

/// A picture flat enough that all three channels are the same cannot tell a red
/// from a blue, so a reader that swaps them passes it untouched. The first
/// version of the photo fixture was exactly that - black text on white - and a
/// channel swap went through it. The fixture has to be able to fail.
fn colourful(tag: &str, rgb: &[u8]) {
    let spread = rgb
        .chunks_exact(3)
        .map(|p| p.iter().max().unwrap() - p.iter().min().unwrap())
        .max()
        .unwrap_or(0);
    assert!(spread > 100, "{tag}: the fixture is too flat to tell the channels apart (spread {spread})");
}

fn exact(tag: &str, ours: &[u8], reference: &[u8]) {
    let (worst, _) = distance(ours, reference);
    assert_eq!(worst, 0, "{tag}: the picture differs from the producer's decode by {worst}");
}

fn within(tag: &str, ours: &[u8], reference: &[u8], worst_allowed: i32, mean_allowed: i32) {
    let (worst, mean) = distance(ours, reference);
    assert!(worst <= worst_allowed, "{tag}: the picture differs from the producer's decode by {worst}, past {worst_allowed}");
    assert!(mean <= mean_allowed, "{tag}: the mean difference is {mean}, past {mean_allowed}");
}

/// Chrome's raster of the SVG, flattened onto white the way our renderer
/// flattens it, so the two pictures can be compared at all.
fn svg_reference_on_white() -> Vec<u8> {
    let mut out = Vec::with_capacity(SVG_REF.len() / 4 * 3);
    for px in SVG_REF.chunks_exact(4) {
        let a = u32::from(px[3]);
        for c in &px[..3] {
            out.push(((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8);
        }
    }
    out
}

#[test]
fn a_jpeg_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::jpeg_read::decode(JPEG).expect("the fixture decodes");
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    colourful("jpeg", JPEG_REF);
    within("jpeg", pix.to_rgb8().as_raw(), JPEG_REF, JPEG_TOLERANCE, 1);
}

#[test]
fn a_gif_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let gif = fileconv::gif_read::decode(GIF).expect("the fixture decodes");
    let (w, h) = gif.pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    colourful("gif", GIF_REF);
    exact("gif", gif.pix.to_rgb8().as_raw(), GIF_REF);
}

#[test]
fn a_bmp_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::bmp_read::decode(BMP).expect("the fixture decodes");
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    exact("bmp", pix.to_rgb8().as_raw(), JPEG_REF);
}

#[test]
fn a_tiff_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::tiff_read::decode(TIFF).expect("the fixture decodes");
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    exact("tiff", pix.to_rgb8().as_raw(), JPEG_REF);
}

#[test]
fn a_webp_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::webp::pixels(WEBP).expect("the fixture decodes").to_pix();
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    exact("webp", pix.to_rgb8().as_raw(), JPEG_REF);
}

#[test]
fn an_svg_from_another_writer_renders_to_the_picture_its_producer_drew() {
    let scene = fileconv::svg::parse(SVG).expect("the fixture parses");
    let rgb = fileconv::svg_draw::render(&scene, 70.0 / 35.0).into_rgb8().expect("it renders");
    let (w, h) = rgb.dimensions();
    assert_eq!((w, h), (70, 72), "a 35x36 viewBox at twice its size");
    within("svg", rgb.as_raw(), &svg_reference_on_white(), SVG_TOLERANCE, SVG_MEAN_TOLERANCE);
}

#[test]
fn an_flv_from_another_muxer_hands_out_the_samples_its_demuxer_does() {
    let d = fileconv::codecs::media::container::flv::read(FLV).expect("the fixture demuxes");
    assert_eq!(d.streams.len(), 1, "one stream");
    let mut joined: Vec<u8> = Vec::new();
    for p in &d.packets {
        joined.extend_from_slice(&p.data);
    }
    assert_eq!(joined.len(), FLV_REF.len(), "the producer's samples are {} bytes", FLV_REF.len());
    assert!(joined == FLV_REF, "the samples are not the ones the producer's demuxer hands out");
}

/// A comparison that accepts anything is not a comparison. The pictures above
/// are shifted by one pixel here, which is what a reader with an off-by-one row
/// or a wrong stride produces, and every one of them has to be rejected.
#[test]
fn the_comparisons_still_reject_a_picture_that_is_not_the_files() {
    let shifted = |d: &[u8], w: usize| {
        let mut out = d.to_vec();
        out.rotate_left(w * 3);
        out
    };
    let (worst, mean) = distance(&shifted(JPEG_REF, 100), JPEG_REF);
    assert!(worst > JPEG_TOLERANCE || mean > 1, "a shifted jpeg passed: {worst} {mean}");

    let (worst, _) = distance(&shifted(GIF_REF, 100), GIF_REF);
    assert!(worst > 0, "a shifted gif passed");

    let (worst, mean) = distance(&shifted(&svg_reference_on_white(), 70), &svg_reference_on_white());
    assert!(worst > SVG_TOLERANCE || mean > SVG_MEAN_TOLERANCE, "a shifted svg passed: {worst} {mean}");
}
