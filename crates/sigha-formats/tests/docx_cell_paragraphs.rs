//! A docx table cell holds paragraphs, and a table written inside a cell is
//! content a flat table has no place for. The reader kept neither boundary: it
//! joined the paragraphs with a space and flattened the nested table's rows into
//! the same run of words, so a cell that read "first line second line" could as
//! well have been one sentence.
//!
//! These tests pin that the paragraph boundary survives in the model, and that
//! the nested table is counted and said once with where the first one is.

use sigha_formats::{docx_model, images::ImageLimits, opc::Limits, zip_write};

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn docx_with(body: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    zip_write::zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
    ])
    .expect("the fixture zip is built by our own writer")
}

/// One cell holding two paragraphs.
const TWO_PARAGRAPHS: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>first line</w:t></w:r></w:p><w:p><w:r><w:t>second line</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;

/// One cell holding a table of two rows.
const NESTED_TABLE: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>outer</w:t></w:r></w:p><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>inner one</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>inner two</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:tc></w:tr></w:tbl>"#;

fn read(bytes: &[u8]) -> sigha_formats::Parsed {
    docx_model::read(bytes, Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts")
}

#[test]
fn a_cell_keeps_its_paragraphs_apart() {
    let parsed = read(&docx_with(TWO_PARAGRAPHS));
    let text = parsed
        .doc
        .blocks
        .iter()
        .find_map(|b| match b {
            // The first row of a table is read as its header, so the cell is
            // there in a table with one row.
            sigha_base::model::Block::Table { header, rows, .. } => {
                header.as_ref().and_then(|h| h.first()).or_else(|| rows.first().and_then(|r| r.first()))
            }
            _ => None,
        })
        .map(|c| c.text.clone())
        .unwrap_or_default();
    assert_eq!(
        text, "first line\nsecond line",
        "the cell's paragraphs were joined into one run of words: {text:?}"
    );
}

#[test]
fn a_nested_table_is_counted_and_named_once() {
    let parsed = read(&docx_with(NESTED_TABLE));
    let said = parsed.warnings.join("\n");
    assert!(
        said.contains("a table inside a cell was flattened"),
        "a table inside a cell was flattened without a word: {:?}",
        parsed.warnings
    );
    assert!(
        said.contains("2 rows") && said.contains("row 1, column 1 of table 1"),
        "the sentence does not count the rows and say where the first cell is: {:?}",
        parsed.warnings
    );
    assert_eq!(
        parsed.warnings.iter().filter(|w| w.contains("a table inside a cell")).count(),
        1,
        "the same loss was said more than once: {:?}",
        parsed.warnings
    );
}
