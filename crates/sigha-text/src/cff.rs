#[derive(Clone, Debug, Default)]
pub struct Index {
    ranges: Vec<(usize, usize)>,
}

impl Index {
    
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn get<'a>(&self, i: usize, data: &'a [u8]) -> Option<&'a [u8]> {
        let (start, end) = *self.ranges.get(i)?;
        data.get(start..end)
    }
}

pub type Dict = Vec<(Vec<f64>, u16)>;

pub fn be16(data: &[u8], at: usize) -> Option<u16> {
    sigha_base::buf::be16_at(data, at)
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    sigha_base::buf::be32_at(data, at)
}

pub fn index(data: &[u8], at: usize) -> Option<(Index, usize)> {
    let count = usize::from(be16(data, at)?);
    if count == 0 {
        return Some((Index::default(), at.checked_add(2)?));
    }
    let off_size = usize::from(*data.get(at.checked_add(2)?)?);
    if !(1..=4).contains(&off_size) {
        return None;
    }
    let offsets_at = at.checked_add(3)?;
    let data_at = offsets_at.checked_add(count.checked_add(1)?.checked_mul(off_size)?)?;
    let mut offsets = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let mut v = 0usize;
        for k in 0..off_size {
            let p = offsets_at.checked_add(i.checked_mul(off_size)?)?.checked_add(k)?;
            v = v << 8 | usize::from(*data.get(p)?);
        }
        offsets.push(v);
    }
    let first = *offsets.first()?;
    if first < 1 {
        return None;
    }
    let mut ranges = Vec::with_capacity(count);
    for pair in offsets.windows(2) {
        let (start, end) = (*pair.first()?, *pair.get(1)?);
        if end < start {
            return None;
        }
        let start = data_at.checked_add(start.checked_sub(1)?)?;
        let end = data_at.checked_add(end.checked_sub(1)?)?;
        if end > data.len() {
            return None;
        }
        ranges.push((start, end));
    }
    let next = data_at.checked_add(offsets.last().copied()?.checked_sub(1)?)?;
    Some((Index { ranges }, next))
}

pub fn dict(data: &[u8]) -> Option<Dict> {
    let mut out = Vec::new();
    let mut operands: Vec<f64> = Vec::new();
    let mut i = 0usize;
    while let Some(&b) = data.get(i) {
        match b {
            0..=21 => {
                i += 1;
                let op = if b == 12 { 0x0c00 | u16::from(*data.get(i)?) } else { u16::from(b) };
                if b == 12 {
                    i += 1;
                }
                out.push((std::mem::take(&mut operands), op));
            }
            28 => {
                let v = be16(data, i + 1)? as i16;
                operands.push(f64::from(v));
                i += 3;
            }
            29 => {
                let v = be32(data, i + 1)? as i32;
                operands.push(f64::from(v));
                i += 5;
            }
            30 => {
                let mut text = String::new();
                i += 1;
                'nibbles: loop {
                    let byte = *data.get(i)?;
                    i += 1;
                    for nib in [byte >> 4, byte & 0x0f] {
                        match nib {
                            0..=9 => text.push(char::from(b'0' + nib)),
                            0xa => text.push('.'),
                            0xb => text.push('E'),
                            0xc => text.push_str("E-"),
                            0xe => text.push('-'),
                            0xf => break 'nibbles,
                            _ => return None,
                        }
                    }
                }
                operands.push(text.parse().ok()?);
            }
            31 | 255 => {
                let v = be32(data, i + 1)? as i32;
                operands.push(f64::from(v) / 65536.0);
                i += 5;
            }
            32..=246 => {
                operands.push(f64::from(i32::from(b) - 139));
                i += 1;
            }
            247..=250 => {
                let v = (i32::from(b) - 247) * 256 + i32::from(*data.get(i + 1)?) + 108;
                operands.push(f64::from(v));
                i += 2;
            }
            251..=254 => {
                let v = -(i32::from(b) - 251) * 256 - i32::from(*data.get(i + 1)?) - 108;
                operands.push(f64::from(v));
                i += 2;
            }
            
            _ => return None,
        }
    }
    Some(out)
}

fn operands_of(entries: &Dict, op: u16) -> Option<&[f64]> {
    entries.iter().find(|(_, o)| *o == op).map(|(v, _)| v.as_slice())
}

fn offset_of(entries: &Dict, op: u16) -> Option<usize> {
    let v = *operands_of(entries, op)?.first()?;
    if v < 0.0 || !v.is_finite() {
        return None;
    }
    Some(v as usize)
}

fn number_of(entries: &Dict, op: u16, default: f64) -> f64 {
    operands_of(entries, op).and_then(|v| v.first().copied()).unwrap_or(default)
}

#[derive(Clone, Debug, Default)]
pub struct Private {
    
    pub default_width_x: f64,
    
    pub nominal_width_x: f64,
    
    pub subrs: Index,
}

const STANDARD_STRINGS: [&str; 391] = [
    ".notdef", "space", "exclam", "quotedbl", "numbersign", "dollar", "percent", "ampersand",
    "quoteright", "parenleft", "parenright", "asterisk", "plus", "comma", "hyphen", "period",
    "slash", "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    "colon", "semicolon", "less", "equal", "greater", "question", "at", "A", "B", "C", "D", "E",
    "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W",
    "X", "Y", "Z", "bracketleft", "backslash", "bracketright", "asciicircum", "underscore",
    "quoteleft", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
    "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "braceleft", "bar", "braceright",
    "asciitilde", "exclamdown", "cent", "sterling", "fraction", "yen", "florin", "section",
    "currency", "quotesingle", "quotedblleft", "guillemotleft", "guilsinglleft",
    "guilsinglright", "fi", "fl", "endash", "dagger", "daggerdbl", "periodcentered",
    "paragraph", "bullet", "quotesinglbase", "quotedblbase", "quotedblright", "guillemotright",
    "ellipsis", "perthousand", "questiondown", "grave", "acute", "circumflex", "tilde",
    "macron", "breve", "dotaccent", "dieresis", "ring", "cedilla", "hungarumlaut", "ogonek",
    "caron", "emdash", "AE", "ordfeminine", "Lslash", "Oslash", "OE", "ordmasculine", "ae",
    "dotlessi", "lslash", "oslash", "oe", "germandbls", "onesuperior", "logicalnot", "mu",
    "trademark", "Eth", "onehalf", "plusminus", "Thorn", "onequarter", "divide", "brokenbar",
    "degree", "thorn", "threequarters", "twosuperior", "registered", "minus", "eth", "multiply",
    "threesuperior", "copyright", "Aacute", "Acircumflex", "Adieresis", "Agrave", "Aring",
    "Atilde", "Ccedilla", "Eacute", "Ecircumflex", "Edieresis", "Egrave", "Iacute",
    "Icircumflex", "Idieresis", "Igrave", "Ntilde", "Oacute", "Ocircumflex", "Odieresis",
    "Ograve", "Otilde", "Scaron", "Uacute", "Ucircumflex", "Udieresis", "Ugrave", "Yacute",
    "Ydieresis", "Zcaron", "aacute", "acircumflex", "adieresis", "agrave", "aring", "atilde",
    "ccedilla", "eacute", "ecircumflex", "edieresis", "egrave", "iacute", "icircumflex",
    "idieresis", "igrave", "ntilde", "oacute", "ocircumflex", "odieresis", "ograve", "otilde",
    "scaron", "uacute", "ucircumflex", "udieresis", "ugrave", "yacute", "ydieresis", "zcaron",
    "exclamsmall", "Hungarumlautsmall", "dollaroldstyle", "dollarsuperior", "ampersandsmall",
    "Acutesmall", "parenleftsuperior", "parenrightsuperior", "twodotenleader", "onedotenleader",
    "zerooldstyle", "oneoldstyle", "twooldstyle", "threeoldstyle", "fouroldstyle",
    "fiveoldstyle", "sixoldstyle", "sevenoldstyle", "eightoldstyle", "nineoldstyle",
    "commasuperior", "threequartersemdash", "periodsuperior", "questionsmall", "asuperior",
    "bsuperior", "centsuperior", "dsuperior", "esuperior", "isuperior", "lsuperior",
    "msuperior", "nsuperior", "osuperior", "rsuperior", "ssuperior", "tsuperior", "ff", "ffi",
    "ffl", "parenleftinferior", "parenrightinferior", "Circumflexsmall", "hyphensuperior",
    "Gravesmall", "Asmall", "Bsmall", "Csmall", "Dsmall", "Esmall", "Fsmall", "Gsmall",
    "Hsmall", "Ismall", "Jsmall", "Ksmall", "Lsmall", "Msmall", "Nsmall", "Osmall", "Psmall",
    "Qsmall", "Rsmall", "Ssmall", "Tsmall", "Usmall", "Vsmall", "Wsmall", "Xsmall", "Ysmall",
    "Zsmall", "colonmonetary", "onefitted", "rupiah", "Tildesmall", "exclamdownsmall",
    "centoldstyle", "Lslashsmall", "Scaronsmall", "Zcaronsmall", "Dieresissmall", "Brevesmall",
    "Caronsmall", "Dotaccentsmall", "Macronsmall", "figuredash", "hypheninferior",
    "Ogoneksmall", "Ringsmall", "Cedillasmall", "questiondownsmall", "oneeighth",
    "threeeighths", "fiveeighths", "seveneighths", "onethird", "twothirds", "zerosuperior",
    "foursuperior", "fivesuperior", "sixsuperior", "sevensuperior", "eightsuperior",
    "ninesuperior", "zeroinferior", "oneinferior", "twoinferior", "threeinferior",
    "fourinferior", "fiveinferior", "sixinferior", "seveninferior", "eightinferior",
    "nineinferior", "centinferior", "dollarinferior", "periodinferior", "commainferior",
    "Agravesmall", "Aacutesmall", "Acircumflexsmall", "Atildesmall", "Adieresissmall",
    "Aringsmall", "AEsmall", "Ccedillasmall", "Egravesmall", "Eacutesmall", "Ecircumflexsmall",
    "Edieresissmall", "Igravesmall", "Iacutesmall", "Icircumflexsmall", "Idieresissmall",
    "Ethsmall", "Ntildesmall", "Ogravesmall", "Oacutesmall", "Ocircumflexsmall", "Otildesmall",
    "Odieresissmall", "OEsmall", "Oslashsmall", "Ugravesmall", "Uacutesmall",
    "Ucircumflexsmall", "Udieresissmall", "Yacutesmall", "Thornsmall", "Ydieresissmall",
    "001.000", "001.001", "001.002", "001.003", "Black", "Bold", "Book", "Light", "Medium",
    "Regular", "Roman", "Semibold",
];

const STANDARD_ENCODING: [(u8, &str); 150] = [
    (0x00, ".notdef"), (0x20, "space"), (0x21, "exclam"), (0x22, "quotedbl"),
    (0x23, "numbersign"), (0x24, "dollar"), (0x25, "percent"), (0x26, "ampersand"),
    (0x27, "quoteright"), (0x28, "parenleft"), (0x29, "parenright"), (0x2a, "asterisk"),
    (0x2b, "plus"), (0x2c, "comma"), (0x2d, "hyphen"), (0x2e, "period"), (0x2f, "slash"),
    (0x30, "zero"), (0x31, "one"), (0x32, "two"), (0x33, "three"), (0x34, "four"),
    (0x35, "five"), (0x36, "six"), (0x37, "seven"), (0x38, "eight"), (0x39, "nine"),
    (0x3a, "colon"), (0x3b, "semicolon"), (0x3c, "less"), (0x3d, "equal"), (0x3e, "greater"),
    (0x3f, "question"), (0x40, "at"), (0x41, "A"), (0x42, "B"), (0x43, "C"), (0x44, "D"),
    (0x45, "E"), (0x46, "F"), (0x47, "G"), (0x48, "H"), (0x49, "I"), (0x4a, "J"), (0x4b, "K"),
    (0x4c, "L"), (0x4d, "M"), (0x4e, "N"), (0x4f, "O"), (0x50, "P"), (0x51, "Q"), (0x52, "R"),
    (0x53, "S"), (0x54, "T"), (0x55, "U"), (0x56, "V"), (0x57, "W"), (0x58, "X"), (0x59, "Y"),
    (0x5a, "Z"), (0x5b, "bracketleft"), (0x5c, "backslash"), (0x5d, "bracketright"),
    (0x5e, "asciicircum"), (0x5f, "underscore"), (0x60, "quoteleft"), (0x61, "a"), (0x62, "b"),
    (0x63, "c"), (0x64, "d"), (0x65, "e"), (0x66, "f"), (0x67, "g"), (0x68, "h"), (0x69, "i"),
    (0x6a, "j"), (0x6b, "k"), (0x6c, "l"), (0x6d, "m"), (0x6e, "n"), (0x6f, "o"), (0x70, "p"),
    (0x71, "q"), (0x72, "r"), (0x73, "s"), (0x74, "t"), (0x75, "u"), (0x76, "v"), (0x77, "w"),
    (0x78, "x"), (0x79, "y"), (0x7a, "z"), (0x7b, "braceleft"), (0x7c, "bar"),
    (0x7d, "braceright"), (0x7e, "asciitilde"), (0xa1, "exclamdown"), (0xa2, "cent"),
    (0xa3, "sterling"), (0xa4, "fraction"), (0xa5, "yen"), (0xa6, "florin"), (0xa7, "section"),
    (0xa8, "currency"), (0xa9, "quotesingle"), (0xaa, "quotedblleft"), (0xab, "guillemotleft"),
    (0xac, "guilsinglleft"), (0xad, "guilsinglright"), (0xae, "fi"), (0xaf, "fl"),
    (0xb1, "endash"), (0xb2, "dagger"), (0xb3, "daggerdbl"), (0xb4, "periodcentered"),
    (0xb6, "paragraph"), (0xb7, "bullet"), (0xb8, "quotesinglbase"), (0xb9, "quotedblbase"),
    (0xba, "quotedblright"), (0xbb, "guillemotright"), (0xbc, "ellipsis"),
    (0xbd, "perthousand"), (0xbf, "questiondown"), (0xc1, "grave"), (0xc2, "acute"),
    (0xc3, "circumflex"), (0xc4, "tilde"), (0xc5, "macron"), (0xc6, "breve"),
    (0xc7, "dotaccent"), (0xc8, "dieresis"), (0xca, "ring"), (0xcb, "cedilla"),
    (0xcd, "hungarumlaut"), (0xce, "ogonek"), (0xcf, "caron"), (0xd0, "emdash"), (0xe1, "AE"),
    (0xe3, "ordfeminine"), (0xe8, "Lslash"), (0xe9, "Oslash"), (0xea, "OE"),
    (0xeb, "ordmasculine"), (0xf1, "ae"), (0xf5, "dotlessi"), (0xf8, "lslash"),
    (0xf9, "oslash"), (0xfa, "oe"), (0xfb, "germandbls"),
];

#[derive(Clone, Debug, Default)]
pub struct Program {
    charstrings: Index,
    global_subrs: Index,
    
    privates: Vec<Private>,
    
    fd_select: Vec<u8>,
    
    cids: Vec<u32>,
    
    strings: Index,
    
    sids: Vec<u16>,
    
    upem: f32,
    cid: bool,
}

const TOP_CHARSET: u16 = 15;
const TOP_FONT_MATRIX: u16 = 0x0c07;
const TOP_CHARSTRINGS: u16 = 17;
const TOP_PRIVATE: u16 = 18;
const TOP_ROS: u16 = 0x0c1e;
const TOP_FDARRAY: u16 = 0x0c24;
const TOP_FDSELECT: u16 = 0x0c25;
const PRIV_SUBRS: u16 = 19;
const PRIV_DEFAULT_WIDTH: u16 = 20;
const PRIV_NOMINAL_WIDTH: u16 = 21;

fn private_at(data: &[u8], entries: &Dict) -> Option<Private> {
    let ops = operands_of(entries, TOP_PRIVATE)?;
    let size = *ops.first()?;
    let off = *ops.get(1)?;
    if size < 0.0 || off < 0.0 {
        return None;
    }
    let (size, off) = (size as usize, off as usize);
    let d = dict(data.get(off..off.checked_add(size)?)?)?;
    let subrs = match offset_of(&d, PRIV_SUBRS) {
        Some(rel) => index(data, off.checked_add(rel)?)?.0,
        None => Index::default(),
    };
    Some(Private {
        default_width_x: number_of(&d, PRIV_DEFAULT_WIDTH, 0.0),
        nominal_width_x: number_of(&d, PRIV_NOMINAL_WIDTH, 0.0),
        subrs,
    })
}

fn fd_select(data: &[u8], at: usize, glyphs: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(glyphs);
    match *data.get(at)? {
        0 => {
            for g in 0..glyphs {
                out.push(*data.get(at.checked_add(1)?.checked_add(g)?)?);
            }
        }
        3 => {
            let n = usize::from(be16(data, at.checked_add(1)?)?);
            let base = at.checked_add(3)?;
            let mut first = usize::from(be16(data, base)?);
            if first != 0 {
                return None;
            }
            for r in 0..n {
                let p = base.checked_add(r.checked_mul(3)?)?;
                let fd = *data.get(p.checked_add(2)?)?;
                let next = usize::from(be16(data, p.checked_add(3)?)?);
                if next < first || next > glyphs {
                    return None;
                }
                out.extend(std::iter::repeat_n(fd, next - first));
                first = next;
            }
            if out.len() != glyphs {
                return None;
            }
        }
        _ => return None,
    }
    Some(out)
}

fn cid_charset(data: &[u8], at: usize, glyphs: usize) -> Option<Vec<u32>> {
    let runs = charset_runs(data, at, glyphs)?;
    Some(runs.into_iter().map(u32::from).collect())
}

fn name_charset(data: &[u8], at: usize, glyphs: usize) -> Option<Vec<u16>> {
    charset_runs(data, at, glyphs)
}

fn charset_runs(data: &[u8], at: usize, glyphs: usize) -> Option<Vec<u16>> {
    if glyphs == 0 {
        return None;
    }
    let mut out: Vec<u16> = Vec::with_capacity(glyphs);
    out.push(0);
    let mut p = at;
    let format = *data.get(p)?;
    p += 1;
    match format {
        0 => {
            while out.len() < glyphs {
                out.push(be16(data, p)?);
                p = p.checked_add(2)?;
            }
        }
        1 | 2 => {
            while out.len() < glyphs {
                let first = be16(data, p)?;
                let (more, after) = if format == 1 {
                    (u16::from(*data.get(p.checked_add(2)?)?), p.checked_add(3)?)
                } else {
                    (be16(data, p.checked_add(2)?)?, p.checked_add(4)?)
                };
                p = after;
                for i in 0..=more {
                    if out.len() == glyphs {
                        return None; 
                    }
                    out.push(first.checked_add(i)?);
                }
            }
        }
        _ => return None,
    }
    Some(out)
}

fn units_per_em_of(entries: &Dict) -> f32 {
    let scale = operands_of(entries, TOP_FONT_MATRIX)
        .and_then(|v| v.first().copied())
        .unwrap_or(0.001);
    if !scale.is_finite() || scale <= 0.0 {
        return 1000.0;
    }
    let upem = 1.0 / scale;
    if upem.is_finite() && upem > 0.0 && upem < 1_000_000.0 {
        upem as f32
    } else {
        1000.0
    }
}

impl Program {
    
    pub fn parse(data: &[u8]) -> Option<Program> {
        if *data.first()? != 1 {
            return None;
        }
        let header_size = usize::from(*data.get(2)?);
        let (_, after_names) = index(data, header_size)?;
        let (top, after_top) = index(data, after_names)?;
        let (strings, after_strings) = index(data, after_top)?;
        let (global_subrs, _) = index(data, after_strings)?;
        let entries = dict(top.get(0, data)?)?;
        let (charstrings, _) = index(data, offset_of(&entries, TOP_CHARSTRINGS)?)?;
        let glyphs = charstrings.len();
        let cid = operands_of(&entries, TOP_ROS).is_some();
        
        let cids = if cid {
            match offset_of(&entries, TOP_CHARSET) {
                None | Some(0) => (0..glyphs as u32).collect(),
                Some(at) if at > 2 => cid_charset(data, at, glyphs)?,
                Some(_) => return None, 
            }
        } else {
            Vec::new()
        };
        
        let sids = if cid {
            Vec::new()
        } else {
            match offset_of(&entries, TOP_CHARSET) {
                None | Some(0) => (0..glyphs)
                    .map(|i| u16::try_from(i).ok())
                    .collect::<Option<Vec<u16>>>()
                    .unwrap_or_default(),
                Some(at) if at > 2 => name_charset(data, at, glyphs).unwrap_or_default(),
                Some(_) => Vec::new(), 
            }
        };
        let upem = units_per_em_of(&entries);
        let (privates, fd_select) = if cid {
            let (fds, _) = index(data, offset_of(&entries, TOP_FDARRAY)?)?;
            let mut v = Vec::with_capacity(fds.len());
            for i in 0..fds.len() {
                v.push(private_at(data, &dict(fds.get(i, data)?)?)?);
            }
            let sel = fd_select(data, offset_of(&entries, TOP_FDSELECT)?, glyphs)?;
            if sel.iter().any(|&f| usize::from(f) >= v.len()) {
                return None;
            }
            (v, sel)
        } else {
            
            (vec![private_at(data, &entries).unwrap_or_default()], Vec::new())
        };
        Some(Program {
            charstrings,
            global_subrs,
            privates,
            fd_select,
            cids,
            strings,
            sids,
            upem,
            cid,
        })
    }

    pub fn glyph_count(&self) -> usize {
        self.charstrings.len()
    }

    pub fn is_cid(&self) -> bool {
        self.cid
    }

    pub fn units_per_em(&self) -> f32 {
        if self.upem > 0.0 {
            self.upem
        } else {
            1000.0
        }
    }

    pub fn gid_for_cid(&self, cid: u32) -> Option<usize> {
        if !self.cid {
            return None;
        }
        self.cids.iter().position(|&c| c == cid)
    }

    pub fn gid_for_sid(&self, sid: u16) -> Option<usize> {
        if self.cid {
            return None;
        }
        self.sids.iter().position(|&s| s == sid)
    }

    pub fn gid_for_standard_code(&self, code: u8, data: &[u8]) -> Option<usize> {
        let name = STANDARD_ENCODING.iter().find(|(c, _)| *c == code).map(|(_, n)| *n)?;
        self.gid_for_name(name, data)
    }

    // g is drawn from 1..self.sids.len().
    #[allow(clippy::indexing_slicing)]
    pub fn gid_for_name(&self, name: &str, data: &[u8]) -> Option<usize> {
        if self.cid {
            return None;
        }
        (1..self.sids.len()).find(|&g| self.sid_name(self.sids[g], data).as_deref() == Some(name))
    }

    pub fn sid_name(&self, sid: u16, data: &[u8]) -> Option<String> {
        if let Some(name) = STANDARD_STRINGS.get(usize::from(sid)) {
            return Some((*name).to_string());
        }
        let i = usize::from(sid).checked_sub(STANDARD_STRINGS.len())?;
        Some(String::from_utf8_lossy(self.strings.get(i, data)?).into_owned())
    }

    pub fn advance(&self, gid: usize, data: &[u8]) -> Option<f64> {
        let code = self.charstring(gid, data)?;
        let private = self.private_of(gid)?;
        Some(crate::charstring::advance(
            code,
            data,
            &self.global_subrs,
            &private.subrs,
            private.default_width_x,
            private.nominal_width_x,
        ))
    }

    pub fn charstring<'a>(&self, gid: usize, data: &'a [u8]) -> Option<&'a [u8]> {
        self.charstrings.get(gid, data)
    }

    pub fn global_subrs(&self) -> &Index {
        &self.global_subrs
    }

    pub fn private_of(&self, gid: usize) -> Option<&Private> {
        if gid >= self.charstrings.len() {
            return None;
        }
        let fd = if self.cid { usize::from(*self.fd_select.get(gid)?) } else { 0 };
        self.privates.get(fd)
    }

    pub fn outline(
        &self,
        gid: usize,
        data: &[u8],
        sink: &mut dyn crate::font::OutlineSink,
    ) -> Option<crate::font::Bbox> {
        let code = self.charstring(gid, data)?;
        let private = self.private_of(gid)?;
        let (bbox, seac) =
            crate::charstring::outline_seac(code, data, &self.global_subrs, &private.subrs, sink)?;
        let Some(seac) = seac else {
            return bbox;
        };
        
        let base = self.gid_for_standard_code(seac.bchar, data)?;
        let accent = self.gid_for_standard_code(seac.achar, data)?;
        let mut union: Option<crate::font::Bbox> = None;
        for (g, dx, dy) in [(base, 0.0, 0.0), (accent, seac.adx, seac.ady)] {
            let part = self.charstring(g, data)?;
            let private = self.private_of(g)?;
            let mut shifted = Shifted { sink: &mut *sink, dx, dy };
            let b = crate::charstring::outline(part, data, &self.global_subrs, &private.subrs, &mut shifted)?;
            
            let b = crate::font::Bbox { x_min: b.x_min + dx, y_min: b.y_min + dy, x_max: b.x_max + dx, y_max: b.y_max + dy };
            union = Some(match (union, b) {
                (None, b) => b,
                (Some(u), b) => crate::font::Bbox {
                    x_min: u.x_min.min(b.x_min),
                    y_min: u.y_min.min(b.y_min),
                    x_max: u.x_max.max(b.x_max),
                    y_max: u.y_max.max(b.y_max),
                },
            });
        }
        union
    }

    pub fn font_dict_count(&self) -> usize {
        self.privates.len()
    }
}

struct Shifted<'a> {
    sink: &'a mut dyn crate::font::OutlineSink,
    dx: f32,
    dy: f32,
}

impl crate::font::OutlineSink for Shifted<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.sink.move_to(x + self.dx, y + self.dy)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.sink.line_to(x + self.dx, y + self.dy)
    }
    fn quad_to(&mut self, a: f32, b: f32, c: f32, d: f32) {
        self.sink.quad_to(a + self.dx, b + self.dy, c + self.dx, d + self.dy)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) {
        self.sink
            .curve_to(a + self.dx, b + self.dy, c + self.dx, d + self.dy, e + self.dx, f + self.dy)
    }
    fn close(&mut self) {
        self.sink.close()
    }
}

// expect_used is allowed in this module's tests because each one carries a
// message that says what failed; unwrap_used and indexing_slicing are not
// allowed here, and the fixture builds its bytes without indexing.
#[allow(clippy::expect_used)]
#[cfg(test)]
mod cid_fixture {
    use super::*;

    fn num(v: i32) -> Vec<u8> {
        let mut b = vec![29u8];
        b.extend_from_slice(&v.to_be_bytes());
        b
    }

    fn index(items: &[Vec<u8>]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&(items.len() as u16).to_be_bytes());
        if items.is_empty() {
            return b;
        }
        b.push(4);
        let mut off: u32 = 1;
        b.extend_from_slice(&off.to_be_bytes());
        for it in items {
            off += it.len() as u32;
            b.extend_from_slice(&off.to_be_bytes());
        }
        for it in items {
            b.extend_from_slice(it);
        }
        b
    }

    /// A CID-keyed CFF program written out by hand: a ROS, a charset naming CIDs,
    /// an FDSelect that gives every glyph the one Font DICT, and three CharStrings.
    fn cid_program(ros: bool) -> Vec<u8> {
        let header = [1u8, 0, 4, 4];
        let names = index(&[b"Handmade".to_vec()]);
        let strings: Vec<u8> = index(&[]);
        let gsubrs: Vec<u8> = index(&[]);
        let charstrings = index(&[vec![14u8], vec![14u8], vec![14u8]]);
        // charset format 0: glyphs 1 and 2 have CID 1 and CID 2
        let charset = vec![0u8, 0, 1, 0, 2];
        // FDSelect format 0: one byte per glyph, all font 0
        let fdselect = vec![0u8, 0, 0, 0];
        // Private DICT: defaultWidthX only, so it is not empty
        let mut private = num(500);
        private.push(20);
        let fdarray = index(&[{
            let mut d = Vec::new();
            d.extend_from_slice(&num(private.len() as i32));
            d.extend_from_slice(&num(0)); // patched below
            d.push(18);
            d
        }]);
        // The top DICT is all fixed-size operands, so its length does not depend on
        // the offsets it holds and the layout can be computed once.
        let top_dict = |charset: i32, charstrings: i32, fdarray: i32, fdselect: i32| {
            let mut d = Vec::new();
            if ros {
                for v in [0, 0, 0] {
                    d.extend_from_slice(&num(v));
                }
                d.extend_from_slice(&[12, 30]); // ROS
            }
            d.extend_from_slice(&num(charset));
            d.push(15); // Charset
            d.extend_from_slice(&num(charstrings));
            d.push(17); // CharStrings
            d.extend_from_slice(&num(fdarray));
            d.extend_from_slice(&[12, 36]); // FDArray
            d.extend_from_slice(&num(fdselect));
            d.extend_from_slice(&[12, 37]); // FDSelect
            d
        };
        let top_len = top_dict(0, 0, 0, 0).len();
        let top_index_len = 2 + 1 + 4 * 2 + top_len;
        let prefix = header.len() + names.len() + top_index_len + strings.len() + gsubrs.len();
        let charset_at = prefix;
        let fdselect_at = charset_at + charset.len();
        let charstrings_at = fdselect_at + fdselect.len();
        let fdarray_at = charstrings_at + charstrings.len();
        let private_at_off = fdarray_at + fdarray.len();
        let top = top_dict(
            charset_at as i32,
            charstrings_at as i32,
            fdarray_at as i32,
            fdselect_at as i32,
        );
        assert_eq!(top.len(), top_len, "the top DICT is a fixed size");

        let mut fd = Vec::new();
        fd.extend_from_slice(&num(private.len() as i32));
        fd.extend_from_slice(&num(private_at_off as i32));
        fd.push(18);
        let fdarray = index(&[fd]);

        let mut out = Vec::new();
        out.extend_from_slice(&header);
        out.extend_from_slice(&names);
        out.extend_from_slice(&index(&[top]));
        out.extend_from_slice(&strings);
        out.extend_from_slice(&gsubrs);
        out.extend_from_slice(&charset);
        out.extend_from_slice(&fdselect);
        out.extend_from_slice(&charstrings);
        out.extend_from_slice(&fdarray);
        out.extend_from_slice(&private);
        out
    }

    #[test]
    fn a_hand_written_cid_keyed_program_parses_and_maps_cids_to_glyphs() {
        let data = cid_program(true);
        let p = Program::parse(&data).expect("the program parses");
        assert!(p.cid, "ROS makes it CID-keyed");
        assert_eq!(p.charstrings.len(), 3, "three CharStrings");
        assert_eq!(p.cids, vec![0, 1, 2], "glyph 1 is CID 1, glyph 2 is CID 2, glyph 0 is CID 0");
        assert_eq!(p.charstrings.get(1, &data), Some(&[14u8][..]), "the CharStrings INDEX is reached");
        assert_eq!(p.fd_select, vec![0, 0, 0], "every glyph is in Font DICT 0");
        assert_eq!(p.privates.len(), 1, "one Font DICT, one Private DICT");
        // The ROS is what makes it CID-keyed, and without it the same bytes are read
        // as a name-keyed program: that is the field this fixture turns on, so a
        // reader that stopped honouring ROS fails here rather than passing quietly.
        let name_keyed = Program::parse(&cid_program(false)).expect("it parses either way");
        assert!(!name_keyed.cid, "without ROS the program is not CID-keyed");
        assert!(name_keyed.cids.is_empty(), "a name-keyed program has no CIDs");
    }
}
