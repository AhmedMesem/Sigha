//! The note a document gets when the OCR route cannot serve the language it was
//! pointed at, printed as a person reads it:
//!
//!     cargo run --example thin_page_note -- /tmp/no-tessdata-here
//!
//! The document is `fixtures/pdf/text-page-and-scan.pdf`: three pages, text on
//! the first and the third, and a page between them that draws nothing, which is
//! what a scanned page looks like to the reader. The language asked for is
//! Arabic, and the tessdata folder is the one named on the command line.
//!
//! Why this exists: the sentence in the note is the whole bug. A tree that uses
//! the folder a caller names without checking it leaves the answer to the
//! engine, so one engine reports its own error and another reads the empty page
//! as empty and says the page read nothing. Neither tells the person that the
//! folder they gave does not hold the language. A tree that checks the folder
//! before the engine starts says so, and names the folder.

use fileconv::{Args, convert, ocr::OcrEngine};

fn main() {
    let tessdata = match std::env::args().nth(1) {
        Some(d) => d,
        None => {
            eprintln!("usage: thin_page_note <tessdata-folder>");
            std::process::exit(2);
        }
    };
    let dir = std::env::temp_dir().join(format!("sigha-thin-note-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("doc.pdf");
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/pdf/text-page-and-scan.pdf");
    std::fs::copy(&fixture, &input).expect("the fixture is copied");
    let output = dir.join("doc.txt");
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        lang: "ara".to_string(),
        tessdata: Some(tessdata),
        engine: OcrEngine::Tesseract,
        ..Args::default()
    };
    match convert(&args) {
        Ok(line) => println!("convert -> Ok\n{line}"),
        Err(e) => println!("convert -> Err\n{e}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
