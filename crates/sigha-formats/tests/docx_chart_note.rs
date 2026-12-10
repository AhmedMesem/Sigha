//! A chart is content a person sees, and this reader cannot hold one: a chart
//! lives in a drawing that has no picture in it, and the drawing is dropped.
//! Dropping it without a word is the reader being quiet about what it does not
//! read, and the document then reads as clean prose with a chart missing from it.
//!
//! These tests pin that the reader says it, once for the document rather than
//! once per drawing, and that a picture is neither dropped nor reported.
//!
//! The fixtures are built in the test with our own zip writer, as the other wiring
//! tests are: no file on disk, nothing to keep in step with the reader.

use sigha_base::model::Block;
use sigha_formats::{docx_model, images::ImageLimits, opc::Limits, zip_write};

/// One red pixel, so the picture in the fixture is a picture this reader accepts.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0,
    0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0,
    201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const DOCRELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;

const CHART: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:layout/></c:plotArea></c:chart></c:chartSpace>"#;

fn docx_with(body: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{body}</w:body></w:document>"#
    );
    zip_write::zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", DOCRELS.as_bytes()),
        ("word/charts/chart1.xml", CHART.as_bytes()),
        ("word/media/image1.png", PNG),
    ])
    .expect("the fixture zip is built by our own writer")
}

const CHART_DRAWING: &str = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="5486400" cy="3200400"/><wp:docPr id="1" name="Chart 1" descr="a bar chart"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId1"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;

const PICTURE_DRAWING: &str = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="9525" cy="9525"/><wp:docPr id="2" name="Picture 1" descr="a red square"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:embed="rId2"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;

/// The sentence the reader already carries for this: it has no picture in it.
const SAID: &str = "no picture in it";

fn read(bytes: &[u8]) -> sigha_formats::Parsed {
    docx_model::read(bytes, Limits::DOCUMENT, ImageLimits::DEFAULT)
        .expect("the fixture is a document this reader accepts")
}

#[test]
fn a_chart_is_named_rather_than_dropped_in_silence() {
    let body = format!(
        "<w:p><w:r><w:t>before</w:t></w:r></w:p>{CHART_DRAWING}<w:p><w:r><w:t>after</w:t></w:r></w:p>"
    );
    let parsed = read(&docx_with(&body));
    let said = parsed.warnings.join("\n");
    assert!(
        said.contains(SAID),
        "a document with a chart in it read without a word about the drawing that was dropped: {:?}",
        parsed.warnings
    );
}

#[test]
fn two_charts_are_one_sentence_rather_than_two() {
    let body = format!("{CHART_DRAWING}{CHART_DRAWING}");
    let parsed = read(&docx_with(&body));
    let about = parsed.warnings.iter().filter(|w| w.contains(SAID)).count();
    assert_eq!(
        about, 1,
        "two drawings dropped, one sentence expected: {:?}",
        parsed.warnings
    );
}

#[test]
fn a_picture_is_read_and_is_not_reported_as_dropped() {
    let parsed = read(&docx_with(PICTURE_DRAWING));
    let pictures = parsed.doc.blocks.iter().filter(|b| matches!(b, Block::Image { .. })).count();
    assert_eq!(pictures, 1, "the picture did not come through: {:?}", parsed.doc.blocks);
    assert!(
        !parsed.warnings.join("\n").contains(SAID),
        "a picture was reported as a dropped drawing: {:?}",
        parsed.warnings
    );
}
