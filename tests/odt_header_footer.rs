//! The odt reader read the body and left the page header and footer, which an
//! odt keeps in `styles.xml` under the master page, without a word. Same
//! sentence as the docx one, because it is the same loss.

use fileconv::{Args, convert};

const BOTH: &[u8] = include_bytes!("../fixtures/odt/header-and-footer.odt");
const NEITHER: &[u8] = include_bytes!("../fixtures/odt/no-header-footer.odt");
const EMPTY_HEADER: &[u8] = include_bytes!("../fixtures/odt/header-with-no-text.odt");
const TWO_LINES: &[u8] = include_bytes!("../fixtures/odt/header-two-lines.odt");
const DOCX_BOTH: &[u8] = include_bytes!("../fixtures/docx/header-and-footer.docx");

const NOTE: &str = "not part of the body text";

fn run(fixture: &[u8], ext: &str, to: &str, name: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("fileconv-odt-header-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join(format!("document.{ext}"));
    std::fs::write(&input, fixture).expect("the fixture");
    let output = dir.join(to);
    let args = Args {
        input: input.to_string_lossy().into_owned(),
        target: output.to_string_lossy().into_owned(),
        ..Args::default()
    };
    let line = convert(&args).expect("the conversion runs");
    let written = std::fs::read_to_string(&output).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    (line, written)
}

fn clause(line: &str) -> String {
    let start = line.find(" line").map(|i| line[..i].rfind("; ").map_or(0, |j| j + 2)).unwrap_or(0);
    line[start..].trim_end_matches(']').to_string()
}

#[test]
fn an_odt_header_and_footer_are_named_once() {
    let (line, md) = run(BOTH, "odt", "document.md", "both");
    assert_eq!(
        line.matches("1 line of header and 1 line of footer are not part of the body text, so they are left out").count(),
        1,
        "{line}"
    );
    assert!(md.contains("Body paragraph."), "{md}");
    assert!(!md.contains("HEADER TEXT") && !md.contains("FOOTER TEXT"), "{md}");
}

#[test]
fn the_sentence_is_the_docx_sentence() {
    let (odt, _) = run(BOTH, "odt", "document.md", "same-odt");
    let (docx, _) = run(DOCX_BOTH, "docx", "document.md", "same-docx");
    assert_eq!(clause(&odt), clause(&docx), "{odt} | {docx}");
}

#[test]
fn the_count_is_the_lines_held() {
    let (line, _) = run(TWO_LINES, "odt", "document.md", "two");
    assert!(line.contains("2 lines of header and 1 line of footer are not part of the body text"), "{line}");
}

#[test]
fn an_odt_with_neither_says_nothing() {
    let (line, _) = run(NEITHER, "odt", "document.md", "neither");
    assert!(!line.contains(NOTE), "{line}");
}

#[test]
fn an_empty_header_says_nothing_about_a_header() {
    let (line, _) = run(EMPTY_HEADER, "odt", "document.md", "empty");
    assert!(!line.contains("of header"), "{line}");
}
