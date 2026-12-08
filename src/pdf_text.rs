








use crate::script;
use crate::util::Res;
use crate::pdf_access::{self as acc, Oid};
use crate::formats::pdf::{Dict, Obj, Page as RawPage, Pdf};
use std::collections::HashMap;

use crate::core::glyph_data;



#[derive(Debug, Clone)]
pub(crate) enum Tok {
    Num(f32),
    Str(Vec<u8>),
    Name(String),
    Arr(Vec<Tok>),
    Op(String),
}







pub(crate) fn tokenize(data: &[u8]) -> Vec<Tok> {
    tokenize_at(data, 0).unwrap_or_default()
}








pub(crate) fn try_tokenize(data: &[u8]) -> Result<Vec<Tok>, crate::formats::Error> {
    tokenize_at(data, 0)
}

fn tokenize_at(data: &[u8], depth: usize) -> Result<Vec<Tok>, crate::formats::Error> {
    if depth > crate::formats::pdf::MAX_DEPTH {
        return Err(crate::formats::Error::Limit {
            what: "content-stream array nesting",
            limit: crate::formats::pdf::MAX_DEPTH as u64,
        });
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    let n = data.len();
    while i < n {
        let c = data[i];
        match c {
            b'%' => {
                while i < n && data[i] != b'\n' && data[i] != b'\r' {
                    i += 1;
                }
            }
            b' ' | b'\n' | b'\r' | b'\t' | 0x0c | 0x00 => i += 1,
            b'(' => {
                let (s, ni) = read_literal_string(data, i);
                out.push(Tok::Str(s));
                i = ni;
            }
            b'<' => {
                if i + 1 < n && data[i + 1] == b'<' {
                    
                    i += 2;
                    let mut depth = 1;
                    while i < n && depth > 0 {
                        if i + 1 < n && data[i] == b'<' && data[i + 1] == b'<' {
                            depth += 1;
                            i += 2;
                        } else if i + 1 < n && data[i] == b'>' && data[i + 1] == b'>' {
                            depth -= 1;
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                } else {
                    let (s, ni) = read_hex_string(data, i);
                    out.push(Tok::Str(s));
                    i = ni;
                }
            }
            b'[' => {
                let (arr, ni) = read_array(data, i, depth)?;
                out.push(Tok::Arr(arr));
                i = ni;
            }
            b']' | b'>' | b')' | b'{' | b'}' => i += 1,
            b'/' => {
                let start = i + 1;
                let mut j = start;
                while j < n && !is_delim(data[j]) {
                    j += 1;
                }
                let name = String::from_utf8_lossy(&data[start..j]).to_string();
                out.push(Tok::Name(name));
                i = j;
            }
            _ => {
                let start = i;
                let mut j = i;
                while j < n && !is_delim(data[j]) {
                    j += 1;
                }
                if j == start {
                    i += 1;
                    continue;
                }
                let word = &data[start..j];
                if let Ok(v) = std::str::from_utf8(word).unwrap_or("").parse::<f32>() {
                    out.push(Tok::Num(v));
                } else {
                    out.push(Tok::Op(String::from_utf8_lossy(word).to_string()));
                }
                i = j;
            }
        }
    }
    Ok(out)
}

fn is_delim(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\n' | b'\r' | b'\t' | 0x0c | 0x00 | b'(' | b')' | b'<' | b'>' | b'[' | b']'
            | b'{' | b'}' | b'/' | b'%'
    )
}

fn read_literal_string(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut i = start + 1;
    let n = data.len();
    let mut depth = 1;
    while i < n {
        let c = data[i];
        match c {
            b'\\' => {
                i += 1;
                if i >= n {
                    break;
                }
                match data[i] {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'(' => out.push(b'('),
                    b')' => out.push(b')'),
                    b'\\' => out.push(b'\\'),
                    b'\n' => {}
                    b'\r' => {}
                    d if d.is_ascii_digit() => {
                        let mut v = 0u32;
                        let mut k = 0;
                        while k < 3 && i < n && data[i].is_ascii_digit() {
                            v = v * 8 + (data[i] - b'0') as u32;
                            i += 1;
                            k += 1;
                        }
                        out.push((v & 0xff) as u8);
                        continue;
                    }
                    other => out.push(other),
                }
                i += 1;
            }
            b'(' => {
                depth += 1;
                out.push(c);
                i += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    i += 1;
                    break;
                }
                out.push(c);
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    (out, i)
}

fn read_hex_string(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut i = start + 1;
    let n = data.len();
    let mut digits = Vec::new();
    while i < n && data[i] != b'>' {
        let c = data[i];
        if c.is_ascii_hexdigit() {
            digits.push(c);
        }
        i += 1;
    }
    i = (i + 1).min(n);
    if digits.len() % 2 == 1 {
        digits.push(b'0');
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k + 1 < digits.len() {
        let hi = (digits[k] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (digits[k + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push(hi * 16 + lo);
        k += 2;
    }
    (out, i)
}

fn read_array(
    data: &[u8],
    start: usize,
    depth: usize,
) -> Result<(Vec<Tok>, usize), crate::formats::Error> {
    
    let mut i = start + 1;
    let n = data.len();
    
    
    let mut inner_start = i;
    let mut end = n;
    while i < n {
        match data[i] {
            b']' => {
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            b'(' => {
                let (_s, ni) = read_literal_string(data, i);
                i = ni;
                continue;
            }
            b'<' => {
                if i + 1 < n && data[i + 1] == b'<' {
                    
                    let mut j = i + 2;
                    let mut d = 1;
                    while j < n && d > 0 {
                        if j + 1 < n && data[j] == b'<' && data[j + 1] == b'<' {
                            d += 1;
                            j += 2;
                        } else if j + 1 < n && data[j] == b'>' && data[j + 1] == b'>' {
                            d -= 1;
                            j += 2;
                        } else {
                            j += 1;
                        }
                    }
                    i = j;
                    continue;
                }
                let (_s, ni) = read_hex_string(data, i);
                i = ni;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    let toks = tokenize_at(&data[inner_start..end], depth + 1)?;
    inner_start = 0;
    let _ = inner_start;
    Ok((toks, (end + 1).min(n)))
}



pub(crate) struct Decoder {
    two_byte: bool,
    to_unicode: HashMap<u32, String>,
    simple: Vec<Option<char>>,
    widths: HashMap<u32, f32>,
    default_width: f32,
    vertical: bool,
    
    stated_encoding: bool,
    
    embedded: bool,
}

impl Decoder {
    fn empty() -> Decoder {
        Decoder {
            two_byte: false,
            to_unicode: HashMap::new(),
            simple: Vec::new(),
            widths: HashMap::new(),
            default_width: 500.0,
            vertical: false,
            stated_encoding: false,
            embedded: false,
        }
    }

    fn decode(&self, bytes: &[u8]) -> String {
        let mut out = String::new();
        if self.two_byte {
            let mut i = 0;
            while i + 1 < bytes.len() {
                let code = ((bytes[i] as u32) << 8) | bytes[i + 1] as u32;
                if let Some(s) = self.to_unicode.get(&code) {
                    push_glyph_text(&mut out, s);
                }
                i += 2;
            }
        } else {
            for &b in bytes {
                let code = b as u32;
                if let Some(s) = self.to_unicode.get(&code) {
                    push_glyph_text(&mut out, s);
                } else if let Some(Some(c)) = self.simple.get(code as usize) {
                    push_expanded(&mut out, *c);
                } else if let Some(c) = win_ansi(code as u8) {
                    out.push(c);
                }
            }
        }
        out
    }

    
    
    
    
    pub(crate) fn glyphs(&self, bytes: &[u8]) -> Vec<(String, f32)> {
        let mut out = Vec::new();
        if self.two_byte {
            let mut i = 0;
            while i + 1 < bytes.len() {
                let code = ((bytes[i] as u32) << 8) | bytes[i + 1] as u32;
                
                
                
                
                
                
                let text = self.to_unicode.get(&code).cloned().unwrap_or_default();
                let w = self.widths.get(&code).copied().unwrap_or(self.default_width);
                out.push((text, w));
                i += 2;
            }
        } else {
            for &b in bytes {
                let code = b as u32;
                let text = self
                    .to_unicode
                    .get(&code)
                    .cloned()
                    .or_else(|| self.simple.get(code as usize).copied().flatten().map(|c| c.to_string()))
                    .or_else(|| win_ansi(b).map(|c| c.to_string()))
                    .unwrap_or_default();
                let w = self.widths.get(&code).copied().unwrap_or(self.default_width);
                out.push((text, w));
            }
        }
        out
    }

    
    
    
    
    
    
    
    
    
    
    
    
    
    
    pub(crate) fn drawn(&self, bytes: &[u8]) -> (Vec<(u32, Option<char>, f32)>, Option<String>) {
        let codes = self.glyph_chars(bytes);
        
        
        
        
        let cid_text = if self.two_byte {
            Some(self.glyphs(bytes).iter().map(|(s, _)| s.as_str()).collect::<String>())
        } else {
            None
        };
        (codes, cid_text)
    }

    fn glyph_chars(&self, bytes: &[u8]) -> Vec<(u32, Option<char>, f32)> {
        let mut out = Vec::new();
        if self.two_byte {
            let mut i = 0;
            while i + 1 < bytes.len() {
                let code = ((bytes[i] as u32) << 8) | bytes[i + 1] as u32;
                let w = self.widths.get(&code).copied().unwrap_or(self.default_width);
                
                
                
                let c = self.to_unicode.get(&code).and_then(|s| s.chars().next());
                out.push((code, c, w));
                i += 2;
            }
        } else {
            for &b in bytes {
                let code = b as u32;
                
                
                
                
                
                
                
                
                let c = if self.stated_encoding || !self.embedded {
                    self.simple.get(code as usize).copied().flatten()
                } else {
                    self.to_unicode
                        .get(&code)
                        .and_then(|s| s.chars().next())
                        .or_else(|| self.simple.get(code as usize).copied().flatten())
                };
                let w = self.widths.get(&code).copied().unwrap_or(self.default_width);
                out.push((code, c, w));
            }
        }
        out
    }

    fn advance(&self, bytes: &[u8], size: f32) -> f32 {
        let mut w = 0.0f32;
        if self.two_byte {
            let mut i = 0;
            while i + 1 < bytes.len() {
                let code = ((bytes[i] as u32) << 8) | bytes[i + 1] as u32;
                w += self
                    .widths
                    .get(&code)
                    .copied()
                    .unwrap_or(self.default_width);
                i += 2;
            }
        } else {
            for &b in bytes {
                w += self
                    .widths
                    .get(&(b as u32))
                    .copied()
                    .unwrap_or(self.default_width);
            }
        }
        w * size / 1000.0
    }

    
    
    
    
    
    fn advance_spaced(&self, bytes: &[u8], size: f32, char_space: f32, word_space: f32) -> f32 {
        let (glyphs, spaces) = if self.two_byte {
            let mut glyphs = 0usize;
            let mut spaces = 0usize;
            let mut i = 0;
            while i + 1 < bytes.len() {
                if ((bytes[i] as u32) << 8) | bytes[i + 1] as u32 == 32 {
                    spaces += 1;
                }
                glyphs += 1;
                i += 2;
            }
            (glyphs, spaces)
        } else {
            (bytes.len(), bytes.iter().filter(|b| **b == 32).count())
        };
        self.advance(bytes, size) + glyphs as f32 * char_space + spaces as f32 * word_space
    }
}



fn push_expanded(out: &mut String, c: char) {
    match c {
        '\u{FB00}' => out.push_str("ff"),
        '\u{FB01}' => out.push_str("fi"),
        '\u{FB02}' => out.push_str("fl"),
        '\u{FB03}' => out.push_str("ffi"),
        '\u{FB04}' => out.push_str("ffl"),
        '\u{FB05}' | '\u{FB06}' => out.push_str("st"),
        _ => out.push(c),
    }
}

fn win_ansi(b: u8) -> Option<char> {
    match b {
        0x20..=0x7e => Some(b as char),
        0xa0..=0xff => char::from_u32(b as u32),
        0x80 => Some('\u{20ac}'),
        0x82 => Some('\u{201a}'),
        0x83 => Some('\u{0192}'),
        0x84 => Some('\u{201e}'),
        0x85 => Some('\u{2026}'),
        0x86 => Some('\u{2020}'),
        0x87 => Some('\u{2021}'),
        0x88 => Some('\u{02c6}'),
        0x89 => Some('\u{2030}'),
        0x8a => Some('\u{0160}'),
        0x8b => Some('\u{2039}'),
        0x8c => Some('\u{0152}'),
        0x8e => Some('\u{017d}'),
        0x91 => Some('\u{2018}'),
        0x92 => Some('\u{2019}'),
        0x93 => Some('\u{201c}'),
        0x94 => Some('\u{201d}'),
        0x95 => Some('\u{2022}'),
        0x96 => Some('\u{2013}'),
        0x97 => Some('\u{2014}'),
        0x98 => Some('\u{02dc}'),
        0x99 => Some('\u{2122}'),
        0x9a => Some('\u{0161}'),
        0x9b => Some('\u{203a}'),
        0x9c => Some('\u{0153}'),
        0x9e => Some('\u{017e}'),
        0x9f => Some('\u{0178}'),
        _ => None,
    }
}




const MAX_CMAP_RANGE: u32 = 65_536;

fn parse_to_unicode(data: &[u8]) -> HashMap<u32, String> {
    let text = String::from_utf8_lossy(data).to_string();
    let mut map = HashMap::new();
    let mut i = 0usize;
    while let Some(pos) = text[i..].find("beginbfchar") {
        let start = i + pos + "beginbfchar".len();
        let end = match text[start..].find("endbfchar") {
            Some(e) => start + e,
            None => break,
        };
        let body = &text[start..end];
        let hexes: Vec<String> = scan_hex_groups(body);
        let mut k = 0;
        while k + 1 < hexes.len() {
            if let Some(code) = hex_to_u32(&hexes[k]) {
                map.insert(code, hex_to_utf16(&hexes[k + 1]));
            }
            k += 2;
        }
        i = end;
    }
    let mut i = 0usize;
    while let Some(pos) = text[i..].find("beginbfrange") {
        let start = i + pos + "beginbfrange".len();
        let end = match text[start..].find("endbfrange") {
            Some(e) => start + e,
            None => break,
        };
        let body = &text[start..end];
        
        let mut j = 0usize;
        let chars: Vec<char> = body.chars().collect();
        while j < chars.len() {
            if chars[j] == '<' {
                let (lo, nj) = read_hex_string_at(&chars, j);
                j = nj;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j >= chars.len() || chars[j] != '<' {
                    continue;
                }
                let (hi, nj) = read_hex_string_at(&chars, j);
                j = nj;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                let lo_n = hex_to_u32(&to_hex(&lo)).unwrap_or(0);
                let hi_n = hex_to_u32(&to_hex(&hi)).unwrap_or(0);
                if j < chars.len() && chars[j] == '[' {
                    j += 1;
                    let mut code = lo_n;
                    while j < chars.len() && chars[j] != ']' {
                        if chars[j] == '<' {
                            let (d, nj) = read_hex_string_at(&chars, j);
                            j = nj;
                            map.insert(code, hex_to_utf16(&to_hex(&d)));
                            code += 1;
                        } else {
                            j += 1;
                        }
                    }
                } else if j < chars.len() && chars[j] == '<' {
                    let (d, nj) = read_hex_string_at(&chars, j);
                    j = nj;
                    let base = hex_to_utf16(&to_hex(&d));
                    let first = base.chars().next().unwrap_or('\u{0}');
                    
                    
                    
                    
                    
                    let last = hi_n.min(lo_n.saturating_add(MAX_CMAP_RANGE - 1));
                    for (k, code) in (lo_n..=last).enumerate() {
                        let c = char::from_u32(first as u32 + k as u32).unwrap_or(first);
                        map.insert(code, c.to_string());
                    }
                }
            } else {
                j += 1;
            }
        }
        i = end;
    }
    map
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02X}", x)).collect()
}

fn read_hex_string_at(chars: &[char], start: usize) -> (Vec<u8>, usize) {
    let mut i = start + 1;
    let mut digits: Vec<char> = Vec::new();
    while i < chars.len() && chars[i] != '>' {
        if chars[i].is_ascii_hexdigit() {
            digits.push(chars[i]);
        }
        i += 1;
    }
    if digits.len() % 2 == 1 {
        digits.push('0');
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k + 1 < digits.len() {
        let hi = digits[k].to_digit(16).unwrap_or(0) as u8;
        let lo = digits[k + 1].to_digit(16).unwrap_or(0) as u8;
        out.push(hi * 16 + lo);
        k += 2;
    }
    (out, (i + 1).min(chars.len()))
}

fn scan_hex_groups(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut inside = false;
    for c in s.chars() {
        if c == '<' {
            inside = true;
            cur.clear();
        } else if c == '>' && inside {
            inside = false;
            out.push(cur.clone());
        } else if inside {
            cur.push(c);
        }
    }
    out
}

fn hex_to_u32(h: &str) -> Option<u32> {
    let h: String = h.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if h.is_empty() {
        return None;
    }
    u32::from_str_radix(&h, 16).ok()
}

fn hex_to_utf16(h: &str) -> String {
    let clean: String = h.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut bytes = Vec::new();
    let cs: Vec<char> = clean.chars().collect();
    let mut i = 0;
    while i + 1 < cs.len() {
        let hi = cs[i].to_digit(16).unwrap_or(0) as u8;
        let lo = cs[i + 1].to_digit(16).unwrap_or(0) as u8;
        bytes.push(hi * 16 + lo);
        i += 2;
    }
    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>().0.iter()
        .map(|c| ((c[0] as u16) << 8) | c[1] as u16)
        .collect();
    String::from_utf16_lossy(&units)
}






pub(crate) fn has_embedded_program(doc: &Pdf, id: Oid) -> bool {
    let Some(d) = acc::dict_at(doc, id) else { return false };
    let fd = match d.get("FontDescriptor") {
        Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
        Some(Obj::Dict(x)) => Some(x.clone()),
        _ => None,
    };
    let Some(fd) = fd else { return false };
    fd.get("FontFile2").is_some() || fd.get("FontFile3").is_some() || fd.get("FontFile").is_some()
}

pub(crate) fn embedded_simple_face(doc: &Pdf, id: Oid) -> Option<crate::core::font::Font> {
    let d = acc::dict_at(doc, id)?;
    let subtype = d.name("Subtype")?;
    
    
    
    if subtype != "TrueType" && subtype != "Type1" {
        return None;
    }
    let fd = match d.get("FontDescriptor")? {
        Obj::Ref(n, g) => acc::dict_at(doc, (*n, *g))?,
        Obj::Dict(x) => x.clone(),
        _ => return None,
    };
    if let Some(ff) = fd.get("FontFile2") {
        let st = acc::stream_at(doc, acc::oid(ff)?)?;
        return crate::core::font::Font::parse(&acc::data_or_raw(doc, &st)).ok();
    }
    let ff = fd.get("FontFile3")?;
    let st = acc::stream_at(doc, acc::oid(ff)?)?;
    if st.dict.name("Subtype")? != "OpenType" {
        return None;
    }
    crate::core::font::Font::parse(&acc::data_or_raw(doc, &st)).ok()
}







pub(crate) struct SimpleCff {
    pub program: crate::core::cff::Program,
    
    pub data: Vec<u8>,
    
    
    pub code_to_gid: Vec<Option<u16>>,
}

pub(crate) fn embedded_simple_cff(doc: &Pdf, id: Oid) -> Option<SimpleCff> {
    let d = acc::dict_at(doc, id)?;
    let fd = match d.get("FontDescriptor")? {
        Obj::Ref(n, g) => acc::dict_at(doc, (*n, *g))?,
        Obj::Dict(x) => x.clone(),
        _ => return None,
    };
    let ff = acc::oid(fd.get("FontFile3")?)?;
    let st = acc::stream_at(doc, ff)?;
    if st.dict.name("Subtype")? != "Type1C" {
        return None;
    }
    let data = acc::data_or_raw(doc, &st);
    let program = crate::core::cff::Program::parse(&data)?;
    if program.is_cid() {
        return None;
    }
    let code_to_gid = crate::formats::pdf_cff::simple_code_to_gid(doc, &d, &data)?;
    Some(SimpleCff { program, data, code_to_gid })
}









fn type3_declared_widths(doc: &Pdf, dict: &Dict) -> Vec<(u32, f32)> {
    let mut out = Vec::new();
    let deref = |o: &Obj| -> Obj {
        match o {
            Obj::Ref(n, g) => acc::object(doc, (*n, *g)).unwrap_or(Obj::Null),
            other => other.clone(),
        }
    };
    let procs = match dict.get("CharProcs").map(|o| deref(o)) {
        Some(Obj::Dict(d)) => d,
        _ => return out,
    };
    let mut codes: Vec<(String, u32)> = Vec::new();
    if let Some(Obj::Dict(ed)) = dict.get("Encoding").map(|o| deref(o)) {
        if let Some(Obj::Array(arr)) = ed.get("Differences").map(|o| deref(o)) {
            let mut code = 0u32;
            for t in &arr {
                let t = deref(t);
                match &t {
                    Obj::Int(i) => code = (*i).max(0) as u32,
                    Obj::Name(nm) => {
                        if code < 256 {
                            codes.push((nm.clone(), code));
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    for (name, code) in codes {
        let Some(pid) = procs.entries().find(|(k, _)| *k == name).and_then(|(_, v)| acc::oid(v)) else {
            continue;
        };
        let Some(st) = acc::stream_at(doc, pid) else { continue };
        let Ok(toks) = try_tokenize(&acc::data_or_raw(doc, &st)) else { continue };
        let mut nums: Vec<f32> = Vec::new();
        for t in &toks {
            match t {
                Tok::Num(n) => nums.push(*n),
                Tok::Op(op) if op == "d0" || op == "d1" => {
                    
                    if let Some(w) = nums.first() {
                        out.push((code, *w));
                    }
                    break;
                }
                _ => nums.clear(),
            }
        }
    }
    out
}

pub(crate) fn build_decoder(doc: &Pdf, id: Oid) -> Decoder {
    let mut d = Decoder::empty();
    let dict = match acc::dict_at(doc, id) {
        Some(d) => d,
        None => return d,
    };
    let subtype = dict.name("Subtype").unwrap_or_default().to_string();

    if subtype == "Type0" {
        d.two_byte = true;
        if let Some(e) = dict.name("Encoding") {
            if e.contains('V') {
                d.vertical = true;
            }
        }
        if let Some(arr) = dict.array("DescendantFonts") {
            if let Some(first) = arr.first() {
                if let Some(cid_id) = acc::oid(first) {
                    if let Some(cid) = acc::dict_at(doc, cid_id) {
                        if let Some(dw) = cid.get("DW").and_then(acc::num) {
                            d.default_width = dw;
                        }
                        if let Some(w) = cid.array("W") {
                            parse_cid_widths(w, &mut d.widths);
                        }
                    }
                }
            }
        }
    } else {
        
        if let Some(fc) = dict.get("FirstChar").and_then(int_of) {
            
            
            
            
            
            let widths = match dict.get("Widths") {
                Some(Obj::Array(a)) => Some(a.clone()),
                Some(Obj::Ref(n, g)) => match acc::object(doc, (*n, *g)) {
                    Some(Obj::Array(a)) => Some(a),
                    _ => None,
                },
                _ => None,
            };
            if let Some(ws) = widths {
                for (i, w) in ws.iter().enumerate() {
                    if let Some(v) = acc::num(w) {
                        d.widths.insert((fc as u32) + i as u32, v);
                    }
                }
            }
        }
        
        
        
        
        if d.widths.is_empty() {
            if let Some(cff) = embedded_simple_cff(doc, id) {
                for (code, gid) in cff.code_to_gid.iter().enumerate() {
                    if let Some(gid) = gid {
                        if let Some(w) = cff.program.advance(usize::from(*gid), &cff.data) {
                            d.widths.insert(code as u32, w as f32);
                        }
                    }
                }
            }
        }
        let is_type3 = subtype == "Type3";
        let is_truetype = subtype == "TrueType";
        d.stated_encoding = dict.get("Encoding").is_some();
        d.embedded = has_embedded_program(doc, id);
        let mut table = base_table(if is_truetype { "WinAnsiEncoding" } else { "StandardEncoding" });
        
        
        let enc_obj = dict.get("Encoding").map(|o| match o {
            Obj::Ref(n, g) => acc::object(doc, (*n, *g)).unwrap_or(Obj::Null),
            other => other.clone(),
        });
        let has_base = match &enc_obj {
            Some(Obj::Name(_)) => true,
            Some(Obj::Dict(ed)) => ed.get("BaseEncoding").is_some(),
            _ => false,
        };
        if !is_truetype && !has_base {
            if let Some(pairs) = type1_builtin_encoding(doc, &dict) {
                table = vec![None; 256];
                for (code, c) in pairs {
                    if code < 256 {
                        table[code as usize] = Some(c);
                    }
                }
                
                for (i, v) in base_table("StandardEncoding").into_iter().enumerate() {
                    if table[i].is_none() {
                        table[i] = v;
                    }
                }
            }
        }
        match enc_obj {
            Some(Obj::Name(n)) => {
                table = base_table(&n);
            }
            Some(Obj::Dict(ed)) => {
                if let Some(Obj::Name(n)) = ed.get("BaseEncoding") {
                    table = base_table(n);
                }
                let diff: Option<Vec<Obj>> = match ed.get("Differences") {
                    Some(Obj::Array(a)) => Some(a.clone()),
                    Some(Obj::Ref(n, g)) => match acc::object(doc, (*n, *g)) {
                        Some(Obj::Array(a)) => Some(a),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(diff) = diff {
                    let mut code = 0u32;
                    for item in &diff {
                        match item {
                            Obj::Int(i) => code = *i as u32,
                            Obj::Name(gname) => {
                                if let Some(c) = glyph_name_to_char(gname) {
                                    if code < 256 {
                                        table[code as usize] = Some(c);
                                    }
                                }
                                code += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        d.simple = table;
        if is_type3 {
            
            
            
            
            
            let m = dict
                .array("FontMatrix")
                .and_then(|a| a.first().and_then(acc::num))
                .unwrap_or(0.001);
            let scale = m * 1000.0;
            for w in d.widths.values_mut() {
                *w *= scale;
            }
            
            
            
            
            
            
            d.default_width = 0.0;
            for (code, w) in type3_declared_widths(doc, &dict) {
                d.widths.entry(code).or_insert(w * scale);
            }
        }
        
        
        
        if d.widths.is_empty() && !is_type3 {
            if let Some(face) = embedded_simple_face(doc, id) {
                let upem = face.units_per_em() as f32;
                if upem > 0.0 {
                    for code in 0..256u32 {
                        let ch = d.simple.get(code as usize).copied().flatten();
                        if let Some(w) = ch
                            .and_then(|c| face.glyph_index(c as u32))
                            .and_then(|gid| face.glyph_hor_advance(gid))
                        {
                            d.widths.insert(code, w as f32 * 1000.0 / upem);
                        }
                    }
                }
            }
        }
        
        
        
        if d.widths.is_empty() && !is_type3 {
            let base = dict.name("BaseFont").unwrap_or_default().to_string();
            if let Some(face) = crate::core::std14::face_for(&base) {
                for code in 0..256u32 {
                    let key = if face.by_code { Some(code) } else { d.simple.get(code as usize).copied().flatten().map(|c| c as u32) };
                    if let Some(w) = key.and_then(|k| face.width(k)) {
                        d.widths.insert(code, w);
                    }
                }
            }
        }
    }

    if let Some(tu_id) = dict.get("ToUnicode").and_then(acc::oid) {
        if let Some(stream) = acc::stream_at(doc, tu_id) {
            let content = acc::data_or_raw(doc, &stream);
            d.to_unicode = parse_to_unicode(&content);
        }
    }
    d
}


fn int_of(o: &Obj) -> Option<i64> {
    match o {
        Obj::Int(i) => Some(*i),
        _ => None,
    }
}

fn parse_cid_widths(arr: &[Obj], out: &mut HashMap<u32, f32>) {
    let mut i = 0usize;
    while i < arr.len() {
        let first = acc::int_or(&arr[i], -1);
        if first < 0 {
            i += 1;
            continue;
        }
        if i + 1 < arr.len() {
            if let Obj::Array(list) = &arr[i + 1] {
                for (k, w) in list.iter().enumerate() {
                    if let Some(v) = acc::num(w) {
                        out.insert(first as u32 + k as u32, v);
                    }
                }
                i += 2;
                continue;
            }
            if i + 2 < arr.len() {
                let last = acc::int_or(&arr[i + 1], first);
                let w = acc::num(&arr[i + 2]).unwrap_or(1000.0);
                for c in first..=last {
                    out.insert(c as u32, w);
                }
                i += 3;
                continue;
            }
        }
        i += 1;
    }
}




fn type1_builtin_encoding(doc: &Pdf, font: &Dict) -> Option<Vec<(u32, char)>> {
    let fd = match font.get("FontDescriptor")? {
        Obj::Ref(n, g) => acc::dict_at(doc, (*n, *g))?,
        Obj::Dict(d) => d.clone(),
        _ => return None,
    };
    let ff = acc::oid(fd.get("FontFile")?)?;
    let stream = acc::stream_at(doc, ff)?;
    let data = acc::data_or_raw(doc, &stream);
    let head_len = data.windows(5).position(|w| w == b"eexec").unwrap_or(data.len().min(65536));
    let head = String::from_utf8_lossy(&data[..head_len]).to_string();
    let at = head.find("/Encoding")?;
    let rest = &head[at + 9..];
    if rest.trim_start().starts_with("StandardEncoding") {
        return None;
    }
    let end = rest.find("readonly def").or_else(|| rest.find(" def\n")).unwrap_or(rest.len());
    let body = &rest[..end];
    let mut out = Vec::new();
    let mut it = body.split_whitespace();
    while let Some(t) = it.next() {
        if t == "dup" {
            let code = it.next().and_then(|c| c.parse::<u32>().ok());
            let name = it.next();
            if let (Some(code), Some(name)) = (code, name) {
                if let Some(n) = name.strip_prefix('/') {
                    if let Some(c) = glyph_name_to_char(n) {
                        out.push((code, c));
                    }
                }
            }
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn base_table(name: &str) -> Vec<Option<char>> {
    let from = |t: &[u32; 256]| -> Vec<Option<char>> {
        t.iter().map(|&c| if c == 0 { None } else { char::from_u32(c) }).collect()
    };
    if name.contains("MacRoman") {
        from(&glyph_data::MACROMAN)
    } else if name.contains("Standard") {
        from(&glyph_data::STANDARD)
    } else {
        (0u32..256).map(|c| win_ansi(c as u8)).collect()
    }
}



pub(crate) fn glyph_name_to_char(name: &str) -> Option<char> {
    let name = name.split('.').next().unwrap_or(name);
    if let Some(hex) = name.strip_prefix("uni") {
        if hex.len() >= 4 && hex.is_char_boundary(4) {
            if let Ok(v) = u32::from_str_radix(&hex[..4], 16) {
                return char::from_u32(v);
            }
        }
    }
    if let Some(hex) = name.strip_prefix('u') {
        if hex.len() >= 4 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Ok(v) = u32::from_str_radix(hex, 16) {
                return char::from_u32(v);
            }
        }
    }
    let i = glyph_data::AGL.binary_search_by(|(n, _)| (*n).cmp(name)).ok()?;
    char::from_u32(glyph_data::AGL[i].1)
}









#[derive(Clone)]
pub struct Run {
    pub x: f32,
    pub end_x: f32,
    pub y: f32,
    pub size: f32,
    pub text: String,
    
    pub rot: bool,
    
    
    
    pub blank_after: bool,
    
    
    
    pub blank_before: bool,
    
    
    pub hidden: bool,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        
        
        f.debug_struct("Run")
            .field("x", &self.x)
            .field("end_x", &self.end_x)
            .field("y", &self.y)
            .field("size", &self.size)
            .field("text", &self.text)
            .field("rot", &self.rot)
            .field("blank_after", &self.blank_after)
            .field("blank_before", &self.blank_before)
            .finish()
    }
}



#[derive(Clone, Debug, Default)]
pub struct Page {
    pub number: u32,
    pub width: f32,
    pub height: f32,
    
    pub rotate: i32,
    pub runs: Vec<Run>,
    
    pub rules: Vec<Rule>,
}

pub(crate) fn mul(m: &[f32; 6], n: [f32; 6]) -> [f32; 6] {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}




pub(crate) fn page_resources(doc: &Pdf, page: &RawPage) -> Dict {
    let mut res = page.resources.clone();
    for key in ["Font", "XObject"] {
        let target = match res.get(key) {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => None,
        };
        if let Some(d) = target {
            res.set(key, Obj::Dict(d));
        }
    }
    res
}






fn push_glyph_text(out: &mut String, s: &str) {
    let base = script::presentation_to_base(s);
    let s = base.as_str();
    let mut it = s.chars();
    if let (Some(first), Some(_)) = (it.next(), it.next()) {
        if script::is_rtl(first) {
            out.extend(s.chars().rev());
            return;
        }
    }
    out.push_str(s);
}







#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    
    pub horizontal: bool,
    
    pub at: f32,
    
    pub from: f32,
    pub to: f32,
    
    pub width: f32,
}

impl Rule {
    pub fn len(&self) -> f32 {
        self.to - self.from
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }
}




#[derive(Clone, Copy)]
struct GState {
    ctm: [f32; 6],
    width: f32,
    stroke_white: bool,
    fill_white: bool,
    
    char_space: f32,
    
    word_space: f32,
    
    h_scale: f32,
    
    render: i32,
}

impl GState {
    fn new(ctm: [f32; 6]) -> GState {
        GState {
            ctm,
            width: 1.0,
            stroke_white: false,
            fill_white: false,
            char_space: 0.0,
            word_space: 0.0,
            h_scale: 1.0,
            render: 0,
        }
    }

    
    
    fn scale(&self) -> f32 {
        (self.ctm[0] * self.ctm[3] - self.ctm[1] * self.ctm[2]).abs().sqrt().max(0.01)
    }
}


#[derive(Default)]
struct Path {
    
    subpaths: Vec<(Vec<(f32, f32)>, bool)>,
    
    rects: Vec<[(f32, f32); 4]>,
    cur: Option<(f32, f32)>,
}

impl Path {
    fn start(&mut self, p: (f32, f32)) {
        self.subpaths.push((vec![p], false));
        self.cur = Some(p);
    }

    fn line(&mut self, p: (f32, f32)) {
        match self.subpaths.last_mut() {
            Some(last) => last.0.push(p),
            None => self.subpaths.push((vec![p], false)),
        }
        self.cur = Some(p);
    }

    fn close_all(&mut self) {
        for sp in self.subpaths.iter_mut() {
            sp.1 = true;
        }
    }

    fn clear(&mut self) {
        self.subpaths.clear();
        self.rects.clear();
        self.cur = None;
    }

    fn is_empty(&self) -> bool {
        self.subpaths.is_empty() && self.rects.is_empty()
    }
}


fn nums_from_end(stack: &[Tok], n: usize) -> Option<Vec<f32>> {
    if stack.len() < n {
        return None;
    }
    let mut v = Vec::with_capacity(n);
    for t in &stack[stack.len() - n..] {
        match t {
            Tok::Num(x) => v.push(*x),
            _ => return None,
        }
    }
    Some(v)
}


fn white_components(nums: &[f32], cmyk: bool) -> bool {
    if cmyk {
        
        nums.iter().sum::<f32>() <= 0.05
    } else {
        !nums.is_empty() && nums.iter().all(|v| *v >= 0.95)
    }
}


fn push_rule(rules: &mut Vec<Rule>, a: (f32, f32), b: (f32, f32), width: f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let tol = width.max(0.6);
    if dy.abs() <= tol && dx.abs() >= 0.5 {
        rules.push(Rule {
            horizontal: true,
            at: (a.1 + b.1) / 2.0,
            from: a.0.min(b.0),
            to: a.0.max(b.0),
            width: dy.abs().max(width),
        });
    } else if dx.abs() <= tol && dy.abs() >= 0.5 {
        rules.push(Rule {
            horizontal: false,
            at: (a.0 + b.0) / 2.0,
            from: a.1.min(b.1),
            to: a.1.max(b.1),
            width: dx.abs().max(width),
        });
    }
}



fn paint(path: &Path, gs: GState, stroke: bool, fill: bool, rules: &mut Vec<Rule>) {
    if path.is_empty() {
        return;
    }
    let w = (gs.width * gs.scale()).max(0.2);
    if stroke && !gs.stroke_white {
        for (pts, closed) in &path.subpaths {
            for pair in pts.windows(2) {
                push_rule(rules, pair[0], pair[1], w);
            }
            if *closed && pts.len() > 2 {
                push_rule(rules, pts[pts.len() - 1], pts[0], w);
            }
        }
        for r in &path.rects {
            for k in 0..4 {
                push_rule(rules, r[k], r[(k + 1) % 4], w);
            }
        }
    }
    if fill && !gs.fill_white {
        for r in &path.rects {
            let (x0, y0, x1, y1) = (r[0].0, r[0].1, r[2].0, r[2].1);
            let (bw, bh) = (x1 - x0, y1 - y0);
            
            
            if bw.min(bh) <= 2.5 {
                if bw >= bh {
                    push_rule(rules, (x0, (y0 + y1) / 2.0), (x1, (y0 + y1) / 2.0), bh.max(0.3));
                } else {
                    push_rule(rules, ((x0 + x1) / 2.0, y0), ((x0 + x1) / 2.0, y1), bw.max(0.3));
                }
            }
        }
    }
}



fn merge_rules(rules: &mut Vec<Rule>) {
    let mut out: Vec<Rule> = Vec::new();
    for horiz in [true, false] {
        let mut seg: Vec<Rule> = rules.iter().copied().filter(|r| r.horizontal == horiz).collect();
        seg.sort_by(|a, b| {
            a.at.partial_cmp(&b.at)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.from.partial_cmp(&b.from).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut merged: Vec<Rule> = Vec::new();
        for r in seg {
            let tol = 0.7f32;
            let mut hit = false;
            for m in merged.iter_mut().rev() {
                if (m.at - r.at).abs() > tol {
                    continue;
                }
                if r.from <= m.to + tol && r.to >= m.from - tol {
                    m.from = m.from.min(r.from);
                    m.to = m.to.max(r.to);
                    m.width = m.width.max(r.width);
                    hit = true;
                    break;
                }
            }
            if !hit {
                merged.push(r);
            }
        }
        out.extend(merged);
    }
    *rules = out;
}


fn page_content(doc: &Pdf, page: &RawPage) -> (Vec<Run>, Vec<Rule>, Option<String>) {
    if page.contents.is_empty() {
        return (Vec::new(), Vec::new(), None);
    }
    let res = page_resources(doc, page);
    let mut cache: HashMap<Oid, Decoder> = HashMap::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut rules: Vec<Rule> = Vec::new();
    let mut refusal: Option<String> = None;
    run_content(
        doc,
        &page.contents,
        Some(&res),
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        0,
        &mut cache,
        &mut runs,
        &mut rules,
        &mut refusal,
    );
    merge_rules(&mut rules);
    
    
    
    
    
    
    if runs.iter().any(|r| r.hidden) {
        let visible: Vec<(f32, f32, f32)> = runs
            .iter()
            .filter(|r| !r.hidden)
            .map(|r| (r.x, r.end_x.max(r.x), r.y))
            .collect();
        runs.retain(|r| {
            if !r.hidden {
                return true;
            }
            let (hx, hx_end) = (r.x, r.end_x.max(r.x));
            !visible.iter().any(|&(vx, vx_end, vy)| {
                (vy - r.y).abs() <= r.size * 0.5 && vx < hx_end && hx < vx_end
            })
        });
    }
    (runs, rules, refusal)
}



fn run_content(
    doc: &Pdf,
    content: &[u8],
    res: Option<&Dict>,
    base_ctm: [f32; 6],
    depth: u32,
    cache: &mut HashMap<Oid, Decoder>,
    runs: &mut Vec<Run>,
    rules: &mut Vec<Rule>,
    refusal: &mut Option<String>,
) {
    let mut fonts: HashMap<String, Oid> = HashMap::new();
    if let Some(res) = res {
        if let Some(fdict) = res.get("Font").and_then(|o| acc::deref_dict(doc, o)) {
            for (name, val) in fdict.entries() {
                if let Some(id) = acc::oid(val) {
                    fonts.insert(name.to_string(), id);
                }
            }
        }
    }
    let mut tm = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm = tm;
    let mut gs = GState::new(base_ctm);
    let mut gs_stack: Vec<GState> = Vec::new();
    let mut leading = 0.0f32;
    let mut font_name = String::new();
    let mut font_size = 12.0f32;
    let mut stack: Vec<Tok> = Vec::new();
    let mut path = Path::default();
    let mut clip_next = false;

    
    
    
    let toks = match try_tokenize(content) {
        Ok(t) => t,
        Err(e) => {
            if refusal.is_none() {
                *refusal = Some(e.to_string());
            }
            return;
        }
    };
    for tok in toks {
        match tok {
            Tok::Op(op) => {
                match op.as_str() {
                    "q" => gs_stack.push(gs),
                    "Q" => {
                        if let Some(g) = gs_stack.pop() {
                            gs = g;
                        }
                    }
                    "cm" => {
                        if let Some(v) = nums_from_end(&stack, 6) {
                            let m = [v[0], v[1], v[2], v[3], v[4], v[5]];
                            gs.ctm = mul(&m, gs.ctm);
                        }
                    }
                    "BT" => {
                        tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                        tlm = tm;
                    }
                    "ET" => {}
                    "Tf" => {
                        if stack.len() >= 2 {
                            if let Tok::Num(sz) = stack[stack.len() - 1] {
                                font_size = sz;
                            }
                            if let Tok::Name(nm) = &stack[stack.len() - 2] {
                                font_name = nm.clone();
                            }
                        }
                    }
                    "Tc" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            gs.char_space = *v;
                        }
                    }
                    "Tw" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            gs.word_space = *v;
                        }
                    }
                    "Tz" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            gs.h_scale = *v / 100.0;
                        }
                    }
                    "Tr" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            gs.render = *v as i32;
                        }
                    }
                    "TL" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            leading = *v;
                        }
                    }
                    "Td" | "TD" => {
                        let ty = match stack.last() {
                            Some(Tok::Num(v)) => *v,
                            _ => 0.0,
                        };
                        let tx = match stack.get(stack.len().wrapping_sub(2)) {
                            Some(Tok::Num(v)) => *v,
                            _ => 0.0,
                        };
                        tlm = mul(&[1.0, 0.0, 0.0, 1.0, tx, ty], tlm);
                        tm = tlm;
                        if op == "TD" {
                            leading = -ty;
                        }
                    }
                    "Tm" => {
                        if let Some(v) = nums_from_end(&stack, 6) {
                            let m = [v[0], v[1], v[2], v[3], v[4], v[5]];
                            tlm = m;
                            tm = m;
                        }
                    }
                    "T*" => {
                        tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -leading], tlm);
                        tm = tlm;
                    }
                    "Tj" | "'" | "\"" => {
                        if op != "Tj" {
                            tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -leading], tlm);
                            tm = tlm;
                        }
                        if let Some(Tok::Str(s)) = stack.last() {
                            let dec = cached_decoder(doc, cache, fonts.get(&font_name).copied());
                            let text = dec.decode(s);
                            let adv = dec.advance_spaced(s, font_size, gs.char_space, gs.word_space)
                                * gs.h_scale;
                            
                            
                            
                            
                            
                            
                            if gs.render != 7 {
                                let first = runs.len();
                                push_run(runs, &text, tm, gs.ctm, font_size, adv);
                                if gs.render == 3 {
                                    for r in &mut runs[first..] {
                                        r.hidden = true;
                                    }
                                }
                            }
                            tm = mul(&[1.0, 0.0, 0.0, 1.0, adv, 0.0], tm);
                        }
                    }
                    "Do" => {
                        if let (Some(Tok::Name(nm)), Some(res)) = (stack.last(), res) {
                            if depth < 8 {
                                do_form(doc, res, nm, gs.ctm, depth, cache, runs, rules, refusal);
                            }
                        }
                    }
                    "TJ" => {
                        if let Some(Tok::Arr(items)) = stack.last() {
                            let mut text = String::new();
                            let mut adv_total = 0.0f32;
                            for it in items {
                                match it {
                                    Tok::Str(s) => {
                                        let dec = cached_decoder(doc, cache, fonts.get(&font_name).copied());
                                        text.push_str(&dec.decode(s));
                                        let adv = dec.advance_spaced(s, font_size, gs.char_space, gs.word_space)
                                            * gs.h_scale;
                                        adv_total += adv;
                                    }
                                    Tok::Num(v) => {
                                        adv_total -= v * font_size / 1000.0;
                                        
                                        
                                        
                                        
                                        if *v < -150.0 && !text.ends_with(' ') {
                                            text.push(' ');
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            let first = runs.len();
                            if gs.render != 7 {
                                push_run(runs, &text, tm, gs.ctm, font_size, adv_total);
                                if gs.render == 3 {
                                    for r in &mut runs[first..] {
                                        r.hidden = true;
                                    }
                                }
                            }
                            tm = mul(&[1.0, 0.0, 0.0, 1.0, adv_total, 0.0], tm);
                        }
                    }
                    
                    "w" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            gs.width = *v;
                        }
                    }
                    "g" | "G" => {
                        if let Some(Tok::Num(v)) = stack.last() {
                            let white = *v >= 0.95;
                            if op == "g" {
                                gs.fill_white = white;
                            } else {
                                gs.stroke_white = white;
                            }
                        }
                    }
                    "rg" | "RG" => {
                        if let Some(v) = nums_from_end(&stack, 3) {
                            let white = white_components(&v, false);
                            if op == "rg" {
                                gs.fill_white = white;
                            } else {
                                gs.stroke_white = white;
                            }
                        }
                    }
                    "k" | "K" => {
                        if let Some(v) = nums_from_end(&stack, 4) {
                            let white = white_components(&v, true);
                            if op == "k" {
                                gs.fill_white = white;
                            } else {
                                gs.stroke_white = white;
                            }
                        }
                    }
                    "re" => {
                        if let Some(v) = nums_from_end(&stack, 4) {
                            let (x, y, w, h) = (v[0], v[1], v[2], v[3]);
                            let a = xform(x, y, gs.ctm);
                            let b = xform(x + w, y + h, gs.ctm);
                            let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
                            let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
                            path.rects.push([(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
                        }
                    }
                    "m" => {
                        if let Some(v) = nums_from_end(&stack, 2) {
                            path.start(xform(v[0], v[1], gs.ctm));
                        }
                    }
                    "l" => {
                        if let Some(v) = nums_from_end(&stack, 2) {
                            path.line(xform(v[0], v[1], gs.ctm));
                        }
                    }
                    "c" | "v" | "y" => {
                        
                        
                        let n = if op == "c" { 6 } else { 4 };
                        if let Some(v) = nums_from_end(&stack, n) {
                            let (x, y) = (v[n - 2], v[n - 1]);
                            path.line(xform(x, y, gs.ctm));
                        }
                    }
                    "h" => path.close_all(),
                    "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                        let close = matches!(op.as_str(), "s" | "b" | "b*");
                        if close {
                            path.close_all();
                        }
                        let stroke = matches!(op.as_str(), "S" | "s" | "B" | "B*" | "b" | "b*");
                        let fill = matches!(op.as_str(), "f" | "F" | "f*" | "B" | "B*" | "b" | "b*");
                        
                        
                        if !(clip_next && !stroke && !fill) {
                            paint(&path, gs, stroke, fill, rules);
                        }
                        path.clear();
                        clip_next = false;
                    }
                    "W" | "W*" => clip_next = true,
                    _ => {}
                }
                stack.clear();
            }
            other => stack.push(other),
        }
    }
}

fn cached_decoder<'a>(
    doc: &Pdf,
    cache: &'a mut HashMap<Oid, Decoder>,
    id: Option<Oid>,
) -> &'a Decoder {
    let key = id.unwrap_or((0, 0));
    cache.entry(key).or_insert_with(|| match id {
        Some(id) => build_decoder(doc, id),
        None => Decoder::empty(),
    })
}




fn do_form(
    doc: &Pdf,
    res: &Dict,
    name: &str,
    ctm: [f32; 6],
    depth: u32,
    cache: &mut HashMap<Oid, Decoder>,
    runs: &mut Vec<Run>,
    rules: &mut Vec<Rule>,
    refusal: &mut Option<String>,
) {
    let xobjs = match res.get("XObject").and_then(|o| acc::deref_dict(doc, o)) {
        Some(d) => d,
        None => return,
    };
    let id = match xobjs.get(name).and_then(acc::oid) {
        Some(id) => id,
        None => return,
    };
    let stream = match acc::stream_at(doc, id) {
        Some(s) => s,
        None => return,
    };
    if stream.dict.name("Subtype") != Some("Form") {
        return;
    }
    let data = match doc.decode_stream(&stream) {
        Ok(d) => d,
        Err(_) => return,
    };
    let mut m = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    if let Some(Obj::Array(a)) = stream.dict.get("Matrix") {
        if a.len() == 6 {
            for (k, v) in a.iter().enumerate() {
                if let Some(f) = acc::num(v) {
                    m[k] = f;
                }
            }
        }
    }
    let own = stream.dict.get("Resources").and_then(|o| acc::deref_dict(doc, o));
    let mut merged = res.clone();
    if let Some(own) = own {
        for (k, v) in own.entries() {
            merged.set(k, v.clone());
        }
    }
    run_content(doc, &data, Some(&merged), mul(&m, ctm), depth + 1, cache, runs, rules, refusal);
}

fn xform(x: f32, y: f32, ctm: [f32; 6]) -> (f32, f32) {
    (x * ctm[0] + y * ctm[2] + ctm[4], x * ctm[1] + y * ctm[3] + ctm[5])
}

fn push_run(out: &mut Vec<Run>, text: &str, tm: [f32; 6], ctm: [f32; 6], size: f32, adv: f32) {
    if text.trim().is_empty() {
        if !text.is_empty() {
            if let Some(last) = out.last_mut() {
                
                
                
                
                
                
                
                
                
                let (bx, by) = xform(tm[4], tm[5], ctm);
                let tol = (last.size * 0.35).max(1.0);
                let right_edge = bx + last.size * 0.28;
                let same_line = (by - last.y).abs() <= last.size * 0.1;
                if (bx - last.end_x).abs() <= tol || !same_line || !script::is_rtl_text(&last.text) {
                    last.blank_after = true;
                } else if (right_edge - last.x).abs() <= tol && bx < last.x {
                    last.blank_before = true;
                } else if right_edge < last.x - tol {
                    
                } else {
                    last.blank_after = true;
                }
            }
        }
        return;
    }
    let (x, y) = xform(tm[4], tm[5], ctm);
    
    let end = mul(&[1.0, 0.0, 0.0, 1.0, adv, 0.0], tm);
    let (ex, _) = xform(end[4], end[5], ctm);
    let scale = (ctm[3].abs() * tm[3].abs()).max(0.2);
    out.push(Run {
        x,
        end_x: if ex.abs() > 0.0 { ex } else { x + 1.0 },
        y,
        size: size * scale,
        text: text.to_string(),
        rot: {
            let m = mul(&[tm[0], tm[1], tm[2], tm[3], 0.0, 0.0], ctm);
            m[1].abs() > m[0].abs() * 0.5
        },
        blank_after: false,
        blank_before: false,
        hidden: false,
    });
}






fn split_blocks<'a>(runs: Vec<&'a Run>, depth: u32) -> Vec<Vec<&'a Run>> {
    if depth > 6 || runs.len() < 16 {
        return vec![runs];
    }
    let mut sizes: Vec<f32> = runs.iter().map(|c| c.size).collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = sizes[sizes.len() / 2].max(4.0);
    let lines_in = |v: &[&Run]| {
        let mut ys: Vec<i32> = v.iter().map(|c| (c.y / (med * 0.5)).round() as i32).collect();
        ys.sort();
        ys.dedup();
        ys.len()
    };
    
    {
        let mut iv: Vec<(f32, f32)> = runs.iter().map(|c| (c.x, c.end_x.max(c.x))).collect();
        iv.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut best: Option<(f32, f32)> = None;
        let mut reach = iv[0].1;
        for &(a, b) in &iv[1..] {
            if a - reach >= med * 1.2 && best.map_or(true, |(s, e)| a - reach > e - s) {
                best = Some((reach, a));
            }
            reach = reach.max(b);
        }
        if let Some((gs, ge)) = best {
            let mid = (gs + ge) / 2.0;
            let (l, r): (Vec<&Run>, Vec<&Run>) = runs.iter().partition(|c| c.x < mid);
            if lines_in(&l) >= 8 && lines_in(&r) >= 8 {
                let mut out = split_blocks(l, depth + 1);
                out.extend(split_blocks(r, depth + 1));
                return out;
            }
        }
    }
    
    {
        let mut iv: Vec<(f32, f32)> = runs.iter().map(|c| (c.y - 0.3 * c.size, c.y + 0.9 * c.size)).collect();
        iv.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut best: Option<(f32, f32)> = None; 
        let mut low = iv[0].0;
        for &(bot, top) in &iv[1..] {
            if low - top >= med * 1.5 && best.map_or(true, |(u, l)| low - top > u - l) {
                best = Some((low, top));
            }
            low = low.min(bot);
        }
        if let Some((u, l)) = best {
            let mid = (u + l) / 2.0;
            let (up, down): (Vec<&Run>, Vec<&Run>) = runs.iter().partition(|c| c.y >= mid);
            if !up.is_empty() && !down.is_empty() {
                let mut out = split_blocks(up, depth + 1);
                out.extend(split_blocks(down, depth + 1));
                return out;
            }
        }
    }
    vec![runs]
}

fn runs_to_lines(runs: &[Run]) -> Vec<String> {
    let mut out = Vec::new();
    let (rotated, flat): (Vec<&Run>, Vec<&Run>) = runs.iter().partition(|c| c.rot);
    for block in split_blocks(flat, 0) {
        out.extend(block_to_lines(&block));
    }
    
    let mut rotated = rotated;
    rotated.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    out.extend(rotated.iter().map(|c| c.text.clone()));
    out
}






pub(crate) fn space_between(prev_end: f32, prev_blank: bool, c: &Run) -> bool {
    prev_blank || c.blank_before || c.x - prev_end > c.size * 0.18
}

fn block_to_lines(runs: &[&Run]) -> Vec<String> {
    if runs.is_empty() {
        return Vec::new();
    }
    let mut sorted: Vec<&Run> = runs.to_vec();
    sorted.sort_by(|a, b| {
        b.y.partial_cmp(&a.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut lines: Vec<(f32, Vec<&Run>)> = Vec::new();
    for c in sorted {
        let mut placed = false;
        if let Some((y, items)) = lines.last_mut() {
            let tol = (c.size.max(6.0) * 0.5).max(2.0);
            if (*y - c.y).abs() <= tol {
                items.push(c);
                placed = true;
            }
        }
        if !placed {
            lines.push((c.y, vec![c]));
        }
    }
    
    
    
    
    
    let edges: Vec<(f32, f32)> = lines
        .iter()
        .map(|(_, items)| {
            let l = items.iter().map(|c| c.x).fold(f32::INFINITY, f32::min);
            let r = items.iter().map(|c| c.end_x.max(c.x)).fold(f32::NEG_INFINITY, f32::max);
            (l, r)
        })
        .collect();
    let left_edge = edges.iter().map(|e| e.0).fold(f32::INFINITY, f32::min);
    let right_edge = edges.iter().map(|e| e.1).fold(f32::NEG_INFINITY, f32::max);
    let flush_left = edges.iter().filter(|e| e.0 - left_edge <= 1.0).count();
    let flush_right = edges.iter().filter(|e| right_edge - e.1 <= 1.0).count();
    let base = if flush_left > flush_right { Base::Ltr } else { Base::Rtl };
    
    
    let tie = flush_left == flush_right;

    let mut out = Vec::new();
    for (_, mut items) in lines {
        items.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        let mut line = String::new();
        let mut prev_end: Option<f32> = None;
        let mut prev_blank = false;
        
        
        
        
        
        
        let line_base = match items.split_last() {
            Some((last, rest))
                if tie
                    && !rest.is_empty()
                    && matches!(last.text.trim(), "." | "?" | "\u{61f}")
                    && script::is_rtl_text(&rest.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ")) =>
            {
                Base::Ltr
            }
            _ => base,
        };
        
        
        
        
        
        for c in items {
            if let Some(pe) = prev_end {
                let spaced = space_between(pe, prev_blank, c);
                if spaced && !line.ends_with(' ') && !c.text.starts_with(' ') {
                    line.push(' ');
                }
            }
            line.push_str(&c.text);
            prev_end = Some(c.end_x.max(c.x));
            prev_blank = c.blank_after;
        }
        out.push(visual_to_logical_in(&line, line_base));
    }
    out
}





#[derive(Clone, Copy, PartialEq)]
enum Base {
    Rtl,
    Ltr,
}

pub(crate) fn visual_to_logical(line: &str) -> String {
    visual_to_logical_in(line, Base::Rtl)
}

fn visual_to_logical_in(line: &str, base: Base) -> String {
    let line = script::presentation_to_base(line);
    if line.is_empty() {
        return line;
    }
    
    
    
    
    
    let mut tail = String::new();
    let mut body = line.clone();
    if base == Base::Ltr && script::is_rtl_text(&body) {
        let chars: Vec<char> = body.chars().collect();
        let cut = chars.iter().rposition(|c| c.is_alphanumeric()).map_or(0, |i| i + 1);
        if cut < chars.len() {
            tail = chars[cut..].iter().collect();
            body = chars[..cut].iter().collect();
        }
    }
    let out = visual_to_logical_rtl(&body);
    let out = format!("{}{}", out.trim_end(), tail);
    script::tidy_spaces(&out)
}

fn visual_to_logical_rtl(line: &str) -> String {
    let line = line.to_string();
    if line.is_empty() {
        return line;
    }
    
    
    
    let dir = if script::is_rtl_text(&line) { crate::core::bidi::Dir::Rtl } else { crate::core::bidi::Dir::Ltr };
    let chars: Vec<char> = line.chars().collect();
    let cls: Vec<crate::core::bidi::Class> = chars.iter().map(|&c| crate::core::bidi::class_of(c)).collect();
    let br = vec![crate::core::bidi::Bracket::None; chars.len()];
    let r = crate::core::bidi::resolve(&cls, &br, dir);
    let order = crate::core::bidi::reorder(&r.levels);
    
    
    let out: String = order
        .into_iter()
        .map(|i| match r.levels[i] {
            Some(l) if l & 1 == 1 => crate::core::bidi::mirror(chars[i]).unwrap_or(chars[i]),
            _ => chars[i],
        })
        .collect();
    script::tidy_spaces(&out)
}







pub fn pages(path: &str) -> Res<Vec<Page>> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let doc = Pdf::open(&bytes).map_err(|e| acc::open_error(path, e))?;
    let raw = doc.pages().map_err(|e| format!("{}: {}", path, e))?;
    if let Some(why) = acc::unreachable_pages(&doc, &raw) {
        return Err(format!("{}: {}", path, why));
    }
    let mut out = Vec::with_capacity(raw.len());
    for page in &raw {
        let (width, height) = page_size(&doc, page);
        let (runs, rules, refusal) = page_content(&doc, page);
        if let Some(why) = refusal {
            return Err(format!("{}: page {}: {}", path, page.index + 1, why));
        }
        out.push(Page { number: page.index as u32 + 1, width, height, rotate: page_rotate(&doc, page), runs, rules });
    }
    Ok(out)
}



fn page_size(doc: &Pdf, page: &RawPage) -> (f32, f32) {
    let boxv = crate::pdf_page_images::inherited(doc, &page.dict, "CropBox")
        .or_else(|| crate::pdf_page_images::inherited(doc, &page.dict, "MediaBox"));
    let mut b = [0.0f32, 0.0, 612.0, 792.0];
    if let Some(Obj::Array(a)) = boxv {
        if a.len() == 4 {
            for (k, v) in a.iter().enumerate() {
                if let Some(f) = acc::num(v) {
                    b[k] = f;
                }
            }
        }
    }
    ((b[2] - b[0]).abs(), (b[3] - b[1]).abs())
}

fn page_rotate(doc: &Pdf, page: &RawPage) -> i32 {
    match crate::pdf_page_images::inherited(doc, &page.dict, "Rotate") {
        Some(Obj::Int(r)) => (r.rem_euclid(360) / 90 * 90) as i32,
        _ => 0,
    }
}

pub fn extract(path: &str) -> Res<String> {
    let mut out = String::new();
    for page in pages(path)? {
        let lines = runs_to_lines(&page.runs);
        let page_text = lines
            .into_iter()
            .filter(|l| !l.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if !page_text.trim().is_empty() {
            out.push_str(&page_text);
            out.push_str("\n\n");
        }
    }
    Ok(out.trim_end().to_string())
}
