use crate::model::Doc;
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

/// Reads a workbook into the document model.
///
/// A thin wrapper, on purpose: `sigha_formats::xlsx::read_doc` is the one
/// builder of a workbook's document, so the path this program runs and the path
/// a harness measures cannot drift apart again.
pub fn read(path: &str) -> Res<Read> {
    let _prof = crate::prof::guard(crate::prof::PARSE);

    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let parsed = sigha_formats::xlsx::read_doc(&bytes, sigha_formats::opc::Limits::DOCUMENT)
        .map_err(|e| format!("xlsx: {}", e))?;
    Ok(Read { doc: parsed.doc, notes: parsed.warnings })
}
