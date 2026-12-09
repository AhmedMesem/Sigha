//! A page can say, in its own font, that a glyph has no character: the mapping
//! is U+0000. The text is then shorter than the page, and the reader has to say
//! so rather than report a clean read.
//!
//! The fixture is a real page from a browser's print pipeline. Its ToUnicode map
//! declares nine codes as `<0000>`, and those codes are the conjuncts Bengali
//! draws as one glyph, so the words they belong to come out with holes in them.

use sigha_formats::pdf_text::extract_with_stats;
use sigha_formats::warn::Warning;

#[test]
fn a_page_that_declares_no_character_for_a_glyph_says_the_text_is_short() {
    let path = format!(
        "{}/harness/fixtures/pdf/bengali-prose-cid-font-page1.pdf",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).expect("the fixture is in the tree");
    let (_text, stats) = extract_with_stats(&bytes).expect("the page reads");
    assert!(
        stats.declared_empty > 0,
        "the page maps glyphs to U+0000 and nothing counted them: {} of {} codes",
        stats.declared_empty,
        stats.codes
    );
    assert_eq!(
        stats.warnings(),
        vec![Warning::TextDeclaredEmpty { missing: 17, total: 282 }],
        "the report has to name the cause the document gave, not the font"
    );
    assert!(
        stats.readable() < 1.0,
        "text the reader could not read is reported as read: {}",
        stats.readable()
    );
}
