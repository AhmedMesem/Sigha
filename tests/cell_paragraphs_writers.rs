//! A docx cell holds paragraphs and an epub cell holds a line break, so the two
//! writers that can keep the boundary apart must keep it: the reader hands them a
//! cell whose paragraphs are separated by a newline, and joining them back into
//! one run of words here would undo the reading on the way out.
//!
//! The document is built in the test rather than read from a fixture: the model is
//! the input these writers take, and the newline in a cell is the one fact under
//! test.

use sigha_base::model::{Block, Cell, Doc};
use std::path::PathBuf;

fn table_doc() -> Doc {
    let header = vec![Cell::text("heading")];
    let rows = vec![vec![Cell::text("first line\nsecond line")]];
    Doc {
        title: Some("cells".to_string()),
        blocks: vec![Block::Table { header: Some(header), rows, rtl: false, name: None, hidden: false }],
        date1904: false,
    }
}

/// One part of a package, by name, as text: both writers hand back a zip.
fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = sigha_formats::zip::Archive::open(
        bytes,
        sigha_formats::zip::Limits {
            max_entries: 64,
            max_entry_bytes: 1 << 20,
            max_total_bytes: 1 << 24,
        },
    )
        .expect("the file the writer made is a package");
    let data = archive
        .read_by_name(name)
        .expect("the part is readable")
        .unwrap_or_default();
    String::from_utf8_lossy(&data).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fileconv-writers-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn a_docx_cell_holds_the_paragraphs_the_reader_found() {
    let out = scratch("docx").join("cells.docx");
    fileconv::docx_write::write(&table_doc(), &out.to_string_lossy()).expect("the document is written");
    let bytes = std::fs::read(&out).expect("the file is there");
    let xml = part(&bytes, "word/document.xml");
    // The two paragraphs are two runs of text with two paragraph starts around
    // them, not one paragraph holding both.
    assert!(
        xml.contains("first line") && xml.contains("second line"),
        "the cell's text did not travel at all"
    );
    let cell_paras = xml.matches("<w:p>").count() + xml.matches("<w:p ").count();
    assert!(
        cell_paras >= 3,
        "the cell's two paragraphs were written as one (paragraph count {cell_paras})"
    );
    assert!(
        !xml.contains("first line\nsecond line"),
        "the newline was written into the cell as raw text instead of a paragraph"
    );
}

#[test]
fn an_epub_cell_holds_a_line_break() {
    let out = scratch("epub").join("cells.epub");
    fileconv::epub_write::write(&table_doc(), &out.to_string_lossy()).expect("the book is written");
    let bytes = std::fs::read(&out).expect("the file is there");
    let text = part(&bytes, "OEBPS/chapter1.xhtml");
    assert!(
        text.contains("first line<br/>second line"),
        "the cell's paragraph boundary was not kept as a line break"
    );
}
