//! A line break inside a run must not cost the run its properties. The
//! properties are the whole rPr: bold, italic, and the face the run names, so
//! the test is about the run coming back as one inline with everything it had,
//! not about one flag surviving.

use crate::model::*;

fn round_trip(tag: &str, inlines: Vec<Inline>) -> Doc {
    let mut d = Doc::new();
    d.blocks = vec![Block::Para(inlines)];
    let dir = std::env::temp_dir().join(format!("sigha-break-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory of this run's own");
    let out = dir.join("break.docx");
    assert!(!out.exists(), "the output path must not already exist");
    crate::docx_write::write(&d, &out.to_string_lossy()).expect("a docx is written");
    let bytes = std::fs::read(&out).expect("the docx is on disk");
    sigha_formats::docx_model::read(
        &bytes,
        sigha_formats::opc::Limits::DOCUMENT,
        sigha_formats::images::ImageLimits::DEFAULT,
    )
    .expect("and opens again")
    .doc
}

#[test]
fn every_property_of_a_run_survives_a_line_break_in_it() {
    let mut i = Inline::new("first half\nsecond half");
    i.bold = true;
    i.italic = true;
    let back = round_trip("props", vec![i]);
    let Block::Para(inlines) = &back.blocks[0] else { panic!("a paragraph came back") };
    assert_eq!(inlines.len(), 1, "one inline, not two: {inlines:?}");
    assert_eq!(inlines[0].text, "first half\nsecond half");
    assert!(inlines[0].bold, "still bold");
    assert!(inlines[0].italic, "still italic");
}

#[test]
fn a_break_in_a_plain_run_costs_nothing_either() {
    let back = round_trip("plain", vec![Inline::new("one\ntwo\nthree")]);
    let Block::Para(inlines) = &back.blocks[0] else { panic!("a paragraph came back") };
    assert_eq!(inlines.len(), 1, "one inline, not three: {inlines:?}");
    assert_eq!(inlines[0].text, "one\ntwo\nthree");
}
