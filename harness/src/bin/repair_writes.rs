//! Development harness: the repair path writes a copy, writes it where it says,
//! leaves the folder it read from alone, and the copy survives a conversion that
//! fails after the repair.
//!
//! Not part of the app. Both damaged files are built here rather than carried as
//! fixtures: a PNG with one CRC byte damaged and the pixel data whole, and a PDF
//! whose cross-reference points past the end of the file. Both are damaged the
//! way a file that lost a few bytes reads, and both repaired copies are opened
//! afterwards by this build's own readers, so "the copy is a file" is measured
//! by a reader that is not the writer.
//!
//! The conversion asked for is one that cannot succeed after the repair: neither
//! file carries a text layer, so the run stops at the text step and the repaired
//! copy has to still be there. That is the case a person meets, and it is the
//! one where the copy is the only thing the run produced.
//!
//!   cargo run -p harness --bin repair_writes
//!
//! Exit code is the number of failed checks, capped at 1, so a gate can read it.

use std::path::{Path, PathBuf};

use fileconv::{cli, pdf_read, png_read};

/// A 2x2 PNG built by a measuring script outside the tree: IHDR, one IDAT and
/// IEND, every length and CRC computed rather than copied. The harness damages
/// one CRC byte of it, which is what a chunk written over by a bad sector reads
/// like, and leaves the pixel data whole so a repair that drops the chunk
/// instead of fixing it is visible.
const PNG_WHOLE: [u8; 73] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82,
    0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0, 0, 0, 253, 212, 154,
    115, 0, 0, 0, 16, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0,
    68, 12, 16, 10, 0, 31, 238, 3, 253, 139, 95, 20, 212, 0, 0, 0,
    0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// A PDF with a catalog, a page tree and one page, and a cross-reference that
/// points 999999 bytes into a file that is a few hundred bytes long. Nothing
/// here needs a real page: the repair rebuilds the table by scanning for object
/// headers, and the page has no text layer, which is what makes the conversion
/// after the repair fail.
const BROKEN_PDF: &str = "%PDF-1.4\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>\nendobj\n\
trailer\n<< /Root 1 0 R /Size 4 >>\n\
startxref\n999999\n%%EOF\n";

struct Checks {
    failed: usize,
}

impl Checks {
    fn check(&mut self, name: &str, ok: bool, detail: impl FnOnce() -> String) {
        if ok {
            println!("ok   {name}");
        } else {
            println!("FAIL {name}: {}", detail());
            self.failed += 1;
        }
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Everything the folder holds, by name and by bytes, so "untouched" is a
/// comparison of contents rather than a count of files.
fn state(dir: &Path) -> Vec<(String, Vec<u8>)> {
    names(dir)
        .into_iter()
        .map(|n| {
            let bytes = std::fs::read(dir.join(&n)).unwrap_or_default();
            (n, bytes)
        })
        .collect()
}

fn convert(from: &Path, to: &Path) -> i32 {
    cli::convert_paths(&[
        from.to_string_lossy().into_owned(),
        to.to_string_lossy().into_owned(),
    ])
}

fn main() {
    let root: PathBuf = std::env::temp_dir().join(format!("sigha-repair-writes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let input = root.join("in");
    let target = root.join("out");
    std::fs::create_dir_all(&input).expect("an input folder");
    std::fs::create_dir_all(&target).expect("a target folder");
    let mut checks = Checks { failed: 0 };

    // The PNG: one byte of the IHDR CRC damaged, the pixel data whole.
    let png_src = input.join("book.png");
    let mut png = PNG_WHOLE;
    png[29] ^= 0xFF;
    std::fs::write(&png_src, png).expect("a damaged PNG");
    let png_input_before = state(&input);
    let png_code = convert(&png_src, &target.join("book.txt"));
    checks.check(
        "a damaged PNG is not converted on the first pass",
        png_code != 0,
        || format!("the run exited {png_code}"),
    );
    let png_copy = target.join("book.repaired.png");
    checks.check(
        "the repaired PNG is in the target folder as book.repaired.png",
        png_copy.is_file(),
        || format!("{} is not there; the target folder holds {:?}", png_copy.display(), names(&target)),
    );
    checks.check(
        "the repaired PNG is still there after a conversion that failed",
        png_copy.is_file(),
        || "the copy was removed when the conversion after it failed".to_string(),
    );
    checks.check(
        "the folder the PNG came from holds exactly what it held, byte for byte",
        state(&input) == png_input_before,
        || format!("it now holds {:?}", names(&input)),
    );
    let decoded = std::fs::read(&png_copy)
        .map_err(|e| e.to_string())
        .and_then(|b| png_read::decode(&b));
    checks.check(
        "this build's own reader decodes the repaired PNG",
        decoded.is_ok(),
        || format!("the reader refused it: {:?}", decoded.err()),
    );

    // The PDF: a cross-reference pointing past the end of the file.
    let pdf_src = input.join("paper.pdf");
    std::fs::write(&pdf_src, BROKEN_PDF).expect("a damaged PDF");
    let pdf_input_before = state(&input);
    let pdf_code = convert(&pdf_src, &target.join("paper.txt"));
    checks.check(
        "a damaged PDF is not converted on the first pass",
        pdf_code != 0,
        || format!("the run exited {pdf_code}"),
    );
    let pdf_copy = target.join("paper.repaired.pdf");
    checks.check(
        "the repaired PDF is in the target folder as paper.repaired.pdf",
        pdf_copy.is_file(),
        || format!("{} is not there; the target folder holds {:?}", pdf_copy.display(), names(&target)),
    );
    checks.check(
        "the folder the PDF came from holds exactly what it held, byte for byte",
        state(&input) == pdf_input_before,
        || format!("it now holds {:?}", names(&input)),
    );
    let pages = pdf_read::page_count(&pdf_copy.to_string_lossy()).ok();
    checks.check(
        "this build's own reader opens the repaired PDF and finds its one page",
        pages == Some(1),
        || format!("the reader answered {pages:?} pages"),
    );

    // Nothing else: no temporary under the name a person is about to open, and
    // no second copy numbered beside it.
    let left = names(&target);
    checks.check(
        "the target folder holds the two repaired copies and nothing else",
        left == vec!["book.repaired.png".to_string(), "paper.repaired.pdf".to_string()],
        || format!("it holds {left:?}"),
    );

    let _ = std::fs::remove_dir_all(&root);
    println!("{} failed", checks.failed);
    std::process::exit(if checks.failed == 0 { 0 } else { 1 });
}
