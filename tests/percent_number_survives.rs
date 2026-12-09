//! The Arabic model reads the percent sign as two ASCII digits, so a line that
//! says 12% comes back as 9612 and the number is wrong in a way nobody notices.
//!
//! The picture is the test, not the string. `percent-lines.png` is three lines
//! printed at 300 dpi by a browser's print pipeline and read through the same
//! path a page takes. A test that only looked for "12%" somewhere in the output
//! would pass on a page where the number was dropped entirely, so each number is
//! counted, the corrupt readings are named, and the page must come back with
//! nothing flagged as unreadable.
//!
//! Skipped, loudly, on a machine without the engine or either language: the
//! answer there would be about that machine rather than about this tree.

use fileconv::ocr::{self, OcrOpts};

const PAGE: &[u8] = include_bytes!("../harness/fixtures/ocr/percent-lines.png");

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-percent-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn count(hay: &str, needle: &str) -> usize {
    hay.matches(needle).count()
}

#[test]
fn a_percent_number_survives_the_arabic_model() {
    if ocr::tesseract_bin().is_none() {
        eprintln!("skipped: no tesseract on this machine");
        return;
    }
    let langs = ocr::system_langs();
    let has = |l: &str| langs.iter().any(|x| x == l);
    if !has("ara") || !has("eng") {
        eprintln!("skipped: needs both ara and eng traineddata, this machine has {langs:?}");
        return;
    }
    let dir = scratch("latin-model");
    let page = dir.join("percent-lines.png");
    std::fs::write(&page, PAGE).expect("the fixture");
    let o = OcrOpts {
        lang: "ara+eng".to_string(),
        psm: 6,
        scratch: Some(dir.to_string_lossy().to_string()),
        ..OcrOpts::default()
    };
    let r = ocr::ocr_image_file(&page.to_string_lossy(), &o).expect("the page reads");
    let text = r.text.clone();
    let _ = std::fs::remove_dir_all(&dir);

    // Two lines carry 12% and one carries 3.5%. Counted, so a page that lost a
    // number fails here even if another number read correctly.
    assert_eq!(
        count(&text, "12%"),
        2,
        "expected two 12% numbers, read:\n{text}"
    );
    assert_eq!(
        count(&text, "3.5%"),
        1,
        "expected one 3.5% number, read:\n{text}"
    );
    // The readings the Arabic model produces on its own. None of them may
    // appear: each is a wrong number that looks like a right one.
    for bad in ["9612", "963.5", "8612", "26812", "8612"] {
        assert_eq!(
            count(&text, bad),
            0,
            "the corrupted reading {bad} came back:\n{text}"
        );
    }
    // A number this page cannot settle is a number someone has to check, and
    // this page has none: clean print, three plain lines.
    let unsure: Vec<&ocr::FlaggedWord> =
        r.flagged.iter().filter(|f| f.flag.unreadable_number).collect();
    assert!(
        unsure.is_empty(),
        "{} word(s) came back unreadable on a clean page: {:?}",
        unsure.len(),
        unsure.iter().map(|f| f.text.clone()).collect::<Vec<_>>()
    );
}

/// The same page with the Latin model declared absent. Nothing may be rewritten:
/// the Arabic model turns a percent sign into two digits at ordinary confidence,
/// so on that path no number is safe and every one of them is flagged instead.
/// The language list is an argument, so this case is reachable on a machine that
/// has the Latin model installed.
#[test]
fn without_the_latin_model_every_number_is_flagged_and_none_rewritten() {
    if ocr::tesseract_bin().is_none() {
        eprintln!("skipped: no tesseract on this machine");
        return;
    }
    let langs = ocr::system_langs();
    if !langs.iter().any(|x| x == "ara") {
        eprintln!("skipped: needs ara traineddata, this machine has {langs:?}");
        return;
    }
    let dir = scratch("no-latin-model");
    let page = dir.join("percent-lines.png");
    std::fs::write(&page, PAGE).expect("the fixture");
    let o = OcrOpts {
        lang: "ara+eng".to_string(),
        psm: 6,
        scratch: Some(dir.to_string_lossy().to_string()),
        ..OcrOpts::default()
    };
    let told_none: Vec<String> = Vec::new();
    let r = ocr::ocr_image_file_with_langs(&page.to_string_lossy(), &o, &told_none)
        .expect("the page reads");
    let text = r.text.clone();
    let _ = std::fs::remove_dir_all(&dir);

    // Exactly as the Arabic model read it. No sign invented, no digits dropped.
    assert!(
        text.contains("963.5"),
        "the number should stand as read, got:\n{text}"
    );
    assert!(
        !text.contains("3.5%"),
        "nothing may be rewritten without the Latin model, got:\n{text}"
    );
    let flagged: Vec<&str> = r
        .flagged
        .iter()
        .filter(|f| f.flag.unreadable_number)
        .map(|f| f.text.as_str())
        .collect();
    // Every number on the page, not the one this test happens to know about.
    for want in ["963.5", "2026"] {
        assert!(
            flagged.contains(&want),
            "expected {want} flagged unreadable, flagged: {flagged:?}"
        );
    }
}
