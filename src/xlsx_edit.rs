










































use crate::docx_edit::{read_directory, replace_part};
use crate::util::Res;
use crate::formats::opc::{Limits, Package};






pub fn set_cell_text(path: &str, sheet: &str, cell: &str, text: &str, must_contain: Option<&str>) -> Res<String> {
    edit_cell(path, sheet, cell, Write::Text(text), must_contain)
}




pub fn set_cell_number(path: &str, sheet: &str, cell: &str, number: &str, must_contain: Option<&str>) -> Res<String> {
    edit_cell(path, sheet, cell, Write::Number(number), must_contain)
}

enum Write<'a> {
    Text(&'a str),
    Number(&'a str),
}

fn edit_cell(path: &str, sheet: &str, cell: &str, write: Write, must_contain: Option<&str>) -> Res<String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let entries = read_directory(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;

    let part = sheet_part(&mut pkg, sheet).map_err(|e| format!("{path}: {e}"))?;
    let xml = part_text(&mut pkg, &part).map_err(|e| format!("{path}: {e}"))?;
    let sst = shared_strings(&mut pkg).unwrap_or_default();
    let date_styles = date_style_indexes(&mut pkg);

    let (start, end) = cell_span(&xml, cell).ok_or_else(|| {
        format!("{path}: sheet {sheet} has no cell {cell} (refused: xlsx_cell_missing)")
    })?;
    let element = &xml[start..end];

    let attrs = open_tag_attrs(element);
    let style = attrs.iter().find(|(n, _)| *n == "s").map(|(_, v)| v.clone());
    let kind = attrs.iter().find(|(n, _)| *n == "t").map(|(_, v)| v.clone());

    if element.contains("<f") || element.contains("<f ") {
        return Err(format!(
            "{path}: cell {cell} on {sheet} holds a formula, and a value written next to it would be overwritten by the next calculation (refused: xlsx_formula)"
        ));
    }
    let current = cell_display(element, kind.as_deref(), &sst)?;
    if let Some(want) = must_contain {
        if !current.contains(want) {
            return Err(format!(
                "{path}: cell {cell} on {sheet} holds \"{current}\", which does not contain \"{want}\" (refused: edit_refusal_text_mismatch)"
            ));
        }
    }
    if let Some(style) = style.as_deref() {
        if date_styles.iter().any(|s| s == style) {
            return Err(format!(
                "{path}: cell {cell} on {sheet} is a date, and this editor does not compute date serials (refused: xlsx_date_cell)"
            ));
        }
    }
    for (name, _) in &attrs {
        if name != "r" && name != "s" && name != "t" {
            return Err(format!(
                "{path}: cell {cell} on {sheet} carries the attribute {name}, which rebuilding the element would drop (refused: xlsx_cell_attributes)"
            ));
        }
    }
    if let Some(range) = merge_covering(&xml, cell) {
        return Err(format!(
            "{path}: cell {cell} on {sheet} is inside the merged range {range} and is not its anchor, so a value written there would not be shown (refused: xlsx_merged)"
        ));
    }
    if let Some((who, where_)) = referenced_by(&mut pkg, sheet, cell) {
        return Err(format!(
            "{path}: cell {cell} on {sheet} is used by the formula in {who} on {where_}, and that cell would keep showing the old value until the workbook recalculates (refused: xlsx_referenced)"
        ));
    }

    let mut new_cell = String::with_capacity(48 + 16);
    new_cell.push_str("<c r=\"");
    new_cell.push_str(cell);
    new_cell.push('"');
    if let Some(style) = style.as_deref() {
        new_cell.push_str(" s=\"");
        new_cell.push_str(style);
        new_cell.push('"');
    }
    match write {
        Write::Text(text) => {
            new_cell.push_str(" t=\"inlineStr\"><is><t");
            if text.trim() != text {
                new_cell.push_str(" xml:space=\"preserve\"");
            }
            new_cell.push('>');
            new_cell.push_str(&escape(text));
            new_cell.push_str("</t></is></c>");
        }
        Write::Number(number) => {
            if number.parse::<f64>().is_err() {
                return Err(format!(
                    "{path}: {number:?} is not a number, and this edit does not guess one (refused: xlsx_not_a_number)"
                ));
            }
            new_cell.push_str("><v>");
            new_cell.push_str(number);
            new_cell.push_str("</v></c>");
        }
    }

    let mut edited = String::with_capacity(xml.len() + new_cell.len());
    edited.push_str(&xml[..start]);
    edited.push_str(&new_cell);
    edited.push_str(&xml[end..]);

    let entry = entries.iter().position(|e| e.name == part).ok_or_else(|| {
        format!("{path}: the workbook names {part} but the archive does not contain it")
    })?;
    let new_bytes = replace_part(&bytes, &entries, entry, edited.as_bytes()).map_err(|e| format!("{path}: {e}"))?;
    write_atomically(path, &new_bytes)?;
    Ok(format!(
        "{path}  [cell {cell} on {sheet} rewritten, {} bytes of {part} replaced, {} other parts copied unchanged; cells that depend on it keep their cached values until the workbook recalculates]",
        edited.len(),
        entries.len() - 1
    ))
}


pub fn cell_text(path: &str, sheet: &str, cell: &str) -> Res<String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;
    let part = sheet_part(&mut pkg, sheet).map_err(|e| format!("{path}: {e}"))?;
    let xml = part_text(&mut pkg, &part).map_err(|e| format!("{path}: {e}"))?;
    let sst = shared_strings(&mut pkg).unwrap_or_default();
    let (start, end) = cell_span(&xml, cell).ok_or_else(|| {
        format!("{path}: sheet {sheet} has no cell {cell} (refused: xlsx_cell_missing)")
    })?;
    let attrs = open_tag_attrs(&xml[start..end]);
    let kind = attrs.iter().find(|(n, _)| *n == "t").map(|(_, v)| v.clone());
    cell_display(&xml[start..end], kind.as_deref(), &sst)
}


pub fn sheet_part_name(path: &str, sheet: &str) -> Res<String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;
    sheet_part(&mut pkg, sheet).map_err(|e| format!("{path}: {e}"))
}


pub fn sheet_names(path: &str) -> Res<Vec<String>> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut pkg = Package::open(&bytes, Limits::DOCUMENT).map_err(|e| format!("{path}: {e}"))?;
    let workbook = workbook_xml(&mut pkg).map_err(|e| format!("{path}: {e}"))?;
    Ok(sheet_elements(&workbook).into_iter().map(|(name, _, _)| name).collect())
}



fn workbook_xml(pkg: &mut Package) -> Result<String, String> {
    let main = pkg.main_part().map_err(|e| e.to_string())?.ok_or("the package names no workbook part")?;
    part_text(pkg, &main)
}

fn part_text(pkg: &mut Package, part: &str) -> Result<String, String> {
    let bytes = pkg.get(part).map_err(|e| e.to_string())?.ok_or_else(|| format!("the package does not contain {part}"))?;
    String::from_utf8(bytes).map_err(|_| format!("{part} is not UTF-8 text"))
}


fn sheet_part(pkg: &mut Package, sheet: &str) -> Result<String, String> {
    let workbook = workbook_xml(pkg)?;
    let sheets = sheet_elements(&workbook);
    let (_, id, _) = sheets
        .iter()
        .find(|(name, _, _)| name == sheet)
        .cloned()
        .ok_or_else(|| format!("the workbook has no sheet named {sheet} (refused: xlsx_sheet_missing)"))?;
    let rels = part_text(pkg, "xl/_rels/workbook.xml.rels").unwrap_or_default();
    let target = relationship_target(&rels, &id)
        .ok_or_else(|| format!("the workbook's relationship {id} for sheet {sheet} is missing"))?;
    let part = if target.starts_with('/') {
        target.trim_start_matches('/').to_string()
    } else {
        format!("xl/{}", target.trim_start_matches("./"))
    };
    Ok(part)
}


fn sheet_elements(workbook: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(workbook, "<sheet", at) {
        let Some(gt) = workbook[found..].find('>').map(|i| found + i + 1) else { break };
        let tag = &workbook[found..gt];
        let name = attr(tag, "name").unwrap_or_default();
        let id = attr(tag, "r:id").unwrap_or_default();
        let sheet_id = attr(tag, "sheetId").unwrap_or_default();
        out.push((name, id, sheet_id));
        at = gt;
    }
    out
}

fn relationship_target(rels: &str, id: &str) -> Option<String> {
    let mut at = 0;
    while let Some(found) = find_tag(rels, "<Relationship", at) {
        let gt = rels[found..].find('>').map(|i| found + i + 1)?;
        let tag = &rels[found..gt];
        if attr(tag, "Id").as_deref() == Some(id) {
            return attr(tag, "Target");
        }
        at = gt;
    }
    None
}



fn shared_strings(pkg: &mut Package) -> Option<Vec<String>> {
    let xml = part_text(pkg, "xl/sharedStrings.xml").ok()?;
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(&xml, "<si", at) {
        let gt = xml[found..].find('>').map(|i| found + i + 1)?;
        if xml[found..gt].ends_with("/>") {
            out.push(String::new());
            at = gt;
            continue;
        }
        let close = xml[gt..].find("</si>").map(|i| gt + i)?;
        out.push(text_of(&xml[gt..close]));
        at = close + "</si>".len();
    }
    Some(out)
}





fn date_style_indexes(pkg: &mut Package) -> Vec<String> {
    let Ok(xml) = part_text(pkg, "xl/styles.xml") else { return Vec::new() };
    let mut custom_dates: Vec<String> = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(&xml, "<numFmt", at) {
        let Some(gt) = xml[found..].find('>').map(|i| found + i + 1) else { break };
        let tag = &xml[found..gt];
        if let (Some(id), Some(code)) = (attr(tag, "numFmtId"), attr(tag, "formatCode")) {
            if looks_like_date(&code) {
                custom_dates.push(id);
            }
        }
        at = gt;
    }
    let mut out = Vec::new();
    let Some(start) = find_tag(&xml, "<cellXfs", 0) else { return out };
    let Some(close) = xml[start..].find("</cellXfs>").map(|i| start + i) else { return out };
    let block = &xml[start..close];
    let mut at = 0;
    let mut index = 0usize;
    while let Some(found) = find_tag(block, "<xf", at) {
        let Some(gt) = block[found..].find('>').map(|i| found + i + 1) else { break };
        if !block[found..gt].ends_with("/>") {
            
            let Some(end) = block[gt..].find("</xf>").map(|i| gt + i + 6) else { break };
            at = end;
        } else {
            at = gt;
        }
        let tag = &block[found..gt];
        let id = attr(tag, "numFmtId").unwrap_or_else(|| "0".to_string());
        let builtin = matches!(id.as_str(), "14" | "15" | "16" | "17" | "18" | "19" | "20" | "21" | "22" | "45" | "46" | "47");
        if builtin || custom_dates.contains(&id) {
            out.push(index.to_string());
        }
        index += 1;
    }
    out
}

fn looks_like_date(code: &str) -> bool {
    let mut in_quotes = false;
    let mut in_brackets = false;
    for c in code.chars() {
        match c {
            '"' => in_quotes = !in_quotes,
            '[' => in_brackets = true,
            ']' => in_brackets = false,
            'y' | 'Y' | 'd' | 'D' if !in_quotes && !in_brackets => return true,
            'm' | 'M' if !in_quotes && !in_brackets => return true,
            'h' | 'H' | 's' | 'S' if !in_quotes && !in_brackets => return true,
            _ => {}
        }
    }
    false
}




fn cell_span(xml: &str, cell: &str) -> Option<(usize, usize)> {
    let needle = format!("r=\"{cell}\"");
    let mut at = 0;
    while let Some(found) = xml[at..].find(&needle).map(|i| at + i) {
        
        let open = xml[..found].rfind('<')?;
        let tag_name = &xml[open + 1..found];
        let name = tag_name.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        if name == "c" || name.ends_with(":c") {
            let gt = found + xml[found..].find('>')? + 1;
            if xml[open..gt].ends_with("/>") {
                return Some((open, gt));
            }
            
            let close_tag = if let Some((prefix, _)) = name.rsplit_once(':') {
                format!("</{prefix}:c>")
            } else {
                "</c>".to_string()
            };
            let close = xml[gt..].find(&close_tag).map(|i| gt + i)?;
            return Some((open, close + close_tag.len()));
        }
        at = found + needle.len();
    }
    None
}


fn open_tag_attrs(element: &str) -> Vec<(String, String)> {
    let gt = element.find('>').map(|i| i + 1).unwrap_or(element.len());
    let tag = &element[..gt];
    let mut out = Vec::new();
    let bytes: Vec<char> = tag.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_whitespace() {
            let start = i;
            while i < bytes.len() && bytes[i].is_whitespace() {
                i += 1;
            }
            let name_start = i;
            while i < bytes.len() && bytes[i] != '=' && !bytes[i].is_whitespace() && bytes[i] != '>' && bytes[i] != '/' {
                i += 1;
            }
            let name: String = bytes[name_start..i].iter().collect();
            if i < bytes.len() && bytes[i] == '=' {
                i += 1;
                if i < bytes.len() && bytes[i] == '"' {
                    i += 1;
                    let value_start = i;
                    while i < bytes.len() && bytes[i] != '"' {
                        i += 1;
                    }
                    let value: String = bytes[value_start..i].iter().collect();
                    if i < bytes.len() {
                        i += 1;
                    }
                    if !name.is_empty() {
                        out.push((name, value));
                    }
                    continue;
                }
            }
            let _ = start;
        } else {
            i += 1;
        }
    }
    out
}


fn cell_display(element: &str, kind: Option<&str>, sst: &[String]) -> Result<String, String> {
    match kind {
        Some("s") => {
            let index: usize = value_of(element, "<v")
                .and_then(|v| v.trim().parse().ok())
                .ok_or("the cell points at a shared string but carries no index")?;
            let entry = sst.get(index).ok_or_else(|| {
                format!("the cell points at shared string {index}, which the table does not hold (refused: xlsx_shared_string)")
            })?;
            if entry.contains('\u{0}') {
                return Err("the shared string is not readable text".to_string());
            }
            Ok(entry.clone())
        }
        Some("inlineStr") => Ok(text_of(element)),
        Some("str") => Ok(value_of(element, "<v").unwrap_or_default()),
        _ => Ok(value_of(element, "<v").unwrap_or_default()),
    }
}


fn text_of(fragment: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some(found) = find_tag(fragment, "<t", at) {
        let Some(gt) = fragment[found..].find('>').map(|i| found + i + 1) else { break };
        if fragment[found..gt].ends_with("/>") {
            at = gt;
            continue;
        }
        let Some(close) = fragment[gt..].find("</t>").map(|i| gt + i) else { break };
        out.push_str(&unescape(&fragment[gt..close]));
        at = close + "</t>".len();
    }
    out
}

fn value_of(fragment: &str, open: &str) -> Option<String> {
    let found = find_tag(fragment, open, 0)?;
    let gt = found + fragment[found..].find('>')? + 1;
    let close = fragment[gt..].find("</")? + gt;
    Some(unescape(&fragment[gt..close]))
}


fn merge_covering(xml: &str, cell: &str) -> Option<String> {
    let start = find_tag(xml, "<mergeCells", 0)?;
    let close = xml[start..].find("</mergeCells>").map(|i| start + i)?;
    let block = &xml[start..close];
    let (col, row) = cell_position(cell)?;
    let mut at = 0;
    while let Some(found) = find_tag(block, "<mergeCell", at) {
        let gt = block[found..].find('>').map(|i| found + i + 1)?;
        if let Some(range) = attr(&block[found..gt], "ref") {
            if let Some((c1, r1, c2, r2)) = range_bounds(&range) {
                let inside = col >= c1 && col <= c2 && row >= r1 && row <= r2;
                let anchor = col == c1 && row == r1;
                if inside && !anchor {
                    return Some(range);
                }
            }
        }
        at = gt;
    }
    None
}

fn range_bounds(range: &str) -> Option<(u32, u32, u32, u32)> {
    let (a, b) = range.split_once(':')?;
    let (c1, r1) = cell_position(a)?;
    let (c2, r2) = cell_position(b)?;
    Some((c1.min(c2), r1.min(r2), c1.max(c2), r1.max(r2)))
}


fn cell_position(cell: &str) -> Option<(u32, u32)> {
    let mut col = 0u32;
    let mut row = 0u32;
    let mut seen_digit = false;
    for c in cell.chars() {
        if let Some(d) = c.to_digit(10) {
            seen_digit = true;
            row = row * 10 + d;
        } else if c.is_ascii_alphabetic() && !seen_digit {
            col = col * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
        } else {
            return None;
        }
    }
    if col == 0 || row == 0 {
        return None;
    }
    Some((col, row))
}










fn referenced_by(pkg: &mut Package, sheet: &str, cell: &str) -> Option<(String, String)> {
    let (col, row) = cell_position(cell)?;
    let target_part = sheet_part(pkg, sheet).ok()?;

    
    let names = defined_names(pkg);
    let workbook = workbook_xml(pkg).ok()?;
    let sheets = sheet_elements(&workbook);
    let parts: Vec<(String, String)> = sheets.iter().filter_map(|(name, _, _)| {
        sheet_part(pkg, name).ok().map(|part| (name.clone(), part))
    }).collect();

    for (name, _, _) in &sheets {
        let Ok(part) = sheet_part(pkg, name) else { continue };
        let Ok(xml) = part_text(pkg, &part) else { continue };
        let mut at = 0;
        while let Some(found) = find_tag(&xml, "<f", at) {
            let Some(gt) = xml[found..].find('>').map(|i| found + i + 1) else { break };
            if xml[found..gt].ends_with("/>") {
                at = gt;
                continue;
            }
            let Some(close) = xml[gt..].find("</f>").map(|i| gt + i) else { break };
            let formula = &xml[gt..close];
            at = close + 4;
            
            let holder = match xml[..found].rfind("<c ") {
                Some(open) => attr(&xml[open..], "r").unwrap_or_default(),
                None => String::new(),
            };
            for token in tokens(formula) {
                if token_hits(&token, name, &part, &target_part, col, row, &names, &parts) {
                    return Some((holder, name.clone()));
                }
            }
        }
    }
    None
}


fn defined_names(pkg: &mut Package) -> Vec<(String, String)> {
    let Ok(workbook) = workbook_xml(pkg) else { return Vec::new() };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = find_tag(&workbook, "<definedName", at) {
        let Some(gt) = workbook[found..].find('>').map(|i| found + i + 1) else { break };
        let tag = &workbook[found..gt];
        let Some(name) = attr(tag, "name") else { at = gt; continue };
        let Some(close) = workbook[gt..].find("</definedName>").map(|i| gt + i) else { break };
        let refers = workbook[gt..close].to_string();
        out.push((name, refers));
        at = close + 14;
    }
    out
}


fn tokens(formula: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in formula.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '$' | '!' | ':' | '\'' | '.' | '_') {
            current.push(c);
        } else {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}


fn token_hits(
    token: &str,
    formula_sheet: &str,
    formula_part: &str,
    target_part: &str,
    col: u32,
    row: u32,
    names: &[(String, String)],
    parts: &[(String, String)],
) -> bool {
    
    if let Some((_, refers)) = names.iter().find(|(n, _)| n.eq_ignore_ascii_case(token)) {
        return refers
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .any(|t| token_hits(t, formula_sheet, formula_part, target_part, col, row, &[], parts));
    }
    let (sheet_name, reference) = match token.rsplit_once('!') {
        Some((prefix, rest)) => (Some(prefix.trim_matches('\'')), rest),
        None => (None, token),
    };
    let this_sheet = match sheet_name {
        Some(name) => {
            
            sheet_name_matches(name, formula_sheet, formula_part, target_part, parts)
        }
        None => formula_part == target_part,
    };
    if !this_sheet {
        return false;
    }
    let reference = reference.replace('$', "");
    if let Some((a, b)) = reference.split_once(':') {
        if let (Some((c1, r1)), Some((c2, r2))) = (cell_position(a), cell_position(b)) {
            return col >= c1.min(c2) && col <= c1.max(c2) && row >= r1.min(r2) && row <= r1.max(r2);
        }
        return false;
    }
    matches!(cell_position(&reference), Some((c, r)) if c == col && r == row)
}




fn sheet_name_matches(prefix: &str, formula_sheet: &str, formula_part: &str, target_part: &str, parts: &[(String, String)]) -> bool {
    if prefix.eq_ignore_ascii_case(formula_sheet) && formula_part == target_part {
        return true;
    }
    parts.iter().any(|(name, part)| name.eq_ignore_ascii_case(prefix) && part == target_part)
}



fn find_tag(haystack: &str, tag: &str, from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(rest) = haystack.get(at..) {
        let Some(found) = rest.find(tag).map(|i| at + i) else { break };
        let after = haystack.get(found + tag.len()..).and_then(|rest| rest.chars().next());
        let boundary = match after {
            Some(c) => c.is_whitespace() || c == '>' || c == '/',
            None => true,
        };
        if boundary {
            return Some(found);
        }
        at = (found + tag.len()).min(haystack.len());
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')? + at;
    Some(unescape(&tag[at..end]))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}





fn write_atomically(path: &str, bytes: &[u8]) -> Res<()> {
    use std::io::Write;
    let target = std::path::Path::new(path);
    let dir = target.parent().unwrap_or_else(|| std::path::Path::new("."));
    let name = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workbook.xlsx".to_string());
    let tmp = dir.join(format!(".{name}.sigha-{}.tmp", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, target)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{path}: cannot write the edited workbook: {e}"));
    }
    Ok(())
}
