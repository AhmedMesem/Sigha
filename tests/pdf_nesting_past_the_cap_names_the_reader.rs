//! A PDF whose text sits inside a chain of nested Form XObjects deeper than the
//! reader follows used to be refused with "every page needs OCR - no page of it
//! carries text that can be read". That sentence blames the document: it says
//! the page has no text, when the text is there and the reader stopped short of
//! it. The refusal has to name the reader's own cap, because the remedy is
//! different - nothing is wrong with the file.
//!
//! The cap itself is measured, not chosen: see `MAX_FORM_DEPTH` in
//! `sigha-formats`.

use fileconv::{Args, convert, ocr::OcrEngine};

/// One page; the text sits on the innermost of `depth` nested forms, each one
/// drawing the next with `Do`.
fn nested_pdf(depth: usize) -> Vec<u8> {
    let first_form = 5usize;
    let content = first_form + depth;
    let font = 4usize;
    let mut out = String::from("%PDF-1.4\n");
    out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
    out.push_str("2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n");
    out.push_str(&format!(
        "3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Resources<</XObject<</F0 {first_form} 0 R>>>>/Contents {content} 0 R>>\nendobj\n"
    ));
    out.push_str(&format!(
        "{font} 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\n"
    ));
    for i in 0..depth {
        let number = first_form + i;
        let last = i + 1 == depth;
        let (body, res) = if last {
            (
                "BT /F1 12 Tf 20 100 Td (NESTED) Tj ET".to_string(),
                format!("/Font<</F1 {font} 0 R>>"),
            )
        } else {
            (
                format!("/F{} Do", i + 1),
                format!("/XObject<</F{} {} 0 R>>", i + 1, number + 1),
            )
        };
        out.push_str(&format!(
            "{number} 0 obj\n<</Type/XObject/Subtype/Form/BBox[0 0 200 200]/Resources<<{res}>>/Length {}>>\nstream\n{body}\nendstream\nendobj\n",
            body.len()
        ));
    }
    let body = "/F0 Do";
    out.push_str(&format!(
        "{content} 0 obj\n<</Length {}>>\nstream\n{body}\nendstream\nendobj\n",
        body.len()
    ));
    out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
    out.into_bytes()
}

fn convert_with_ocr_missing(fixture: &[u8], name: &str) -> Result<(String, String), String> {
    let dir = std::env::temp_dir().join(format!("fileconv-nest-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("doc.pdf");
    std::fs::write(&input, fixture).expect("the fixture");
    let output = dir.join("doc.txt");
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        lang: "ara".to_string(),
        engine: OcrEngine::Qari,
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
fn text_inside_the_cap_is_read() {
    // Twelve nested forms: inside the cap, so the text is there to read.
    let (_, text) = convert_with_ocr_missing(&nested_pdf(12), "inside")
        .expect("twelve nested forms are followed");
    assert!(text.contains("NESTED"), "the text is read through the nesting, and the output was {text:?}");
}

#[test]
fn past_the_cap_the_refusal_names_the_reader() {
    // Past the cap: the reader stops, and it has to say so. "Every page needs
    // OCR" tells the person the file is a scan, which it is not.
    let said = convert_with_ocr_missing(&nested_pdf(300), "past")
        .expect_err("nothing was read, so the run is refused");
    assert!(
        said.contains("nested") && said.contains("256"),
        "the refusal names the reader's own cap, and it said: {said}"
    );
    assert!(
        !said.contains("every page needs OCR"),
        "the refusal must not blame the document for having no text, and it said: {said}"
    );
}
