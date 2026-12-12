//! The TIFF writer and the TIFF reader, put against each other.
//!
//! The input is a picture, not a file: `Pix` goes through `encode`, the bytes
//! come back through `decode`, and the result is compared with the picture that
//! went in. Nothing here compares bytes, and nothing here reads a file this
//! tree wrote earlier, so a writer and a reader that agree on the same mistake
//! cannot pass each other.
//!
//! The pictures are built from their own coordinates, so the expectation is
//! arithmetic rather than a recording. Every geometry is chosen for a boundary
//! the format has, not for variety:
//!
//! * `RowsPerStrip` is `height.clamp(1, 64)`, so height 1 is one strip of one
//!   row, 63 is one strip of its full length, 64 is one full strip, 65 is
//!   64 + 1, and 130 is 64 + 64 + 2: a strip count that does not divide the
//!   picture, and a last strip shorter than the rest.
//! * width and height 255, 256 and 257 put a row and a strip either side of
//!   255, where a one-byte count becomes a two-byte one.
//! * width and height 65535, 65536 and 70000 cross the sixteen-bit field, which
//!   is where a count or an offset written as `u16` cuts a picture short.
//! * one, three and four samples per pixel put a tag's value array either side
//!   of the four bytes a TIFF entry holds inline, where a value moves out to an
//!   offset of its own.
//! * one pixel is the smallest picture the format can hold.
//!
//! Each mismatch is reported as what came back different and by how much, not
//! as a boolean: the variant, the geometry, the first sample that differs and
//! its index in the picture, both values, and how many samples differ in total.
//!
//! The last tests are not round trips. One checks that the comparison below can
//! see a single sample one level off, so a green run of this file means
//! something. Two record pictures the writer takes and cannot hold, and the
//! limit the reader enforces on the size a file declares.

use fileconv::pix::{L16, L8, La16, La8, Pix, Rgb16, Rgb8, Rgba8, Rgba16};
mod common;

use common::rows;
use sigha_claims::measure::{row_of, Measure};
use sigha_claims::{bugs_list, measured, measurements_list};

/// What every round trip in this file is supposed to do, in the words a row
/// carries. One sentence, so a row's expectation can be compared with the next
/// row's instead of being restated per case.
const ROUND_TRIP_EXPECTED: &str =
    "the same picture back: same variant, same width and height, same number of samples, every sample equal";

/// The seed the random sweep runs from. In the file rather than in the test, so a
/// row can name the draw that produced it.
const RANDOM_SEED: u64 = 0x2545_F491_4F6C_DD1D;

/// The seed the width sweep runs from.
const SWEEP_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// The function that built a picture, by the name a row can be regenerated with.
fn builder_name(variant: &str) -> &'static str {
    match variant {
        "L8" => "l8",
        "L16" => "l16",
        "Rgb8" => "rgb8",
        "Rgb16" => "rgb16",
        "Rgba8" => "rgba8",
        _ => "?",
    }
}

/// A sample from its coordinates alone, with the values a sample can be wrong
/// about spelled out at the corners of the picture: 0 and 255, and 1 and 254
/// beside them, so an off-by-one, a wrap and a signedness mistake all land on a
/// pixel that the failure can name.
fn sample8(x: u32, y: u32, w: u32, h: u32, c: u32) -> u8 {
    match (x, y) {
        (0, 0) => 0,
        _ if (x, y) == (w - 1, h - 1) => 255,
        _ if (x, y) == (w - 1, 0) => 254,
        _ if (x, y) == (0, h - 1) => 1,
        _ => ((x * 37 + y * 91 + c * 53) % 256) as u8,
    }
}

/// The same for sixteen bits, whose whole range is the thing that can be cut
/// off: a value written as eight bits comes back 255 where 65535 was asked for.
fn sample16(x: u32, y: u32, w: u32, h: u32, c: u32) -> u16 {
    match (x, y) {
        (0, 0) => 0,
        _ if (x, y) == (w - 1, h - 1) => 65535,
        _ if (x, y) == (w - 1, 0) => 65534,
        _ if (x, y) == (0, h - 1) => 1,
        // In u64 so that a picture 65536 columns wide cannot wrap the product
        // before the remainder is taken; the remainder is what the cast needs.
        _ => ((u64::from(x) * 4051 + u64::from(y) * 9973 + u64::from(c) * 65521) % 65536) as u16,
    }
}

fn l8(w: u32, h: u32) -> L8 {
    L8::from_fn(w, h, |x, y| [sample8(x, y, w, h, 0)])
}

fn l16(w: u32, h: u32) -> L16 {
    let mut v: Vec<u16> = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h {
        for x in 0..w {
            v.push(sample16(x, y, w, h, 0));
        }
    }
    L16::from_raw(w, h, v).expect("one sample per pixel")
}

fn rgb8(w: u32, h: u32) -> Rgb8 {
    Rgb8::from_fn(w, h, |x, y| {
        [sample8(x, y, w, h, 0), sample8(x, y, w, h, 1), sample8(x, y, w, h, 2)]
    })
}

fn rgb16(w: u32, h: u32) -> Rgb16 {
    let mut v: Vec<u16> = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                v.push(sample16(x, y, w, h, c));
            }
        }
    }
    Rgb16::from_raw(w, h, v).expect("three samples per pixel")
}

fn rgba8(w: u32, h: u32) -> Rgba8 {
    Rgba8::from_fn(w, h, |x, y| {
        [
            sample8(x, y, w, h, 0),
            sample8(x, y, w, h, 1),
            sample8(x, y, w, h, 2),
            sample8(x, y, w, h, 3),
        ]
    })
}

/// Everything a comparison needs about a picture without caring which variant
/// it is: the name the reader must hand back, the geometry, how many samples a
/// pixel holds, and the samples themselves.
struct Flat {
    variant: &'static str,
    width: u32,
    height: u32,
    channels: usize,
    samples: Vec<u32>,
}

fn flatten(p: &Pix) -> Flat {
    let mut f = Flat { variant: "", width: p.width(), height: p.height(), channels: 0, samples: Vec::new() };
    let (v, ch, s) = match p {
        Pix::L8(b) => ("L8", 1, b.as_raw().iter().map(|v| *v as u32).collect::<Vec<u32>>()),
        Pix::La8(b) => ("La8", 2, b.as_raw().iter().map(|v| *v as u32).collect()),
        Pix::L16(b) => ("L16", 1, b.as_raw().iter().map(|v| *v as u32).collect()),
        Pix::La16(b) => ("La16", 2, b.as_raw().iter().map(|v| *v as u32).collect()),
        Pix::Rgb8(b) => ("Rgb8", 3, b.as_raw().iter().map(|v| *v as u32).collect()),
        Pix::Rgba8(b) => ("Rgba8", 4, b.as_raw().iter().map(|v| *v as u32).collect()),
        Pix::Rgb16(b) => ("Rgb16", 3, b.as_raw().iter().map(|v| *v as u32).collect()),
        Pix::Rgba16(b) => ("Rgba16", 4, b.as_raw().iter().map(|v| *v as u32).collect()),
    };
    f.variant = v;
    f.channels = ch;
    f.samples = s;
    f
}

/// What came back different, in the words the failure needs: which picture,
/// which pixel, which channel, both values and the size of the gap.
fn differ(want: &Flat, got: &Flat, label: &str) -> Option<String> {
    if want.variant != got.variant {
        return Some(format!("{label}: went in as {}, came back as {}", want.variant, got.variant));
    }
    if (want.width, want.height) != (got.width, got.height) {
        return Some(format!(
            "{label}: went in as {}x{}, came back as {}x{}",
            want.width, want.height, got.width, got.height
        ));
    }
    if want.samples.len() != got.samples.len() {
        return Some(format!(
            "{label}: went in with {} samples, came back with {}",
            want.samples.len(),
            got.samples.len()
        ));
    }
    let mut off = 0usize;
    let mut first: Option<String> = None;
    let mut worst = 0i64;
    for (i, (a, b)) in want.samples.iter().zip(got.samples.iter()).enumerate() {
        if a != b {
            off += 1;
            let gap = *a as i64 - *b as i64;
            worst = worst.max(gap.abs());
            if first.is_none() {
                let pixel = i / want.channels;
                let x = pixel as u32 % want.width;
                let y = pixel as u32 / want.width;
                first = Some(format!(
                    "first at ({x},{y}) channel {}, wrote {a}, read {b}, off by {gap}",
                    i % want.channels
                ));
            }
        }
    }
    first.map(|f| format!("{label}: {off} of {} samples differ, {f}; worst gap {worst}", want.samples.len()))
}

/// One geometry: a width and a height that sit on a boundary of the format.
struct Geometry {
    label: &'static str,
    w: u32,
    h: u32,
}

const GEOMETRIES: &[Geometry] = &[
    Geometry { label: "one pixel", w: 1, h: 1 },
    Geometry { label: "one column", w: 1, h: 17 },
    Geometry { label: "one row", w: 17, h: 1 },
    Geometry { label: "one row of 255 bytes", w: 255, h: 1 },
    Geometry { label: "one row of 256 bytes", w: 256, h: 1 },
    Geometry { label: "one row of 257 bytes", w: 257, h: 1 },
    Geometry { label: "strip of 1 row", w: 5, h: 1 },
    Geometry { label: "strip of 63 rows", w: 3, h: 63 },
    Geometry { label: "strip of 64 rows", w: 3, h: 64 },
    Geometry { label: "64 rows and one more", w: 3, h: 65 },
    Geometry { label: "64+64+2 rows", w: 2, h: 130 },
    Geometry { label: "255 rows", w: 2, h: 255 },
    Geometry { label: "256 rows", w: 2, h: 256 },
    Geometry { label: "257 rows", w: 2, h: 257 },
    Geometry { label: "odd 7x7", w: 7, h: 7 },
    Geometry { label: "16x9", w: 16, h: 9 },
    Geometry { label: "one row of 65535 bytes", w: 65535, h: 1 },
    Geometry { label: "one row of 65536 bytes", w: 65536, h: 1 },
    Geometry { label: "65536 rows", w: 1, h: 65536 },
    Geometry { label: "70000 rows, past the u16 field", w: 1, h: 70000 },
    Geometry { label: "16 strips", w: 3, h: 1000 },
    Geometry { label: "one column of 1000", w: 1, h: 1000 },
    Geometry { label: "one row of 1000", w: 1000, h: 1 },
];

type Builder = fn(u32, u32) -> Pix;

/// The five variants the writer holds as they are. The other three are in
/// `three_pictures_the_writer_takes_and_cannot_hold` below.
const VARIANTS: &[(&str, Builder)] = &[
    ("L8", |w, h| Pix::L8(l8(w, h))),
    ("L16", |w, h| Pix::L16(l16(w, h))),
    ("Rgb8", |w, h| Pix::Rgb8(rgb8(w, h))),
    ("Rgb16", |w, h| Pix::Rgb16(rgb16(w, h))),
    ("Rgba8", |w, h| Pix::Rgba8(rgba8(w, h))),
];

/// One case: a picture in, the same picture out, or the reason it is not.
fn round_trip(label: &str, picture: &Pix) -> Result<(), String> {
    let want = flatten(picture);
    let bytes = fileconv::tiff_write::encode(picture).expect("the writer refuses a picture it carries");
    match fileconv::tiff_read::decode(&bytes) {
        Ok(back) => match differ(&want, &flatten(&back), label) {
            None => Ok(()),
            Some(why) => Err(format!("{why} [{} bytes written]", bytes.len())),
        },
        Err(e) => Err(format!("{label}: does not read back at all: {e} [{} bytes written]", bytes.len())),
    }
}

/// The grid: every variant the writer carries, at every geometry the format has
/// a boundary at, one case each, and a row for each that does not come back.
fn grid() -> Measure {
    let mut m = rows::measure();
    for (variant, build) in VARIANTS {
        for g in GEOMETRIES {
            m.case();
            let label = format!("{variant} {}x{} ({})", g.w, g.h, g.label);
            if let Err(why) = round_trip(&label, &build(g.w, g.h)) {
                m.push(row_of(
                    &format!("grid:{label}"),
                    &format!(
                        "{variant} {}x{} ({}): VARIANTS[{variant}] = {}::{}(w, h), samples from sample8/sample16 of the coordinates",
                        g.w,
                        g.h,
                        g.label,
                        variant,
                        builder_name(variant)
                    ),
                    ROUND_TRIP_EXPECTED,
                    &why,
                ));
            }
        }
    }
    m
}

/// A deterministic stream of numbers, so a failure is reproducible from the
/// seed alone and the sweep is the same on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u32) -> u32 {
        (self.next() % n as u64) as u32
    }
}

fn random_picture(rng: &mut Rng, variant: usize, w: u32, h: u32) -> Pix {
    // The bytes are taken, not cast: a sample is any bit pattern, so the
    // generator's low byte is the value and there is nothing to cut.
    let n8 = |rng: &mut Rng| rng.next().to_le_bytes()[0];
    let n16 = |rng: &mut Rng| {
        let b = rng.next().to_le_bytes();
        u16::from_le_bytes([b[0], b[1]])
    };
    match variant {
        0 => Pix::L8(
            L8::from_raw(w, h, (0..w * h).map(|_| n8(rng)).collect()).expect("one sample per pixel"),
        ),
        1 => Pix::L16(
            L16::from_raw(w, h, (0..w * h).map(|_| n16(rng)).collect()).expect("one sample per pixel"),
        ),
        2 => Pix::Rgb8(
            Rgb8::from_raw(w, h, (0..w * h * 3).map(|_| n8(rng)).collect())
                .expect("three samples per pixel"),
        ),
        3 => Pix::Rgb16(
            Rgb16::from_raw(w, h, (0..w * h * 3).map(|_| n16(rng)).collect())
                .expect("three samples per pixel"),
        ),
        _ => Pix::Rgba8(
            Rgba8::from_raw(w, h, (0..w * h * 4).map(|_| n8(rng)).collect())
                .expect("four samples per pixel"),
        ),
    }
}

/// Random pictures from a fixed seed: geometry anywhere between an icon and a
/// small page, samples over the whole range of the type. The grid above is
/// chosen by hand at the boundaries this file knows about; this one is chosen by
/// nobody, which is where a boundary nobody thought of shows up.
fn random() -> Measure {
    let mut m = rows::measure();
    let mut rng = Rng(RANDOM_SEED);
    for draw in 0..400 {
        let variant = rng.below(5) as usize;
        let w = 1 + rng.below(140);
        let h = 1 + rng.below(200);
        m.case();
        let picture = random_picture(&mut rng, variant, w, h);
        let label = format!("{} {w}x{h} (random)", flatten(&picture).variant);
        if let Err(why) = round_trip(&label, &picture) {
            m.push(row_of(
                &format!("random:{label}"),
                &format!(
                    "random_picture #{draw} of Rng(0x{RANDOM_SEED:016X}), variant {variant}, {w}x{h}"
                ),
                ROUND_TRIP_EXPECTED,
                &why,
            ));
        }
    }
    m
}

/// Widths one at a time, so every compressed strip size from a few bytes to a
/// few hundred is tried: a byte count that crosses 255 and 256 inside the file
/// is where a one-byte field would cut it. The rows are random, so the strip
/// really grows rather than compressing to a constant.
fn sweep() -> Measure {
    let mut m = rows::measure();
    let mut rng = Rng(SWEEP_SEED);
    let mut draw = 0usize;
    for w in 1..=300u32 {
        for h in [1u32, 2, 65] {
            m.case();
            let picture = random_picture(&mut rng, 2, w, h);
            let label = format!("Rgb8 {w}x{h} (width sweep)");
            if let Err(why) = round_trip(&label, &picture) {
                m.push(row_of(
                    &format!("sweep:{label}"),
                    &format!(
                        "random_picture #{draw} of Rng(0x{SWEEP_SEED:016X}), variant 2 (Rgb8), {w}x{h}"
                    ),
                    ROUND_TRIP_EXPECTED,
                    &why,
                ));
            }
            draw += 1;
        }
    }
    m
}

/// The smallest picture the format can hold, on its own, because a reader that
/// walks rows and strips has one row to walk and one strip to read here.
#[test]
fn a_single_pixel_picture_comes_back() {
    let picture = Pix::Rgb8(rgb8(1, 1));
    let bytes = fileconv::tiff_write::encode(&picture).expect("the writer carries one pixel");
    let back = fileconv::tiff_read::decode(&bytes).expect("a one pixel tiff does not read back");
    assert_eq!(back.dimensions(), (1, 1), "the picture came back a different size");
    assert_eq!(flatten(&back).samples, flatten(&picture).samples, "the one pixel changed");
}

/// The comparison itself, against a change of one level in one sample. Without
/// this a green run above says only that nothing threw.
#[test]
fn the_comparison_notices_one_sample_one_level_off() {
    let picture = Pix::Rgb8(rgb8(9, 4));
    let want = flatten(&picture);
    let mut got = flatten(&picture);
    got.samples[3 * 5 + 1] += 1;
    let why = differ(&want, &got, "one sample").expect("a change of one level is a difference");
    println!("{why}");
    assert!(
        why.contains("1 of 108 samples differ") && why.contains("(5,0) channel 1") && why.contains("worst gap 1"),
        "the report does not name the sample that moved: {why}"
    );
}

/// A picture with no pixels is not a picture, and the writer says so.
///
/// It used to write one: 0x0 came out as a 146-byte header with an empty strip
/// table, which the reader refuses with "tiff: empty image". A conversion that
/// leaves a file behind that nothing can open is worse than one that refuses,
/// so the refusal moved to where the caller can still do something about it.
#[test]
fn a_picture_with_no_pixels_is_refused() {
    for (w, h) in [(0u32, 0u32), (0, 5), (5, 0)] {
        let empty = Pix::L8(L8::from_raw(w, h, Vec::new()).expect("a picture of no bytes is consistent"));
        match fileconv::tiff_write::encode(&empty) {
            Ok(bytes) => {
                let read = match fileconv::tiff_read::decode(&bytes) {
                    Ok(p) => format!("read back as {}x{}", p.width(), p.height()),
                    Err(e) => format!("the reader refuses it: {e}"),
                };
                panic!("a {w} x {h} picture was written as {} bytes, and {read}", bytes.len());
            }
            Err(e) => {
                println!("{w} x {h}: refused: {e}");
                assert!(
                    e.contains(&format!("a {w} x {h} picture has no pixels")),
                    "the refusal does not name the picture it refused: {e}"
                );
            }
        }
    }
}

/// A picture of exactly the pixels the reader allows, and one row more.
///
/// The limit is `MAX_PIXELS`, checked by the reader against the size the file
/// declares. At the limit the picture must come back whole; past it, it must be
/// refused, because a reader that quietly cuts the picture down returns a
/// picture that is not the one that was written.
#[test]
fn the_pixel_limit_is_where_the_reader_says_it_is() {
    let limit = fileconv::util::MAX_PIXELS;
    let w = 80_000u32;
    assert_eq!(limit % w as u64, 0, "the limit does not divide into rows of {w}");
    let h = (limit / w as u64) as u32;
    println!("the reader's pixel limit is {limit} pixels: {w}x{h}");

    let picture = Pix::L8(L8::from_fn(w, h, |x, y| [((x * 37 + y * 91) % 256) as u8]));
    let started = std::time::Instant::now();
    let bytes = fileconv::tiff_write::encode(&picture).expect("the writer carries the picture at the limit");
    let encoded = started.elapsed();
    let back = fileconv::tiff_read::decode(&bytes).unwrap_or_else(|e| {
        panic!("a picture of exactly the {limit} pixels the reader allows does not read back: {e}")
    });
    println!(
        "at the limit: {} bytes written in {encoded:?}, read back in {:?}",
        bytes.len(),
        started.elapsed() - encoded
    );
    assert_eq!(back.dimensions(), (w, h), "the picture at the limit came back a different size");
    if let Some(why) = differ(&flatten(&picture), &flatten(&back), "at the pixel limit") {
        panic!("{why}");
    }

    let over = Pix::L8(L8::from_fn(w, h + 1, |x, y| [((x * 37 + y * 91) % 256) as u8]));
    let bytes = fileconv::tiff_write::encode(&over).expect("the writer has no pixel limit of its own");
    match fileconv::tiff_read::decode(&bytes) {
        Ok(p) => panic!(
            "a picture of {} pixels, one row past the {limit} the reader allows, came back as {}x{} instead of being refused",
            w as u64 * (h as u64 + 1),
            p.width(),
            p.height()
        ),
        Err(e) => println!("past the limit: refused with: {e}"),
    }
}

/// Three pictures the writer refuses, because it has no layout for them.
///
/// `Pix` has eight variants. The writer writes five of them as they are (L8,
/// L16, Rgb8, Rgb16, Rgba8) and the other three hold an alpha sample that none
/// of those layouts has: `La8` and `La16` are grey-and-alpha, `Rgba16` is
/// sixteen bits with alpha. Until it writes them, it says so. Writing them as
/// RGB8 instead lost the alpha and, for the sixteen-bit two, the low eight bits
/// of every sample, with nothing said: `imgconv` hands this writer any `Pix` a
/// reader produced, so a grey-and-alpha or sixteen-bit PNG converted to TIFF
/// came out a different picture.
const REFUSED_EXPECTED: &str =
    "a refusal that names the picture and says the alpha sample is what it cannot carry, and no bytes written";

/// The three pictures, so the measurement and anything that names one agree.
fn refused_pictures() -> [(&'static str, Pix); 3] {
    [
        ("La8", Pix::La8(La8::from_fn(3, 2, |_, _| [200u8, 128]))),
        ("La16", Pix::La16(La16::from_raw(2, 2, [40000u16, 65535].repeat(4)).expect("La16"))),
        (
            "Rgba16",
            Pix::Rgba16(Rgba16::from_raw(2, 2, [65535u16, 30000, 7, 12345].repeat(4)).expect("Rgba16")),
        ),
    ]
}

/// One case per refused variant: a row when the writer takes it anyway, and a row
/// when the refusal does not say what it refused.
fn refused_variants() -> Measure {
    let mut m = rows::measure();
    for (label, picture) in refused_pictures() {
        m.case();
        let input = format!("{label} 2x2 or 3x2 from refused_pictures(): the writer has no layout for this variant");
        match fileconv::tiff_write::encode(&picture) {
            Ok(bytes) => {
                let back = fileconv::tiff_read::decode(&bytes)
                    .map(|p| format!("{} {:?}", flatten(&p).variant, p.to_rgba8().get_pixel(0, 0)))
                    .unwrap_or_else(|e| format!("the reader refuses it: {e}"));
                m.push(row_of(
                    &format!("refuse:{label}"),
                    &input,
                    REFUSED_EXPECTED,
                    &format!("written as {} bytes and read back as {back}", bytes.len()),
                ));
            }
            Err(e) => {
                if !e.contains(&format!("does not carry a {label} picture")) || !e.contains("alpha") {
                    m.push(row_of(
                        &format!("refuse:{label}"),
                        &input,
                        REFUSED_EXPECTED,
                        &format!("refused, but the refusal does not say which picture and what is missing: {e}"),
                    ));
                }
            }
        }
    }
    m
}

/// Sixty-five thousand strips: past the sixteen bits a strip count or a strip
/// offset would be written in. Ignored because it takes about sixteen seconds:
/// the writer compresses every strip on its own, and this is 65,625 of them.
#[test]
#[ignore = "about 16 seconds: one zlib stream per strip, 65,625 strips"]
fn sixty_five_thousand_strips_come_back() {
    let (w, h) = (1u32, 4_200_000u32);
    let picture = Pix::L8(L8::from_fn(w, h, |_, y| [(y % 251) as u8]));
    let started = std::time::Instant::now();
    let bytes = fileconv::tiff_write::encode(&picture).expect("the writer carries 65,625 strips");
    let encoded = started.elapsed();
    let back = fileconv::tiff_read::decode(&bytes).expect("a file of 65,625 strips does not read back");
    println!(
        "{w}x{h}: {} strips of {} rows, {} bytes written in {encoded:?}, read back in {:?}",
        h.div_ceil(64),
        64,
        bytes.len(),
        started.elapsed() - encoded
    );
    assert_eq!(back.to_luma8().as_raw(), picture.to_luma8().as_raw(), "the pixels changed");
}

// The claims this file makes, one per family of case it measures.
//
// A claim written here is expanded into a registry entry and the `#[test]` that
// runs the measurement, so the sentence the run is held to and the run itself
// cannot drift apart. A row whose case belongs to a family no claim covers is
// counted as `neither` and fails the run: the measurement reached something the
// theory has not.
// No defect is written down for this harness yet: every family the measurements
// reach is spoken for by a claim. A row filed against a bug id would be refused
// until one is listed here.
bugs_list!();

measurements_list!(
    tiff_grid_roundtrip,
    tiff_random_roundtrip,
    tiff_width_sweep_roundtrip,
    tiff_refused_variants
);

measured! {
    tiff_grid_roundtrip,
    site: "tests/tiff_writer_roundtrip.rs::grid",
    claim: "every picture the writer carries comes back sample for sample",
    falsifier: "one sample of one case differs, or the reader refuses bytes the writer wrote",
    covers: &["grid:"],
    measure: grid,
}

measured! {
    tiff_random_roundtrip,
    site: "tests/tiff_writer_roundtrip.rs::random",
    claim: "a picture of any size the writer takes, with any samples, comes back sample for sample",
    falsifier: "one sample of one of the 400 seeded draws differs, or the reader refuses the bytes",
    covers: &["random:"],
    measure: random,
}

measured! {
    tiff_width_sweep_roundtrip,
    site: "tests/tiff_writer_roundtrip.rs::sweep",
    claim: "a strip whose compressed size crosses 255 bytes is still written with its whole length",
    falsifier: "one width in 1..=300 comes back with a different sample count or different samples",
    covers: &["sweep:"],
    measure: sweep,
}

measured! {
    tiff_refused_variants,
    site: "tests/tiff_writer_roundtrip.rs::refused_variants",
    claim: "a picture whose layout the writer has no tag for is refused by name, and nothing is written",
    falsifier: "the writer writes bytes for one of La8, La16 or Rgba16, or refuses it without saying which picture and what it cannot carry",
    covers: &["refuse:"],
    measure: refused_variants,
}
