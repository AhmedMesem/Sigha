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
//! A machine without the engine or either language does not pass quietly: the
//! suite fails and names what is missing, because a green there measured nothing
//! and that is how this read as fine on one platform while another job was red.
//! `SIGHA_OCR_MAY_BE_ABSENT=1` is the one way to say the absence is expected, and
//! it prints the skip.

use fileconv::ocr::{self, OcrOpts};

const PAGE: &[u8] = include_bytes!("../fixtures/ocr/percent-lines.png");

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-percent-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn count(hay: &str, needle: &str) -> usize {
    hay.matches(needle).count()
}

/// The engine and both models are expected on every machine that runs this suite:
/// the linux job installs them with apt, the windows job installs them pinned, and
/// the box the gate runs on carries them. Returning quietly when they are missing
/// is a green that measured nothing, and that is how the OCR read as fine here while
/// another job was red. So an absence fails and names itself, unless the environment
/// says the absence is expected.
const MAY_BE_ABSENT: &str = "SIGHA_OCR_MAY_BE_ABSENT";

fn engine_is_missing(test: &str) -> bool {
    let mut missing: Vec<String> = Vec::new();
    if ocr::tesseract_bin().is_none() {
        missing.push("the tesseract engine".to_string());
    }
    let langs = ocr::system_langs();
    for want in ["ara", "eng"] {
        if !langs.iter().any(|l| l == want) {
            missing.push(format!("{want} traineddata"));
        }
    }
    if missing.is_empty() {
        return false;
    }
    let what = missing.join(", ");
    if std::env::var(MAY_BE_ABSENT).is_ok() {
        eprintln!(
            "skipped on purpose, {MAY_BE_ABSENT} is set: no {what} (this machine has {langs:?})"
        );
        return true;
    }
    panic!(
        "{test}: this machine has no {what}. The engine is expected here - the linux and \
windows jobs both install it and the gate box carries it - so a quiet return would be a \
green that measured nothing. Set {MAY_BE_ABSENT}=1 only if the absence is genuinely \
expected on this machine."
    );
}

#[test]
fn a_percent_number_survives_the_arabic_model() {
    if engine_is_missing("a_percent_number_survives_the_arabic_model") {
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

/// How many times the engine is asked to read the same bytes before its reading
/// is trusted. The flake this guards against is the engine segmenting one line
/// two ways on identical input, so one reading is not evidence.
const STABILITY_RUNS: usize = 3;

fn engine_version() -> String {
    std::process::Command::new(ocr::tesseract_bin().unwrap_or_else(|| "tesseract".to_string()))
        .arg("--version")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("unknown")
                .trim()
                .to_string()
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// The same bytes, read several times, must come back the same. A disagreement
/// here is the engine's segmentation being unstable on this input, and it is
/// named as that rather than left to show up as a wrong number in one of the
/// tests above: a red that looks like our defect and is not costs a landing.
///
/// This one fails loudly when the engine or either language is missing, and
/// never skips green: a stability check that passes on a machine without the
/// engine has measured nothing at all.
#[test]
fn the_engine_reads_the_page_the_same_way_every_time() {
    assert!(
        ocr::tesseract_bin().is_some(),
        "no tesseract on this machine, so the engine's stability was not measured"
    );
    let langs = ocr::system_langs();
    for want in ["ara", "eng"] {
        assert!(
            langs.iter().any(|l| l == want),
            "needs {want} traineddata to measure the engine's stability, this machine has {langs:?}"
        );
    }
    let dir = scratch("stability");
    let page = dir.join("percent-lines.png");
    std::fs::write(&page, PAGE).expect("the fixture");
    let o = OcrOpts {
        lang: "ara+eng".to_string(),
        psm: 6,
        scratch: Some(dir.to_string_lossy().to_string()),
        ..OcrOpts::default()
    };
    let mut readings: Vec<String> = Vec::new();
    for _ in 0..STABILITY_RUNS {
        let r = ocr::ocr_image_file(&page.to_string_lossy(), &o).expect("the page reads");
        readings.push(r.text.clone());
    }
    let _ = std::fs::remove_dir_all(&dir);
    let first = readings.first().cloned().unwrap_or_default();
    let differing: Vec<usize> = readings
        .iter()
        .enumerate()
        .filter(|(_, t)| **t != first)
        .map(|(i, _)| i)
        .collect();
    assert!(
        differing.is_empty(),
        "the engine read the same page {STABILITY_RUNS} times and did not agree, so the reading is \
         the engine's and not this tree's: run 0 was {first:?}, runs {differing:?} differ, all \
         readings {readings:?}, engine {}",
        engine_version()
    );
}
