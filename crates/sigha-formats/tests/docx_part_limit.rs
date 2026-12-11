//! A part past a ceiling is a refusal, not a part the document never had.
//!
//! The styles, numbering and notes parts are looked up through their
//! relationship and read on the way to the body. Every failure of that read
//! used to be the same answer: the part is not there, carry on. For a part past
//! a ceiling that answer is a document read with its styling silently gone.

use sigha_formats::{docx_model, images::ImageLimits, opc::Limits, zip_write};

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

/// A document with one body paragraph and a styles part of the caller's making.
fn docx_with_styles(styles: &str) -> Vec<u8> {
    let doc = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>hello</w:t></w:r></w:p></w:body></w:document>"#;
    zip_write::zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ])
    .expect("the fixture zip is built by our own writer")
}

fn limits(max_part: u64) -> Limits {
    Limits { max_entries: 20_000, max_part, max_total: 192 << 20 }
}

#[test]
fn a_styles_part_past_the_ceiling_is_refused() {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{}</w:styles>"#,
        r#"<w:style w:type="paragraph" w:styleId="Body"><w:name w:val="Body"/></w:style>"#.repeat(40)
    );
    assert!(styles.len() > 2_000, "the fixture's styles part is {} bytes, too small to pass a ceiling", styles.len());
    let bytes = docx_with_styles(&styles);
    let got = docx_model::read(&bytes, limits(2_000), ImageLimits::DEFAULT);
    assert!(
        got.as_ref().err().is_some_and(|e| e.is_limit()),
        "a styles part past the ceiling was read as a document without styles: {:?}",
        got.map(|p| p.doc.blocks.len())
    );
}

#[test]
fn a_damaged_styles_part_is_still_skipped() {
    let bytes = docx_with_styles("<w:styles this is not xml");
    let got = docx_model::read(&bytes, limits(64 << 20), ImageLimits::DEFAULT);
    assert!(got.is_ok(), "a damaged styles part stopped the read: {got:?}");
}
