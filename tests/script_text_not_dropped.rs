//! A line whose script cannot be drawn keeps its width and says why.
//!
//! The renderer used to drop a segment the shaper refused, so the glyphs either
//! side of it closed up and the line read as if the text had never been there.
//! The neighbour above it in the same function, for a segment no face covers,
//! emitted one space per character and kept the width. Both now keep the width,
//! and both hand the reason out with the run so a page cannot be drawn missing
//! its text without saying so.

use fileconv::text::bidi::Dir;
use fileconv::font_layout::FontLayout;
use fileconv::font_parse::Font;
use fileconv::text_tex::{shape_segment, shaped_runs};

fn latin() -> (Font, FontLayout) {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/LiberationSans-Regular.ttf");
    let bytes = std::fs::read(p).expect("the tree's Latin face");
    let f = Font::parse(&bytes).expect("the Latin face parses");
    let l = FontLayout::parse(&f).expect("the Latin layout parses");
    (f, l)
}

#[test]
fn text_no_face_covers_keeps_its_width_and_says_which_character() {
    let (f, l) = latin();
    let faces = [(&f, &l)];
    let shaped = shaped_runs("abc漢字", 16.0, Dir::Ltr, &faces);
    let glyphs = &shaped.runs[0].1;
    assert_eq!(
        glyphs.len(),
        5,
        "three letters and two blank slots for the two characters no face covers, not {}",
        glyphs.len()
    );
    let blank: f32 = glyphs[3..].iter().map(|g| g.advance).sum();
    assert!(blank > 0.0, "the undrawn text carries no width, so the line collapses around it");
    assert_eq!(
        shaped.lost,
        vec!["no font covers the text (first character U+6F22)".to_string()],
        "the run does not say what it could not draw: {:?}",
        shaped.lost
    );
}

#[test]
fn the_shaper_refuses_a_script_by_name_and_says_what_it_covers() {
    let (f, l) = latin();
    let why = shape_segment(&f, Some(&l), "漢", false).expect_err("Han is a script the shaper refuses");
    assert!(why.contains("Han"), "the refusal does not name the script: {why}");
    assert!(
        why.contains("Latin, Cyrillic, and Arabic"),
        "the refusal does not say what it does cover: {why}"
    );
}

// The other branch, which no test could reach before: a face that claims the
// segment and a shaper that refuses it. The mono face in the tree has Lao and
// the shaper refuses Lao, so this is the case a person hits when their machine
// has a face for a script this shaper does not shape. The face has to keep
// claiming the character, or the run takes the uncovered branch instead and the
// test proves nothing, so the premise is asserted first.
#[test]
fn a_script_a_face_covers_and_the_shaper_refuses_keeps_its_width() {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/DejaVuSansMono-Regular.ttf");
    let bytes = std::fs::read(p).expect("the tree's mono face");
    let f = Font::parse(&bytes).expect("the mono face parses");
    let l = FontLayout::parse(&f).expect("its layout parses");
    let lao = "\u{0E81}\u{0E82}";
    assert!(
        lao.chars().all(|c| f.glyph_index(c as u32).is_some()),
        "the mono face no longer covers Lao, so this would test the other branch"
    );
    let faces = [(&f, &l)];
    let shaped = shaped_runs(lao, 16.0, Dir::Ltr, &faces);
    let glyphs = &shaped.runs[0].1;
    assert_eq!(
        glyphs.len(),
        2,
        "two characters the shaper refuses left {} glyph(s), so the line closed up",
        glyphs.len()
    );
    let blank: f32 = glyphs.iter().map(|g| g.advance).sum();
    assert_eq!(
        blank,
        2.0 * 16.0 * 0.25,
        "the refused segment advanced {blank}, and the same characters with no face at all advance {}",
        2.0 * 16.0 * 0.25
    );
    assert_eq!(shaped.lost.len(), 1, "one segment lost, one reason: {:?}", shaped.lost);
    assert!(
        shaped.lost[0].contains("Lao"),
        "the reason does not name the script: {:?}",
        shaped.lost
    );
}
