//! A markdown table cell holds one line, so a cell whose paragraphs the reader
//! kept apart has to be written some way. Joining them with a space makes two
//! paragraphs read as one run of words; the writer now puts a visible separator
//! between them and says, once for the document, how many cells it did that to
//! and where the first one is. One line for the whole document, because a real
//! sheet in the corpus has three hundred such cells.

use fileconv::{Args, convert};
use sigha_formats::zip_write;

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn cell(paragraphs: &str) -> String {
    format!("<w:tc><w:tcPr/>{paragraphs}</w:tc>")
}

fn docx(body: &str) -> Vec<u8> {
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

fn table(cells: &[String]) -> String {
    let row: String = cells.concat();
    format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{row}</w:tr></w:tbl>")
}

fn convert_to_md(fixture: &[u8], name: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("fileconv-cells-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("book.docx");
    std::fs::write(&input, fixture).expect("the fixture");
    let output = dir.join("book.md");
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        ..Args::default()
    };
    let line = convert(&args).expect("the fixture converts");
    (line, std::fs::read_to_string(&output).expect("the markdown was written"))
}

const TWO: &str = "<w:p><w:r><w:t>first line</w:t></w:r></w:p><w:p><w:r><w:t>second line</w:t></w:r></w:p>";

#[test]
fn a_cell_with_two_paragraphs_is_written_with_a_visible_separator() {
    let (_, md) = convert_to_md(&docx(&table(&[cell(TWO)])), "two");
    assert!(
        md.contains("first line · second line"),
        "the paragraphs were joined without a visible separator: {md}"
    );
}

#[test]
fn the_flattening_is_said_once_with_the_count_and_the_first_place() {
    let many: Vec<String> = (0..6).map(|_| cell(TWO)).collect();
    let fixture = docx(&table(&many));
    let (line, _) = convert_to_md(&fixture, "many");
    assert!(
        line.contains("cells holding more than one paragraph are joined into one line here"),
        "the line does not say the paragraphs were joined: {line}"
    );
    assert!(
        line.contains("6 cells in 1 table") && line.contains("the first at row 1, column 1 of table 1"),
        "the sentence does not carry the count and where the first cell is: {line}"
    );
    assert_eq!(
        line.matches("cells holding more than one paragraph").count(),
        1,
        "the same loss was said more than once: {line}"
    );
}

#[test]
fn a_cell_with_one_paragraph_says_nothing() {
    let one = cell("<w:p><w:r><w:t>just one line</w:t></w:r></w:p>");
    let (line, md) = convert_to_md(&docx(&table(&[one])), "one");
    assert!(md.contains("just one line"), "the cell's text did not travel: {md}");
    assert!(
        !line.contains("more than one paragraph"),
        "a cell with one paragraph was reported as flattened: {line}"
    );
}
