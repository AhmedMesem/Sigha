//! RTF tables: a row is written with the cells it has, and two tables written
//! one after the other stay two tables.

use crate::model::*;

fn round_trip(doc: &Doc, tag: &str) -> Doc {
    let bytes = crate::rtf_write::to_rtf(doc);
    sigha_formats::rtf::read(&bytes, sigha_formats::images::ImageLimits::DEFAULT)
        .unwrap_or_else(|e| panic!("{tag}: the rtf we wrote does not read: {e}"))
        .doc
}

fn table(rows: Vec<Vec<&str>>) -> Block {
    Block::Table {
        header: None,
        rows: rows
            .into_iter()
            .map(|r| r.into_iter().map(Cell::from).collect::<Vec<Cell>>())
            .collect(),
        rtl: false,
        name: None,
        hidden: false,
    }
}

fn widths(doc: &Doc) -> Vec<Vec<usize>> {
    doc.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Table { rows, .. } => Some(rows.iter().map(|r| r.len()).collect()),
            _ => { sigha_base::law!(catchall); None },
        })
        .collect()
}

#[test]
fn a_short_row_is_not_padded_out_to_the_widest_row() {
    let mut d = Doc::new();
    d.blocks = vec![table(vec![vec!["a", "b", "c"], vec!["d"], vec!["e", "f"]])];
    let back = round_trip(&d, "padding");
    assert_eq!(widths(&back), vec![vec![3, 1, 2]], "each row keeps its own cells");
}

#[test]
fn two_tables_written_one_after_the_other_stay_two_tables() {
    let mut d = Doc::new();
    d.blocks = vec![table(vec![vec!["a", "b", "c"]]), table(vec![vec!["d", "e"]])];
    let back = round_trip(&d, "boundary");
    assert_eq!(widths(&back), vec![vec![3], vec![2]], "two tables, not one");
}
