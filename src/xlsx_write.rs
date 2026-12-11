use crate::model::*;
use crate::util::Res;

fn esc(s: &str) -> String {
    crate::util::xml_esc(s)
}

pub(crate) fn col_name(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s
}

fn number(s: &str) -> Option<&str> {
    let t = s.trim();
    if t.is_empty() || t.len() > 24 {
        return None;
    }
    let body = t.strip_prefix('-').unwrap_or(t);
    if body.is_empty() {
        return None;
    }
    let mut seen_dot = false;
    for c in body.chars() {
        match c {
            '0'..='9' => {}
            '.' if !seen_dot => seen_dot = true,
            _ => return None,
        }
    }
    
    if body.len() > 1 && body.starts_with('0') && !body.starts_with("0.") {
        return None;
    }
    if body.ends_with('.') {
        return None;
    }
    Some(t)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Empty,
    Text,
    Number,
    Bool,
    Error,
    Date,
}

struct Part {
    name: String,
    rows: Vec<Vec<(String, Kind)>>,
    merges: Vec<(u32, u32, u32, u32)>,
    rtl: bool,
    hidden: bool,
}

fn kind_of(c: &Cell) -> Kind {
    if c.inferred {
        return table_kind(&c.text);
    }
    match c.kind {
        CellKind::Date => Kind::Date,
        CellKind::Bool => Kind::Bool,
        CellKind::Empty => Kind::Empty,
        CellKind::Text | CellKind::Number => table_kind(&c.text),
    }
}

fn date_serial(text: &str, date1904: bool) -> Option<(f64, bool)> {
    let text = text.trim();
    let (day, time) = match text.split_once(' ') {
        Some((d, t)) => (d, Some(t)),
        None => (text, None),
    };
    let mut parts = day.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let z = days_from_civil(y, m, d);
    let serial = if date1904 {
        z + 24_107
    } else if z + 25_569 <= 60 {
        // Serial 60 is 1900-02-29, a day that never existed: Excel counts it
        // anyway, so every date before 1900-03-01 is one less than the days
        // since 1899-12-30. 1900-02-28 is 59, not 60.
        z + 25_568
    } else {
        z + 25_569
    };
    let mut secs = 0.0f64;
    if let Some(t) = time {
        let mut clock = t.split(':');
        let hh: f64 = clock.next()?.parse().ok()?;
        let mm: f64 = clock.next()?.parse().ok()?;
        let ss: f64 = clock.next().unwrap_or("0").parse().ok()?;
        if !(0.0..24.0).contains(&hh) || !(0.0..60.0).contains(&mm) || !(0.0..61.0).contains(&ss) {
            return None;
        }
        secs = hh * 3600.0 + mm * 60.0 + ss;
    }
    Some((serial as f64 + secs / 86_400.0, time.is_some()))
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn table_kind(s: &str) -> Kind {
    if s.is_empty() {
        Kind::Empty
    } else if s.trim().is_empty() {
        // A cell holding only spaces is a value the file had. Writing nothing
        // there would lose it, so it goes out as text.
        Kind::Text
    } else if number(s).is_some() {
        Kind::Number
    } else {
        Kind::Text
    }
}

fn sheet_xml(part: &Part, date1904: bool) -> String {
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">",
    );
    if part.rtl {
        x.push_str("<sheetViews><sheetView rightToLeft=\"1\" workbookViewId=\"0\"/></sheetViews>");
    }
    x.push_str("<sheetData>");
    for (r, row) in part.rows.iter().enumerate() {
        x.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, (text, kind)) in row.iter().enumerate() {
            let at = format!("{}{}", col_name(c), r + 1);
            match kind {
                Kind::Empty => continue,
                Kind::Number => x.push_str(&format!("<c r=\"{at}\"><v>{}</v></c>", text.trim())),
                Kind::Bool => {
                    let v = if text.trim().eq_ignore_ascii_case("true") { "1" } else { "0" };
                    x.push_str(&format!("<c r=\"{at}\" t=\"b\"><v>{v}</v></c>"));
                }
                Kind::Error => x.push_str(&format!(
                    "<c r=\"{at}\" t=\"e\"><v>{}</v></c>",
                    esc(text.trim())
                )),
                
                Kind::Date => match date_serial(text, date1904) {
                    Some((serial, has_time)) => {
                        let style = if has_time { 2 } else { 1 };
                        x.push_str(&format!("<c r=\"{at}\" s=\"{style}\"><v>{serial}</v></c>"));
                    }
                    None => x.push_str(&format!(
                        "<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                        esc(text)
                    )),
                },
                Kind::Text => x.push_str(&format!(
                    "<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    esc(text)
                )),
            }
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData>");
    if !part.merges.is_empty() {
        x.push_str(&format!("<mergeCells count=\"{}\">", part.merges.len()));
        for (r0, c0, r1, c1) in &part.merges {
            x.push_str(&format!(
                "<mergeCell ref=\"{}{}:{}{}\"/>",
                col_name(*c0 as usize),
                r0 + 1,
                col_name(*c1 as usize),
                r1 + 1
            ));
        }
        x.push_str("</mergeCells>");
    }
    x.push_str("</worksheet>");
    x
}

pub const MAX_ROWS: usize = 1_048_576;
pub const MAX_COLS: usize = 16_384;

fn check_extent(name: &str, rows: usize, cols: usize) -> Res<()> {
    if rows > MAX_ROWS {
        return Err(format!(
            "xlsx: sheet \"{name}\" has {rows} rows and a worksheet holds at most {MAX_ROWS}. Nothing was written."
        ));
    }
    if cols > MAX_COLS {
        return Err(format!(
            "xlsx: sheet \"{name}\" has {cols} columns and a worksheet holds at most {MAX_COLS} (column XFD). Nothing was written."
        ));
    }
    Ok(())
}

fn pack(parts: &[Part], date1904: bool) -> Res<Vec<u8>> {
    for p in parts {
        let cols = p.rows.iter().map(|r| r.len()).max().unwrap_or(0);
        
        let mr = p.merges.iter().map(|m| m.2.max(m.0) as usize + 1).max().unwrap_or(0);
        let mc = p.merges.iter().map(|m| m.3.max(m.1) as usize + 1).max().unwrap_or(0);
        check_extent(&p.name, p.rows.len().max(mr), cols.max(mc))?;
    }
    let n = parts.len();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ct = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>",
    );
    for i in 1..=n {
        ct.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
    }
    ct.push_str(
        "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
    );
    ct.push_str("</Types>");
    files.push(("[Content_Types].xml".to_string(), ct.into_bytes()));
    files.push((
        "_rels/.rels".to_string(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
         </Relationships>"
            .as_bytes()
            .to_vec(),
    ));
    let mut wb = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
    );
    
    if date1904 {
        wb.push_str("<workbookPr date1904=\"1\"/>");
    }
    wb.push_str("<sheets>");
    for (i, part) in parts.iter().enumerate() {
        let i = i + 1;
        let name = if part.name.trim().is_empty() { format!("Sheet{i}") } else { part.name.clone() };
        let state = if part.hidden { " state=\"hidden\"" } else { "" };
        wb.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{i}\" r:id=\"rId{i}\"{state}/>",
            esc(&name)
        ));
    }
    wb.push_str("</sheets></workbook>");
    files.push(("xl/workbook.xml".to_string(), wb.into_bytes()));
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for i in 1..=n {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>"
        ));
    }
    rels.push_str(&format!(
        "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
        n + 1
    ));
    rels.push_str("</Relationships>");
    files.push(("xl/_rels/workbook.xml.rels".to_string(), rels.into_bytes()));
    
    files.push((
        "xl/styles.xml".to_string(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
         <fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
         <fills count=\"1\"><fill><patternFill patternType=\"none\"/></fill></fills>\
         <borders count=\"1\"><border/></borders>\
         <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
         <cellXfs count=\"3\">\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
         <xf numFmtId=\"14\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\
         <xf numFmtId=\"22\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\
         </cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>"
            .as_bytes()
            .to_vec(),
    ));
    for (i, part) in parts.iter().enumerate() {
        files.push((
            format!("xl/worksheets/sheet{}.xml", i + 1),
            sheet_xml(part, date1904).into_bytes(),
        ));
    }
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    sigha_formats::zip_write::zip(&refs).map_err(|e| format!("xlsx: {}", e))
}

pub fn write(doc: &Doc) -> Res<Vec<u8>> {
    let mut parts: Vec<Part> = Vec::new();
    for b in &doc.blocks {
        if let Block::Table { header, rows, rtl, name, hidden } = b {
            let mut out: Vec<Vec<(String, Kind)>> = Vec::new();
            let mut merges: Vec<(u32, u32, u32, u32)> = Vec::new();
            
            let mut shift = 0u32;
            if let Some(h) = header
                && !h.is_empty() {
                    out.push(h.iter().map(|s| (s.text.clone(), kind_of(s))).collect());
                    for c in h.iter() {
                        if let Some(m) = c.merge {
                            merges.push((m.first_row, m.first_col, m.last_row, m.last_col));
                        }
                    }
                    shift = 1;
                }
            for r in rows {
                out.push(r.iter().map(|s| (s.text.clone(), kind_of(s))).collect());
                for c in r.iter() {
                    if let Some(m) = c.merge {
                        merges.push((
                            m.first_row + shift,
                            m.first_col,
                            m.last_row + shift,
                            m.last_col,
                        ));
                    }
                }
            }
            if !out.is_empty() {
                let sheet_name = match name.as_deref().map(str::trim) {
                    Some(n) if !n.is_empty() => n.to_string(),
                    _ => format!("Sheet{}", parts.len() + 1),
                };
                parts.push(Part {
                    name: sheet_name,
                    rows: out,
                    merges,
                    rtl: *rtl,
                    hidden: *hidden,
                });
            }
        }
    }
    if parts.is_empty() {
        // A document with no table in it is still a workbook a person can open:
        // one empty sheet, the way a spreadsheet program hands you a new file.
        // Refusing here would leave an empty workbook unable to round trip,
        // which is the shape of the bug that made 45430.xlsx unopenable.
        parts.push(Part {
            name: "Sheet1".to_string(),
            rows: Vec::new(),
            merges: Vec::new(),
            rtl: false,
            hidden: false,
        });
    }
    pack(&parts, doc.date1904)
}

pub fn write_sheet(sheet: &sigha_formats::xlsx::Sheet) -> Res<Vec<u8>> {
    
    pack(&[part_from_sheet(sheet, 1)], false)
}

pub fn write_book(book: &sigha_formats::xlsx::Workbook) -> Res<Vec<u8>> {
    if book.sheets.is_empty() {
        return Err("xlsx: the workbook has no sheets to write".into());
    }
    let parts: Vec<Part> =
        book.sheets.iter().enumerate().map(|(i, s)| part_from_sheet(s, i + 1)).collect();
    
    pack(&parts, book.date1904)
}

fn part_from_sheet(sheet: &sigha_formats::xlsx::Sheet, index: usize) -> Part {
    use sigha_formats::xlsx::CellKind;
    let rows = sheet
        .rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| {
                    let kind = match c.kind {
                        CellKind::Empty => Kind::Empty,
                        CellKind::Number => Kind::Number,
                        CellKind::Date => Kind::Date,
                        CellKind::Bool => Kind::Bool,
                        CellKind::Error => Kind::Error,
                        CellKind::Text => Kind::Text,
                    };
                    (c.text.clone(), kind)
                })
                .collect()
        })
        .collect();
    let name = if sheet.name.trim().is_empty() { format!("Sheet{index}") } else { sheet.name.clone() };
    Part {
        name,
        rows,
        merges: sheet.merges.iter().map(|m| (m.first_row, m.first_col, m.last_row, m.last_col)).collect(),
        rtl: matches!(sheet.direction, sigha_formats::xlsx::Direction::Rtl),
        hidden: sheet.hidden,
    }
}

#[cfg(test)]
mod date_serial_tests {
    use super::*;

    #[test]
    fn the_day_before_the_invented_leap_day_keeps_its_own_serial() {
        // Excel's serial 60 is 1900-02-29, a day that never existed. From
        // 1900-03-01 up the serial is the days since 1899-12-30, and before
        // that it is the days since 1899-12-31. 1900-02-28 is serial 59, so
        // writing 60 names a different day.
        assert_eq!(date_serial("1900-02-28", false), Some((59.0, false)), "1900-02-28 is serial 59");
        assert_eq!(date_serial("1900-03-01", false), Some((61.0, false)), "1900-03-01 is serial 61, the day after the invented one");
        assert_eq!(date_serial("2026-12-11", false), Some((46367.0, false)), "a date past the invented day keeps the base it always had");
    }
}
