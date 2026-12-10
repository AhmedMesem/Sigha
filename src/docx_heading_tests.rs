//! A heading is bold because it is a heading. Its inlines are not, and a
//! round trip must not make them so: a heading written by us carries the
//! Heading style, whose rPr is bold, and folding that into the inline makes the
//! heading read back bolder than it was written.

use crate::model::*;

#[test]
fn a_heading_comes_back_with_plain_inlines() {
    let mut d = Doc::new();
    d.blocks =
        vec![Block::Heading(2, vec![Inline::new("Notes")]), Block::Para(vec![Inline::new("body")])];
    let dir = std::env::temp_dir().join(format!("sigha-heading-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory of this run's own");
    let out = dir.join("heading.docx");
    assert!(!out.exists(), "the output path must not already exist");
    crate::docx_write::write(&d, &out.to_string_lossy()).expect("a docx is written");
    let bytes = std::fs::read(&out).expect("the docx is on disk");
    let back = sigha_formats::docx_model::read(
        &bytes,
        sigha_formats::opc::Limits::DOCUMENT,
        sigha_formats::images::ImageLimits::DEFAULT,
    )
    .expect("and opens again")
    .doc;
    let Block::Heading(level, inlines) = &back.blocks[0]
    else {
        panic!("a heading came back: {:?}", back.blocks)
    };
    assert_eq!(*level, 2);
    assert_eq!(inlines.len(), 1, "one inline: {inlines:?}");
    assert_eq!(inlines[0].text, "Notes");
    assert!(!inlines[0].bold, "the level carries the bold, the inline does not: {inlines:?}");
}

#[test]
fn a_bold_run_inside_a_heading_keeps_its_bold() {
    let mut bold = Inline::new("bold part");
    bold.bold = true;
    let mut d = Doc::new();
    d.blocks = vec![Block::Heading(
        2,
        vec![Inline::new("plain part "), bold, Inline::new(" plain again")],
    )];
    let dir = std::env::temp_dir().join(format!("sigha-heading-bold-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory of this run's own");
    let out = dir.join("heading-bold.docx");
    assert!(!out.exists(), "the output path must not already exist");
    crate::docx_write::write(&d, &out.to_string_lossy()).expect("a docx is written");
    let bytes = std::fs::read(&out).expect("the docx is on disk");
    let back = sigha_formats::docx_model::read(
        &bytes,
        sigha_formats::opc::Limits::DOCUMENT,
        sigha_formats::images::ImageLimits::DEFAULT,
    )
    .expect("and opens again")
    .doc;
    let Block::Heading(level, inlines) = &back.blocks[0]
    else {
        panic!("a heading came back: {:?}", back.blocks)
    };
    assert_eq!(*level, 2);
    let bold_text: Vec<&str> = inlines.iter().filter(|i| i.bold).map(|i| i.text.as_str()).collect();
    assert_eq!(bold_text, vec!["bold part"], "the bold run is the only bold one: {inlines:?}");
    let plain_text: String = inlines.iter().filter(|i| !i.bold).map(|i| i.text.clone()).collect();
    assert_eq!(plain_text, "plain part  plain again", "and the rest is not bold: {inlines:?}");
}
