//! A page can lose characters and still read as text: the font maps a code to
//! U+0000, which is the producer saying it has no character for that glyph, and
//! the text comes out a character shorter than the page.
//!
//! The reader counted those characters (`Stats::readable()` is built from the
//! count) but nothing outside the read saw them, so the run said the page was
//! read and never said how much of it was not. The count now comes out of the
//! read and into the run's own report, as a count: no cut-off here decides that
//! a page has lost too much, because that would be a verdict and not a fact.
//!
//! The fixtures are written here rather than kept in the tree: a one-page PDF
//! with Helvetica, an optional ToUnicode map, and a line of sixteen characters.

use std::path::{Path, PathBuf};

use fileconv::{convert_detailed, Args};

/// One page drawing `text`, with a ToUnicode map that sends the code `0x41` to
/// U+0000 when `no_character` is set.
fn one_page_pdf(text: &str, no_character: bool) -> Vec<u8> {
    let content = format!("BT /F1 12 Tf 1 0 0 1 72 700 Tm ({text}) Tj ET");
    let font = if no_character {
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/ToUnicode 6 0 R>>"
    } else {
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"
    };
    let cmap = "/CIDInit /ProcSet findresource begin\n\
                12 dict begin\n\
                begincmap\n\
                1 begincodespacerange\n\
                <00> <FF>\n\
                endcodespacerange\n\
                1 beginbfchar\n\
                <41> <0000>\n\
                endbfchar\n\
                endcmap\n\
                CMapName currentdict /CMap defineresource pop\n\
                end\n\
                end\n";
    let mut out = String::new();
    out.push_str("%PDF-1.4\n");
    out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
    out.push_str("2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n");
    out.push_str(&format!(
        "3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>\nendobj\n"
    ));
    out.push_str(&format!("4 0 obj\n{font}\nendobj\n"));
    out.push_str(&format!(
        "5 0 obj\n<</Length {}>>\nstream\n{}\nendstream\nendobj\n",
        content.len(),
        content
    ));
    out.push_str(&format!("6 0 obj\n<</Length {}>>\nstream\n{cmap}\nendstream\nendobj\n", cmap.len()));
    out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
    out.into_bytes()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-text-loss-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn args(input: &Path, target: &Path) -> Args {
    Args {
        input: input.display().to_string(),
        target: target.display().to_string(),
        lang: "eng".to_string(),
        ..Default::default()
    }
}

#[test]
fn a_conversion_says_how_many_characters_it_could_not_read() {
    let dir = scratch("report");
    let lost = dir.join("lost.pdf");
    std::fs::write(&lost, one_page_pdf("AB CDEFGHIJKLMNO", true)).expect("the fixture is written");
    let out = dir.join("lost.txt");
    let outcome = match convert_detailed(&args(&lost, &out)) {
        Ok(o) => o,
        Err(r) => panic!("a page that lost one character still converts: {}", r.text),
    };
    let said = outcome.sentence();
    assert!(
        said.contains("1 of 16 characters in the text layer could not be read"),
        "the run has to say how much of the text it could not read: {said}"
    );
    // The character really is gone from the text, so the count is not a claim
    // about the font alone.
    let written = std::fs::read_to_string(&out).expect("the text was written");
    assert!(!written.contains('A'), "the page drew an A and the text has none: {written:?}");
    assert!(written.contains("CDEFGHIJKLMNO"), "the rest of the line is there: {written:?}");

    // The same page with a font that has every character: nothing was lost, so
    // the run says nothing about characters it could not read.
    let clean = dir.join("clean.pdf");
    std::fs::write(&clean, one_page_pdf("AB CDEFGHIJKLMNO", false)).expect("the fixture is written");
    let clean_out = dir.join("clean.txt");
    let outcome = match convert_detailed(&args(&clean, &clean_out)) {
        Ok(o) => o,
        Err(r) => panic!("a clean page converts: {}", r.text),
    };
    let said = outcome.sentence();
    assert!(
        !said.contains("could not be read"),
        "a page that lost nothing must not be reported as having lost something: {said}"
    );
    let written = std::fs::read_to_string(&clean_out).expect("the text was written");
    assert!(written.contains("AB CDEFGHIJKLMNO"), "the whole line is there: {written:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
