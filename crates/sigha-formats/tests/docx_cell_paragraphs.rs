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

/// One cell whose paragraph sits inside a tracked insertion, and one paragraph
/// outside it.
const INS_IN_CELL: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:ins w:id="1" w:author="a"><w:p><w:r><w:t>tracked insert</w:t></w:r></w:p></w:ins><w:p><w:r><w:t>kept</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;

/// One cell whose only paragraph is inside a data-bound element, and one whose
/// only paragraph is inside a smart tag.
const CUSTOM_XML_IN_CELL: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:customXml><w:p><w:r><w:t>data bound</w:t></w:r></w:p></w:customXml></w:tc></w:tr></w:tbl>"#;
const SMART_TAG_IN_CELL: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:smartTag><w:p><w:r><w:t>tagged</w:t></w:r></w:p></w:smartTag></w:tc></w:tr></w:tbl>"#;

/// One cell whose paragraph was moved in from elsewhere, which is current text.
const MOVED_IN_CELL: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:moveTo w:id="2" w:author="a"><w:p><w:r><w:t>moved in</w:t></w:r></w:p></w:moveTo></w:tc></w:tr></w:tbl>"#;

/// One cell holding a tracked deletion next to a paragraph that stays.
const DELETED_IN_CELL: &str = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:del w:id="3" w:author="a"><w:p><w:r><w:delText>cut</w:delText></w:r></w:p></w:del><w:p><w:r><w:t>kept</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;

fn first_cell_text(body: &str) -> String {
    let parsed = read(&docx_with(body));
    parsed
        .doc
        .blocks
        .iter()
        .find_map(|b| match b {
            sigha_base::model::Block::Table { header, rows, .. } => {
                header.as_ref().and_then(|h| h.first()).or_else(|| rows.first().and_then(|r| r.first()))
            }
            _ => None,
        })
        .map(|c| c.text.clone())
        .unwrap_or_default()
}

#[test]
fn a_tracked_insertion_in_a_cell_is_read() {
    let text = first_cell_text(INS_IN_CELL);
    assert_eq!(
        text, "tracked insert\nkept",
        "the cell lost the paragraphs a reviewer inserted: {text:?}"
    );
}

#[test]
fn a_wrapper_around_a_cell_paragraph_is_read_through() {
    assert_eq!(first_cell_text(CUSTOM_XML_IN_CELL), "data bound", "a data-bound paragraph was dropped");
    assert_eq!(first_cell_text(SMART_TAG_IN_CELL), "tagged", "a smart-tagged paragraph was dropped");
}

#[test]
fn a_moved_block_in_a_cell_is_read() {
    let text = first_cell_text(MOVED_IN_CELL);
    assert_eq!(text, "moved in", "text moved into a cell is current text and was dropped: {text:?}");
}

#[test]
fn a_tracked_deletion_in_a_cell_does_not_come_back() {
    // The recursion that reads a cell through its wrappers must not read it
    // through this one: deleted text is text the document no longer has, and
    // resurrecting it would be a worse fault than the drop this fixes.
    let text = first_cell_text(DELETED_IN_CELL);
    assert_eq!(text, "kept", "a tracked deletion came back into the cell: {text:?}");
    assert!(!text.contains("cut"), "the deleted run was read: {text:?}");
}
