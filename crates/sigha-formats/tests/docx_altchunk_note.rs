//! A `w:altChunk` is a part imported into the document: the words a person
//! reads are in that part, not in `document.xml`. This reader does not read the
//! part, and until now it said nothing about it, so a document with an imported
//! section read as prose with the section simply absent.
//!
//! These tests pin that the reader names the part that still holds the text, and
//! that an OLE object is not a second silent hole: its preview picture is a
//! picture this reader can show, and it shows it.
//!
//! The fixtures are built in the test with our own zip writer, as the other
//! wiring tests are: no file on disk, nothing to keep in step with the reader.

use sigha_base::model::Block;
use sigha_formats::{docx_model, images::ImageLimits, opc::Limits, zip_write};

/// One red pixel, so the picture in the fixture is a picture this reader accepts.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0,
    0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0,
    201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="html" ContentType="text/html"/><Default Extension="png" ContentType="image/png"/><Default Extension="bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

/// One imported HTML part and one picture an object draws itself with.
const DOCRELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk" Target="afchunk.html"/><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk" Target="afchunk2.html"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/><Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject" Target="embeddings/oleObject1.bin"/><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/subDocument" Target="sub/chapter2.docx"/></Relationships>"#;

fn docx_with(body: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:v="urn:schemas-microsoft-com:vml"><w:body>{body}</w:body></w:document>"#
    );
    zip_write::zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", DOCRELS.as_bytes()),
        ("word/afchunk.html", b"<html><body><p>imported words</p></body></html>"),
        ("word/afchunk2.html", b"<html><body><p>second import</p></body></html>"),
        ("word/media/image1.png", PNG),
        ("word/embeddings/oleObject1.bin", &[0u8; 64]),
    ])
    .expect("the fixture zip is built by our own writer")
}

const IMPORTED: &str = r#"<w:p><w:altChunk r:id="rId9"/></w:p>"#;
const IMPORTED_TWICE: &str = r#"<w:p><w:altChunk r:id="rId9"/></w:p><w:p><w:altChunk r:id="rId8"/></w:p>"#;

/// An OLE object drawn by the picture the file carries for it.
const OBJECT_WITH_PICTURE: &str = r#"<w:p><w:r><w:object><v:shape id="_x1" style="width:9525px;height:9525px"><v:imagedata r:id="rId5" o:title="an embedded chart"/></v:shape><o:OLEObject Type="Embed" ProgID="Excel.Sheet.12" ShapeID="_x1" r:id="rId6"/></w:object></w:r></w:p>"#;

/// An OLE object with no picture to draw itself with.
const OBJECT_WITHOUT_PICTURE: &str = r#"<w:p><w:r><w:object><v:shape id="_x2" style="width:9525px;height:9525px"/><o:OLEObject Type="Embed" ProgID="Equation.3" ShapeID="_x2"/></w:object></w:r></w:p>"#;

const SAID: &str = "an imported part was not read";

fn read(bytes: &[u8]) -> sigha_formats::Parsed {
    docx_model::read(bytes, Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts")
}

#[test]
fn an_imported_part_is_named_rather_than_dropped_in_silence() {
    let body = format!("<w:p><w:r><w:t>before</w:t></w:r></w:p>{IMPORTED}");
    let parsed = read(&docx_with(&body));
    let said = parsed.warnings.join("\n");
    assert!(
        said.contains(SAID),
        "a document with an imported part read without a word about it: {:?}",
        parsed.warnings
    );
    assert!(
        said.contains("word/afchunk.html"),
        "the sentence does not name the part that still holds the text: {:?}",
        parsed.warnings
    );
}

#[test]
fn two_imported_parts_are_named_one_by_one() {
    let parsed = read(&docx_with(IMPORTED_TWICE));
    let about: Vec<&String> = parsed.warnings.iter().filter(|w| w.contains(SAID)).collect();
    assert_eq!(about.len(), 2, "two parts dropped, two sentences expected: {:?}", parsed.warnings);
    let said = parsed.warnings.join("\n");
    assert!(
        said.contains("word/afchunk.html") && said.contains("word/afchunk2.html"),
        "both parts are not named: {:?}",
        parsed.warnings
    );
}

#[test]
fn an_object_drawn_by_a_picture_is_read_as_that_picture() {
    let parsed = read(&docx_with(OBJECT_WITH_PICTURE));
    let pictures = parsed.doc.blocks.iter().filter(|b| matches!(b, Block::Image { .. })).count();
    assert_eq!(
        pictures, 1,
        "the picture the object is drawn by did not come through: {:?}",
        parsed.doc.blocks
    );
    assert!(
        !parsed.warnings.join("\n").contains("no picture in it"),
        "an object with a picture was reported as a drawing with none: {:?}",
        parsed.warnings
    );
}

#[test]
fn an_object_with_no_picture_is_named() {
    let parsed = read(&docx_with(OBJECT_WITHOUT_PICTURE));
    assert!(
        parsed.warnings.join("\n").contains("no picture in it"),
        "an object with nothing to draw it was dropped without a word: {:?}",
        parsed.warnings
    );
}

#[test]
fn a_subdocument_is_named_as_an_imported_part() {
    // A subdocument holds text that belongs in this document and lives in another file. The
    // sentence is the imported-part one, because the person's next move is the same: look at
    // the file it names. The cause rides in the name so a record can tell them apart.
    let body = r#"<w:p><w:r><w:t>before</w:t></w:r></w:p><w:subDoc r:id="rId7"/><w:p><w:r><w:t>after</w:t></w:r></w:p>"#;
    let parsed = docx_model::read(&docx_with(body), Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts");
    let said = parsed.warnings.join("\n");
    assert!(
        said.contains("word/sub/chapter2.docx"),
        "a subdocument was dropped without naming the file that holds its text: {:?}",
        parsed.warnings
    );
}

#[test]
fn an_imported_part_inside_a_cell_is_named_too() {
    // A cell is a place a package hides a part that no walk visits on purpose: the cell path
    // reads paragraphs and has no relationship table to name a part with. The document-wide
    // pass finds it wherever it sits, and counts it once.
    let body = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>kept</w:t></w:r></w:p><w:altChunk r:id="rId9"/></w:tc></w:tr></w:tbl>"#;
    let parsed = docx_model::read(&docx_with(body), Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts");
    let said = parsed.warnings.join("\n");
    assert!(
        said.contains("word/afchunk.html"),
        "an imported part inside a cell was dropped without naming it: {:?}",
        parsed.warnings
    );
    assert_eq!(
        parsed.warnings.iter().filter(|w| w.contains("word/afchunk.html")).count(),
        1,
        "the same part was named more than once: {:?}",
        parsed.warnings
    );
}

#[test]
fn an_imported_part_at_body_level_is_named_once() {
    // The pass owns every part, and the per-path arms record nothing, so a part the walk used to
    // claim is not counted twice.
    let body = r#"<w:p><w:r><w:t>before</w:t></w:r></w:p><w:altChunk r:id="rId9"/><w:p><w:r><w:t>after</w:t></w:r></w:p>"#;
    let parsed = docx_model::read(&docx_with(body), Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts");
    assert_eq!(
        parsed.warnings.iter().filter(|w| w.contains("word/afchunk.html")).count(),
        1,
        "the body-level part was named twice once the pass took it over: {:?}",
        parsed.warnings
    );
}
