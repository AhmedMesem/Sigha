use crate::model::*;
use crate::util::Res;

/// The document a workbook becomes, and the sentences the workbook needs
/// beside it.
///
/// The notes are the reader's own facts, forwarded instead of swallowed: a
/// sheet whose rows or columns ran past the limit, a cell that points at a
/// shared string that is not there, a formula with no stored result, a merged
/// range whose top-left cell is not in the sheet, a sheet with no value in it
/// at all. Every one of them is a hole in the table, and a table with a hole in
/// it that does not say so is worse than no table.
pub struct Read {
    pub doc: Doc,
    pub notes: Vec<String>,
}

pub fn read(path: &str) -> Res<Read> {
    let _prof = crate::prof::guard(crate::prof::PARSE);

    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let wb = sigha_formats::xlsx::read(&bytes, sigha_formats::opc::Limits::DOCUMENT)
        .map_err(|e| format!("xlsx: {}", e))?;
    let mut doc = Doc::new();
    let mut notes: Vec<String> = wb.warnings.clone();

    doc.date1904 = wb.date1904;
    for s in &wb.sheets {
        let label = sheet_label(&s.name);
        // A hidden sheet is the one case where the output shows something the
        // file was hiding rather than losing something it had. Left unsaid it is
        // the worst kind of quiet: content the author kept out of sight travels
        // as ordinary text. Said per sheet, with its name, so a person can go
        // and look at the tab the workbook kept closed.
        if s.hidden {
            notes.push(format!("{label}: hidden in the file, and read like any other sheet"));
        }

        let mut rows: Vec<Vec<Cell>> = s.rows.iter().map(|r| r.iter().map(cell_of).collect()).collect();

        for r in rows.iter_mut() {
            while r.last().map(|c| c.text.trim().is_empty()).unwrap_or(false) {
                r.pop();
            }
        }
        while rows.last().map(|r| r.is_empty()).unwrap_or(false) {
            rows.pop();
        }
        if rows.is_empty() {
            // A sheet that is in the workbook and not in the output is a tab a
            // person will look for and not find, so it is named here.
            notes.push(format!("{label}: no cell in it holds a value, so it is not in the output"));
            continue;
        }

        for m in &s.merges {
            let anchor =
                rows.get_mut(m.first_row as usize).and_then(|r| r.get_mut(m.first_col as usize));
            match anchor {
                Some(cell) => {
                    cell.merge = Some(Merge {
                        first_row: m.first_row,
                        first_col: m.first_col,
                        last_row: m.last_row,
                        last_col: m.last_col,
                    })
                }
                // The merge lives on its top-left cell, so a merge whose anchor
                // is not in the sheet has nowhere to go. Said out loud rather
                // than dropped, because the range is gone from every output
                // including a workbook written back out.
                None => notes.push(format!(
                    "{label}: merged range {}:{} has no cell at its top left, so it was not carried",
                    cell_ref(m.first_row, m.first_col),
                    cell_ref(m.last_row, m.last_col)
                )),
            }
        }

        let rtl = s.direction == sigha_formats::xlsx::Direction::Rtl;

        let name = if s.name.trim().is_empty() { None } else { Some(s.name.clone()) };
        doc.push(Block::Table { header: None, rows, rtl, name, hidden: s.hidden });
    }
    if doc.blocks.is_empty() {
        return Err("xlsx: no cell data found".to_string());
    }
    Ok(Read { doc, notes })
}

fn sheet_label(name: &str) -> String {
    if name.trim().is_empty() { "sheet with no name".to_string() } else { format!("sheet {name}") }
}

/// A cell address as a person reads it, `B3`, from the row and column the
/// reader counts in.
fn cell_ref(row: u32, col: u32) -> String {
    format!("{}{}", crate::xlsx_write::col_name(col as usize), row + 1)
}

fn cell_of(c: &sigha_formats::xlsx::Cell) -> Cell {
    let kind = match c.kind {
        sigha_formats::xlsx::CellKind::Empty => CellKind::Empty,
        sigha_formats::xlsx::CellKind::Number => CellKind::Number,
        sigha_formats::xlsx::CellKind::Date => CellKind::Date,
        sigha_formats::xlsx::CellKind::Bool => CellKind::Bool,
        sigha_formats::xlsx::CellKind::Text | sigha_formats::xlsx::CellKind::Error => CellKind::Text,
    };
    Cell { text: c.text.clone(), kind, inferred: c.inferred, merge: None }
}
