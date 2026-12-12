use std::collections::HashSet;

use crate::inflate;
use crate::Error;

/// Objects in one PDF.
///
/// 8,388,607 is the format's own ceiling: ISO 32000-1 Annex C, Table C.1, the
/// limits a conforming reader is expected to accommodate, gives that number of
/// indirect objects in a file. Two million was below it, so a file the format
/// says must open was refused; the map this counts against is 12 bytes an
/// object, and at this ceiling it is 96 MiB.
pub const MAX_OBJECTS: usize = 8_388_607;

pub const MAX_STREAM: usize = 64 << 20;

const MAX_REVISIONS: usize = 64;

pub const MAX_DEPTH: usize = 64;

const TAIL: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(String),
    Array(Vec<Obj>),
    Dict(Dict),
    Ref(u32, u16),
    Stream(Stream),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dict(Vec<(String, Obj)>);

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub dict: Dict,
    
    pub raw: Vec<u8>,
}

impl Dict {
    pub fn get(&self, key: &str) -> Option<&Obj> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, &Obj)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Obj> {
        self.0.iter_mut().map(|(_, v)| v)
    }

    pub fn push(&mut self, key: String, value: Obj) {
        self.0.push((key, value));
    }

    pub fn set(&mut self, key: &str, value: Obj) {
        self.0.retain(|(k, _)| k != key);
        self.0.push((key.to_string(), value));
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn name(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Obj::Name(n) => Some(n.as_str()),
            _ => { sigha_base::law!(catchall); None },
        }
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Obj::Int(i) => Some(*i),
            Obj::Real(r) => Some(*r as i64),
            _ => { sigha_base::law!(catchall); None },
        }
    }

    pub fn dict(&self, key: &str) -> Option<&Dict> {
        match self.get(key)? {
            Obj::Dict(d) => Some(d),
            _ => { sigha_base::law!(catchall); None },
        }
    }

    pub fn array(&self, key: &str) -> Option<&[Obj]> {
        match self.get(key)? {
            Obj::Array(a) => Some(a.as_slice()),
            _ => { sigha_base::law!(catchall); None },
        }
    }
}

impl Obj {
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(&s.dict),
            _ => { sigha_base::law!(catchall); None },
        }
    }
}

struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok<'a> {
    
    Delim(&'static str),
    Name(String),
    
    Num(&'a [u8]),
    Str(Vec<u8>),
    
    Word(&'a [u8]),
    Eof,
}

impl<'a> Lexer<'a> {
    fn new(b: &'a [u8]) -> Self {
        Lexer { b, i: 0 }
    }

    fn at(b: &'a [u8], i: usize) -> Self {
        Lexer { b, i }
    }

    fn peek(&self, n: usize) -> &'a [u8] {
        self.b.get(self.i..self.i + n).unwrap_or(&[])
    }

    fn peek_byte(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn skip_space(&mut self) {
        loop {
            match self.peek_byte() {
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'\0' | b'\x0c') => self.i += 1,
                Some(b'%') => {
                    while let Some(c) = self.peek_byte() {
                        self.i += 1;
                        if c == b'\n' || c == b'\r' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn structural_ahead(&mut self) -> Option<&'static str> {
        let save = self.i;
        self.skip_space();
        let found = match self.next() {
            Ok(Tok::Word(w)) => match w {
                b"endobj" => Some("endobj"),
                b"endstream" => Some("endstream"),
                b"obj" => Some("obj"),
                b"stream" => Some("stream"),
                b"xref" => Some("xref"),
                b"trailer" => Some("trailer"),
                b"startxref" => Some("startxref"),
                _ => None,
            },
            _ => { sigha_base::law!(catchall); None },
        };
        self.i = save;
        found
    }

    fn next(&mut self) -> Result<Tok<'a>, Error> {
        self.skip_space();
        let Some(c) = self.peek_byte() else {
            return Ok(Tok::Eof);
        };
        match c {
            b'<' => {
                if self.b.get(self.i + 1) == Some(&b'<') {
                    self.i += 2;
                    return Ok(Tok::Delim("<<"));
                }
                self.hex_string()
            }
            b'>' => {
                if self.b.get(self.i + 1) == Some(&b'>') {
                    self.i += 2;
                    return Ok(Tok::Delim(">>"));
                }
                self.i += 1;
                Ok(Tok::Delim(">"))
            }
            b'[' => {
                self.i += 1;
                Ok(Tok::Delim("["))
            }
            b']' => {
                self.i += 1;
                Ok(Tok::Delim("]"))
            }
            b'(' => self.literal_string(),
            b'/' => {
                self.i += 1;
                Ok(Tok::Name(self.name()))
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let start = self.i;
                self.i += 1;
                while let Some(c) = self.peek_byte() {
                    if c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E') {
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                Ok(Tok::Num(self.b.get(start..self.i).unwrap_or(&[])))
            }
            _ => {
                let start = self.i;
                while let Some(c) = self.peek_byte() {
                    if c.is_ascii_whitespace() || matches!(c, b'/' | b'[' | b']' | b'<' | b'>' | b'(' | b')' | b'%' | b'{' | b'}') {
                        break;
                    }
                    self.i += 1;
                }
                if start == self.i {
                    self.i += 1;
                    return Ok(Tok::Delim("?"));
                }
                Ok(Tok::Word(self.b.get(start..self.i).unwrap_or(&[])))
            }
        }
    }

    fn name(&mut self) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek_byte() {
            if c.is_ascii_whitespace() || matches!(c, b'/' | b'[' | b']' | b'<' | b'>' | b'(' | b')' | b'%' | b'{' | b'}') {
                break;
            }
            if c == b'#' {
                let hi = self.b.get(self.i + 1).copied().and_then(hex_digit);
                let lo = self.b.get(self.i + 2).copied().and_then(hex_digit);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push((hi * 16 + lo) as char);
                    self.i += 3;
                    continue;
                }
            }
            out.push(c as char);
            self.i += 1;
        }
        out
    }

    fn hex_string(&mut self) -> Result<Tok<'a>, Error> {
        self.i += 1;
        let mut nibbles: Vec<u8> = Vec::new();
        loop {
            let Some(c) = self.peek_byte() else {
                return Err(Error::Pdf("a hex string is not closed".into()));
            };
            self.i += 1;
            if c == b'>' {
                break;
            }
            if let Some(d) = hex_digit(c) {
                nibbles.push(d);
            }
        }
        let mut out = Vec::with_capacity(nibbles.len() / 2 + 1);
        for pair in nibbles.chunks(2) {
            let hi = pair.first().copied().unwrap_or(0);
            let lo = pair.get(1).copied().unwrap_or(0);
            out.push(hi * 16 + lo);
        }
        Ok(Tok::Str(out))
    }

    fn literal_string(&mut self) -> Result<Tok<'a>, Error> {
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        let mut depth = 1usize;
        loop {
            let Some(c) = self.peek_byte() else {
                return Err(Error::Pdf("a string is not closed".into()));
            };
            self.i += 1;
            match c {
                b'\\' => {
                    let Some(e) = self.peek_byte() else {
                        return Err(Error::Pdf("a string ends in a backslash".into()));
                    };
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'(' | b')' | b'\\' => out.push(e),
                        b'\n' => {}
                        b'\r' => {
                            if self.peek_byte() == Some(b'\n') {
                                self.i += 1;
                            }
                        }
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek_byte() {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + u32::from(d - b'0');
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push((v & 0xff) as u8);
                        }
                        other => out.push(other),
                    }
                }
                b'(' => {
                    depth += 1;
                    out.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                _ => out.push(c),
            }
        }
        Ok(Tok::Str(out))
    }
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn num(t: &[u8]) -> Option<Obj> {
    let s = std::str::from_utf8(t).ok()?;
    if let Ok(i) = s.parse::<i64>() {
        return Some(Obj::Int(i));
    }
    s.parse::<f64>().ok().map(Obj::Real)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    
    Free,
    
    At(usize),
    
    InStream { stream: u32, index: u32 },
}

/// One object per row, sorted by number, in twelve bytes.
///
/// The map used to be a `HashMap<u32, Entry>`: at a million objects that is
/// 35.8 bytes an object measured, before the slots a hash map keeps empty, and
/// a file chooses how many objects it asks for. At the two million this tree
/// allowed, that was 78 MiB of map; at the format's own ceiling of 8,388,607
/// objects it was 327 MiB, and that cost is the reason the limit was never
/// raised to where the format says it should be.
///
/// A row here is three words and nothing is empty: the number with its kind in
/// the top bit, then the offset, or the object stream and the index inside it.
/// 8,388,607 rows are 96 MiB.
///
/// Rows arrive a section at a time, so they are collected in `staging` and
/// merged into `rows` when the section ends: a merge sorts once and keeps the
/// row already there, which is how a newer revision wins over an older one.
pub(crate) struct ObjectMap {
    rows: Vec<(u32, u32, u32)>,
    staging: Vec<(u32, u32, u32)>,
}

/// The top bit of the number word says the object lives inside an object
/// stream. The format's own ceiling is 8,388,607 objects, so a number this
/// large is a file lying about its numbers, and it is refused instead of being
/// stored with the bit overwritten.
const IN_STREAM: u32 = 1 << 31;

const NUMBER_MASK: u32 = IN_STREAM - 1;

fn row_of(number: u32, entry: Entry) -> (u32, u32, u32) {
    match entry {
        Entry::Free => (number, 0, 0),
        Entry::At(off) => (number, off as u32, 0),
        Entry::InStream { stream, index } => (number | IN_STREAM, stream, index),
    }
}

fn entry_of(row: (u32, u32, u32)) -> Entry {
    if row.0 & IN_STREAM != 0 {
        Entry::InStream { stream: row.1, index: row.2 }
    } else if row.1 == 0 {
        Entry::Free
    } else {
        Entry::At(row.1 as usize)
    }
}

impl ObjectMap {
    fn new() -> ObjectMap {
        ObjectMap { rows: Vec::new(), staging: Vec::new() }
    }

    fn len(&self) -> usize {
        self.rows.len() + self.staging.len()
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn clear(&mut self) {
        self.rows.clear();
        self.staging.clear();
    }

    /// Add one row, or say no when its number cannot be written down.
    ///
    /// A number written twice in a row replaces the row just written instead of
    /// adding a second one: a section that lists an object twice is one object,
    /// and the budget it is checked against counts objects.
    fn push(&mut self, number: u32, entry: Entry) -> bool {
        if number > NUMBER_MASK {
            return false;
        }
        if let Some(last) = self.staging.last()
            && last.0 & NUMBER_MASK == number
        {
            self.staging.pop();
        }
        self.staging.push(row_of(number, entry));
        true
    }

    /// Record one object, or refuse the file when the table is full.
    ///
    /// A number already in the finished table is a newer revision rewriting an
    /// object an older one named: the same object, replaced, spending nothing.
    /// A number written twice in a row in the batch being collected is the same
    /// thing, and the row just written is replaced in place.
    fn write(&mut self, number: u32, entry: Entry, limit: usize) -> Result<(), Error> {
        if number > NUMBER_MASK {
            return Err(Error::Limit { what: "an object number", limit: u64::from(NUMBER_MASK) });
        }
        if let Some(at) = self.in_rows(number) {
            self.replace(at, entry);
            return Ok(());
        }
        if let Some(last) = self.staging.last()
            && last.0 & NUMBER_MASK == number
        {
            self.staging.pop();
            self.staging.push(row_of(number, entry));
            return Ok(());
        }
        if self.len() >= limit {
            return Err(Error::Limit { what: "objects in a PDF", limit: limit as u64 });
        }
        self.staging.push(row_of(number, entry));
        Ok(())
    }

    /// Where `number` already sits in the finished table.
    fn in_rows(&self, number: u32) -> Option<usize> {
        self.rows.binary_search_by_key(&number, |r| r.0 & NUMBER_MASK).ok()
    }

    fn replace(&mut self, at: usize, entry: Entry) {
        if let Some(slot) = self.rows.get_mut(at) {
            let number = slot.0 & NUMBER_MASK;
            *slot = row_of(number, entry);
        }
    }

    fn get(&self, number: u32) -> Option<Entry> {
        if let Ok(at) = self.rows.binary_search_by_key(&number, |r| r.0 & NUMBER_MASK) {
            return self.rows.get(at).map(|r| entry_of(*r));
        }
        self.staging
            .iter()
            .rev()
            .find(|r| r.0 & NUMBER_MASK == number)
            .map(|r| entry_of(*r))
    }

    fn numbers(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.rows.iter().map(|r| r.0 & NUMBER_MASK).collect();
        v.extend(self.staging.iter().map(|r| r.0 & NUMBER_MASK));
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Sort what arrived since the last merge and fold it into the table, one
    /// row per number, the row already there winning.
    fn merge(&mut self) {
        if self.staging.is_empty() {
            return;
        }
        self.staging.sort_unstable_by_key(|r| r.0 & NUMBER_MASK);
        // A number written twice in one batch is one object; the first is the
        // one kept, and `sort_unstable` is allowed to reorder equals, so the
        // batch is deduplicated by the same rule the merge uses on the table.
        self.staging.dedup_by_key(|r| r.0 & NUMBER_MASK);
        if self.rows.is_empty() {
            std::mem::swap(&mut self.rows, &mut self.staging);
            return;
        }
        let mut staged = std::mem::take(&mut self.staging);
        let mut out: Vec<(u32, u32, u32)> = Vec::with_capacity(self.rows.len() + staged.len());
        let (mut i, mut j) = (0usize, 0usize);
        // `get` rather than `rows[i]`: the indices are in range by the loop's own
        // condition, and the workspace denies `clippy::indexing_slicing`, so a
        // walk that says so in the type rather than in an invariant comment is
        // the one that can be read as safe.
        while let (Some(a), Some(b)) = (self.rows.get(i), staged.get(j)) {
            let (an, bn) = (a.0 & NUMBER_MASK, b.0 & NUMBER_MASK);
            if an < bn {
                out.push(*a);
                i += 1;
            } else if an > bn {
                out.push(*b);
                j += 1;
            } else {
                out.push(*a);
                i += 1;
                j += 1;
            }
        }
        out.extend(self.rows.drain(i..));
        out.extend(staged.drain(j..));
        self.rows = out;
    }
}

struct Section {
    prev: Option<usize>,
}

pub struct Pdf<'a> {
    bytes: &'a [u8],
    entries: ObjectMap,
    
    /// Objects this file may name. `MAX_OBJECTS` for a file a person opens; a
    /// test that has to stand at the boundary sets it lower instead of building
    /// eight million objects.
    object_limit: usize,
    
    pub trailer: Dict,
    pub warnings: Vec<String>,
    
    pub rebuilt: bool,
    
    pub adler_bad: std::cell::Cell<usize>,
    
    pub streams_lost: std::cell::Cell<usize>,

    /// Content streams refused because they asked for more than the reader
    /// will decode. Kept apart from the damaged ones: the text may be there.
    pub streams_too_large: std::cell::Cell<usize>,
    
    pub contents_unread: std::cell::Cell<usize>,
    
    pub length_repaired: std::cell::Cell<usize>,
    
    pub truncated: std::cell::Cell<usize>,
    
    pub unfiltered_flate: std::cell::Cell<usize>,
    
    decryptor: Option<crate::pdf_crypt::Decryptor>,
    
    encrypt_object: Option<u32>,
    
    crypt_filters: Vec<(String, crate::pdf_crypt::Method)>,
}

impl<'a> Pdf<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Pdf<'a>, Error> {
        Pdf::open_inner(bytes, MAX_OBJECTS)
    }

    /// Open with a ceiling other than the format's own.
    ///
    /// The guard this counts against lives in `read_table` and in
    /// `read_stream_xref`, on the path a file takes and not on a function a
    /// test can call. A test that has to stand at the boundary needs the
    /// ceiling it can reach, so it comes in here; nothing else does.
    #[cfg(test)]
    fn open_within(bytes: &'a [u8], object_limit: usize) -> Result<Pdf<'a>, Error> {
        Pdf::open_inner(bytes, object_limit)
    }

    fn open_inner(bytes: &'a [u8], object_limit: usize) -> Result<Pdf<'a>, Error> {
        if bytes.len() > 1 << 30 {
            return Err(Error::Limit { what: "bytes in a PDF", limit: 1 << 30 });
        }
        let mut pdf = Pdf {
            bytes,
            entries: ObjectMap::new(),
            object_limit,
            trailer: Dict::default(),
            warnings: Vec::new(),
            rebuilt: false,
            adler_bad: std::cell::Cell::new(0),
            streams_lost: std::cell::Cell::new(0),
            streams_too_large: std::cell::Cell::new(0),
            contents_unread: std::cell::Cell::new(0),
            truncated: std::cell::Cell::new(0),
            unfiltered_flate: std::cell::Cell::new(0),
            length_repaired: std::cell::Cell::new(0),
            decryptor: None,
            encrypt_object: None,
            crypt_filters: Vec::new(),
        };
        match pdf.read_xref() {
            Ok(()) => {
                if pdf.entries.is_empty() {
                    pdf.rebuild()?;
                }
            }
            // A ceiling is a refusal, not damage. Answering it by scanning the
            // file again would read the whole thing a second time and then
            // refuse it for the same reason, which is the work a file that
            // declares eight million objects is asking for.
            Err(e @ Error::Limit { .. }) => return Err(e),
            Err(e) => {
                pdf.warnings.push(format!("the cross-reference could not be read ({e}); rebuilt by scanning"));
                pdf.rebuild()?;
            }
        }
        
        if pdf.trailer.get("Encrypt").is_some() {
            pdf.install_decryptor()?;
        }
        
        if !pdf.catalog_leads_to_a_page_tree() {
            pdf.warnings.push("the cross-reference does not lead to a page tree; rebuilt by scanning".into());
            pdf.rebuild()?;
        }
        
        if pdf.decryptor.is_some() && !pdf.catalog_leads_to_a_page_tree() {
            return Err(Error::Encrypted);
        }
        
        if !pdf.catalog_leads_to_a_page_tree() {
            let why = pdf
                .warnings
                .first()
                .cloned()
                .unwrap_or_else(|| "the file has no catalog and no page tree".to_string());
            return Err(Error::Pdf(format!("no page tree could be found: {why}")));
        }
        Ok(pdf)
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn numbers(&self) -> Vec<u32> {
        self.entries.numbers()
    }

    fn read_xref(&mut self) -> Result<(), Error> {
        let start = self.start_xref()?;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut next = Some(start);
        let mut revisions = 0usize;
        let mut first = true;
        while let Some(off) = next {
            revisions += 1;
            if revisions > MAX_REVISIONS {
                self.warnings.push("the cross-reference has more revisions than are followed".into());
                break;
            }
            if !seen.insert(off) {
                break;
            }
            let Some(section) = self.read_section(off, first)? else {
                break;
            };
            first = false;
            next = section.prev;
        }
        Ok(())
    }

    fn start_xref(&self) -> Result<usize, Error> {
        let from = self.bytes.len().saturating_sub(TAIL);
        let tail = self.bytes.get(from..).unwrap_or(&[]);
        let mut at = None;
        for (i, w) in tail.windows(9).enumerate() {
            if w == b"startxref" {
                at = Some(from + i + 9);
            }
        }
        let Some(mut i) = at else {
            return Err(Error::Pdf("no startxref".into()));
        };
        let mut lx = Lexer::at(self.bytes, i);
        lx.skip_space();
        i = lx.i;
        let _ = i;
        match lx.next()? {
            Tok::Num(n) => std::str::from_utf8(n).ok().and_then(|s| s.parse::<usize>().ok()).ok_or_else(|| Error::Pdf("startxref is not a number".into())),
            _ => Err(Error::Pdf("startxref is not a number".into())),
        }
    }

    fn read_section(&mut self, off: usize, newest: bool) -> Result<Option<Section>, Error> {
        if off >= self.bytes.len() {
            return Err(Error::Pdf("the cross-reference offset is past the end".into()));
        }
        let mut lx = Lexer::at(self.bytes, off);
        lx.skip_space();
        let starts_table = self.bytes.get(lx.i..lx.i + 4) == Some(b"xref");
        if starts_table {
            self.read_table(&mut lx, newest)
        } else {
            self.read_stream_xref(off, newest)
        }
    }

    fn read_table(&mut self, lx: &mut Lexer<'a>, newest: bool) -> Result<Option<Section>, Error> {
        lx.i += 4;
        loop {
            lx.skip_space();
            if self.bytes.get(lx.i..lx.i + 7) == Some(b"trailer") {
                lx.i += 7;
                break;
            }
            let start = match lx.next()? {
                Tok::Num(n) => std::str::from_utf8(n).ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0),
                Tok::Word(b"trailer") => break,
                Tok::Eof => return Err(Error::Pdf("the cross-reference table ends early".into())),
                _ => return Err(Error::Pdf("a cross-reference section is not a number".into())),
            };
            let count = match lx.next()? {
                Tok::Num(n) => std::str::from_utf8(n).ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0),
                _ => return Err(Error::Pdf("a cross-reference count is not a number".into())),
            };
            for k in 0..count {
                let offset = match lx.next()? {
                    Tok::Num(n) => std::str::from_utf8(n).ok().and_then(|s| s.parse::<usize>().ok()),
                    _ => { sigha_base::law!(catchall); None },
                };
                let _gen = lx.next()?;
                let kind = lx.next()?;
                let number = start.saturating_add(k);
                let entry = match (offset, kind) {
                    (Some(o), Tok::Word(b"n")) if o > 0 && o < self.bytes.len() => Entry::At(o),
                    _ => Entry::Free,
                };
                note_entry(&mut self.entries, number, entry, self.object_limit)?;
            }
        }
        self.entries.merge();
        let trailer = match self.parse_dict(lx, 0)? {
            Obj::Dict(d) => d,
            _ => return Err(Error::Pdf("the trailer is not a dictionary".into())),
        };
        if newest {
            self.trailer = trailer.clone();
        }
        
        if let Some(Obj::Int(x)) = trailer.get("XRefStm") {
            let at = *x as usize;
            if at > 0 && at < self.bytes.len() {
                let _ = self.read_stream_xref(at, false);
            }
        }
        let prev = match trailer.get("Prev") {
            Some(Obj::Int(p)) if *p > 0 => Some(*p as usize),
            _ => { sigha_base::law!(catchall); None },
        };
        Ok(Some(Section { prev }))
    }

    fn read_stream_xref(&mut self, off: usize, newest: bool) -> Result<Option<Section>, Error> {
        let (_, obj) = self.parse_indirect_at(off)?;
        let Obj::Stream(s) = obj else {
            return Err(Error::Pdf("the cross-reference offset does not point at a stream".into()));
        };
        if s.dict.name("Type") != Some("XRef") {
            return Err(Error::Pdf("the cross-reference stream is not an XRef stream".into()));
        }
        let widths: Vec<usize> = match s.dict.get("W") {
            Some(Obj::Array(a)) => a.iter().map(|o| if let Obj::Int(i) = o { *i as usize } else { 0 }).collect(),
            _ => return Err(Error::Pdf("a cross-reference stream has no /W".into())),
        };
        if widths.len() < 3 {
            return Err(Error::Pdf("a cross-reference stream has a short /W".into()));
        }
        let data = self.decode_stream(&s)?;
        let index: Vec<i64> = match s.dict.get("Index") {
            Some(Obj::Array(a)) => a.iter().map(|o| if let Obj::Int(i) = o { *i } else { 0 }).collect(),
            _ => vec![0, s.dict.int("Size").unwrap_or(0)],
        };
        let w0 = widths.first().copied().unwrap_or(0);
        let w1 = widths.get(1).copied().unwrap_or(0);
        let w2 = widths.get(2).copied().unwrap_or(0);
        let row = w0 + w1 + w2;
        if row == 0 {
            return Err(Error::Pdf("a cross-reference stream has empty rows".into()));
        }
        let mut at = 0usize;
        for pair in index.chunks(2) {
            let start = pair.first().copied().unwrap_or(0).max(0) as u32;
            let count = pair.get(1).copied().unwrap_or(0).max(0) as u32;
            for k in 0..count {
                let Some(chunk) = data.get(at..at + row) else { break };
                at += row;
                let f0 = be(chunk.get(..w0).unwrap_or(&[]));
                let f1 = be(chunk.get(w0..w0 + w1).unwrap_or(&[]));
                let f2 = be(chunk.get(w0 + w1..).unwrap_or(&[]));
                
                let kind = if w0 == 0 { 1 } else { f0 };
                let number = start.saturating_add(k);
                let entry = match kind {
                    0 => Entry::Free,
                    1 => Entry::At(f1 as usize),
                    2 => Entry::InStream { stream: f1 as u32, index: f2 as u32 },
                    _ => Entry::Free,
                };
                note_entry(&mut self.entries, number, entry, self.object_limit)?;
            }
        }
        self.entries.merge();
        if newest {
            self.trailer = s.dict.clone();
        }
        let prev = match s.dict.get("Prev") {
            Some(Obj::Int(p)) if *p > 0 => Some(*p as usize),
            _ => { sigha_base::law!(catchall); None },
        };
        Ok(Some(Section { prev }))
    }

    fn catalog_leads_to_a_page_tree(&self) -> bool {
        
        let Ok(Some(cat)) = self.catalog() else { return false };
        let Some(pages) = cat.get("Pages") else { return false };
        matches!(self.resolve(pages), Ok(Obj::Dict(_)))
    }

    fn install_decryptor(&mut self) -> Result<(), Error> {
        use crate::pdf_crypt::{EncryptionParams, Method};

        let encrypt = self.trailer.get("Encrypt").cloned().ok_or(Error::Encrypted)?;
        let (dict, encrypt_object) = match &encrypt {
            Obj::Ref(n, g) => match self.object(*n, *g)? {
                Some(Obj::Dict(d)) => (d, Some(*n)),
                
                _ => return Err(Error::Pdf(format!("the encryption object {n} is damaged: it is not a dictionary"))),
            },
            Obj::Dict(d) => (d.clone(), None),
            _ => return Err(Error::Pdf("the /Encrypt entry is damaged: it is neither a dictionary nor a reference".to_string())),
        };
        
        let resolve = |obj: Option<&Obj>| -> Option<Obj> {
            match obj? {
                Obj::Ref(n, g) => self.object(*n, *g).ok().flatten(),
                other => { sigha_base::law!(catchall); Some(other.clone()) },
            }
        };
        if let Some(Obj::Name(filter)) = resolve(dict.get("Filter"))
            && filter != "Standard"
        {
            return Err(Error::Pdf(format!("the security handler {filter} is not read")));
        }
        let int_field = |key: &str| -> Option<i64> {
            match resolve(dict.get(key)) {
                Some(Obj::Int(i)) => Some(i),
                Some(Obj::Real(r)) => Some(r as i64),
                _ => { sigha_base::law!(catchall); None },
            }
        };
        let revision = int_field("R").unwrap_or(0);
        if revision <= 0 {
            return Err(Error::Encrypted);
        }
        let version = int_field("V").unwrap_or(0);
        let string_field = |key: &str| -> Vec<u8> {
            match resolve(dict.get(key)) {
                Some(Obj::Str(b)) => b,
                _ => Vec::new(),
            }
        };
        let name_field = |key: &str| -> Option<String> {
            match resolve(dict.get(key)) {
                Some(Obj::Name(n)) => Some(n),
                _ => { sigha_base::law!(catchall); None },
            }
        };
        let id0 = match self.trailer.get("ID") {
            Some(Obj::Array(ids)) => match ids.first() {
                Some(Obj::Str(b)) => b.clone(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        
        let default_method = if version >= 5 { Method::Aes256 } else { Method::Rc4 };
        let mut stream_method = default_method;
        let mut string_method = default_method;
        let mut crypt_filters: Vec<(String, Method)> = Vec::new();
        if version >= 4 {
            let filters: Option<Dict> = match resolve(dict.get("CF")) {
                Some(Obj::Dict(d)) => Some(d),
                _ => { sigha_base::law!(catchall); None },
            };
            let method_in = |entry: &Dict| -> Method {
                match entry.name("CFM") {
                    Some("AESV2") => Method::Aes128,
                    Some("AESV3") => Method::Aes256,
                    Some("None") => Method::None,
                    _ => Method::Rc4,
                }
            };
            let method_of = |name: &str| -> Method {
                if name == "Identity" {
                    return Method::None;
                }
                let Some(filters) = &filters else { return Method::Rc4 };
                match resolve(filters.get(name)) {
                    Some(Obj::Dict(entry)) => method_in(&entry),
                    _ => Method::Rc4,
                }
            };
            stream_method = method_of(&name_field("StmF").unwrap_or_else(|| "Identity".to_string()));
            string_method = method_of(&name_field("StrF").unwrap_or_else(|| "Identity".to_string()));
            if let Some(filters) = &filters {
                for (name, value) in filters.entries() {
                    let method = match resolve(Some(value)) {
                        Some(Obj::Dict(entry)) => method_in(&entry),
                        _ => Method::Rc4,
                    };
                    crypt_filters.push((name.to_string(), method));
                }
            }
        }
        let params = EncryptionParams {
            revision: revision as u8,
            key_bits: int_field("Length").unwrap_or(40).max(0) as usize,
            p: int_field("P").unwrap_or(-1) as i32,
            o: string_field("O"),
            u: string_field("U"),
            ue: string_field("UE"),
            oe: string_field("OE"),
            id0,
            encrypt_metadata: !matches!(resolve(dict.get("EncryptMetadata")), Some(Obj::Bool(false))),
            stream_method,
            string_method,
        };
        match params.decryptor(b"") {
            Some(decryptor) => self.decryptor = Some(decryptor),
            
            None if stream_method == Method::None && string_method == Method::None => {
                self.encrypt_object = encrypt_object;
                return Ok(());
            }
            None => return Err(Error::Encrypted),
        }
        self.encrypt_object = encrypt_object;
        self.crypt_filters = crypt_filters;
        Ok(())
    }

    fn crypt_method_for(&self, dict: &Dict, decryptor: &crate::pdf_crypt::Decryptor) -> crate::pdf_crypt::Method {
        use crate::pdf_crypt::Method;
        let filters: Vec<&str> = match dict.get("Filter") {
            Some(Obj::Name(n)) => vec![n.as_str()],
            Some(Obj::Array(a)) => a.iter().filter_map(|o| if let Obj::Name(n) = o { Some(n.as_str()) } else { None }).collect(),
            _ => Vec::new(),
        };
        let Some(at) = filters.iter().position(|f| *f == "Crypt") else {
            return decryptor.stream_method();
        };
        let parms = match dict.get("DecodeParms").or_else(|| dict.get("DP")) {
            Some(Obj::Dict(d)) => Some(d.clone()),
            Some(Obj::Array(a)) => a.get(at).and_then(|o| o.as_dict().cloned()),
            _ => { sigha_base::law!(catchall); None },
        };
        let name = parms.as_ref().and_then(|p| p.name("Name")).unwrap_or("Identity");
        if name == "Identity" {
            return Method::None;
        }
        match self.crypt_filters.iter().find(|(n, _)| n == name) {
            Some((_, method)) => *method,
            None => decryptor.stream_method(),
        }
    }

    fn decrypt_strings(&self, decryptor: &crate::pdf_crypt::Decryptor, id: (u32, u16), obj: &mut Obj) {
        match obj {
            Obj::Str(bytes) => {
                if let Ok(plain) = decryptor.decrypt_string(id, bytes) {
                    *bytes = plain;
                }
            }
            Obj::Array(items) => {
                for item in items.iter_mut() {
                    self.decrypt_strings(decryptor, id, item);
                }
            }
            Obj::Dict(d) => {
                for value in d.values_mut() {
                    self.decrypt_strings(decryptor, id, value);
                }
            }
            Obj::Stream(s) => {
                for value in s.dict.values_mut() {
                    self.decrypt_strings(decryptor, id, value);
                }
            }
            _ => {}
        }
    }

    fn rebuild(&mut self) -> Result<(), Error> {
        self.rebuilt = true;
        self.entries.clear();
        let mut found: Vec<(u32, usize)> = Vec::new();
        let mut i = 0usize;
        while i + 3 < self.bytes.len() {
            if self.bytes.get(i) == Some(&b'o') && self.bytes.get(i + 1) == Some(&b'b') && self.bytes.get(i + 2) == Some(&b'j') {
                let mut j = i;
                while j > 0 && self.bytes.get(j - 1).is_some_and(|c| c.is_ascii_whitespace()) {
                    j -= 1;
                }
                let gen_end = j;
                while j > 0 && self.bytes.get(j - 1).is_some_and(|c| c.is_ascii_digit()) {
                    j -= 1;
                }
                let gen_start = j;
                while j > 0 && self.bytes.get(j - 1).is_some_and(|c| c.is_ascii_whitespace()) {
                    j -= 1;
                }
                let num_end = j;
                while j > 0 && self.bytes.get(j - 1).is_some_and(|c| c.is_ascii_digit()) {
                    j -= 1;
                }
                let num_start = j;
                if num_start < num_end
                    && gen_start < gen_end
                    && let Some(n) = std::str::from_utf8(self.bytes.get(num_start..num_end).unwrap_or(&[])).ok().and_then(|s| s.parse::<u32>().ok())
                {
                    found.push((n, num_start));
                }
                i += 3;
                continue;
            }
            i += 1;
        }
        if found.is_empty() {
            return Err(Error::Pdf("the file holds no objects".into()));
        }
        sigha_guardmax::note(sigha_guardmax::PDF_MAX_OBJECTS_FOUND, found.len() as u64);
        if found.len() > MAX_OBJECTS {
            return Err(Error::Limit { what: "objects in a PDF", limit: MAX_OBJECTS as u64 });
        }
        
        for (n, off) in found {
            if !self.entries.push(n, Entry::At(off)) {
                return Err(Error::Limit { what: "an object number", limit: u64::from(NUMBER_MASK) });
            }
        }
        self.entries.merge();
        
        for n in self.numbers() {
            let Ok(Some(Obj::Stream(s))) = self.object(n, 0) else { continue };
            if s.dict.name("Type") != Some("ObjStm") {
                continue;
            }
            let Some(count) = s.dict.int("N") else { continue };
            let Ok(data) = self.decode_stream(&s) else { continue };
            let mut lx = Lexer::new(&data);
            for index in 0..count.max(0) as u32 {
                let (Ok(Tok::Num(a)), Ok(Tok::Num(_))) = (lx.next(), lx.next()) else { break };
                let Some(inner) = std::str::from_utf8(a).ok().and_then(|s| s.parse::<u32>().ok()) else { break };
                if !self.entries.push(inner, Entry::InStream { stream: n, index }) {
                    return Err(Error::Limit { what: "an object number", limit: u64::from(NUMBER_MASK) });
                }
            }
        }
        self.entries.merge();
        if self.trailer.get("Root").is_none()
            && let Some(d) = self.find_trailer()
        {
            self.trailer = d;
        }
        if self.trailer.get("Root").is_none() {
            
            for n in self.numbers() {
                if let Ok(Some(Obj::Dict(d))) = self.object(n, 0)
                    && d.name("Type") == Some("Catalog")
                {
                    self.trailer.push("Root".to_string(), Obj::Ref(n, 0));
                    self.warnings.push("the trailer was lost; the catalog object was found by scanning".into());
                    break;
                }
            }
        }
        Ok(())
    }

    fn find_trailer(&self) -> Option<Dict> {
        let from = self.bytes.len().saturating_sub(TAIL * 4);
        let tail = self.bytes.get(from..)?;
        let mut at = None;
        for (i, w) in tail.windows(7).enumerate() {
            if w == b"trailer" {
                at = Some(from + i + 7);
            }
        }
        let mut lx = Lexer::at(self.bytes, at?);
        match self.parse_dict(&mut lx, 0).ok()? {
            Obj::Dict(d) => Some(d),
            _ => { sigha_base::law!(catchall); None },
        }
    }

    pub fn object(&self, num: u32, generation: u16) -> Result<Option<Obj>, Error> {
        self.object_depth(num, generation, 0)
    }

    fn object_depth(&self, num: u32, generation: u16, depth: usize) -> Result<Option<Obj>, Error> {
        sigha_guardmax::note(sigha_guardmax::PDF_DEPTH, depth as u64);
        if depth > MAX_DEPTH {
            return Err(Error::Pdf("objects refer to each other in a loop".into()));
        }
        match self.entries.get(num) {
            None | Some(Entry::Free) => Ok(None),
            Some(Entry::At(off)) => {
                let (_, obj) = self.parse_indirect_at(off)?;
                let _ = generation;
                Ok(Some(self.resolve_length(obj, depth)?))
            }
            Some(Entry::InStream { stream, index }) => {
                let Some(Obj::Stream(s)) = self.object_depth(stream, 0, depth + 1)? else {
                    return Ok(None);
                };
                let data = self.decode_stream(&s)?;
                let count = s.dict.int("N").unwrap_or(0).max(0) as usize;
                let first = s.dict.int("First").unwrap_or(0).max(0) as usize;
                let mut lx = Lexer::new(&data);
                let mut offsets: Vec<(u32, usize)> = Vec::new();
                for _ in 0..count {
                    let (Ok(Tok::Num(a)), Ok(Tok::Num(b))) = (lx.next(), lx.next()) else { break };
                    let n = std::str::from_utf8(a).ok().and_then(|s| s.parse::<u32>().ok());
                    let o = std::str::from_utf8(b).ok().and_then(|s| s.parse::<usize>().ok());
                    if let (Some(n), Some(o)) = (n, o) {
                        offsets.push((n, o));
                    }
                }
                let Some(off) = offsets.get(index as usize).map(|(_, o)| *o) else {
                    return Ok(None);
                };
                let mut lx = Lexer::new(data.get(first + off..).unwrap_or(&[]));
                Ok(Some(self.parse_object(&mut lx, 0)?))
            }
        }
    }

    pub fn resolve(&self, o: &Obj) -> Result<Obj, Error> {
        match o {
            Obj::Ref(n, g) => Ok(self.object(*n, *g)?.unwrap_or(Obj::Null)),
            other => { sigha_base::law!(catchall); Ok(other.clone()) },
        }
    }

    fn resolve_length(&self, obj: Obj, depth: usize) -> Result<Obj, Error> {
        let Obj::Stream(mut s) = obj else { return Ok(obj) };
        let Some(Obj::Ref(n, g)) = s.dict.get("Length").cloned() else { return Ok(Obj::Stream(s)) };
        let len = match self.object_depth(n, g, depth + 1) {
            Ok(Some(Obj::Int(i))) if i >= 0 => Some(i),
            _ => { sigha_base::law!(catchall); None },
        };
        match len {
            Some(len) => s.dict.set("Length", Obj::Int(len)),
            None => {
                s.dict.set("Length", Obj::Null);
                self.length_repaired.set(self.length_repaired.get() + 1);
            }
        }
        Ok(Obj::Stream(s))
    }

    fn length_at(&self, num: u32, generation: u16) -> Option<usize> {
        let _ = generation;
        let Entry::At(off) = self.entries.get(num)? else { return None };
        let mut lx = Lexer::at(self.bytes, off);
        match lx.next() { Ok(Tok::Num(_)) => {}, _ => return None }
        match lx.next() { Ok(Tok::Num(_)) => {}, _ => return None }
        match lx.next() { Ok(Tok::Word(b"obj")) => {}, _ => return None }
        match lx.next() { Ok(Tok::Num(n)) => std::str::from_utf8(n).ok()?.parse::<usize>().ok(), _ => { sigha_base::law!(catchall); None }}
    }

    fn parse_indirect_at(&self, off: usize) -> Result<(u32, Obj), Error> {
        if off >= self.bytes.len() {
            return Err(Error::Pdf("an object offset is past the end".into()));
        }
        let mut lx = Lexer::at(self.bytes, off);
        let num = match lx.next()? {
            Tok::Num(n) => std::str::from_utf8(n).ok().and_then(|s| s.parse::<u32>().ok()).ok_or_else(|| Error::Pdf("an object has no number".into()))?,
            _ => return Err(Error::Pdf("an object offset does not point at an object".into())),
        };
        let generation = match lx.next()? {
            Tok::Num(g) => std::str::from_utf8(g).ok().and_then(|s| s.parse::<u16>().ok()).unwrap_or(0),
            _ => 0,
        };
        match lx.next()? {
            Tok::Word(b"obj") => {}
            _ => return Err(Error::Pdf("an object offset does not point at an object".into())),
        }
        let mut obj = self.parse_object(&mut lx, 0)?;
        
        if let Some(decryptor) = &self.decryptor
            && Some(num) != self.encrypt_object
        {
            self.decrypt_strings(decryptor, (num, generation), &mut obj);
        }
        let Obj::Dict(dict) = obj else { return Ok((num, obj)) };
        let mut probe = lx;
        probe.skip_space();
        if self.bytes.get(probe.i..probe.i + 6) != Some(b"stream") {
            return Ok((num, Obj::Dict(dict)));
        }
        let mut start = probe.i + 6;
        if self.bytes.get(start) == Some(&b'\r') {
            start += 1;
        }
        if self.bytes.get(start) == Some(&b'\n') {
            start += 1;
        }
        
        let declared = match dict.get("Length") {
            Some(Obj::Int(n)) if *n >= 0 => Some(*n as usize),
            Some(Obj::Ref(n, g)) => self.length_at(*n, *g),
            _ => { sigha_base::law!(catchall); None },
        };
        
        let declared_end_fits = match declared {
            Some(len) if start + len <= self.bytes.len() => {
                let mut p = start + len;
                while matches!(self.bytes.get(p), Some(b'\r' | b'\n' | b' ' | b'\t')) {
                    p += 1;
                }
                self.bytes.get(p..p + 9) == Some(b"endstream")
            }
            _ => false,
        };
        if declared.is_some() && !declared_end_fits {
            self.length_repaired.set(self.length_repaired.get() + 1);
        }
        let mut raw = match declared {
            Some(len) if declared_end_fits => self.bytes.get(start..start + len).unwrap_or(&[]).to_vec(),
            _ => {
                
                let mut i = start;
                while i + 9 <= self.bytes.len() {
                    if self.bytes.get(i..i + 9) == Some(b"endstream") {
                        break;
                    }
                    i += 1;
                }
                let mut end = i;
                while end > start && matches!(self.bytes.get(end - 1), Some(b'\r' | b'\n')) {
                    end -= 1;
                }
                self.bytes.get(start..end).unwrap_or(&[]).to_vec()
            }
        };
        
        if let Some(decryptor) = &self.decryptor {
            let is_xref = dict.name("Type") == Some("XRef");
            let is_metadata = dict.name("Type") == Some("Metadata");
            if !(is_xref || (is_metadata && !decryptor.encrypt_metadata())) {
                let method = self.crypt_method_for(&dict, decryptor);
                if let Ok(plain) = decryptor.decrypt((num, generation), &raw, method) {
                    raw = plain;
                }
            }
        }
        Ok((num, Obj::Stream(Stream { dict, raw })))
    }

    fn parse_object(&self, lx: &mut Lexer<'a>, depth: usize) -> Result<Obj, Error> {
        sigha_guardmax::note(sigha_guardmax::PDF_DEPTH, depth as u64);
        if depth > MAX_DEPTH {
            return Err(Error::Pdf("a value is nested too deeply".into()));
        }
        match lx.next()? {
            Tok::Delim("<<") => {
                let Obj::Dict(d) = self.parse_dict(lx, depth + 1)? else {
                    return Err(Error::Pdf("a dictionary is malformed".into()));
                };
                Ok(Obj::Dict(d))
            }
            Tok::Delim("[") => {
                let mut items = Vec::new();
                loop {
                    lx.skip_space();
                    if lx.peek_byte() == Some(b']') {
                        lx.i += 1;
                        break;
                    }
                    if lx.peek_byte().is_none() {
                        self.truncated.set(self.truncated.get() + 1);
                        break;
                    }
                    if lx.structural_ahead().is_some() {
                        
                        self.truncated.set(self.truncated.get() + 1);
                        break;
                    }
                    // The ceiling is asked before the next item is parsed, not
                    // after it is pushed. Asked after, the array was built one
                    // item past its own number, that item was parsed in full -
                    // a whole subtree, for a nested one - and the instrument
                    // below reported the length past the limit rather than at
                    // it. An array of exactly the limit still parses: the `]`
                    // arm above is reached first.
                    if items.len() >= 1_000_000 {
                        return Err(Error::Limit { what: "items in one array", limit: 1_000_000 });
                    }
                    items.push(self.parse_object(lx, depth + 1)?);
                    sigha_guardmax::note(sigha_guardmax::PDF_ARRAY_ITEMS, items.len() as u64);
                }
                Ok(Obj::Array(items))
            }
            Tok::Delim("]") | Tok::Delim(">>") | Tok::Eof => Ok(Obj::Null),
            Tok::Name(n) => Ok(Obj::Name(n)),
            Tok::Str(s) => Ok(Obj::Str(s)),
            Tok::Num(n) => {
                let first = num(n).ok_or_else(|| Error::Pdf("a number is malformed".into()))?;
                
                if let Obj::Int(a) = first {
                    let save = lx.i;
                    if let Ok(Tok::Num(g)) = lx.next()
                        && let Some(Obj::Int(b)) = num(g)
                        && let Ok(Tok::Word(b"R")) = lx.next()
                    {
                        return Ok(Obj::Ref(a.max(0) as u32, b.max(0) as u16));
                    }
                    lx.i = save;
                }
                Ok(first)
            }
            Tok::Word(w) => Ok(match w {
                b"true" => Obj::Bool(true),
                b"false" => Obj::Bool(false),
                b"null" => Obj::Null,
                _ => Obj::Null,
            }),
            Tok::Delim(_) => { sigha_base::law!(catchall); Ok(Obj::Null) },
        }
    }

    fn parse_dict(&self, lx: &mut Lexer<'a>, depth: usize) -> Result<Obj, Error> {
        let mut d = Dict::default();
        loop {
            lx.skip_space();
            if lx.peek(2) == b">>" {
                lx.i += 2;
                break;
            }
            
            if lx.peek_byte().is_none() {
                self.truncated.set(self.truncated.get() + 1);
                break;
            }
            if lx.structural_ahead().is_some() {
                self.truncated.set(self.truncated.get() + 1);
                break;
            }
            let key = match lx.next()? {
                Tok::Name(n) => n,
                Tok::Eof => {
                    self.truncated.set(self.truncated.get() + 1);
                    break;
                }
                
                _ => continue,
            };
            let value = self.parse_object(lx, depth + 1)?;
            d.push(key, value);
        }
        Ok(Obj::Dict(d))
    }

    pub fn decode_stream(&self, s: &Stream) -> Result<Vec<u8>, Error> {
        let mut data = s.raw.clone();
        let filters: Vec<String> = match s.dict.get("Filter") {
            Some(Obj::Name(n)) => vec![n.clone()],
            Some(Obj::Array(a)) => a.iter().filter_map(|o| if let Obj::Name(n) = o { Some(n.clone()) } else { None }).collect(),
            _ => Vec::new(),
        };
        
        if filters.is_empty()
            && data.len() > 2
            && data.first() == Some(&0x78)
            && (u16::from(*data.first().unwrap_or(&0)) * 256 + u16::from(*data.get(1).unwrap_or(&0))) % 31 == 0
        {
            let (body, adler) = zlib_parts(&data);
            // A stream with no filter that happens to start like zlib is read as
            // zlib. Past the ceiling it is a bomb, not a stream that was not
            // zlib after all: falling through would hand the caller the
            // compressed bytes as though they were the content.
            match inflate::inflate(body, MAX_STREAM) {
                Ok(out) => {
                    if let Some(expected) = adler
                        && adler32(&out) != expected
                    {
                        self.adler_bad.set(self.adler_bad.get() + 1);
                    }
                    self.unfiltered_flate.set(self.unfiltered_flate.get() + 1);
                    data = out;
                }
                Err(inflate::InflateError::TooLarge) => {
                    return Err(Error::Limit { what: "bytes in a decoded stream", limit: MAX_STREAM as u64 });
                }
                Err(_) => {}
            }
        }
        for f in filters {
            data = match f.as_str() {
                
                "FlateDecode" | "Fl" => {
                    let (body, adler) = zlib_parts(&data);
                    let out = inflate::inflate(body, MAX_STREAM).map_err(|e| match e {
                        inflate::InflateError::TooLarge => Error::Limit { what: "bytes in a decoded stream", limit: MAX_STREAM as u64 },
                        _ => Error::Pdf(format!("a Flate stream is damaged: {}", e.message())),
                    })?;
                    if let Some(expected) = adler
                        && adler32(&out) != expected
                    {
                        
                        self.adler_bad.set(self.adler_bad.get() + 1);
                    }
                    out
                }
                "ASCIIHexDecode" | "AHx" => ascii_hex(&data),
                "ASCII85Decode" | "A85" => ascii_85::<MAX_STREAM>(&data)?,
                "RunLengthDecode" | "RL" => run_length(&data, MAX_STREAM)?,
                
                "LZWDecode" | "LZW" => {
                    sigha_base::law!(lzw);
                    let early_change =
                        parm_int(s.dict.get("DecodeParms").or_else(|| s.dict.get("DP")), "EarlyChange", 1) != 0;
                    sigha_base::lzw::lzw_decode(&data, early_change, Some(MAX_STREAM))
                        .map_err(|e| Error::Pdf(format!("an LZW stream is damaged: {e:?}")))?
                }
                "DCTDecode" | "JPXDecode" | "CCITTFaxDecode" | "JBIG2Decode" => data,
                
                "Crypt" => data,
                other => return Err(Error::Pdf(format!("the stream filter {other} is not read"))),
            };
        }
        if let Some(params) = s.dict.get("DecodeParms").or_else(|| s.dict.get("DP")) {
            let p = match params {
                Obj::Dict(d) => Some(d.clone()),
                Obj::Array(a) => a.first().and_then(|o| o.as_dict().cloned()),
                _ => { sigha_base::law!(catchall); None },
            };
            if let Some(p) = p {
                data = unpredict(&data, &p)?;
            }
        }
        sigha_guardmax::note(sigha_guardmax::PDF_STREAM_DECODED, data.len() as u64);
        if data.len() > MAX_STREAM {
            return Err(Error::Limit { what: "bytes in a decoded stream", limit: MAX_STREAM as u64 });
        }
        Ok(data)
    }

    pub fn pages(&self) -> Result<Vec<Page>, Error> {
        let mut out: Vec<Page> = Vec::new();
        let Some(cat) = self.catalog()? else { return Ok(out) };
        let Some(root) = cat.get("Pages") else { return Ok(out) };
        let mut seen: HashSet<u32> = HashSet::new();
        self.walk_pages(root, &Dict::default(), &mut out, &mut seen, 0)?;
        Ok(out)
    }

    fn walk_pages(
        &self,
        node: &Obj,
        inherited: &Dict,
        out: &mut Vec<Page>,
        seen: &mut HashSet<u32>,
        depth: usize,
    ) -> Result<(), Error> {
        sigha_guardmax::note(sigha_guardmax::PDF_DEPTH, depth as u64);
        if depth > MAX_DEPTH {
            return Ok(());
        }
        if let Obj::Ref(n, _) = node
            && !seen.insert(*n)
        {
            
            return Ok(());
        }
        let resolved = self.resolve(node)?;
        let Some(d) = resolved.as_dict() else { return Ok(()) };
        let resources = match d.get("Resources") {
            Some(r) => {
                
                let own = self.resolve(r)?.as_dict().cloned().unwrap_or_default();
                let mut merged = inherited.clone();
                for (key, value) in own.entries() {
                    merged.set(key, value.clone());
                }
                merged
            }
            None => inherited.clone(),
        };
        
        let untyped_interior = d.name("Type").is_none() && d.get("Kids").is_some() && d.get("Contents").is_none();
        if d.name("Type") == Some("Pages") || untyped_interior {
            if let Some(kids) = d.get("Kids")
                && let Obj::Array(list) = self.resolve(kids)?
            {
                for kid in list {
                    self.walk_pages(&kid, &resources, out, seen, depth + 1)?;
                }
            }
            return Ok(());
        }
        let mut contents: Vec<u8> = Vec::new();
        let names_contents = d.get("Contents").is_some();
        let mut read_any = false;
        let mut lost_here = 0usize;
        
        let resolved_contents = match d.get("Contents") {
            Some(value) => Some(self.resolve(value)?),
            None => None,
        };
        match resolved_contents {
            Some(Obj::Array(parts)) => {
                for part in parts.clone() {
                    if let Obj::Stream(s) = self.resolve(&part)? {
                        match self.decode_stream(&s) {
                            Ok(bytes) => {
                                contents.extend_from_slice(&bytes);
                                read_any = true;
                            }
                            Err(Error::Limit { .. }) => {
                                self.streams_too_large.set(self.streams_too_large.get() + 1);
                            }
                            Err(_) => {
                                self.streams_lost.set(self.streams_lost.get() + 1);
                                lost_here += 1;
                            }
                        }
                        contents.push(b'\n');
                    }
                }
            }
            Some(part) => {
                if let Obj::Stream(s) = self.resolve(&part)? {
                    match self.decode_stream(&s) {
                        Ok(bytes) => {
                            contents = bytes;
                            read_any = true;
                        }
                        Err(Error::Limit { .. }) => {
                            self.streams_too_large.set(self.streams_too_large.get() + 1);
                        }
                        Err(_) => {
                            self.streams_lost.set(self.streams_lost.get() + 1);
                            lost_here += 1;
                        }
                    }
                }
            }
            None => {}
        }
        
        if names_contents && !read_any {
            self.contents_unread.set(self.contents_unread.get() + 1);
        }
        let index = out.len();
        out.push(Page { index, dict: d.clone(), contents, resources, lost_streams: lost_here });
        Ok(())
    }

    pub fn page_count(&self) -> Result<usize, Error> {
        let Some(cat) = self.catalog()? else { return Ok(0) };
        let Some(pages) = cat.get("Pages") else { return Ok(0) };
        let pages = self.resolve(pages)?;
        let Some(d) = pages.as_dict() else { return Ok(0) };
        Ok(d.int("Count").unwrap_or(0).max(0) as usize)
    }

    pub fn catalog(&self) -> Result<Option<Dict>, Error> {
        let Some(root) = self.trailer.get("Root") else { return Ok(None) };
        Ok(self.resolve(root)?.as_dict().cloned())
    }
}

fn zlib_parts(data: &[u8]) -> (&[u8], Option<u32>) {
    let cmf = data.first().copied().unwrap_or(0);
    let flg = data.get(1).copied().unwrap_or(0);
    let wrapped = data.len() > 6 && cmf & 0x0f == 8 && ((u16::from(cmf) << 8) | u16::from(flg)) % 31 == 0;
    if !wrapped {
        return (data, None);
    }
    let start = if flg & 0x20 != 0 { 6 } else { 2 };
    let end = data.len().saturating_sub(4);
    let body = data.get(start..end).unwrap_or(&[]);
    let tail = data.get(end..).unwrap_or(&[]);
    let adler = Some(u32::from_be_bytes([tail.first().copied().unwrap_or(0), tail.get(1).copied().unwrap_or(0), tail.get(2).copied().unwrap_or(0), tail.get(3).copied().unwrap_or(0)]));
    (body, adler)
}

pub(crate) fn adler32(data: &[u8]) -> u32 {
    
    sigha_base::deflate::inflate::adler32(data)
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    
    pub index: usize,
    pub dict: Dict,
    pub contents: Vec<u8>,
    pub resources: Dict,
    /// Content streams this page named that could not be decoded, counted while
    /// the page's contents were assembled. `Pdf::streams_lost` is the same loss
    /// for the whole document; this is the per-page count a renderer needs to
    /// say which page is missing part of its drawing.
    pub lost_streams: usize,
}

fn be(bytes: &[u8]) -> u64 {
    let mut v: u64 = 0;
    for b in bytes {
        v = (v << 8) | u64::from(*b);
    }
    v
}

fn run_length(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let mut out: Vec<u8> = Vec::with_capacity(data.len().saturating_mul(2).min(limit));
    let mut i = 0usize;
    while i < data.len() {
        let Some(&n) = data.get(i) else { break };
        i += 1;
        match n {
            128 => break,
            0..=127 => {
                let len = n as usize + 1;
                let end = (i + len).min(data.len());
                if out.len().saturating_add(end - i) > limit {
                    return Err(Error::Limit { what: "bytes in a decoded stream", limit: limit as u64 });
                }
                let Some(chunk) = data.get(i..end) else { break };
                out.extend_from_slice(chunk);
                i = end;
            }
            _ => {
                let Some(&b) = data.get(i) else { break };
                i += 1;
                // One pair names up to a hundred and twenty-eight copies, so a
                // stream of pairs asks for sixty-four times its own length. The
                // flate, LZW and ASCII85 decoders in the same chain are each
                // given the stream limit; this one was not, and the check after
                // the chain runs only once the whole expansion is in memory.
                let run = 257 - n as usize;
                if out.len().saturating_add(run) > limit {
                    return Err(Error::Limit { what: "bytes in a decoded stream", limit: limit as u64 });
                }
                for _ in 0..run {
                    out.push(b);
                }
            }
        }
    }
    Ok(out)
}

fn parm_int(params: Option<&Obj>, key: &str, default: i64) -> i64 {
    let dict = match params {
        Some(Obj::Dict(d)) => Some(d),
        Some(Obj::Array(a)) => a.first().and_then(|o| o.as_dict()),
        _ => { sigha_base::law!(catchall); None },
    };
    match dict.and_then(|d| d.get(key)) {
        Some(Obj::Int(i)) => *i,
        Some(Obj::Real(f)) => *f as i64,
        _ => default,
    }
}

/// Record one cross-reference entry, refusing the file as soon as the map is
/// past `limit` instead of after the whole section has been read.
///
/// The check used to sit at the end of `open`, after `read_table` and
/// `read_stream_xref` had already filled the map: a file declaring three
/// million objects built all three million entries and was refused with the
/// memory already spent.
fn note_entry(
    entries: &mut ObjectMap,
    number: u32,
    entry: Entry,
    limit: usize,
) -> Result<(), Error> {
    sigha_guardmax::note(sigha_guardmax::PDF_MAX_OBJECTS_ENTRIES, entries.len() as u64);
    entries.write(number, entry, limit)
}

fn ascii_85<const MAX_STREAM: usize>(data: &[u8]) -> Result<Vec<u8>, Error> {
    // The ceiling is asked before each write, not at the top of the loop. Asked
    // at the top it let one group through - a `z` arriving while the buffer
    // stood at the limit left four bytes past it, and only `decode_stream`'s
    // check after every filter stopped them. Every other decoder in this file
    // asks the same way this one does now: `run_length` at `:1437`, the flate
    // arm and LZW all compare before they append.
    let over = || Error::Limit { what: "bytes in a decoded stream", limit: MAX_STREAM as u64 };
    let mut out: Vec<u8> = Vec::new();
    let mut acc: u32 = 0;
    let mut n = 0usize;
    for &c in data {
        sigha_guardmax::note(sigha_guardmax::PDF_STREAM_ASCII85, out.len() as u64);
        if out.len() > MAX_STREAM {
            return Err(Error::Limit { what: "bytes in a decoded stream", limit: MAX_STREAM as u64 });
        }
        match c {
            b'~' => break,
            b'z' => {
                if n != 0 {
                    return Err(Error::Pdf("an ASCII85 stream has z inside a group".to_string()));
                }
                if out.len().saturating_add(4) > MAX_STREAM {
                    return Err(over());
                }
                out.extend_from_slice(&[0, 0, 0, 0]);
            }
            c if c.is_ascii_whitespace() => {}
            b'!'..=b'u' => {
                acc = acc
                    .checked_mul(85)
                    .and_then(|a| a.checked_add(u32::from(c - b'!')))
                    .ok_or_else(|| Error::Pdf("an ASCII85 group does not fit in 32 bits".to_string()))?;
                n += 1;
                if n == 5 {
                    if out.len().saturating_add(4) > MAX_STREAM {
                        return Err(over());
                    }
                    out.extend_from_slice(&acc.to_be_bytes());
                    acc = 0;
                    n = 0;
                }
            }
            _ => break,
        }
    }
    if n > 1 {
        for _ in n..5 {
            acc = acc
                .checked_mul(85)
                .and_then(|a| a.checked_add(84))
                .ok_or_else(|| Error::Pdf("an ASCII85 group does not fit in 32 bits".to_string()))?;
        }
        // The tail of a short group writes up to three bytes, so it is asked
        // separately: the loop's checks are behind it.
        if out.len().saturating_add(n - 1) > MAX_STREAM {
            return Err(over());
        }
        out.extend_from_slice(acc.to_be_bytes().get(..n - 1).unwrap_or(&[]));
    }
    Ok(out)
}

fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut nibbles: Vec<u8> = Vec::new();
    for c in data {
        if *c == b'>' {
            break;
        }
        if let Some(d) = hex_digit(*c) {
            nibbles.push(d);
        }
    }
    let mut out = Vec::with_capacity(nibbles.len() / 2 + 1);
    for pair in nibbles.chunks(2) {
        let hi = pair.first().copied().unwrap_or(0);
        let lo = pair.get(1).copied().unwrap_or(0);
        out.push(hi * 16 + lo);
    }
    out
}

fn unpredict(data: &[u8], p: &Dict) -> Result<Vec<u8>, Error> {
    let predictor = p.int("Predictor").unwrap_or(1);
    if predictor <= 1 {
        return Ok(data.to_vec());
    }
    let colors = p.int("Colors").unwrap_or(1).max(1) as usize;
    let bpc = p.int("BitsPerComponent").unwrap_or(8).max(1) as usize;
    let columns = p.int("Columns").unwrap_or(1).max(1) as usize;
    let bpp = colors.saturating_mul(bpc).div_ceil(8);
    
    let row = columns
        .saturating_mul(colors)
        .saturating_mul(bpc)
        .div_ceil(8)
        .min(data.len().max(1));
    if predictor == 2 {
        
        if bpc != 8 {
            return Ok(data.to_vec());
        }
        let mut out = data.to_vec();
        for r in out.chunks_mut(row.max(1)) {
            for i in bpp..r.len() {
                let prev = r.get(i - bpp).copied().unwrap_or(0);
                if let Some(slot) = r.get_mut(i) {
                    *slot = slot.wrapping_add(prev);
                }
            }
        }
        return Ok(out);
    }
    
    let stride = row + 1;
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    let mut prior: Vec<u8> = vec![0u8; row];
    for chunk in data.chunks(stride) {
        let Some((filter, rest)) = chunk.split_first() else { break };
        let mut line = rest.to_vec();
        line.resize(row, 0);
        for i in 0..row {
            let left = if i >= bpp { line.get(i - bpp).copied().unwrap_or(0) } else { 0 };
            let up = prior.get(i).copied().unwrap_or(0);
            let upleft = if i >= bpp { prior.get(i - bpp).copied().unwrap_or(0) } else { 0 };
            let v = line.get(i).copied().unwrap_or(0);
            let fixed = match filter {
                0 => v,
                1 => v.wrapping_add(left),
                2 => v.wrapping_add(up),
                3 => v.wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => {
                    let p = i16::from(left) + i16::from(up) - i16::from(upleft);
                    let pa = (p - i16::from(left)).abs();
                    let pb = (p - i16::from(up)).abs();
                    let pc = (p - i16::from(upleft)).abs();
                    let pred = if pa <= pb && pa <= pc { left } else if pb <= pc { up } else { upleft };
                    v.wrapping_add(pred)
                }
                _ => v,
            };
            if let Some(slot) = line.get_mut(i) {
                *slot = fixed;
            }
        }
        out.extend_from_slice(&line);
        prior = line;
    }
    Ok(out)
}

#[cfg(test)]
mod pdf_ascii85_max_stream_limit_witnesses {
    #![allow(clippy::expect_used)]
    use super::*;

    const ALIGNED_MAX_STREAM: usize = 16;
    const UNALIGNED_MAX_STREAM: usize = 15;

    #[test]
    fn max_stream_ascii85_z_group_accepts_exact_limit() {
        let mut encoded = vec![b'z'; ALIGNED_MAX_STREAM / 4];
        encoded.extend_from_slice(b"~>");
        let decoded = ascii_85::<ALIGNED_MAX_STREAM>(&encoded).expect("exact-limit z groups must decode");
        assert_eq!(decoded, vec![0; ALIGNED_MAX_STREAM], "z groups must fill, not exceed, MAX_STREAM");
    }

    #[test]
    fn max_stream_ascii85_full_group_accepts_exact_limit() {
        let mut encoded = vec![b'!'; (ALIGNED_MAX_STREAM / 4) * 5];
        encoded.extend_from_slice(b"~>");
        let decoded = ascii_85::<ALIGNED_MAX_STREAM>(&encoded).expect("exact-limit full groups must decode");
        assert_eq!(decoded, vec![0; ALIGNED_MAX_STREAM], "full groups must fill, not exceed, MAX_STREAM");
    }

    #[test]
    fn max_stream_ascii85_partial_group_accepts_exact_limit() {
        let mut encoded = vec![b'!'; 3 * 5];
        encoded.extend_from_slice(b"!!!!~>");
        let decoded = ascii_85::<UNALIGNED_MAX_STREAM>(&encoded).expect("exact-limit partial group must decode");
        assert_eq!(decoded, vec![0; UNALIGNED_MAX_STREAM], "partial groups must fill, not exceed, MAX_STREAM");
    }
}

#[cfg(test)]
mod pdf_array_one_million_item_limit_witnesses {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn pdf_array_parser_refuses_item_past_one_million_item_limit() {
        let doc = super::guard_boundary_tests::nested_pdf(1);
        let pdf = Pdf::open(&doc).expect("the minimal PDF opens");
        let mut array = Vec::with_capacity(2_000_004);
        array.push(b'[');
        for _ in 0..=1_000_000 {
            array.extend_from_slice(b"1 ");
        }
        array.push(b']');
        let mut lexer = Lexer::new(&array);
        let result = pdf.parse_object(&mut lexer, 0);
        assert!(
            matches!(result, Err(Error::Limit { what: "items in one array", limit }) if limit == 1_000_000),
            "the first item past the one-million-item array limit was not refused"
        );
    }
}

#[cfg(test)]
mod entry_limit_tests {
    #![allow(clippy::expect_used)]
    use super::*;

    /// The map is refused at the limit, not after it.
    ///
    /// The check used to run at the end of `open`, over a map that
    /// `read_table` and `read_stream_xref` had already filled. Here the third
    /// entry is the one that is refused, and the map still holds the two the
    /// file was allowed.
    #[test]
    fn the_third_entry_is_refused_at_a_limit_of_two() {
        let mut entries = ObjectMap::new();
        note_entry(&mut entries, 1, Entry::Free, 2).expect("the first entry fits");
        note_entry(&mut entries, 2, Entry::Free, 2).expect("the second entry fits");
        let third = note_entry(&mut entries, 3, Entry::Free, 2);
        assert!(
            matches!(third, Err(Error::Limit { limit, .. }) if limit == 2),
            "the third entry was not refused at the limit: {third:?}"
        );
        assert_eq!(entries.len(), 2, "the map grew past the limit");
    }

    /// A file with two million objects is read, and the ceiling is the
    /// format's own number.
    ///
    /// The limit was two million, so this file was refused: a file holding the
    /// number of objects the format's ceiling allows is exactly the file the old
    /// number could not carry, and no real file had to be found to see it. The
    /// entries go through `note_entry`, which is where the budget is spent.
    #[test]
    fn two_million_objects_are_read_and_the_ceiling_is_the_formats_own() {
        let mut entries = ObjectMap::new();
        let count = 2_000_001u32;
        for number in 1..=count {
            let fitted = note_entry(&mut entries, number, Entry::Free, MAX_OBJECTS);
            assert!(fitted.is_ok(), "object {number} was refused: {fitted:?}");
        }
        entries.merge();
        assert_eq!(entries.len(), count as usize, "the table did not hold every object");
        assert_eq!(
            MAX_OBJECTS, 8_388_607,
            "the ceiling is ISO 32000-1 Annex C Table C.1: 8,388,607 indirect objects"
        );
    }

    /// The same number twice is one entry, so a file that rewrites a section
    /// cannot spend the budget twice.
    #[test]
    fn a_number_written_twice_is_one_entry() {
        let mut entries = ObjectMap::new();
        note_entry(&mut entries, 7, Entry::Free, 1).expect("the first write fits");
        note_entry(&mut entries, 7, Entry::At(10), 1).expect("the second write replaces it");
        entries.merge();
        assert_eq!(entries.len(), 1);
    }
}

#[cfg(test)]
mod object_ceiling_tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here.
    #![allow(clippy::expect_used)]
    use super::*;

    /// A file whose classic cross-reference table names `n` objects: number 0
    /// is the free head, and 1 to n-1 are the objects, three of them a page
    /// tree so this is a document and not a fragment.
    fn table_pdf(n: usize) -> Vec<u8> {
        let mut out = String::from("%PDF-1.7\n");
        let mut offsets: Vec<usize> = Vec::new();
        for i in 1..n {
            offsets.push(out.len());
            let body = match i {
                1 => "<< /Type /Catalog /Pages 2 0 R >>",
                2 => "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                3 => "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
                _ => "null",
            };
            out.push_str(&format!("{i} 0 obj\n{body}\nendobj\n"));
        }
        let xref_at = out.len();
        out.push_str(&format!("xref\n0 {n}\n0000000000 65535 f \n"));
        for off in &offsets {
            out.push_str(&format!("{off:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n"
        ));
        out.into_bytes()
    }

    /// The same document with its table in a cross-reference stream, which is
    /// the other reader the ceiling is counted in.
    fn stream_xref_pdf(n: usize) -> Vec<u8> {
        let mut out: Vec<u8> = b"%PDF-1.5\n".to_vec();
        let mut offsets: Vec<usize> = vec![0];
        for i in 1..n - 1 {
            offsets.push(out.len());
            let body = match i {
                1 => "<< /Type /Catalog /Pages 2 0 R >>",
                2 => "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                3 => "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
                _ => "null",
            };
            out.extend_from_slice(format!("{i} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        let xref_at = out.len();
        offsets.push(xref_at);
        let mut rows: Vec<u8> = Vec::new();
        for (number, off) in offsets.iter().enumerate() {
            rows.push(if number == 0 { 0 } else { 1 });
            rows.push(((off >> 8) & 0xFF) as u8);
            rows.push((off & 0xFF) as u8);
            rows.push(0);
        }
        let dict = format!(
            "<< /Type /XRef /Size {n} /W [1 2 1] /Root 1 0 R /Length {} >>",
            rows.len()
        );
        out.extend_from_slice(format!("{} 0 obj\n{dict}\nstream\n", n - 1).as_bytes());
        out.extend_from_slice(&rows);
        out.extend_from_slice(b"\nendstream\nendobj\n");
        out.extend_from_slice(format!("startxref\n{xref_at}\n%%EOF\n").as_bytes());
        out
    }

    /// At the ceiling the file opens; one past it the reader refuses it and the
    /// message names the ceiling.
    #[test]
    fn a_table_of_objects_past_the_ceiling_is_refused_where_it_is_read() {
        let five = table_pdf(5);
        let fits = Pdf::open_within(&five, 5).expect("five objects at a ceiling of five");
        assert_eq!(fits.len(), 5);
        let six = table_pdf(6);
        let refused = Pdf::open_within(&six, 5).err();
        let named = match refused {
            Some(Error::Limit { what, limit }) => {
                assert_eq!(what, "objects in a PDF");
                Some(limit)
            }
            _ => None,
        };
        assert_eq!(
            named,
            Some(5),
            "a sixth object at a ceiling of five was not refused at that ceiling"
        );
    }

    #[test]
    fn an_xref_stream_of_objects_past_the_ceiling_is_refused_where_it_is_read() {
        let five = stream_xref_pdf(5);
        let fits = Pdf::open_within(&five, 5).expect("five objects at a ceiling of five");
        assert_eq!(fits.len(), 5);
        let six = stream_xref_pdf(6);
        let refused = Pdf::open_within(&six, 5).err();
        let named = match refused {
            Some(Error::Limit { what, limit }) => {
                assert_eq!(what, "objects in a PDF");
                Some(limit)
            }
            _ => None,
        };
        assert_eq!(
            named,
            Some(5),
            "a sixth object at a ceiling of five was not refused at that ceiling"
        );
    }
}

#[cfg(test)]
mod run_length_tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here. unwrap_used and indexing_slicing stay
    // denied: a test that indexes or unwraps can pass on a panic.
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn a_stream_of_pairs_stops_at_the_limit() {
        // A thousand and twenty-four pairs ask for a hundred and twenty-eight
        // bytes each: a hundred and thirty-one thousand from two thousand bytes
        // of file.
        let mut data = Vec::new();
        for _ in 0..1024 {
            data.extend_from_slice(&[0x81, b'A']);
        }
        let got = run_length(&data, 4096);
        assert!(
            matches!(got, Err(Error::Limit { .. })),
            "the expansion was not stopped at the limit: {:?}",
            got.map(|v| v.len())
        );
    }

    #[test]
    fn a_short_stream_still_decodes() {
        let data = vec![0x81, b'A', 0x00, b'B', 0x80];
        let got = run_length(&data, 1024).expect("the stream decoded");
        let mut want = vec![b'A'; 128];
        want.push(b'B');
        assert_eq!(got, want);
    }
}

#[cfg(test)]
mod guard_boundary_tests {
    // A test fails by assertion, so an expect that carries a message is allowed
    // here.
    #![allow(clippy::expect_used)]
    use super::*;

    /// A document whose object 4 is `n` arrays wrapped around one number, so
    /// the value at the bottom of the nest is parsed at depth `n`.
    pub(super) fn nested_pdf(n: usize) -> Vec<u8> {
        let body = format!("{}1{}", "[".repeat(n), "]".repeat(n));
        let objects: [&str; 4] = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            &body,
        ];
        let mut out = String::from("%PDF-1.7\n");
        let mut offsets: Vec<usize> = Vec::new();
        for (i, obj) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{obj}\nendobj\n", i + 1));
        }
        let xref_at = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
        for off in &offsets {
            out.push_str(&format!("{off:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            objects.len() + 1
        ));
        out.into_bytes()
    }

    /// A document carrying `n` cross-reference sections, each pointing back at
    /// the one before it, which is how a file with `n` revisions is written.
    fn revised_pdf(n: usize) -> Vec<u8> {
        let mut out = String::from("%PDF-1.7\n");
        let first = out.len();
        out.push_str("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let second = out.len();
        out.push_str("2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        let third = out.len();
        out.push_str("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>\nendobj\n");
        let mut prev: Option<usize> = None;
        for _ in 0..n {
            let at = out.len();
            out.push_str(&format!(
                "xref\n0 4\n0000000000 65535 f \n{first:010} 00000 n \n{second:010} 00000 n \n{third:010} 00000 n \ntrailer\n"
            ));
            match prev {
                Some(p) => out.push_str(&format!("<< /Size 4 /Root 1 0 R /Prev {p} >>\n")),
                None => out.push_str("<< /Size 4 /Root 1 0 R >>\n"),
            }
            prev = Some(at);
        }
        out.push_str(&format!("startxref\n{}\n%%EOF\n", prev.unwrap_or(0)));
        out.into_bytes()
    }

    #[test]
    fn a_value_at_the_depth_ceiling_is_read_and_one_past_it_is_refused() {
        let at_bytes = nested_pdf(MAX_DEPTH);
        let at = Pdf::open(&at_bytes).expect("a document at the depth ceiling");
        let value = at.object(4, 0).expect("a value nested exactly at the ceiling");
        assert!(value.is_some(), "the nested value was not read at all");
        let past_bytes = nested_pdf(MAX_DEPTH + 1);
        let past = Pdf::open(&past_bytes).expect("the file still opens");
        let refused = past.object(4, 0);
        assert!(
            matches!(&refused, Err(Error::Pdf(why)) if why.contains("nested too deeply")),
            "a value one level past the ceiling was not refused: {refused:?}"
        );
    }

    #[test]
    fn a_file_with_the_most_revisions_is_followed_and_one_more_is_cut() {
        let all_bytes = revised_pdf(MAX_REVISIONS);
        let all = Pdf::open(&all_bytes).expect("a file at the revision ceiling");
        assert!(
            !all.warnings.iter().any(|w| w.contains("more revisions")),
            "a file with exactly the ceiling of revisions was cut: {:?}",
            all.warnings
        );
        let cut_bytes = revised_pdf(MAX_REVISIONS + 1);
        let cut = Pdf::open(&cut_bytes).expect("the file still opens");
        assert!(
            cut.warnings.iter().any(|w| w.contains("more revisions")),
            "a file one revision past the ceiling was followed to the end: {:?}",
            cut.warnings
        );
    }

    #[test]
    fn a_decoded_stream_at_the_ceiling_is_read_and_one_byte_past_it_is_refused() {
        let at = Stream { dict: Dict(Vec::new()), raw: vec![0u8; MAX_STREAM] };
        let doc_bytes = nested_pdf(1);
        let doc = Pdf::open(&doc_bytes).expect("a document to hold the stream");
        let fits = doc.decode_stream(&at).expect("a stream exactly at the ceiling");
        assert_eq!(fits.len(), MAX_STREAM);
        let past = Stream { dict: Dict(Vec::new()), raw: vec![0u8; MAX_STREAM + 1] };
        assert!(
            matches!(
                doc.decode_stream(&past),
                Err(Error::Limit { what: "bytes in a decoded stream", limit }) if limit == MAX_STREAM as u64
            ),
            "a stream one byte past the ceiling was not refused with the ceiling named"
        );
    }
}

#[cfg(test)]
mod unfiltered_flate_limit_tests {
    #![allow(clippy::expect_used)]
    use super::*;

    /// A zlib stream that is a bomb: one literal and then copies of it, each
    /// 258 bytes, so a few hundred kilobytes of input ask for gigabytes.
    fn bomb() -> Vec<u8> {
        let mut out: Vec<u8> = vec![0x78, 0x9c];
        let mut bit: u8 = 0;
        let mut at: u32 = 0;
        let push = |out: &mut Vec<u8>, bit: &mut u8, at: &mut u32, one: bool| {
            if one {
                *bit |= 1 << *at;
            }
            *at += 1;
            if *at == 8 {
                out.push(*bit);
                *bit = 0;
                *at = 0;
            }
        };
        // final block, fixed Huffman tables
        push(&mut out, &mut bit, &mut at, true);
        push(&mut out, &mut bit, &mut at, true);
        push(&mut out, &mut bit, &mut at, false);
        // the literal 'A', most significant bit first
        for i in (0..8).rev() {
            push(&mut out, &mut bit, &mut at, (0x71u32 >> i) & 1 == 1);
        }
        // copies of it: length code 285 is 258 bytes, distance code 0 is one back
        let copies = MAX_STREAM / 258 + 1;
        for _ in 0..copies {
            for i in (0..8).rev() {
                push(&mut out, &mut bit, &mut at, (0xC5u32 >> i) & 1 == 1);
            }
            for _ in 0..5 {
                push(&mut out, &mut bit, &mut at, false);
            }
        }
        // end of block
        for _ in 0..7 {
            push(&mut out, &mut bit, &mut at, false);
        }
        if at > 0 {
            out.push(bit);
        }
        out.extend_from_slice(&[0, 0, 0, 0]);
        out
    }

    #[test]
    fn a_stream_that_starts_like_zlib_and_is_a_bomb_is_refused() {
        let bytes = super::guard_boundary_tests::nested_pdf(1);
        let doc = Pdf::open(&bytes).expect("a document to hold the stream");
        let stream = Stream { dict: Dict(Vec::new()), raw: bomb() };
        assert!(stream.raw.len() < MAX_STREAM, "the bomb's own bytes are already past the ceiling");
        let got = doc.decode_stream(&stream);
        assert!(
            matches!(got, Err(Error::Limit { what: "bytes in a decoded stream", .. })),
            "a bomb that starts like zlib was not refused: {:?}",
            got.map(|v| v.len())
        );
    }
}
