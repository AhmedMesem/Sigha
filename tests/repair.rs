//! The repair path, checked on the disk.
//!
//! A repair exists to produce a file. So these tests look at the directory
//! after the run, not only at the value that came back: what was written, in
//! which directory, and whether what was written opens and reads. The three
//! questions are separate, and a run can answer them differently.

use std::path::{Path, PathBuf};

use fileconv::{convert, convert_detailed, Args, RefusalKind};

/// A 1x1 rgba png, 70 bytes, checksums intact.
const PNG_1X1: &str = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489\
0000000d4944415478da63fccfc0500f000485018084a98c210000000049454e44ae426082";

/// A pdf with three objects and no cross-reference table at all: the startxref
/// points at a byte that is not an xref. The page is blank, so the repair can
/// succeed while the conversion to text still has nothing to read.
const PDF_NO_XREF: &str = "%PDF-1.4
1 0 obj
<< /Type /Catalog /Pages 2 0 R >>
endobj
2 0 obj
<< /Type /Pages /Kids [3 0 R] /Count 1 >>
endobj
3 0 obj
<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>
endobj
trailer
<< /Root 1 0 R /Size 4 >>
startxref
999999
%%EOF
";

fn unhex(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let clean: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut i = 0;
    while i + 1 < clean.len() {
        let pair = std::str::from_utf8(&clean[i..i + 2]).unwrap_or("");
        match u8::from_str_radix(pair, 16) {
            Ok(b) => out.push(b),
            Err(_) => return out,
        }
        i += 2;
    }
    out
}

/// The same picture with the four checksum bytes of its header chunk zeroed, so
/// the chunk no longer checks out while the picture itself is intact.
fn broken_png() -> Vec<u8> {
    let mut png = unhex(PNG_1X1);
    for b in png.iter_mut().skip(29).take(4) {
        *b = 0;
    }
    png
}

/// Take the OCR engine off the path for as long as this guard lives.
///
/// The repair of a blank page ends in the OCR path, and what it says there
/// depends on whether this machine happens to have tesseract installed. A
/// verdict that changes with the machine is not a verdict, so the test asks for
/// the case it can always produce: no engine, and the file still named first.
struct NoOcr {
    old: Option<std::ffi::OsString>,
    dir: PathBuf,
}

impl NoOcr {
    fn new() -> NoOcr {
        let dir = scratch("no-ocr-path");
        let old = std::env::var_os("PATH");
        let joined = std::env::join_paths([dir.clone()]).expect("PATH");
        unsafe { std::env::set_var("PATH", joined) };
        NoOcr { old, dir }
    }
}

impl Drop for NoOcr {
    fn drop(&mut self) {
        unsafe {
            match self.old.take() {
                Some(old) => std::env::set_var("PATH", old),
                None => std::env::remove_var("PATH"),
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-repair-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(|n| n.to_string()))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn args(input: &Path, target: &Path) -> Args {
    Args {
        input: input.display().to_string(),
        target: target.display().to_string(),
        lang: "eng".to_string(),
        ..Default::default()
    }
}

#[test]
fn a_pdf_whose_cross_reference_is_gone_is_repaired_and_the_copy_stays() {
    let _no_ocr = NoOcr::new();
    let dir = scratch("pdf-xref");
    let input = dir.join("broken.pdf");
    std::fs::write(&input, PDF_NO_XREF).expect("the broken file");
    let target = dir.join("out.txt");
    let original = std::fs::metadata(&input).expect("the broken file").len();

    let refused = match convert_detailed(&args(&input, &target)) {
        Ok(o) => panic!("a blank page cannot become text: {}", o.sentence()),
        Err(r) => r,
    };
    let text = refused.text.clone();

    // The repair worked, so the copy it built is on the disk and is a pdf.
    let copy = dir.join("broken.repaired.pdf");
    let bytes = std::fs::read(&copy).expect("the repaired copy has to stay on the disk");
    assert!(bytes.starts_with(b"%PDF-1.4"), "the copy is not a pdf");
    assert!(
        bytes.len() as u64 > original,
        "the copy is {} bytes and the broken file was {original}, so nothing was added",
        bytes.len()
    );

    // The kind carries where the copy was saved, so a window can name the file
    // without reading the sentence it was given.
    match &refused.kind {
        RefusalKind::RepairFailed { copy: saved, .. } => assert_eq!(
            saved,
            &copy.display().to_string(),
            "the refusal has to carry the saved copy, not only a sentence about it"
        ),
        other => panic!("the kind has to be RepairFailed: {other:?}"),
    }

    // The reason the conversion stopped leads the message, and it is not the
    // cross-reference: that one was fixed.
    let first = text.lines().next().unwrap_or("");
    assert!(
        first.starts_with(&input.display().to_string()),
        "the first line has to name the file a person handed over: {first}"
    );
    assert!(
        first.contains("the OCR engine is not installed"),
        "the reason has to survive under the file's name: {first}"
    );
    assert!(
        !first.contains("cross-reference"),
        "the cross-reference was rebuilt, so it is not why this stopped: {first}"
    );
    assert!(
        !first.contains("repaired"),
        "the first line is the reason, not the repair: {first}"
    );

    // And the repair is reported after it, naming where the copy was saved.
    assert!(text.contains("rebuilt xref"), "{text}");
    assert!(text.contains(&copy.display().to_string()), "{text}");

    // The conversion wrote nothing to the target, and says so.
    assert!(!target.exists(), "a failed conversion must not leave a target");
    assert!(text.contains("Nothing was written"), "{text}");
}

#[test]
fn a_png_with_a_broken_checksum_is_repaired_and_the_picture_reads_back() {
    let dir = scratch("png-crc");
    let input = dir.join("broken.png");
    std::fs::write(&input, broken_png()).expect("the broken file");
    let target = dir.join("out.png");

    let ok = match convert_detailed(&args(&input, &target)) {
        Ok(o) => o,
        Err(r) => panic!("{}", r.text),
    };
    assert!(ok.repaired.is_some(), "a repair has to be reported, not done quietly");
    assert_eq!(std::fs::metadata(&target).expect("the target").len(), 70);

    // What was written opens and reads as the picture it claims to be.
    let back = dir.join("back.bmp");
    match convert_detailed(&args(&target, &back)) {
        Ok(o) => assert!(o.sentence().contains("1x1"), "{}", o.sentence()),
        Err(r) => panic!("the written picture does not read back: {}", r.text),
    }
    assert!(back.exists());

    // The conversion succeeded, so the copy it read was folded into the output
    // and removed: one input leaves one file, and it is the output.
    assert!(
        !dir.join("broken.repaired.png").exists(),
        "a successful conversion keeps no copy"
    );
    let note = ok.repaired.expect("a repair is still reported");
    assert!(note.copy.is_empty(), "a note with no copy left names no path: {note:?}");
}

#[test]
fn the_repaired_copy_goes_into_the_output_directory_and_never_the_input_one() {
    let base = scratch("two-dirs");
    let in_dir = base.join("in");
    let out_dir = base.join("out");
    std::fs::create_dir_all(&in_dir).expect("the input directory");
    std::fs::create_dir_all(&out_dir).expect("the output directory");
    // A page with no text: the repair works and the conversion after it stops,
    // so the copy is the one thing the run leaves and it has to be in the
    // output directory, not beside the file the person handed over.
    let input = in_dir.join("broken.pdf");
    std::fs::write(&input, PDF_NO_XREF).expect("the broken file");
    let target = out_dir.join("out.txt");

    match convert_detailed(&args(&input, &target)) {
        Ok(o) => panic!("a blank page cannot become text: {}", o.sentence()),
        Err(r) => assert!(r.text.contains("rebuilt xref"), "{}", r.text),
    }

    assert_eq!(
        files(&in_dir),
        vec!["broken.pdf".to_string()],
        "nothing may be written beside the file a person handed over"
    );
    assert_eq!(
        files(&out_dir),
        vec!["broken.repaired.pdf".to_string()],
        "the copy belongs in the output directory and the target stays unwritten"
    );
}

#[test]
fn a_repair_that_converts_names_no_copy_and_leaves_one_file() {
    let dir = scratch("one-file");
    let input = dir.join("broken.png");
    std::fs::write(&input, broken_png()).expect("the broken file");
    let target = dir.join("out.png");

    let line = convert(&args(&input, &target)).expect("the picture converts once it is repaired");
    assert!(!line.contains("repaired copy is"), "there is no copy left to name: {line}");
    assert!(line.contains("CRC recomputed"), "the repair is still reported: {line}");
    assert_eq!(
        files(&dir),
        vec!["broken.png".to_string(), "out.png".to_string()],
        "one input, one output, and nothing left between them"
    );
}

#[test]
fn repairing_the_same_file_three_times_leaves_one_copy() {
    let dir = scratch("twice");
    let input = dir.join("broken.png");
    std::fs::write(&input, broken_png()).expect("the broken file");

    let mut seen = Vec::new();
    for _ in 0..3 {
        let got = fileconv::repair::attempt("image", &input, &dir).expect("the picture can be repaired");
        seen.push(got.path);
    }
    assert_eq!(seen.get(1), seen.first(), "the same repair lands on the same copy");
    assert_eq!(seen.get(2), seen.first());
    assert_eq!(
        files(&dir),
        vec!["broken.png".to_string(), "broken.repaired.png".to_string()],
        "three repairs leave one copy, not three"
    );
}

#[test]
fn a_file_this_build_recognises_and_does_not_carry_is_not_repaired() {
    // A PSD is a file its own first bytes name, and this build has no reader
    // for it. The repair gate has to answer no: a file that is exactly what it
    // says it is, is not a damaged file, so repairing it would be work done to
    // the wrong question. The kind is named in the assertion and not only the
    // answer, so a wildcard that happens to answer false for another reason
    // cannot pass this test.
    let dir = scratch("recognised-not-carried");
    let input = dir.join("scan.psd");
    std::fs::write(&input, b"8BPS\x00\x01").expect("the file the bytes name");
    let target = dir.join("out.png");

    let refused = match convert_detailed(&args(&input, &target)) {
        Ok(o) => panic!("this build has no reader for a PSD: {}", o.sentence()),
        Err(r) => r,
    };

    match &refused.kind {
        RefusalKind::RecognisedNotCarried { format, name_ext } => {
            assert_eq!(format, "Photoshop document", "the kind names what the bytes say");
            assert_eq!(name_ext, "psd", "and the name the person gave it");
        }
        other => panic!(
            "a recognised file this build does not carry has to stay \
             RecognisedNotCarried, which is the answer that says no repair was \
             offered: {other:?}"
        ),
    }

    // Nothing was written, and no repair was attempted or reported.
    assert_eq!(
        files(&dir),
        vec!["scan.psd".to_string()],
        "a refused file leaves the directory as it was"
    );
    assert!(!target.exists(), "a refused conversion must not leave a target");
    // The sentence does not claim a repair either. The word to look for is the
    // one a repair sentence uses about its copy, not the bare word: the scratch
    // directory is called fileconv-repair-*, and it is printed in the path.
    assert!(!refused.text.contains("repaired"), "no repair is offered: {}", refused.text);
}
