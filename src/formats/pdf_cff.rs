







use std::collections::HashMap;


use crate::core::cff::{be16, dict, index, Index};

use crate::formats::pdf::{Dict, Obj, Pdf};


#[derive(Clone, Debug, Default)]
pub(crate) struct Cff {
    
    pub glyphs: usize,
    
    pub charset: usize,
    
    pub encoding: usize,
    
    pub cid: bool,
    
    strings: Index,
}

fn offset_of(entries: &[(Vec<f64>, u16)], op: u16) -> Option<usize> {
    let (operands, _) = entries.iter().find(|(_, o)| *o == op)?;
    let v = *operands.first()?;
    if v < 0.0 {
        return None;
    }
    Some(v as usize)
}


pub(crate) fn parse(data: &[u8]) -> Option<Cff> {
    let header_size = usize::from(*data.get(2)?);
    let (_, after_names) = index(data, header_size)?;
    let (top, after_top) = index(data, after_names)?;
    let (strings, _) = index(data, after_top)?;
    let entries = dict(top.get(0, data)?)?;
    let cid = entries.iter().any(|(_, op)| *op == 0x0c1e);
    let charset = offset_of(&entries, 15).unwrap_or(0);
    let encoding = offset_of(&entries, 16).unwrap_or(0);
    let charstrings = offset_of(&entries, 17)?;
    let (glyphs, _) = index(data, charstrings)?;
    Some(Cff { glyphs: glyphs.len(), charset, encoding, cid, strings })
}




static STANDARD_STRINGS: [&str; 391] = [
    ".notdef",
    "space",
    "exclam",
    "quotedbl",
    "numbersign",
    "dollar",
    "percent",
    "ampersand",
    "quoteright",
    "parenleft",
    "parenright",
    "asterisk",
    "plus",
    "comma",
    "hyphen",
    "period",
    "slash",
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "colon",
    "semicolon",
    "less",
    "equal",
    "greater",
    "question",
    "at",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "bracketleft",
    "backslash",
    "bracketright",
    "asciicircum",
    "underscore",
    "quoteleft",
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "braceleft",
    "bar",
    "braceright",
    "asciitilde",
    "exclamdown",
    "cent",
    "sterling",
    "fraction",
    "yen",
    "florin",
    "section",
    "currency",
    "quotesingle",
    "quotedblleft",
    "guillemotleft",
    "guilsinglleft",
    "guilsinglright",
    "fi",
    "fl",
    "endash",
    "dagger",
    "daggerdbl",
    "periodcentered",
    "paragraph",
    "bullet",
    "quotesinglbase",
    "quotedblbase",
    "quotedblright",
    "guillemotright",
    "ellipsis",
    "perthousand",
    "questiondown",
    "grave",
    "acute",
    "circumflex",
    "tilde",
    "macron",
    "breve",
    "dotaccent",
    "dieresis",
    "ring",
    "cedilla",
    "hungarumlaut",
    "ogonek",
    "caron",
    "emdash",
    "AE",
    "ordfeminine",
    "Lslash",
    "Oslash",
    "OE",
    "ordmasculine",
    "ae",
    "dotlessi",
    "lslash",
    "oslash",
    "oe",
    "germandbls",
    "onesuperior",
    "logicalnot",
    "mu",
    "trademark",
    "Eth",
    "onehalf",
    "plusminus",
    "Thorn",
    "onequarter",
    "divide",
    "brokenbar",
    "degree",
    "thorn",
    "threequarters",
    "twosuperior",
    "registered",
    "minus",
    "eth",
    "multiply",
    "threesuperior",
    "copyright",
    "Aacute",
    "Acircumflex",
    "Adieresis",
    "Agrave",
    "Aring",
    "Atilde",
    "Ccedilla",
    "Eacute",
    "Ecircumflex",
    "Edieresis",
    "Egrave",
    "Iacute",
    "Icircumflex",
    "Idieresis",
    "Igrave",
    "Ntilde",
    "Oacute",
    "Ocircumflex",
    "Odieresis",
    "Ograve",
    "Otilde",
    "Scaron",
    "Uacute",
    "Ucircumflex",
    "Udieresis",
    "Ugrave",
    "Yacute",
    "Ydieresis",
    "Zcaron",
    "aacute",
    "acircumflex",
    "adieresis",
    "agrave",
    "aring",
    "atilde",
    "ccedilla",
    "eacute",
    "ecircumflex",
    "edieresis",
    "egrave",
    "iacute",
    "icircumflex",
    "idieresis",
    "igrave",
    "ntilde",
    "oacute",
    "ocircumflex",
    "odieresis",
    "ograve",
    "otilde",
    "scaron",
    "uacute",
    "ucircumflex",
    "udieresis",
    "ugrave",
    "yacute",
    "ydieresis",
    "zcaron",
    "exclamsmall",
    "Hungarumlautsmall",
    "dollaroldstyle",
    "dollarsuperior",
    "ampersandsmall",
    "Acutesmall",
    "parenleftsuperior",
    "parenrightsuperior",
    "twodotenleader",
    "onedotenleader",
    "zerooldstyle",
    "oneoldstyle",
    "twooldstyle",
    "threeoldstyle",
    "fouroldstyle",
    "fiveoldstyle",
    "sixoldstyle",
    "sevenoldstyle",
    "eightoldstyle",
    "nineoldstyle",
    "commasuperior",
    "threequartersemdash",
    "periodsuperior",
    "questionsmall",
    "asuperior",
    "bsuperior",
    "centsuperior",
    "dsuperior",
    "esuperior",
    "isuperior",
    "lsuperior",
    "msuperior",
    "nsuperior",
    "osuperior",
    "rsuperior",
    "ssuperior",
    "tsuperior",
    "ff",
    "ffi",
    "ffl",
    "parenleftinferior",
    "parenrightinferior",
    "Circumflexsmall",
    "hyphensuperior",
    "Gravesmall",
    "Asmall",
    "Bsmall",
    "Csmall",
    "Dsmall",
    "Esmall",
    "Fsmall",
    "Gsmall",
    "Hsmall",
    "Ismall",
    "Jsmall",
    "Ksmall",
    "Lsmall",
    "Msmall",
    "Nsmall",
    "Osmall",
    "Psmall",
    "Qsmall",
    "Rsmall",
    "Ssmall",
    "Tsmall",
    "Usmall",
    "Vsmall",
    "Wsmall",
    "Xsmall",
    "Ysmall",
    "Zsmall",
    "colonmonetary",
    "onefitted",
    "rupiah",
    "Tildesmall",
    "exclamdownsmall",
    "centoldstyle",
    "Lslashsmall",
    "Scaronsmall",
    "Zcaronsmall",
    "Dieresissmall",
    "Brevesmall",
    "Caronsmall",
    "Dotaccentsmall",
    "Macronsmall",
    "figuredash",
    "hypheninferior",
    "Ogoneksmall",
    "Ringsmall",
    "Cedillasmall",
    "questiondownsmall",
    "oneeighth",
    "threeeighths",
    "fiveeighths",
    "seveneighths",
    "onethird",
    "twothirds",
    "zerosuperior",
    "foursuperior",
    "fivesuperior",
    "sixsuperior",
    "sevensuperior",
    "eightsuperior",
    "ninesuperior",
    "zeroinferior",
    "oneinferior",
    "twoinferior",
    "threeinferior",
    "fourinferior",
    "fiveinferior",
    "sixinferior",
    "seveninferior",
    "eightinferior",
    "nineinferior",
    "centinferior",
    "dollarinferior",
    "periodinferior",
    "commainferior",
    "Agravesmall",
    "Aacutesmall",
    "Acircumflexsmall",
    "Atildesmall",
    "Adieresissmall",
    "Aringsmall",
    "AEsmall",
    "Ccedillasmall",
    "Egravesmall",
    "Eacutesmall",
    "Ecircumflexsmall",
    "Edieresissmall",
    "Igravesmall",
    "Iacutesmall",
    "Icircumflexsmall",
    "Idieresissmall",
    "Ethsmall",
    "Ntildesmall",
    "Ogravesmall",
    "Oacutesmall",
    "Ocircumflexsmall",
    "Otildesmall",
    "Odieresissmall",
    "OEsmall",
    "Oslashsmall",
    "Ugravesmall",
    "Uacutesmall",
    "Ucircumflexsmall",
    "Udieresissmall",
    "Yacutesmall",
    "Thornsmall",
    "Ydieresissmall",
    "001.000",
    "001.001",
    "001.002",
    "001.003",
    "Black",
    "Bold",
    "Book",
    "Light",
    "Medium",
    "Regular",
    "Roman",
    "Semibold",
];

impl Cff {
    
    pub(crate) fn name(&self, sid: u16, data: &[u8]) -> Option<String> {
        if let Some(name) = STANDARD_STRINGS.get(usize::from(sid)) {
            return Some((*name).to_string());
        }
        let i = usize::from(sid).checked_sub(STANDARD_STRINGS.len())?;
        Some(String::from_utf8_lossy(self.strings.get(i, data)?).into_owned())
    }

    
    
    
    
    
    
    
    
    pub(crate) fn glyph_names(&self, data: &[u8]) -> Option<Vec<String>> {
        if self.cid {
            return None;
        }
        let sids = self.sids(data)?;
        sids.iter().map(|sid| self.name(*sid, data)).collect()
    }

    
    fn sids(&self, data: &[u8]) -> Option<Vec<u16>> {
        if self.cid {
            return None;
        }
        if self.charset == 0 {
            return (0..self.glyphs).map(|i| u16::try_from(i).ok()).collect();
        }
        if self.charset <= 2 {
            return None;
        }
        let mut sids: Vec<u16> = Vec::with_capacity(self.glyphs);
        sids.push(0);
        let mut at = self.charset;
        let format = *data.get(at)?;
        at += 1;
        match format {
            0 => {
                while sids.len() < self.glyphs {
                    sids.push(be16(data, at)?);
                    at += 2;
                }
            }
            1 | 2 => {
                while sids.len() < self.glyphs {
                    let first = be16(data, at)?;
                    at += 2;
                    let left = if format == 1 {
                        let v = u16::from(*data.get(at)?);
                        at += 1;
                        v
                    } else {
                        let v = be16(data, at)?;
                        at += 2;
                        v
                    };
                    for k in 0..=left {
                        if sids.len() >= self.glyphs {
                            break;
                        }
                        sids.push(first.checked_add(k)?);
                    }
                }
            }
            _ => return None,
        }
        Some(sids)
    }

    
    pub(crate) fn codes(&self, data: &[u8]) -> Option<Codes> {
        match self.encoding {
            0 => return Some(Codes::Standard),
            1 => return Some(Codes::Expert),
            _ => {}
        }
        let sids = self.sids(data)?;
        let mut at = self.encoding;
        let mut format = *data.get(at)?;
        at += 1;
        let supplemented = format & 0x80 != 0;
        format &= 0x7f;
        let mut out: Vec<(u8, u16)> = Vec::new();
        match format {
            0 => {
                let count = usize::from(*data.get(at)?);
                at += 1;
                for i in 0..count {
                    let code = *data.get(at + i)?;
                    let glyph = i + 1;
                    if let Some(sid) = sids.get(glyph) {
                        out.push((code, *sid));
                    }
                }
                at += count;
            }
            1 => {
                let ranges = usize::from(*data.get(at)?);
                at += 1;
                let mut glyph = 1usize;
                for _ in 0..ranges {
                    let first = *data.get(at)?;
                    let left = *data.get(at + 1)?;
                    at += 2;
                    for k in 0..=u16::from(left) {
                        let code = u16::from(first).checked_add(k)?;
                        let code = u8::try_from(code).ok()?;
                        if let Some(sid) = sids.get(glyph) {
                            out.push((code, *sid));
                        }
                        glyph += 1;
                    }
                }
            }
            
            
            _ => return None,
        }
        if supplemented {
            let count = usize::from(*data.get(at)?);
            at += 1;
            for _ in 0..count {
                let code = *data.get(at)?;
                let sid = be16(data, at + 1)?;
                at += 3;
                out.retain(|(c, _)| *c != code);
                out.push((code, sid));
            }
        }
        Some(Codes::Listed(out))
    }
}


#[derive(Clone, Debug)]
pub(crate) enum Codes {
    
    Listed(Vec<(u8, u16)>),
    
    Standard,
    
    Expert,
}










pub fn simple_code_to_gid(pdf: &Pdf<'_>, font: &Dict, data: &[u8]) -> Option<Vec<Option<u16>>> {
    let cff = parse(data)?;
    if cff.cid {
        return None;
    }
    let names = cff.glyph_names(data)?;
    let mut gid_of: HashMap<&str, u16> = HashMap::new();
    for (gid, name) in names.iter().enumerate() {
        
        if let Ok(g) = u16::try_from(gid) {
            gid_of.entry(name.as_str()).or_insert(g);
        }
    }
    
    
    let mut by_code: HashMap<u8, String> =
        crate::formats::pdf_text::type1c_encoding_of(data).unwrap_or_default();
    if let Some(Obj::Dict(d)) = font.get("Encoding").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) {
        if let Some(Obj::Array(list)) =
            d.get("Differences").map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
        {
            let mut code: i64 = 0;
            for item in list {
                match item {
                    Obj::Int(n) => code = n,
                    Obj::Name(name) => {
                        if (0..=255).contains(&code) {
                            by_code.insert(code as u8, name.clone());
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    let mut table: Vec<Option<u16>> = vec![None; 256];
    for (code, name) in by_code {
        if let Some(slot) = table.get_mut(usize::from(code)) {
            *slot = gid_of.get(name.as_str()).copied();
        }
    }
    
    
    
    
    
    
    let base = font
        .get("Encoding")
        .map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
        .and_then(|e| match e {
            Obj::Name(n) => Some(n),
            Obj::Dict(d) => match d.get("BaseEncoding").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) {
                Some(Obj::Name(n)) => Some(n),
                _ => None,
            },
            _ => None,
        })
        .and_then(|n| crate::formats::pdf_text::base_encoding(&n));
    let table_chars = base.unwrap_or(&crate::formats::pdf_text::STANDARD);
    for code in 0..256usize {
        if matches!(table.get(code), Some(Some(_))) {
            continue;
        }
        let Some(&ch) = table_chars.get(code) else { continue };
        let Some(c) = char::from_u32(ch) else { continue };
        if c == '\0' {
            continue;
        }
        let mut hit: Option<u16> = None;
        let mut several = false;
        for (gid, name) in names.iter().enumerate() {
            let mapped = crate::formats::pdf_text::name_to_unicode(name);
            let mut it = mapped.chars();
            if !matches!((it.next(), it.next()), (Some(m), None) if m == c) {
                continue;
            }
            match u16::try_from(gid) {
                Ok(g) if hit.is_none() => hit = Some(g),
                Ok(_) => several = true,
                Err(_) => {}
            }
        }
        if !several {
            if let Some(slot) = table.get_mut(code) {
                *slot = hit;
            }
        }
    }
    Some(table)
}

