//! A document whose pages all read used to be refused outright if any one page
//! carried less than eight characters: `layer_verdict` called that page Absent,
//! the run of absent pages went to OCR, and the OCR failure was turned into a
//! refusal of the whole file by a `?`. The sentence printed blamed the language
//! model, so a PDF that reads perfectly was refused with "language data
//! missing: ara" and an apt line, which says nothing about the cover page that
//! caused it.
//!
//! What it does now: every page that has text keeps it, a page that needs OCR is
//! named by number in the output, and only a document with no readable text
//! anywhere is refused - in words about the document rather than about a page.

use fileconv::{Args, convert, ocr::OcrEngine};

/// A PDF with one page per string. An empty string is a page with a content
/// stream that draws nothing: a scan, as far as the reader can tell.
fn pdf(pages: &[&str]) -> Vec<u8> {
    let font = 3 + 2 * pages.len();
    let mut out = String::from("%PDF-1.4\n");
    out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
    out.push_str(&format!(
        "2 0 obj\n<</Type/Pages/Kids[{}]/Count {}>>\nendobj\n",
        kids.join(" "),
        pages.len()
    ));
    for (i, body) in pages.iter().enumerate() {
        let page = 3 + 2 * i;
        let content = 4 + 2 * i;
        let stream = if body.is_empty() {
            String::new()
        } else {
            format!("BT /F1 12 Tf 1 0 0 1 72 700 Tm ({body}) Tj ET")
        };
        out.push_str(&format!(
            "{page} 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 {font} 0 R>>>>/Contents {content} 0 R>>\nendobj\n"
        ));
        out.push_str(&format!(
            "{content} 0 obj\n<</Length {}>>\nstream\n{}\nendstream\nendobj\n",
            stream.len(),
            stream
        ));
    }
    out.push_str(&format!(
        "{font} 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\n"
    ));
    out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
    out.into_bytes()
}

/// Convert `fixture` to text with an OCR route that cannot work: `tessdata`
/// points at a folder that does not exist, so a page sent to OCR fails for the
/// same reason it failed in the report - the language data is not there - on any
/// machine, whether or not tesseract is installed.
fn convert_with_ocr_missing(fixture: &[u8], name: &str) -> Result<(String, String), String> {
    let dir = std::env::temp_dir().join(format!("fileconv-thin-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("doc.pdf");
    std::fs::write(&input, fixture).expect("the fixture");
    let output = dir.join("doc.txt");
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        lang: "ara".to_string(),
        tessdata: Some(dir.join("no-tessdata-here").to_string_lossy().into_owned()),
        engine: OcrEngine::Tesseract,
        ..Args::default()
    };
    match convert(&args) {
        Ok(line) => {
            let text = std::fs::read_to_string(&output).unwrap_or_default();
            let _ = std::fs::remove_dir_all(&dir);
            Ok((line, text))
        }
        Err(e) => {
            let said = e.to_string();
            let _ = std::fs::remove_dir_all(&dir);
            Err(said)
        }
    }
}

#[test]
fn one_page_that_needs_ocr_does_not_refuse_the_document() {
    let fixture = pdf(&[
        "The first page carries a sentence of real text.",
        "",
        "The third page carries another sentence.",
    ]);
    let (line, text) = convert_with_ocr_missing(&fixture, "one-thin-page")
        .expect("a document that reads on two of three pages is not refused");
    assert!(
        text.contains("The first page carries a sentence of real text."),
        "the page that reads has to be in the output, and the output was: {text:?}"
    );
    assert!(
        text.contains("The third page carries another sentence."),
        "and so does the third page, and the output was: {text:?}"
    );
    assert!(
        line.contains("page 2") && line.contains("need OCR"),
        "the page that could not be read is named by number, and the note was: {line}"
    );
}

#[test]
fn a_page_with_three_words_keeps_them() {
    // Seven characters: under PAGE_MIN_CHARS, so this page used to be called a
    // scan and sent to OCR. The words are real text and they come through.
    let fixture = pdf(&["Preface"]);
    let (line, text) = convert_with_ocr_missing(&fixture, "short-page")
        .expect("a page with a few real words is not a scan");
    assert!(
        text.contains("Preface"),
        "the words on the page are the page's text, and the output was: {text:?}"
    );
    assert!(
        line.contains("may be a scan"),
        "the page is still reported as short, and the note was: {line}"
    );
}

#[test]
fn a_document_with_no_text_layer_says_every_page_needs_ocr() {
    let fixture = pdf(&["", ""]);
    let said = convert_with_ocr_missing(&fixture, "scanned").expect_err(
        "a document with no readable text anywhere has nothing to convert, so it is refused",
    );
    assert!(
        said.contains("every page needs OCR"),
        "the refusal has to be about the document, not about one page, and it said: {said}"
    );
    assert!(
        !said.contains("page 1") && !said.contains("page 2"),
        "and it must not single out a page when every page is the same, and it said: {said}"
    );
}
