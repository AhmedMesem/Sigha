//! The Arabic face in the tree needs GSUB type 5 (context substitution) for its
//! `ccmp` feature. A shaper that refuses type 5 draws nothing for Arabic: the
//! segment comes back unshaped, the caller drops it, and the line loses its text
//! rather than showing it wrong. These tests are the two halves of that: the
//! substitution runs, and a character only the other face has does not take the
//! Arabic run with it.

use fileconv::text::bidi::Dir;
use fileconv::font_layout::FontLayout;
use fileconv::font_parse::Font;
use fileconv::shaper::Shaper;
use fileconv::text_tex::shaped_runs;

fn latin() -> (Vec<u8>, Vec<u8>) {
    let la = std::fs::read("assets/fonts/LiberationSans-Regular.ttf")
        .expect("the Latin face is in the tree");
    let ar = std::fs::read("assets/fonts/NotoNaskhArabic-Regular.ttf")
        .expect("the Arabic face is in the tree");
    (la, ar)
}

#[test]
fn a_joining_word_is_shaped_by_the_substitutions_not_drawn_letter_by_letter() {
    let (_, ar_b) = latin();
    let ar = Font::parse(&ar_b).expect("the Arabic face parses");
    let layout = FontLayout::parse(&ar).expect("its layout tables parse");
    let word = "\u{628}\u{646}\u{62F}";
    let cmap: Vec<Option<u16>> = word.chars().map(|c| ar.glyph_index(c as u32)).collect();
    let shaped = Shaper::with_layout(&ar, word, true, &layout)
        .shape_positioned_text(word)
        .expect("the word shapes");
    let gids: Vec<u16> = shaped.iter().map(|(g, _, _, _, _, _)| *g).collect();
    assert!(!gids.is_empty(), "the word shaped to nothing");
    assert!(
        gids.len() >= word.chars().count(),
        "{} glyphs for {} letters: {gids:?}",
        gids.len(),
        word.chars().count()
    );
    assert!(
        gids.iter().zip(cmap.iter()).any(|(a, b)| Some(*a) != *b),
        "every glyph is the one the cmap gives, so no substitution ran: cmap {cmap:?}, shaped {gids:?}"
    );
}

#[test]
fn a_character_only_the_latin_face_has_does_not_take_the_arabic_run_with_it() {
    let (la_b, ar_b) = latin();
    let la = Font::parse(&la_b).expect("the Latin face parses");
    let ar = Font::parse(&ar_b).expect("the Arabic face parses");
    let la_l = FontLayout::parse(&la).expect("the Latin layout parses");
    let ar_l = FontLayout::parse(&ar).expect("the Arabic layout parses");
    let faces = [(&la, &la_l), (&ar, &ar_l)];

    for (text, what) in [
        ("\u{628}\u{646}\u{62F}\u{2190}\u{628}\u{646}\u{62F}", "an arrow"),
        ("\u{628}\u{646}\u{62F}\u{2014}\u{628}\u{646}\u{62F}", "an em dash"),
    ] {
        let runs = shaped_runs(text, 14.0, Dir::Ltr, &faces).runs;
        let glyphs: Vec<_> = runs.iter().flat_map(|(_, g)| g.iter()).collect();
        assert!(
            glyphs.len() > 1,
            "{what} in the middle of an Arabic word left {} glyph(s)",
            glyphs.len()
        );
        let used: std::collections::BTreeSet<usize> = glyphs.iter().map(|g| g.font).collect();
        assert_eq!(
            used.len(),
            2,
            "{what}: the line drew from {} face(s), and it needs the face that has the character and the one that has the letters: {used:?}",
            used.len()
        );
        // The two Arabic halves are still drawn: what the substitution does to
        // them is the face's business, so the count is measured, not asserted to
        // a literal.
        let arabic_glyphs = glyphs.iter().filter(|g| g.font == 1).count();
        assert!(
            arabic_glyphs > 2,
            "{what}: only {arabic_glyphs} Arabic glyphs survived around it"
        );
    }
}
