







use crate::model::{Block, Doc};


pub fn delimiter_for(ext: &str) -> u8 {
    if ext.eq_ignore_ascii_case("tsv") { b'\t' } else { b',' }
}


pub fn read(bytes: &[u8], delimiter: u8) -> Doc {
    read_text(&decode(bytes), delimiter)
}


pub fn read_text(text: &str, delimiter: u8) -> Doc {
    let rows = parse(text, delimiter);
    if rows.is_empty() {
        return Doc::default();
    }
    
    
    
    
    
    
    
    Doc { title: None, blocks: vec![Block::table(None, rows)], date1904: false }
}



fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        
        
        Err(_) => crate::repair::text_of_bytes(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned()),
    }
}


pub fn parse(text: &str, delimiter: u8) -> Vec<Vec<String>> {
    let bytes = text.as_bytes();
    let delimiter = char::from(delimiter);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut i = 0;
    let mut saw_anything = false;
    while let Some(&b) = bytes.get(i) {
        let c = char::from(b);
        if quoted {
            match c {
                '"' => {
                    if bytes.get(i + 1) == Some(&b'"') {
                        field.push('"');
                        i += 2;
                        continue;
                    }
                    quoted = false;
                    i += 1;
                }
                _ => {
                    
                    
                    let rest = text.get(i..).unwrap_or("");
                    let mut chars = rest.chars();
                    match chars.next() {
                        Some(ch) => {
                            field.push(ch);
                            i += ch.len_utf8();
                        }
                        None => break,
                    }
                }
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => {
                quoted = true;
                saw_anything = true;
                i += 1;
            }
            '\r' => i += 1,
            '\n' => {
                
                if saw_anything || !field.is_empty() || !row.is_empty() {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                saw_anything = false;
                i += 1;
            }
            c if c == delimiter => {
                row.push(std::mem::take(&mut field));
                saw_anything = true;
                i += 1;
            }
            _ => {
                let rest = text.get(i..).unwrap_or("");
                match rest.chars().next() {
                    Some(ch) => {
                        field.push(ch);
                        i += ch.len_utf8();
                        saw_anything = true;
                    }
                    None => break,
                }
            }
        }
    }
    if saw_anything || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

