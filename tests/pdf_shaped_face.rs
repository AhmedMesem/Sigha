//! Where the glyphs on a page come from.
//!
//! A PDF that embeds its fonts is asking to be drawn in those fonts. These two
//! pages are the same construction with different scripts: both are Type0 text,
//! both carry their face inside the file, and both must be drawn from it.
//!
//! The English page is the control. It is not shaped today (its text is ASCII,
//! so the shaper is never asked) and it must not get worse: same page size, same
//! glyph count, and now from its own face.
//!
//! These counts are the whole page, not one text object. Measured before the
//! fix, the English page already drew all 386 of its glyphs from its own face;
//! the Arabic page drew 331 of 335 from its own face and 4 from a face picked on
//! this machine.

fn render(file: &str) -> fileconv::pdf_raster::Stats {
    let path = format!("fixtures/pdf/{file}");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path} is in the tree: {e}"));
    let doc = fileconv::pdf_raster::Doc::open(&path, &bytes).expect("the fixture opens");
    let (r, stats) = doc.render(1, 96, None).expect("the page renders");
    assert_eq!((r.w, r.h), (795, 1123), "a 595.92 by 841.92 point page at 96 dpi");
    stats
}

#[test]
fn arabic_cid_page_is_drawn_in_the_face_it_embeds() {
    let s = render("arabic-prose-cid-font-page1.pdf");
    assert_eq!(
        (s.glyphs_embedded, s.glyphs_system),
        (335, 0),
        "the page embeds its own face, so all 335 of its glyphs are the document's: \
         {} from the document, {} from a system face (total {})",
        s.glyphs_embedded,
        s.glyphs_system,
        s.glyphs
    );
}

#[test]
fn english_cid_page_is_drawn_in_the_face_it_embeds() {
    let s = render("english-prose-cid-font-page1.pdf");
    assert_eq!(
        (s.glyphs_embedded, s.glyphs_system),
        (386, 0),
        "the control page drew 386 glyphs before this change; it must draw 386 now, \
         from its own face: {} from the document, {} from a system face (total {})",
        s.glyphs_embedded,
        s.glyphs_system,
        s.glyphs
    );
}
