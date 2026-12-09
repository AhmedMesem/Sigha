//! The wiring these tests pin is ours, not upstream's: a symbol-font run reads as the
//! character its font draws, a hyperlink keeps the anchor in its field code, and a target
//! that is not safe to follow never reaches the model.
//!
//! Each fixture is built in the test: no file on disk, no fixture directory, nothing to keep
//! in step with the reader.

use sigha_base::model::{Block, Inline};
use sigha_formats::{docx_model, images::ImageLimits, opc::Limits, rtf, zip_write};

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn docx_with(body: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    zip_write::zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
    ])
    .expect("the fixture zip is built by our own writer")
}

fn first_paragraph(bytes: &[u8]) -> Vec<Inline> {
    let parsed = docx_model::read(bytes, Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts");
    for block in &parsed.doc.blocks {
        if let Block::Para(inlines) = block {
            return inlines.clone();
        }
    }
    panic!("the fixture has a body paragraph");
}

fn joined(inlines: &[Inline]) -> String {
    inlines.iter().map(|i| i.text.as_str()).collect()
}

#[test]
fn a_wingdings_run_reads_as_the_character_the_font_draws() {
    let body = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/></w:rPr><w:t>J</w:t></w:r></w:p>"#;
    let inlines = first_paragraph(&docx_with(body));
    assert_eq!(joined(&inlines), "\u{263A}", "the symbol font's code was not mapped");
}

#[test]
fn a_run_in_an_ordinary_font_is_left_alone() {
    let body = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/></w:rPr><w:t>J</w:t></w:r></w:p>"#;
    let inlines = first_paragraph(&docx_with(body));
    assert_eq!(joined(&inlines), "J", "a font with no symbol table must not be mapped");
}

#[test]
fn a_hyperlink_field_keeps_the_anchor_its_instruction_carries() {
    let body = r#"<w:p><w:fldSimple w:instr=" HYPERLINK &quot;https://e.com&quot; \l &quot;sec2&quot; "><w:r><w:t>jump</w:t></w:r></w:fldSimple></w:p>"#;
    let inlines = first_paragraph(&docx_with(body));
    assert_eq!(joined(&inlines), "jump");
    assert_eq!(inlines[0].link.as_deref(), Some("https://e.com#sec2"), "the anchor was lost");
}

#[test]
fn a_bookmark_hyperlink_keeps_its_anchor() {
    let body = r#"<w:p><w:hyperlink w:anchor="sec2"><w:r><w:t>jump</w:t></w:r></w:hyperlink></w:p>"#;
    let inlines = first_paragraph(&docx_with(body));
    assert_eq!(inlines[0].link.as_deref(), Some("#sec2"));
}

#[test]
fn a_target_that_is_not_safe_to_follow_is_dropped_on_read() {
    let body = r#"<w:p><w:fldSimple w:instr=" HYPERLINK &quot;javascript:alert(1)&quot; "><w:r><w:t>click</w:t></w:r></w:fldSimple></w:p>"#;
    let inlines = first_paragraph(&docx_with(body));
    assert_eq!(joined(&inlines), "click", "the text must survive the dropped target");
    assert_eq!(inlines[0].link, None, "a javascript: target reached the model");
}

#[test]
fn the_rtf_reader_keeps_an_anchor_and_drops_an_unsafe_target() {
    // In the rtf source the switch is written \\l: a bare \l is the paragraph control word
    // and never reaches the field instruction, which is exactly how Word writes it.
    let anchored = br#"{\rtf1{\field{\*\fldinst HYPERLINK "https://e.com" \\l "sec2"}{\fldrslt jump}}}"#;
    let parsed = rtf::read(anchored, Default::default()).expect("the fixture is rtf this reader accepts");
    let mut links: Vec<String> = Vec::new();
    for block in &parsed.doc.blocks {
        if let Block::Para(inlines) = block {
            links.extend(inlines.iter().filter_map(|i| i.link.clone()));
        }
    }
    assert_eq!(links, vec!["https://e.com#sec2".to_string()], "the rtf anchor was lost");

    let unsafe_target = br#"{\rtf1{\field{\*\fldinst HYPERLINK "javascript:alert(1)"}{\fldrslt click}}}"#;
    let parsed = rtf::read(unsafe_target, Default::default()).expect("the fixture is rtf this reader accepts");
    for block in &parsed.doc.blocks {
        if let Block::Para(inlines) = block {
            assert!(inlines.iter().all(|i| i.link.is_none()), "an unsafe target reached the model");
        }
    }
}
