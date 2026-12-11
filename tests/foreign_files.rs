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

const LOCKED: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/locked.pdf"));
const LOCKED_USER: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/locked-user.pdf"));
const LOCKED_WORDS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/locked.words"));

const TYPE1C: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/type1c.pdf"));
const TYPE1C_WORDS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/type1c.words"));
const TYPE1C_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/foreign/type1c.png"));

/// The type 1c page against ghostscript's own raster of it. The mean is a
/// rasteriser's antialiasing, measured at two on 255; the count is pixels that
/// differ by more than half the range, which is a glyph whose body is not the
/// producer's glyph rather than an edge drawn a shade differently. Measured at
/// 457, and a page drawn with a substituted face at 10,648.
const TYPE1C_MEAN: i32 = 4;
const TYPE1C_HARD: usize = 2_000;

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
        .as_chunks::<3>().0.iter()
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

/// The mean difference over the pixels both pictures hold, and how many of
/// those pixels differ by more than half the range. A page raster is one column
/// wider than ghostscript's - the media box is 595.276 points and the two round
/// it in opposite directions - and the page is drawn from the same corner in
/// both, so the comparison is the smaller of the two and the extra column has
/// nothing to be compared against.
fn page_difference(ours: &[u8], ow: usize, oh: usize, reference: &[u8], rw: usize, rh: usize) -> (i32, usize) {
    assert_eq!(ours.len(), ow * oh * 3, "our picture is not the size it says");
    assert_eq!(reference.len(), rw * rh * 3, "the reference is not the size it says");
    let mut total = 0i64;
    let mut n = 0i64;
    let mut hard = 0usize;
    for y in 0..oh.min(rh) {
        for x in 0..ow.min(rw) {
            let mut worst = 0i32;
            for c in 0..3 {
                let d = (i32::from(ours[(y * ow + x) * 3 + c]) - i32::from(reference[(y * rw + x) * 3 + c])).abs();
                worst = worst.max(d);
                total += i64::from(d);
                n += 1;
            }
            if worst > 128 {
                hard += 1;
            }
        }
    }
    ((total / n) as i32, hard)
}

/// Chrome's raster of the SVG, flattened onto white the way our renderer
/// flattens it, so the two pictures can be compared at all.
fn svg_reference_on_white() -> Vec<u8> {
    let mut out = Vec::with_capacity(SVG_REF.len() / 4 * 3);
    for px in SVG_REF.as_chunks::<4>().0 {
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
    colourful("photo.jpg", JPEG_REF);
    within("photo.jpg", pix.to_rgb8().as_raw(), JPEG_REF, JPEG_TOLERANCE, 1);
}

#[test]
fn a_gif_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let gif = fileconv::gif_read::decode(GIF).expect("the fixture decodes");
    let (w, h) = gif.pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    colourful("flower.gif", GIF_REF);
    exact("flower.gif", gif.pix.to_rgb8().as_raw(), GIF_REF);
}

#[test]
fn a_bmp_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::bmp_read::decode(BMP).expect("the fixture decodes");
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    exact("photo.bmp", pix.to_rgb8().as_raw(), JPEG_REF);
}

#[test]
fn a_tiff_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::tiff_read::decode(TIFF).expect("the fixture decodes");
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    exact("photo.tiff", pix.to_rgb8().as_raw(), JPEG_REF);
}

#[test]
fn a_webp_from_another_encoder_decodes_to_the_pixels_it_says_it_holds() {
    let pix = fileconv::webp::pixels(WEBP).expect("the fixture decodes").to_pix();
    let (w, h) = pix.dimensions();
    assert_eq!((w, h), (100, 75), "the producer wrote a 100x75 picture");
    exact("photo.webp", pix.to_rgb8().as_raw(), JPEG_REF);
}

#[test]
fn an_svg_from_another_writer_renders_to_the_picture_its_producer_drew() {
    let scene = fileconv::svg::parse(SVG).expect("the fixture parses");
    let rgb = fileconv::svg_draw::render(&scene, 70.0 / 35.0).into_rgb8().expect("it renders");
    let (w, h) = rgb.dimensions();
    assert_eq!((w, h), (70, 72), "a 35x36 viewBox at twice its size");
    within("combobox.svg", rgb.as_raw(), &svg_reference_on_white(), SVG_TOLERANCE, SVG_MEAN_TOLERANCE);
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

    let pix = fileconv::png_read::decode(TYPE1C_PNG).expect("the producer's picture decodes");
    let (w, h) = pix.dimensions();
    let (w, h) = (w as usize, h as usize);
    let raw = pix.to_rgb8().as_raw().to_vec();
    let mut one_column = raw.clone();
    for y in 0..h {
        one_column[y * w * 3..(y + 1) * w * 3].rotate_left(3);
    }
    let (_, hard) = page_difference(&one_column, w, h, &raw, w, h);
    assert!(hard > TYPE1C_HARD, "a type 1c page one column out passed: {hard}");
}

/// A PDF encrypted by another program, with an empty user password: the file is
/// genuinely encrypted - every string in it is ciphertext - and the producer's
/// own decryptor is what says what the text is. `qpdf --decrypt` followed by
/// `pdftotext` gives the words below, so a reader that skipped the decryption
/// would have to produce them out of ciphertext.
#[test]
fn a_pdf_encrypted_by_another_writer_opens_with_an_empty_password() {
    let text = fileconv::formats::pdf_text::extract(LOCKED)
        .expect("locked.pdf: an empty user password is not a password");
    let ours: Vec<&str> = text.split_whitespace().collect();
    let theirs: Vec<&str> = std::str::from_utf8(LOCKED_WORDS)
        .expect("the reference words are text")
        .lines()
        .collect();
    assert_eq!(ours.len(), theirs.len(), "locked.pdf: {} words against the producer's {}", ours.len(), theirs.len());
    for (i, (a, b)) in ours.iter().zip(theirs.iter()).enumerate() {
        assert_eq!(a, b, "locked.pdf: word {i} is not the producer's");
    }
}

/// The same document behind a user password. This is not a test of decryption:
/// it is a test that the refusal says what is missing. A file this build cannot
/// open has to come back as "needs a password", not as damaged, because the two
/// send a person to different places.
#[test]
fn a_pdf_that_needs_a_password_is_refused_by_saying_so() {
    match fileconv::formats::pdf_text::extract(LOCKED_USER) {
        Ok(t) => panic!("locked-user.pdf opened without a password and produced {} bytes", t.len()),
        Err(e) => {
            let m = format!("{e}");
            assert!(m.contains("needs a password"), "locked-user.pdf: the refusal is {m:?}");
        }
    }
}

/// A page from a document written by pdfTeX, whose font programs are CFF (Type
/// 1C): `pdffonts` calls them `Type 1C` and every one of them carries an
/// encoding of its own. The producer's words are `pdftotext` on the same page.
///
/// The words are not what reddens on a fault in the CFF reader. With both CFF
/// parsers in this tree disabled the letters below still come out identical,
/// because a page whose fonts carry an encoding never needs the program to read
/// its text. This row says the file's text reaches us at all; the outlines are
/// the row after it.
#[test]
fn a_pdf_whose_fonts_are_type_1c_gives_the_words_its_producer_does() {
    let text = fileconv::formats::pdf_text::extract(TYPE1C).expect("type1c.pdf: a page whose fonts are type 1c");
    let ours: String = text.chars().filter(|c| c.is_alphanumeric()).collect();
    let theirs: String = std::str::from_utf8(TYPE1C_WORDS)
        .expect("the reference words are text")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    assert_eq!(ours.len(), theirs.len(), "type1c.pdf: {} letters against the producer's {}", ours.len(), theirs.len());
    assert!(ours == theirs, "type1c.pdf: the letters are not the producer's");
}

/// The same page drawn. This is the half that needs the CFF program: the glyph
/// outlines are charstrings inside it, and a reader that cannot parse them falls
/// back to a face of its own without saying so - which is why the comparison is
/// against ghostscript's raster of the same page and not against ink.
#[test]
fn a_pdf_whose_fonts_are_type_1c_draws_the_page_its_producer_does() {
    let doc = fileconv::pdf_raster::Doc::open("type1c.pdf", TYPE1C).expect("type1c.pdf opens");
    let (raster, _stats) = doc.render(1, 72, None).expect("type1c.pdf renders");
    let pix = fileconv::png_read::decode(TYPE1C_PNG).expect("the producer's picture decodes");
    let (rw, rh) = pix.dimensions();
    let (mean, hard) = page_difference(&raster.rgb, raster.w as usize, raster.h as usize, pix.to_rgb8().as_raw(), rw as usize, rh as usize);
    assert!(mean <= TYPE1C_MEAN, "type1c.pdf: the mean difference is {mean}, past {TYPE1C_MEAN}");
    assert!(hard <= TYPE1C_HARD, "type1c.pdf: {hard} pixels are a different colour by more than 128, past {TYPE1C_HARD}");
}
