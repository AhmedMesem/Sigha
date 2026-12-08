//! A page whose text sits in a simple TrueType font that states no encoding,
//! and what it must look like when this renderer draws it.
//!
//! The fixture is `harness/fixtures/pdf/outside-ar-two-lines-simple-font.pdf`,
//! written by an office suite on this machine; its provenance is in
//! `harness/fixtures/pdf/SOURCES`.
//!
//! What makes the page worth a fixture: the font dictionary has no /Encoding
//! and the file has no /Differences anywhere, so the encoding is the embedded
//! font's own cmap. That cmap is a single format 0 subtable, which is a
//! 256-entry array of one byte per code; it maps the codes 1 to 16 onto glyphs
//! 1 to 21. Read as a pair of bytes per code, every code past the first lands
//! on an entry that belongs to another code, and all of the page's Arabic drew
//! as .notdef boxes.
//!
//! Everything below is read off an independent render of the same page at
//! 96 dpi, or off an independent extractor's word boxes scaled from points to
//! pixels. Nothing here is read back out of this tree.
//!
//! The ink counts are a coarse check only: a row of .notdef boxes puts about
//! as much ink in the same boxes as the words do, so the counts pass on a
//! broken build too. What tells the two apart is where the ink is, which is
//! what the pins at the end assert. Each pin is a pixel that is dark in the
//! independent render and dark here, or light in both; every one of them is
//! flipped by the format 0 defect.

use fileconv::pdf_raster::Doc;

const PAGE: &str = "harness/fixtures/pdf/outside-ar-two-lines-simple-font.pdf";

fn gray_at(px: &[u8], w: u32, x: u32, y: u32) -> u32 {
    let i = ((y * w + x) * 3) as usize;
    (px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32) / 3
}

fn dark_in(px: &[u8], w: u32, x0: u32, y0: u32, bw: u32, bh: u32) -> usize {
    let mut n = 0;
    for y in y0..y0 + bh {
        for x in x0..x0 + bw {
            if gray_at(px, w, x, y) < 128 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_simple_font_with_no_encoding_is_read_through_its_own_cmap() {
    let bytes = std::fs::read(PAGE).expect("the fixture is in the tree");
    let doc = Doc::open(PAGE, &bytes).expect("the fixture opens");
    let (r, _) = doc.render(1, 96, None).expect("the page renders");
    assert_eq!(
        (r.w, r.h),
        (794, 1123),
        "a 595.304 by 841.89 point page at 96 dpi rounds up to 794 by 1123"
    );

    // Coarse: ink where the words are, and none to their right.
    for (what, bw, bh, x, y, outside) in [
        ("the first word", 24u32, 17u32, 76u32, 74u32, 50usize),
        ("the second line", 152, 18, 76, 89, 304),
        ("the blank to the right of both lines", 100, 33, 300, 74, 0),
    ] {
        let got = dark_in(&r.rgb, r.w, x, y, bw, bh);
        println!("{what}: {got} dark pixels; the outside render has {outside}");
        if outside == 0 {
            assert_eq!(got, 0, "{what}: nothing is drawn where the outside render has nothing");
        } else {
            assert!(got > 0, "{what}: the glyphs are drawn at all, not left as .notdef");
        }
    }

    // Where the ink actually is. (x, y, dark) taken from the independent render.
    let pins = [
        (88u32, 83u32, true),
        (90, 83, true),
        (81, 84, true),
        (85, 84, true),
        (87, 84, true),
        (94, 84, true),
        (85, 85, true),
        (86, 85, true),
        (81, 86, true),
        (79, 83, false),
        (93, 83, false),
        (79, 84, false),
        (86, 89, false),
        (87, 89, false),
        (88, 89, false),
        (110, 96, false),
        (78, 97, false),
    ];
    let mut wrong = Vec::new();
    for (x, y, dark) in pins {
        let g = gray_at(&r.rgb, r.w, x, y);
        let ok = if dark { g < 96 } else { g > 160 };
        if !ok {
            wrong.push(format!("({x}, {y}) should be {}, gray {g}", if dark { "dark" } else { "light" }));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} pins are on the wrong side: {}\n\
         A row of .notdef boxes is the usual reason: each code past the first is \
         read from the wrong entry of the font's format 0 cmap.",
        wrong.len(),
        pins.len(),
        wrong.join(", ")
    );
}
