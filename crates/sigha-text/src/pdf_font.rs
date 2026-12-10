//! The font a PDF page draws with: its codes, their widths, and what a code
//! means.
//!
//! The rasteriser and the extractor both read a page's fonts, and they read the
//! same facts: how long a code is, what advance the document states for it, and
//! which character it carries. Those facts and the rules over them live here so
//! that a wrong code or a wrong width is fixed once. What stays behind in each
//! caller is parsing: turning the document's own objects into this struct.

use std::collections::HashMap;

pub struct PdfFont {
    
    pub two_byte: bool,
    
    pub codespace: Vec<(usize, u32, u32)>,
    
    pub cid_map: Option<HashMap<(usize, u32), u32>>,
    
    pub cid_to_gid: Option<Vec<u16>>,
    
    pub gid_to_unicode: Option<HashMap<u32, u32>>,
    pub to_unicode: Option<CMap>,
    pub encoding: Encoding,
    
    pub widths: HashMap<u32, f64>,
    
    pub default_width: f64,
    
    pub base: Option<Base>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    
    Declared,
    
    Fallback,
    
    SymbolTieBreak,
    
    Reverse,

    /// The document's own map says this glyph carries no character.
    NoCharacter,
}

#[derive(Clone, Debug)]
pub enum Base {
    
    Table(&'static [u32; 256]),
    
    Named(HashMap<u8, String>),
}

#[derive(Clone, Debug, Default)]
pub enum Encoding {
    #[default]
    Simple,
    
    Differences(HashMap<u8, String>),
}

#[derive(Debug, Default, Clone)]
pub struct CMap {
    pub map: HashMap<(usize, u32), String>,
}

impl CMap {
    pub fn get(&self, len: usize, code: u32) -> Option<&str> {
        
        if len == 2 && code <= 0xFF {
            return self.map.get(&(len, code)).or_else(|| self.map.get(&(1, code))).map(|s| s.as_str());
        }
        self.map.get(&(len, code)).map(|s| s.as_str())
    }

}

pub fn be(bytes: &[u8]) -> u32 {
    let mut out = 0u32;
    for b in bytes.iter().take(4) {
        out = (out << 8) | u32::from(*b);
    }
    out
}

impl PdfFont {
    fn code_len(&self, bytes: &[u8], i: usize) -> usize {
        if self.two_byte {
            if !self.codespace.is_empty() {
                
                for len in 1..=4usize {
                    if i + len > bytes.len() {
                        break;
                    }
                    let Some(chunk) = bytes.get(i..i + len) else { break };
                    let code = be(chunk);
                    if self.codespace.iter().any(|&(l, lo, hi)| l == len && code >= lo && code <= hi) {
                        return len;
                    }
                }
            }
            return 2.min(bytes.len() - i);
        }
        1
    }

    pub fn reverse_char(&self, len: usize, code: u32) -> Option<u32> {
        let gid_to_unicode = self.gid_to_unicode.as_ref()?;
        let cid = match &self.cid_map {
            Some(map) => *map.get(&(len, code))?,
            None => code,
        };
        let gid = match &self.cid_to_gid {
            Some(gids) => u32::from(*gids.get(usize::try_from(cid).ok()?)?),
            None => cid,
        };
        gid_to_unicode.get(&gid).copied()
    }

    pub fn has_reverse(&self) -> bool {
        self.gid_to_unicode.is_some()
    }
}

impl crate::pdf_codes::CodeFont for PdfFont {
    fn code_len(&self, bytes: &[u8], i: usize) -> usize {
        PdfFont::code_len(self, bytes, i)
    }

    fn width_of(&self, code: u32) -> f64 {
        self.widths.get(&code).copied().unwrap_or(self.default_width)
    }
}
