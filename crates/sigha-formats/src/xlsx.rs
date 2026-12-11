use std::collections::HashMap;

use crate::opc::{self, Package, Rels};
use crate::xml::El;
use crate::{Error, Parsed};
use sigha_base::model::{Block, Doc, plain};

pub const MAX_ROWS: usize = 100_000;

pub const MAX_COLS: usize = 1_024;

pub const MAX_MERGES: usize = 4_096;

pub const MAX_SHARED: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Empty,
    Number,
    Date,
    Text,
    Bool,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    
    pub text: String,
    pub kind: CellKind,
    
    pub inferred: bool,
}

impl Cell {
    fn empty() -> Cell {
        Cell { text: String::new(), kind: CellKind::Empty, inferred: false }
    }

    pub fn is_empty(&self) -> bool {
        self.kind == CellKind::Empty
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merge {
    pub first_row: u32,
    pub first_col: u32,
    pub last_row: u32,
    pub last_col: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    
    pub hidden: bool,
    pub rows: Vec<Vec<Cell>>,
    pub merges: Vec<Merge>,
    
    pub direction: Direction,
}

impl Sheet {
    
    pub fn text_rows(&self) -> Vec<Vec<String>> {
        self.rows.iter().map(|r| r.iter().map(|c| c.text.clone()).collect()).collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
    
    pub date1904: bool,
    pub warnings: Vec<String>,
}

pub fn read(bytes: &[u8], limits: opc::Limits) -> Result<Workbook, Error> {
    let mut pkg = Package::open(bytes, limits)?;
    let mut warnings: Vec<String> = pkg.warnings().to_vec();

    let book_part = workbook_part(&mut pkg)?;
    let book = pkg.xml(&book_part)?.ok_or_else(|| Error::Package(opc::Error::Missing(book_part.clone())))?;
    let rels = pkg.rels(&book_part)?;

    let date1904 = book
        .child("workbookPr")
        .and_then(|p| p.attr("date1904"))
        .is_some_and(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"));

    let shared = shared_strings(&mut pkg, &rels, &mut warnings)?;
    let styles = styles(&mut pkg, &rels)?;

    let mut sheets: Vec<Sheet> = Vec::new();
    for s in book.child("sheets").map(|e| e.elements()).into_iter().flatten() {
        if s.local() != "sheet" {
            continue;
        }
        let name = s.attr("name").unwrap_or("Sheet").to_string();
        let hidden = matches!(s.attr("state"), Some("hidden" | "veryHidden"));
        let Some(part) = s.attr_prefixed("id").and_then(|id| rels.by_id(id)).map(|r| r.target.clone()) else {
            warnings.push(format!("sheet {name}: the workbook names no part for it, left out"));
            continue;
        };
        let Some(xml) = pkg.xml(&part)? else {
            warnings.push(format!("sheet {name}: {part} is missing, left out"));
            continue;
        };
        let rows = sheet_rows(&xml, &shared, &styles, date1904, &name, &mut warnings);
        let merges = sheet_merges(&xml, &name, &mut warnings);
        
        let direction = match xml
            .child("sheetViews")
            .and_then(|v| v.child("sheetView"))
            .and_then(|v| v.attr("rightToLeft"))
        {
            Some("1" | "true") => Direction::Rtl,
            _ => Direction::Ltr,
        };
        sheets.push(Sheet { name, hidden, rows, merges, direction });
    }
    Ok(Workbook { sheets, date1904, warnings })
}

fn workbook_part(pkg: &mut Package) -> Result<String, Error> {
    if let Some(r) = pkg.rels("")?.first("officeDocument")
        && !r.external
    {
        return Ok(r.target.clone());
    }
    Ok("xl/workbook.xml".to_string())
}

fn part_or(rels: &Rels, pkg: &Package, kind: &str, default: &str) -> String {
    rels.first(kind).map(|r| r.target.clone()).filter(|p| pkg.has(p)).unwrap_or_else(|| default.to_string())
}

fn shared_strings(pkg: &mut Package, rels: &Rels, warnings: &mut Vec<String>) -> Result<Vec<String>, Error> {
    let part = part_or(rels, pkg, "sharedStrings", "xl/sharedStrings.xml");
    let Some(root) = pkg.xml(&part)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for si in root.elements().filter(|e| e.local() == "si") {
        if out.len() >= MAX_SHARED {
            warnings.push(format!("shared strings past {MAX_SHARED} left out"));
            break;
        }
        out.push(rich_text(si));
    }
    Ok(out)
}

fn rich_text(e: &El) -> String {
    fn go(e: &El, s: &mut String) {
        for c in e.elements() {
            match c.local() {
                "rPh" => {}
                "t" => s.push_str(&c.text()),
                _ => go(c, s),
            }
        }
    }
    let mut s = String::new();
    go(e, &mut s);
    s
}

#[derive(Clone, Copy, Debug)]
struct DateKind {
    date: bool,
    time: bool,
}

#[derive(Clone, Debug, Default)]
struct Styles {
    
    kind: Vec<Option<DateKind>>,
    /// The number format each style carries, when it is one this conversion has
    /// nowhere to put. A date format is not one of these: a date is turned into
    /// a date, so its format travelled in the only form a table can hold it.
    format: Vec<Option<NumFormat>>,
}

/// A number format whose meaning does not survive into a plain table.
///
/// A percent format and a currency format both change what a person reads: 0.5
/// is the number, 50.0% is what the sheet shows, and a column of 0.5 where the
/// sheet said 50% is off by a hundred with nothing saying why. Decimal and
/// thousands formats are not here: the number is the same number, only grouped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NumFormat {
    /// A percent format, with the number of decimals its code asks for: 0 for
    /// the built-in 0%, 2 for 0.00%.
    Percent(u8),
    Currency,
}

fn styles(pkg: &mut Package, rels: &Rels) -> Result<Styles, Error> {
    let part = part_or(rels, pkg, "styles", "xl/styles.xml");
    let Some(root) = pkg.xml(&part)? else {
        return Ok(Styles::default());
    };
    let mut custom: HashMap<u16, String> = HashMap::new();
    for nf in root.child("numFmts").map(|e| e.elements()).into_iter().flatten() {
        if nf.local() != "numFmt" {
            continue;
        }
        if let (Some(id), Some(code)) = (nf.attr("numFmtId"), nf.attr("formatCode"))
            && let Ok(id) = id.trim().parse::<u16>()
        {
            custom.insert(id, code.to_string());
        }
    }
    let mut kind = Vec::new();
    let mut format = Vec::new();
    for xf in root.child("cellXfs").map(|e| e.elements()).into_iter().flatten() {
        if xf.local() != "xf" {
            continue;
        }
        let id = xf.attr("numFmtId").and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(0);
        let k = match custom.get(&id) {
            Some(code) => scan_format(code),
            None => builtin_date(id),
        };
        format.push(if k.is_some() {
            None
        } else {
            match custom.get(&id) {
                Some(code) => scan_number_format(code),
                None => builtin_number_format(id),
            }
        });
        kind.push(k);
    }
    Ok(Styles { kind, format })
}

/// A built-in format id whose meaning a table cannot hold: 9 and 10 are the two
/// percent formats, 5 to 8 the currency ones, 37 to 44 the accounting and
/// currency-with-brackets family.
fn builtin_number_format(id: u16) -> Option<NumFormat> {
    match id {
        9 => Some(NumFormat::Percent(0)),
        10 => Some(NumFormat::Percent(2)),
        5..=8 | 37..=44 => Some(NumFormat::Currency),
        _ => None,
    }
}

/// The same question asked of a format code the workbook wrote out itself.
fn scan_number_format(code: &str) -> Option<NumFormat> {
    let mut chars = code.chars().peekable();
    let mut percent = false;
    // How many decimals the code asks for, counted up to the percent sign:
    // `0.0%` shows one, `0.00%` two, `0%` none.
    let mut decimals = 0u8;
    let mut after_point = false;
    let mut seen_percent = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                for d in chars.by_ref() {
                    if d == '"' {
                        break;
                    }
                }
            }
            '[' => {
                let mut inside = String::new();
                for d in chars.by_ref() {
                    if d == ']' {
                        break;
                    }
                    inside.push(d);
                }
                // `[$-407]` and `[$€-407]` are the locale and currency prefix;
                // a bracketed colour or condition is neither.
                if inside.starts_with('$') {
                    return Some(NumFormat::Currency);
                }
            }
            '\\' | '_' | '*' => {
                chars.next();
            }
            '%' => {
                percent = true;
                seen_percent = true;
            }
            '.' if !seen_percent => after_point = true,
            '0' | '#' if after_point && !seen_percent => decimals = decimals.saturating_add(1),
            '¤' | '$' | '€' | '£' | '¥' | '₹' | '₩' | '₽' | '₪' => {
                return Some(NumFormat::Currency);
            }
            _ => {}
        }
    }
    if percent { Some(NumFormat::Percent(decimals)) } else { None }
}

fn builtin_date(id: u16) -> Option<DateKind> {
    match id {
        14..=17 | 27..=36 | 50..=58 => Some(DateKind { date: true, time: false }),
        18..=21 | 45..=47 => Some(DateKind { date: false, time: true }),
        22 => Some(DateKind { date: true, time: true }),
        _ => None,
    }
}

fn scan_format(code: &str) -> Option<DateKind> {
    let mut plain = String::new();
    let mut chars = code.chars().peekable();
    let mut elapsed_time = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                for d in chars.by_ref() {
                    if d == '"' {
                        break;
                    }
                }
            }
            '[' => {
                
                let mut inside = String::new();
                for d in chars.by_ref() {
                    if d == ']' {
                        break;
                    }
                    inside.push(d.to_ascii_lowercase());
                }
                if !inside.is_empty() && inside.chars().all(|d| matches!(d, 'h' | 'm' | 's')) {
                    elapsed_time = true;
                }
            }
            '\\' | '_' | '*' => {
                chars.next();
            }
            _ => plain.push(c.to_ascii_lowercase()),
        }
    }
    let mut date = plain.contains(['y', 'd']);
    let time = plain.contains(['h', 's']) || elapsed_time || plain.contains("am/pm") || plain.contains("a/p");
    if plain.contains('m') && !date && !time {
        
        date = true;
    }
    if date || time {
        Some(DateKind { date, time })
    } else {
        None
    }
}

fn date_text(serial: f64, kind: DateKind, date1904: bool, name: &str, warnings: &mut Vec<String>) -> Option<String> {
    if !serial.is_finite() || serial < 0.0 {
        return None;
    }
    let limit = if date1904 { 69_380.0 } else { 2_958_465.0 };
    if serial > limit {
        return None;
    }
    let mut days = serial.floor() as i64;
    let mut secs = ((serial - serial.floor()) * 86_400.0).round() as i64;
    if secs >= 86_400 {
        secs -= 86_400;
        days += 1;
    }
    if !date1904 && days == 60 {
        warnings.push(format!("sheet {name}: serial 60 is the 1900-02-29 Excel invented; written as that date"));
        return Some(if kind.date { "1900-02-29".to_string() } else { clock(secs) });
    }
    
    let base = if date1904 {
        -24_107
    } else if days < 60 {
        -25_568
    } else {
        -25_569
    };
    let (y, m, d) = civil_from_days(base + days);
    let date = format!("{y:04}-{m:02}-{d:02}");
    Some(match (kind.date, kind.time) {
        (true, true) if secs != 0 => format!("{date} {}", clock(secs)),
        (false, true) => clock(secs),
        _ => date,
    })
}

fn clock(secs: i64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn cell_ref(r: &str) -> Option<(usize, usize)> {
    let mut col = 0usize;
    let mut row = 0usize;
    let mut in_row = false;
    for ch in r.trim().chars() {
        // The reference is whatever the file wrote. A column of fourteen
        // letters, or a row of twenty digits, is past what the arithmetic holds,
        // and wrapping lands the cell somewhere the file never named: refuse the
        // reference instead and let the caller fall back to the running position.
        if !in_row && ch.is_ascii_alphabetic() {
            let digit = ch.to_ascii_uppercase() as usize - 'A' as usize + 1;
            col = col.checked_mul(26)?.checked_add(digit)?;
        } else if ch.is_ascii_digit() {
            in_row = true;
            row = row.checked_mul(10)?.checked_add(ch as usize - '0' as usize)?;
        } else {
            return None;
        }
    }
    if row == 0 || col == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn sheet_rows(xml: &El, shared: &[String], styles: &Styles, date1904: bool, name: &str, warnings: &mut Vec<String>) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let Some(data) = xml.child("sheetData") else {
        return rows;
    };
    let mut next_row = 0usize;
    let mut over_rows = false;
    let mut over_cols = false;
    let mut formulas = 0usize;
    let mut without_result = 0usize;
    // A percent cell is read the way the sheet shows it now, so nothing is
    // counted as an unhonoured format for it.
    let percent = 0usize;
    let mut currency = 0usize;
    for row in data.elements().filter(|e| e.local() == "row") {
        let r = row.attr("r").and_then(|v| v.trim().parse::<usize>().ok()).map_or(next_row, |n| n.saturating_sub(1));
        if r >= MAX_ROWS {
            over_rows = true;
            continue;
        }
        while rows.len() < r {
            rows.push(Vec::new());
        }
        let mut cells: Vec<Cell> = Vec::new();
        let mut next_col = 0usize;
        for c in row.elements().filter(|e| e.local() == "c") {
            let col = c.attr("r").and_then(cell_ref).map_or(next_col, |(_, col)| col);
            if col >= MAX_COLS {
                over_cols = true;
                continue;
            }
            let cell = read_cell(c, shared, styles, date1904, name, warnings);
            // A formula cell whose result was never stored reads as an empty
            // cell, and an empty cell is a value a person will believe. Counted
            // here, while the element is still in hand, so the reader can say
            // how many holes it left instead of leaving them to be found.
            if c.child("f").is_some() {
                formulas += 1;
                if cell.is_empty() {
                    without_result += 1;
                }
            }
            // A format the table cannot hold is counted while the cell's style
            // index is still in hand. An empty cell is not counted: there is no
            // value whose reading could change.
            if !cell.is_empty()
                && let Some(f) = c
                    .attr("s")
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .and_then(|i| styles.format.get(i))
                    .copied()
                    .flatten()
            {
                match f {
                    NumFormat::Percent(_) => {}
                    NumFormat::Currency => currency += 1,
                }
            }
            while cells.len() < col {
                cells.push(Cell::empty());
            }
            if cells.len() == col {
                cells.push(cell);
            } else if let Some(slot) = cells.get_mut(col) {
                *slot = cell;
            }
            next_col = col + 1;
        }
        while cells.last().is_some_and(Cell::is_empty) {
            cells.pop();
        }
        if rows.len() == r {
            rows.push(cells);
        } else if let Some(slot) = rows.get_mut(r) {
            *slot = cells;
        }
        next_row = r + 1;
    }
    while rows.last().is_some_and(|r| r.iter().all(Cell::is_empty)) {
        rows.pop();
    }
    if over_rows {
        warnings.push(format!("sheet {name}: rows past {MAX_ROWS} left out"));
    }
    if over_cols {
        warnings.push(format!("sheet {name}: columns past {MAX_COLS} left out"));
    }
    if without_result > 0 {
        warnings.push(format!("sheet {name}: {}", formula_without_result(without_result)));
    }
    let stored = formulas - without_result;
    if stored > 0 {
        warnings.push(format!("sheet {name}: {}", formula_result_only(stored)));
    }
    if let Some(note) = number_format_note(percent, currency) {
        warnings.push(format!("sheet {name}: {note}"));
    }
    rows
}

/// A percent or currency format changes what a person reads, and a table has
/// nowhere to put either, so the cells that carry one are counted and the kinds
/// that were seen are named. A bare count would leave the reader guessing which
/// kind of loss it is.
fn number_format_note(percent: usize, currency: usize) -> Option<String> {
    let n = percent + currency;
    if n == 0 {
        return None;
    }
    let mut kinds: Vec<&str> = Vec::new();
    if percent > 0 {
        kinds.push("percent");
    }
    if currency > 0 {
        kinds.push("currency");
    }
    let kinds = kinds.join(", ");
    Some(match n {
        1 => format!(
            "a cell carries a number format this conversion does not carry ({kinds}), so its value reads as stored rather than as the sheet shows it"
        ),
        n => format!(
            "{n} cells carry number formats this conversion does not carry ({kinds}), so their values read as stored rather than as the sheet shows them"
        ),
    })
}

/// A cell that carries a formula and no stored result is empty on every route,
/// because this program does not calculate formulas. Said once per sheet with
/// the count, so the hole in the table has a sentence beside it.
fn formula_without_result(n: usize) -> String {
    match n {
        1 => "a cell holds a formula with no stored result, so it is empty; this program does not calculate formulas"
            .to_string(),
        n => format!(
            "{n} cells hold formulas with no stored result, so they are empty; this program does not calculate formulas"
        ),
    }
}

/// A formula cell whose result *is* stored keeps the result and loses the
/// formula: the number that comes out is the one the file was last calculated
/// with, which is not the same claim as the number the formula would give now.
fn formula_result_only(n: usize) -> String {
    match n {
        1 => "a cell holds a formula; the result stored in the file was carried, not the formula"
            .to_string(),
        n => format!(
            "{n} cells hold formulas; the results stored in the file were carried, not the formulas"
        ),
    }
}

fn read_cell(c: &El, shared: &[String], styles: &Styles, date1904: bool, name: &str, warnings: &mut Vec<String>) -> Cell {
    let t = c.attr("t").unwrap_or("n");
    let raw = c.child("v").map(|v| v.text()).unwrap_or_default();
    let raw = raw.trim();
    if t != "inlineStr" && raw.is_empty() {
        return Cell::empty();
    }
    match t {
        "s" => match raw.parse::<usize>().ok().and_then(|i| shared.get(i)) {
            Some(s) => Cell { text: s.clone(), kind: CellKind::Text, inferred: false },
            None => {
                warnings.push(format!("sheet {name}: a cell points at shared string {raw}, which is not there; left empty"));
                Cell::empty()
            }
        },
        "inlineStr" => {
            let text = c.child("is").map(rich_text).unwrap_or_default();
            if text.is_empty() {
                Cell::empty()
            } else {
                Cell { text, kind: CellKind::Text, inferred: false }
            }
        }
        "str" => Cell { text: raw.to_string(), kind: CellKind::Text, inferred: false },
        "b" => Cell {
            text: if raw == "1" || raw.eq_ignore_ascii_case("true") { "TRUE" } else { "FALSE" }.to_string(),
            kind: CellKind::Bool,
            inferred: false,
        },
        "e" => Cell { text: raw.to_string(), kind: CellKind::Error, inferred: false },
        "d" => Cell { text: raw.to_string(), kind: CellKind::Date, inferred: false },
        _ => {
            let style = c.attr("s").and_then(|s| s.trim().parse::<usize>().ok()).and_then(|i| styles.kind.get(i)).copied().flatten();
            if let Some(kind) = style
                && let Ok(serial) = raw.parse::<f64>()
                && let Some(text) = date_text(serial, kind, date1904, name, warnings)
            {
                return Cell { text, kind: CellKind::Date, inferred: false };
            }
            // A percent cell reads as the sheet shows it: 0.938 with a 0.0%
            // format is 93.8%, not 0.938. A column that is off by a hundred
            // from what the sheet says is the kind of quiet wrong a table
            // cannot afford.
            let fmt = c
                .attr("s")
                .and_then(|v| v.trim().parse::<usize>().ok())
                .and_then(|i| styles.format.get(i))
                .copied()
                .flatten();
            if let Some(NumFormat::Percent(d)) = fmt
                && let Ok(v) = raw.parse::<f64>()
                && v.is_finite()
            {
                return Cell {
                    text: format!("{:.*}%", d as usize, v * 100.0),
                    kind: CellKind::Number,
                    inferred: false,
                };
            }
            Cell { text: raw.to_string(), kind: CellKind::Number, inferred: false }
        }
    }
}

fn sheet_merges(xml: &El, name: &str, warnings: &mut Vec<String>) -> Vec<Merge> {
    let mut out: Vec<Merge> = Vec::new();
    let Some(m) = xml.child("mergeCells") else {
        return out;
    };
    for e in m.elements().filter(|e| e.local() == "mergeCell") {
        let Some((first, last)) = e.attr("ref").and_then(|r| r.split_once(':')) else {
            continue;
        };
        let (Some((r1, c1)), Some((r2, c2))) = (cell_ref(first), cell_ref(last)) else {
            continue;
        };
        if out.len() >= MAX_MERGES {
            warnings.push(format!("sheet {name}: merged ranges past {MAX_MERGES} left out"));
            break;
        }
        out.push(Merge {
            first_row: r1 as u32,
            first_col: c1 as u32,
            last_row: r2 as u32,
            last_col: c2 as u32,
        });
    }
    out
}

/// A cell as the model carries it. The workbook's own kind survives, and an
/// inferred kind stays marked as inferred so the writer does not turn a guess
/// into a fact.
fn model_cell(c: &Cell) -> sigha_base::model::Cell {
    use sigha_base::model::CellKind as K;
    let kind = match c.kind {
        CellKind::Empty => K::Empty,
        CellKind::Number => K::Number,
        CellKind::Date => K::Date,
        CellKind::Bool => K::Bool,
        CellKind::Text | CellKind::Error => K::Text,
    };
    sigha_base::model::Cell { text: c.text.clone(), kind, inferred: c.inferred, merge: None }
}

fn sheet_label(name: &str) -> String {
    if name.trim().is_empty() { "sheet with no name".to_string() } else { format!("sheet {name}") }
}

/// A cell address as a person reads it, `B3`, from the row and column the
/// reader counts in.
fn address(row: u32, col: u32) -> String {
    let mut n = col as usize + 1;
    let mut letters = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        letters.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    format!("{}{}", letters, row + 1)
}

pub fn read_doc(bytes: &[u8], limits: opc::Limits) -> Result<Parsed, Error> {
    let wb = read(bytes, limits)?;
    let mut doc = Doc::new();
    doc.date1904 = wb.date1904;
    let mut warnings = wb.warnings.clone();
    for sheet in &wb.sheets {
        let label = sheet_label(&sheet.name);
        // A hidden sheet is the one case where the output shows something the
        // file was hiding rather than losing something it had. Left unsaid it is
        // the worst kind of quiet: content the author kept out of sight travels
        // as ordinary text. Said per sheet, with its name, so a person can go
        // and look at the tab the workbook kept closed.
        if sheet.hidden {
            warnings.push(format!("{label}: hidden in the file, and read like any other sheet"));
        }

        let mut rows: Vec<Vec<sigha_base::model::Cell>> =
            sheet.rows.iter().map(|r| r.iter().map(model_cell).collect()).collect();
        // Only a cell with nothing at all in it is trimmed away. A cell holding
        // a space is a value the file had, and dropping it would lose it.
        for r in rows.iter_mut() {
            while r.last().map(|c| c.text.is_empty()).unwrap_or(false) {
                r.pop();
            }
        }
        while rows.last().map(|r| r.is_empty()).unwrap_or(false) {
            rows.pop();
        }
        if rows.is_empty() {
            // A sheet that is in the workbook and not in the output is a tab a
            // person will look for and not find, so it is named here.
            warnings
                .push(format!("{label}: no cell in it holds a value, so it is not in the output"));
            continue;
        }

        for m in &sheet.merges {
            let anchor =
                rows.get_mut(m.first_row as usize).and_then(|r| r.get_mut(m.first_col as usize));
            match anchor {
                Some(cell) => {
                    cell.merge = Some(sigha_base::model::Merge {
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
                None => warnings.push(format!(
                    "{label}: merged range {}:{} has no cell at its top left, so it was not carried",
                    address(m.first_row, m.first_col),
                    address(m.last_row, m.last_col)
                )),
            }
        }

        let rtl = sheet.direction == Direction::Rtl;
        let name = if sheet.name.trim().is_empty() { None } else { Some(sheet.name.clone()) };
        // The heading is what carries the sheet name into every renderer,
        // including the PDF one, which draws a table but never a table's name.
        // The name also rides on the block so a workbook written back out keeps
        // its tabs, and the text renderers skip a name their own heading has
        // already said.
        if let Some(n) = name.as_deref() {
            doc.push(Block::Heading(2, plain(n)));
        }
        doc.push(Block::Table { header: None, rows, rtl, name, hidden: sheet.hidden });
    }
    if doc.blocks.is_empty() {
        // An empty workbook is a workbook, not a broken package: it opens as an
        // empty document and says so, instead of refusing the file.
        warnings.push("no cell in any sheet of the workbook holds a value".to_string());
    }
    Ok(Parsed { doc, warnings })
}

#[cfg(test)]
mod cell_ref_tests {
    use super::*;

    #[test]
    fn a_reference_that_is_too_long_is_refused_rather_than_wrapping() {
        // Fifteen letters name a column past what a machine word holds.
        assert_eq!(cell_ref("AAAAAAAAAAAAAAA1"), None);
        // Twenty digits name a row past what a machine word holds.
        assert_eq!(cell_ref("A99999999999999999999"), None);
    }

    #[test]
    fn an_ordinary_reference_still_reads() {
        assert_eq!(cell_ref("B3"), Some((2, 1)));
        assert_eq!(cell_ref("AA10"), Some((9, 26)));
    }
}

#[cfg(test)]
mod date_text_tests {
    //! The one carry in `date_text`: a fraction of a day that rounds up to a
    //! whole day belongs to the next day, not to 24:00:00 of this one.
    use super::*;

    fn date(serial: f64) -> Option<String> {
        let mut w: Vec<String> = Vec::new();
        date_text(serial, DateKind { date: true, time: false }, false, "sheet", &mut w)
    }

    fn time(serial: f64) -> Option<String> {
        let mut w: Vec<String> = Vec::new();
        date_text(serial, DateKind { date: false, time: true }, false, "sheet", &mut w)
    }

    #[test]
    fn a_fraction_that_rounds_to_a_whole_day_carries_into_the_next_one() {
        // 45,000.9999999 is 86,399.99 seconds into its day, which rounds to
        // 86,400: the seconds of the next day, at the date of this one.
        let carried = date(45_000.999_999_9);
        let whole = date(45_001.0);
        assert_eq!(carried, whole, "a fraction that rounds to a whole day did not carry");
        let clocked = time(45_000.999_999_9);
        assert_eq!(clocked.as_deref(), Some("00:00:00"), "the carried clock reads {clocked:?}");
        // One second short of the rounding stays where it is.
        let short = time(45_000.999_988);
        assert_eq!(short.as_deref(), Some("23:59:59"), "a second short reads {short:?}");
    }
}

#[cfg(test)]
mod sheet_limits_tests {
    //! The three ceilings a sheet's own XML can cross, each stood on at N and
    //! N+1: the columns in a row, the rows in a sheet, and the merged ranges.
    //!
    //! They live in the module rather than in `tests/` because the mutation step
    //! runs `cargo test -p sigha-formats --lib` for this file.
    #![allow(clippy::expect_used)]
    use super::*;

    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#;
    const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    const BOOK: &str = r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    const BOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

    /// A workbook with one sheet whose body is the caller's.
    fn workbook(sheet_body: &str) -> Workbook {
        let sheet = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{sheet_body}</worksheet>"#
        );
        let bytes = crate::zip_write::zip(&[
            ("[Content_Types].xml", CT.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("xl/workbook.xml", BOOK.as_bytes()),
            ("xl/_rels/workbook.xml.rels", BOOK_RELS.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ])
        .expect("the fixture zip is built by our own writer");
        read(&bytes, opc::Limits::DOCUMENT).expect("the fixture is a workbook this reader accepts")
    }

    fn says(wb: &Workbook, needle: &str) -> bool {
        wb.warnings.iter().any(|w| w.contains(needle))
    }

    #[test]
    fn a_row_at_the_column_ceiling_is_read_and_one_past_it_is_left_out() {
        let cells = "<c><v>1</v></c>".repeat(MAX_COLS);
        let at = workbook(&format!("<sheetData><row>{cells}</row></sheetData>"));
        assert!(!says(&at, "columns past"), "a row at the column ceiling warned: {:?}", at.warnings);
        let cells = "<c><v>1</v></c>".repeat(MAX_COLS + 1);
        let past = workbook(&format!("<sheetData><row>{cells}</row></sheetData>"));
        assert!(says(&past, &format!("columns past {MAX_COLS} left out")), "one column past the ceiling: {:?}", past.warnings);
    }

    #[test]
    fn a_sheet_at_the_row_ceiling_is_read_and_one_past_it_is_left_out() {
        let rows = "<row><c><v>1</v></c></row>".repeat(MAX_ROWS);
        let at = workbook(&format!("<sheetData>{rows}</sheetData>"));
        assert!(!says(&at, "rows past"), "a sheet at the row ceiling warned: {:?}", at.warnings);
        let rows = "<row><c><v>1</v></c></row>".repeat(MAX_ROWS + 1);
        let past = workbook(&format!("<sheetData>{rows}</sheetData>"));
        assert!(says(&past, &format!("rows past {MAX_ROWS} left out")), "one row past the ceiling: {:?}", past.warnings);
    }

    #[test]
    fn merged_ranges_at_the_ceiling_are_read_and_one_past_it_is_left_out() {
        let one = r#"<mergeCell ref="A1:B1"/>"#.repeat(MAX_MERGES);
        let at = workbook(&format!("<mergeCells>{one}</mergeCells>"));
        assert!(!says(&at, "merged ranges past"), "a sheet at the merge ceiling warned: {:?}", at.warnings);
        let one = r#"<mergeCell ref="A1:B1"/>"#.repeat(MAX_MERGES + 1);
        let past = workbook(&format!("<mergeCells>{one}</mergeCells>"));
        assert!(says(&past, &format!("merged ranges past {MAX_MERGES} left out")), "one merge past the ceiling: {:?}", past.warnings);
    }
}
