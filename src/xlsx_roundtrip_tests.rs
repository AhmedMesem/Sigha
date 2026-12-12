//! The workbook path, end to end: one builder, a name that survives a write, a
//! cell that holds a space, an empty workbook that opens, and a sheet name the
//! text renderer says once.

use crate::model::*;

fn doc_with(blocks: Vec<Block>) -> Doc {
    let mut d = Doc::new();
    d.blocks = blocks;
    d
}

fn sheet(name: &str, rows: Vec<Vec<&str>>) -> Block {
    Block::Table {
        header: None,
        rows: rows
            .into_iter()
            .map(|r| r.into_iter().map(Cell::from).collect::<Vec<Cell>>())
            .collect(),
        rtl: false,
        name: Some(name.to_string()),
        hidden: false,
    }
}

fn round_trip(doc: &Doc) -> sigha_formats::Parsed {
    let bytes = crate::xlsx_write::write(doc).expect("a workbook is written");
    sigha_formats::xlsx::read_doc(&bytes, sigha_formats::opc::Limits::DOCUMENT)
        .expect("a workbook this program wrote opens again")
}

fn names(doc: &Doc) -> Vec<String> {
    doc.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Table { name, .. } => name.clone(),
            _ => { sigha_base::law!(catchall); None },
        })
        .collect()
}

fn cells(doc: &Doc) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for b in &doc.blocks {
        if let Block::Table { rows, .. } = b {
            for r in rows {
                out.push(r.iter().map(|c| c.text.clone()).collect());
            }
        }
    }
    out
}

#[test]
fn a_sheet_name_survives_a_write_and_a_read() {
    let doc = doc_with(vec![sheet("Alpha", vec![vec!["a"]]), sheet("Beta", vec![vec!["b"]])]);
    let parsed = round_trip(&doc);
    assert_eq!(names(&parsed.doc), vec!["Alpha".to_string(), "Beta".to_string()]);
}

#[test]
fn a_cell_holding_a_space_survives_a_round_trip() {
    let doc = doc_with(vec![sheet("S", vec![vec!["x", " "]])]);
    let parsed = round_trip(&doc);
    assert_eq!(cells(&parsed.doc), vec![vec!["x".to_string(), " ".to_string()]]);
}

#[test]
fn an_empty_workbook_opens_and_says_so() {
    let doc = doc_with(vec![sheet("Empty", vec![vec![""]])]);
    let parsed = round_trip(&doc);
    assert!(parsed.doc.blocks.is_empty(), "an empty sheet is no block");
    assert!(
        parsed.warnings.iter().any(|w| w.contains("no cell in any sheet")),
        "an empty workbook says it is empty: {:?}",
        parsed.warnings
    );
}

#[test]
fn a_sheet_name_is_said_once_in_the_text() {
    let doc = doc_with(vec![sheet("Alpha", vec![vec!["a"]]), sheet("Beta", vec![vec!["b"]])]);
    let parsed = round_trip(&doc);
    let txt = crate::render_text::to_txt(&parsed.doc);
    assert_eq!(txt.matches("Alpha").count(), 1, "one line for Alpha:\n{txt}");
    assert_eq!(txt.matches("Beta").count(), 1, "one line for Beta:\n{txt}");
}

#[test]
fn an_empty_document_still_writes_a_workbook() {
    let parsed = round_trip(&Doc::new());
    assert!(parsed.doc.blocks.is_empty(), "nothing in, nothing out");
    assert!(
        parsed.warnings.iter().any(|w| w.contains("no cell in any sheet")),
        "and the empty workbook says so: {:?}",
        parsed.warnings
    );
}
