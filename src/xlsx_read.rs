




use crate::model::*;
use crate::util::Res;

pub fn read(path: &str) -> Res<Doc> {
    let _prof = crate::prof::guard(crate::prof::PARSE);
    
    
    
    
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let wb = sigha_formats::xlsx::read(&bytes, sigha_formats::opc::Limits::DOCUMENT)
        .map_err(|e| format!("xlsx: {}", e))?;
    let mut doc = Doc::new();
    
    
    doc.date1904 = wb.date1904;
    for s in &wb.sheets {
        
        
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
            continue;
        }
        
        
        
        
        for m in &s.merges {
            if let Some(cell) =
                rows.get_mut(m.first_row as usize).and_then(|r| r.get_mut(m.first_col as usize))
            {
                cell.merge = Some(Merge {
                    first_row: m.first_row,
                    first_col: m.first_col,
                    last_row: m.last_row,
                    last_col: m.last_col,
                });
            }
        }
        
        
        
        
        let rtl = s.direction == sigha_formats::xlsx::Direction::Rtl;
        
        
        
        
        
        let name = if s.name.trim().is_empty() { None } else { Some(s.name.clone()) };
        doc.push(Block::Table { header: None, rows, rtl, name, hidden: s.hidden });
    }
    if doc.blocks.is_empty() {
        return Err("xlsx: no cell data found".to_string());
    }
    Ok(doc)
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
