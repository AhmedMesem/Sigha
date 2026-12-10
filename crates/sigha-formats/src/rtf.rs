#![allow(clippy::indexing_slicing)]

use std::collections::HashMap;

use crate::images::{self, ImageBudget};
use crate::{Error, Parsed};
use sigha_base::model::{Block, Doc, Inline};

const MAX_INPUT: usize = 32 << 20;
const MAX_GROUP_DEPTH: usize = 256;
const MAX_BIN: u64 = 32 << 20;

const EMU_PER_TWIP: u64 = 635;

const HEX: [u8; 16] = *b"0123456789abcdef";

#[derive(Clone, Default, PartialEq, Eq)]
struct Fmt {
    bold: bool,
    italic: bool,
    link: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dest {
    Text,
    
    FieldInst,
    
    FieldResult,
    
    Pict,
    
    ListText,
    
    Title,
    
    Skip,
}

/// Why a group's text is not in the document. The reasons are kept apart
/// because each one is answered differently: a header or a footer is counted
/// and reported as left out, a footnote is carried to the end of the document
/// rather than dropped, and an annotation is counted as a comment. One enum
/// rather than a bool per reason, so a reason added later cannot be mistaken
/// for one of the others.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum SkipKind {
    #[default]
    None,
    Header,
    Footer,
    Note,
    Annotation,
    Other,
}

#[derive(Clone)]
struct State {
    fmt: Fmt,
    dest: Dest,
    skip_kind: SkipKind,
    uc: usize,
    heading: Option<u8>,
    
    in_stylesheet: bool,
}

impl Default for State {
    fn default() -> Self {
        State { fmt: Fmt::default(), dest: Dest::Text, skip_kind: SkipKind::None, uc: 1, heading: None, in_stylesheet: false }
    }
}

pub fn read(bytes: &[u8], limits: images::ImageLimits) -> Result<Parsed, Error> {
    if bytes.len() > MAX_INPUT {
        return Err(Error::Limit { what: "RTF input bytes", limit: MAX_INPUT as u64 });
    }
    let mut r = Reader {
        b: bytes,
        i: 0,
        out: Vec::new(),
        cur: Vec::new(),
        st: State::default(),
        stack: Vec::new(),
        skip: 0,
        cp: Codepage::Cp1252,
        pending_high: None,
        styles: HashMap::new(),
        pending_style: None,
        style_buf: String::new(),
        style: None,
        title: None,
        field: None,
        field_text: String::new(),
        pic: None,
        pic_hex: Vec::new(),
        row: Vec::new(),
        rows: Vec::new(),
        list_marker: String::new(),
        list_level: 0,
        list_item: false,
        list_buf: Vec::new(),
        list_ordered: None,
        row_header: false,
        header_row: None,
        budget: ImageBudget::new(limits),
        warnings: Vec::new(),
        in_table: false,
        skip_pars: 0,
        skip_text_since_par: false,
        header_lines: 0,
        footer_lines: 0,
        annotations: 0,
        notes: Vec::new(),
        note_buf: String::new(),
    };
    r.run()?;
    r.finish()?;
    let Reader { mut out, mut warnings, title, header_lines, footer_lines, annotations, notes, .. } = r;
    // What the body does not carry is said out loud, in the vocabulary the
    // other readers use, so a person converting a file with a header or a
    // comment hears about it instead of finding it gone.
    if header_lines > 0 || footer_lines > 0 {
        let said = crate::warn::Warning::HeaderFooterDropped { header: header_lines, footer: footer_lines }.text();
        if !said.is_empty() {
            warnings.push(said);
        }
    }
    if annotations > 0 {
        warnings.push(crate::warn::Warning::CommentDropped { count: annotations }.text());
    }
    // A footnote or an endnote is not part of the body text and the model has
    // no place for it on the page, so it is carried to the end of the document
    // under one heading rather than dropped. Same shape as the pptx reader's
    // speaker notes.
    if !notes.is_empty() {
        out.push(Block::Heading(2, vec![Inline { text: "Notes".to_string(), bold: false, italic: false, code: false, link: None }]));
        for note in notes {
            out.push(Block::Para(vec![Inline { text: note, bold: false, italic: false, code: false, link: None }]));
        }
    }
    warnings.dedup();
    Ok(Parsed { doc: Doc { title: title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()), blocks: out, date1904: false }, warnings })
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    out: Vec<Block>,
    cur: Vec<Inline>,
    st: State,
    stack: Vec<State>,
    
    skip: usize,
    cp: Codepage,
    
    pending_high: Option<u16>,
    
    styles: HashMap<u32, String>,
    
    pending_style: Option<u32>,
    style_buf: String,
    style: Option<u32>,
    title: Option<String>,
    field: Option<String>,
    field_text: String,
    pic: Option<(Option<u64>, Option<u64>)>,
    pic_hex: Vec<u8>,
    row: Vec<String>,
    rows: Vec<Vec<String>>,
    
    list_marker: String,
    
    list_level: u8,
    list_item: bool,
    
    list_buf: Vec<(u8, Vec<Inline>)>,
    list_ordered: Option<bool>,
    row_header: bool,
    header_row: Option<Vec<String>>,
    budget: ImageBudget,
    warnings: Vec<String>,
    in_table: bool,

    skip_pars: u32,
    skip_text_since_par: bool,
    header_lines: u32,
    footer_lines: u32,
    annotations: u32,
    notes: Vec<String>,
    note_buf: String,
}

impl Reader<'_> {
    fn warn(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if !self.warnings.contains(&m) && self.warnings.len() < 100 {
            self.warnings.push(m);
        }
    }

    fn run(&mut self) -> Result<(), Error> {
        while self.i < self.b.len() {
            match self.b[self.i] {
                b'{' => {
                    self.i += 1;
                    if self.stack.len() >= MAX_GROUP_DEPTH {
                        return Err(Error::Limit { what: "RTF group nesting", limit: MAX_GROUP_DEPTH as u64 });
                    }
                    self.stack.push(self.st.clone());
                }
                b'}' => {
                    self.i += 1;
                    self.close_group()?;
                }
                b'\\' => {
                    self.i += 1;
                    self.control()?;
                }
                b'\r' | b'\n' => self.i += 1,
                c => {
                    self.i += 1;
                    self.text_byte(c);
                }
            }
        }
        Ok(())
    }

    /// Start a group whose text is not part of the body. The reason is kept,
    /// because what happens to the text depends on it.
    fn begin_skip(&mut self, kind: SkipKind) {
        self.st.dest = Dest::Skip;
        self.st.skip_kind = kind;
        self.skip_pars = 0;
        self.skip_text_since_par = false;
    }

    /// Fold one skipped group into the counts and the note list. A group nested
    /// inside another group of the same kind is part of it, so it is not folded
    /// twice: the parent's state is what says whether this close ends the
    /// skipped part or only a run inside it.
    fn fold_skip(&mut self) {
        let parent = self.stack.last().map(|s| s.skip_kind).unwrap_or(SkipKind::None);
        if self.st.skip_kind == SkipKind::None || self.st.skip_kind == parent {
            return;
        }
        let lines = self.skip_pars + u32::from(self.skip_text_since_par);
        match self.st.skip_kind {
            SkipKind::Header => self.header_lines += lines,
            SkipKind::Footer => self.footer_lines += lines,
            SkipKind::Note => {
                let t = self.note_buf.trim().to_string();
                if !t.is_empty() {
                    self.notes.push(t);
                }
                self.note_buf.clear();
            }
            SkipKind::Annotation | SkipKind::Other | SkipKind::None => {}
        }
    }

    fn close_group(&mut self) -> Result<(), Error> {
        self.fold_skip();
        match self.st.dest {
            Dest::FieldInst => {
                
                if !self.field_text.trim().is_empty() {
                    self.field = crate::link::hyperlink_target(&self.field_text)
                        .filter(|u| crate::link::is_safe_href(u));
                }
                self.field_text.clear();
            }
            Dest::Pict => self.finish_picture()?,
            Dest::FieldResult => {
                self.st.fmt.link = None;
            }
            _ => {}
        }
        match self.stack.pop() {
            Some(prev) => self.st = prev,
            None => self.st = State::default(),
        }
        Ok(())
    }

    fn control(&mut self) -> Result<(), Error> {
        let Some(&c) = self.b.get(self.i) else { return Ok(()) };
        if !c.is_ascii_alphabetic() {
            self.i += 1;
            match c {
                b'\\' | b'{' | b'}' => self.text_byte(c),
                b'\'' => {
                    
                    let hex = self.b.get(self.i..self.i + 2).map(|h| String::from_utf8_lossy(h).into_owned()).unwrap_or_default();
                    self.i = (self.i + 2).min(self.b.len());
                    if let Ok(v) = u8::from_str_radix(hex.trim(), 16) {
                        self.text_byte(v);
                    }
                }
                b'*' => self.st.dest = Dest::Skip,
                b'~' => self.char('\u{a0}'),
                b'_' => self.char('\u{2011}'),
                b'\r' | b'\n' => self.char('\n'),
                
                _ => {}
            }
            return Ok(());
        }
        let start = self.i;
        while self.i < self.b.len() && self.b[self.i].is_ascii_alphabetic() {
            self.i += 1;
        }
        let word = String::from_utf8_lossy(&self.b[start..self.i]).to_ascii_lowercase();
        let mut negative = false;
        if self.b.get(self.i) == Some(&b'-') {
            negative = true;
            self.i += 1;
        }
        let digits = self.i;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let mut param: Option<i64> = None;
        if self.i > digits {
            let text = String::from_utf8_lossy(&self.b[digits..self.i]);
            match text.parse::<i64>() {
                Ok(n) => param = Some(if negative { -n } else { n }),
                Err(_) => {
                    
                    self.warn("a control word's number was too large to read and was clipped");
                    param = Some(if negative { i64::MIN } else { i64::MAX });
                }
            }
        }
        if self.b.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        self.word(&word, param)?;
        Ok(())
    }

    fn word(&mut self, w: &str, p: Option<i64>) -> Result<(), Error> {
        let n = p.unwrap_or(0);
        let on = p != Some(0);
        match w {
            
            "stylesheet" => {
                self.st.dest = Dest::Skip;
                self.st.in_stylesheet = true;
            }
            "header" | "headerl" | "headerr" | "headerf" => self.begin_skip(SkipKind::Header),
            "footer" | "footerl" | "footerr" | "footerf" => self.begin_skip(SkipKind::Footer),
            // A footnote or an endnote is text the document carries and the
            // body does not: it is collected here and written at the end of the
            // document rather than dropped, the way the pptx reader carries
            // speaker notes.
            "footnote" | "endnote" => self.begin_skip(SkipKind::Note),
            "annotation" => {
                self.annotations += 1;
                self.begin_skip(SkipKind::Annotation)
            }
            "fonttbl" | "colortbl" | "info" | "object" | "objdata" | "listtable" | "listoverridetable"
            | "rsidtbl" | "generator" | "xmlnstbl" | "themedata" | "colorschememapping" | "latentstyles" | "datastore"
            | "mmathpr" | "pgdsctbl" | "filetbl" | "revtbl" | "xmlopen" | "private" | "nonshppict" | "shppict" => {
                self.begin_skip(SkipKind::Other)
            }
            "listtext" => {
                self.list_marker.clear();
                self.list_item = true;
                self.st.dest = Dest::ListText;
            }
            "pict" => {
                self.st.dest = Dest::Pict;
                self.pic = Some((None, None));
                self.pic_hex.clear();
            }
            "fldinst" => {
                self.st.dest = Dest::FieldInst;
                self.field_text.clear();
            }
            "fldrslt" => {
                self.st.dest = Dest::FieldResult;
                self.st.fmt.link = self.field.clone();
            }
            "title" if self.st.dest == Dest::Skip => self.st.dest = Dest::Title,
            
            "bin" => {
                let take = u64::try_from(n).unwrap_or(0).min(MAX_BIN) as usize;
                if u64::try_from(n).unwrap_or(0) > MAX_BIN {
                    self.warn("a binary run was longer than the limit and was cut");
                }
                let end = (self.i + take).min(self.b.len());
                if self.st.dest == Dest::Pict {
                    let bytes = self.b;
                    for &byte in &bytes[self.i..end] {
                        self.pic_hex.push(HEX[(byte >> 4) as usize]);
                        self.pic_hex.push(HEX[(byte & 0x0f) as usize]);
                    }
                }
                self.i = end;
            }
            "uc" => self.st.uc = n.clamp(0, 16) as usize,
            "u" => {
                
                let code = if n < 0 { n + 65536 } else { n };
                match u16::try_from(code) {
                    Ok(unit) => self.code_unit(unit),
                    Err(_) => self
                        .warn("a character was written as a number that is not a code unit and was dropped"),
                }
                self.skip = self.st.uc;
            }
            "ansicpg" => {
                self.cp = match n {
                    1256 => Codepage::Cp1256,
                    1252 | 0 => Codepage::Cp1252,
                    other => {
                        self.warn(format!("the text is in code page {other}, which is read as Windows-1252"));
                        Codepage::Cp1252
                    }
                }
            }
            "picwgoal" => {
                if let Some(pic) = self.pic.as_mut() {
                    pic.0 = u64::try_from(n).ok().map(|v| v * EMU_PER_TWIP);
                }
            }
            "pichgoal" => {
                if let Some(pic) = self.pic.as_mut() {
                    pic.1 = u64::try_from(n).ok().map(|v| v * EMU_PER_TWIP);
                }
            }
            "pngblip" | "jpegblip" | "emfblip" | "wmetafile" | "macpict" | "dibitmap" | "wbitmap" => {}
            
            "s" if p.is_some() && self.st.in_stylesheet => {
                self.finish_style();
                self.pending_style = u32::try_from(n).ok();
                self.style_buf.clear();
            }

            _ if self.st.dest != Dest::Text => {}
            "s" if p.is_some() => self.style = Some(n as u32),
            "outlinelevel" => self.st.heading = Some((n.clamp(0, 5) + 1) as u8),
            
            "ls" => self.list_item = true,
            "ilvl" => self.list_level = n.clamp(0, 8) as u8,
            
            "b" => self.st.fmt.bold = on,
            "i" => self.st.fmt.italic = on,
            "plain" => {
                self.st.fmt = Fmt::default();
                self.style = None;
                self.st.heading = None;
            }
            "pard" => {
                self.st.heading = None;
                self.style = None;
            }
            "par" => {
                if self.st.dest == Dest::Skip {
                    self.skip_pars += 1;
                    self.skip_text_since_par = false;
                    if self.st.skip_kind == SkipKind::Note {
                        self.note_buf.push(' ');
                    }
                } else {
                    self.paragraph()
                }
            }
            "line" => self.char('\n'),
            "tab" => self.char('\t'),
            
            "trowd" => self.in_table = true,
            "trhdr" => self.row_header = true,
            "cell" => {
                let text = take_text(&mut self.cur);
                self.row.push(text);
            }
            "row" => {
                let text = take_text(&mut self.cur);
                if !text.is_empty() {
                    self.row.push(text);
                }
                let row = std::mem::take(&mut self.row);
                if !row.is_empty() {
                    if self.row_header && self.header_row.is_none() {
                        self.header_row = Some(row);
                    } else {
                        self.rows.push(row);
                    }
                }
                self.row_header = false;
                self.in_table = false;
            }
            _ => {}
        }
        Ok(())
    }

    fn text_byte(&mut self, c: u8) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        match self.st.dest {
            Dest::Pict => {
                if self.pic_hex.len() < MAX_BIN as usize {
                    self.pic_hex.push(c);
                }
            }
            _ => {
                let ch = self.cp.decode(c);
                self.char(ch);
            }
        }
    }

    fn char(&mut self, c: char) {
        match self.st.dest {
            Dest::Text | Dest::FieldResult => {
                let mut buf = [0u8; 4];
                let s = c.encode_utf8(&mut buf);
                self.push_text(s);
            }
            Dest::FieldInst => self.field_text.push(c),
            Dest::ListText => self.list_marker.push(c),
            Dest::Title => self.title.get_or_insert_with(String::new).push(c),
            Dest::Pict => {
                let mut buf = [0u8; 4];
                let s = c.encode_utf8(&mut buf);
                self.pic_hex.extend_from_slice(s.as_bytes());
            }
            Dest::Skip => {
                if self.st.in_stylesheet && self.pending_style.is_some() {
                    if c == ';' {
                        self.finish_style();
                    } else {
                        self.style_buf.push(c);
                    }
                }
                match self.st.skip_kind {
                    SkipKind::Note => self.note_buf.push(c),
                    // A header or a footer is content only once it carries a
                    // non-space character, so an empty one is not a line of
                    // anything and does not earn a mention.
                    SkipKind::Header | SkipKind::Footer if !c.is_whitespace() => {
                        self.skip_text_since_par = true;
                    }
                    _ => {}
                }
            }
        }
    }

    fn finish_style(&mut self) {
        if let Some(n) = self.pending_style.take() {
            let name = self.style_buf.trim().trim_end_matches(';').trim().to_ascii_lowercase();
            if !name.is_empty() {
                self.styles.insert(n, name);
            }
        }
        self.style_buf.clear();
    }

    fn code_unit(&mut self, unit: u16) {
        if let Some(high) = self.pending_high.take() {
            if (0xDC00..=0xDFFF).contains(&unit) {
                let code = 0x1_0000 + (((high as u32) - 0xD800) << 10) + ((unit as u32) - 0xDC00);
                if let Some(c) = char::from_u32(code) {
                    self.char(c);
                }
                return;
            }
            self.warn("half of a character was left without its other half and dropped");
        }
        if (0xD800..=0xDBFF).contains(&unit) {
            self.pending_high = Some(unit);
        } else if let Some(c) = char::from_u32(unit as u32) {
            self.char(c);
        } else {
            self.warn("half of a character was left without its other half and dropped");
        }
    }

    fn push_text(&mut self, s: &str) {
        if let Some(last) = self.cur.last_mut()
            && last.bold == self.st.fmt.bold
            && last.italic == self.st.fmt.italic
            && last.link == self.st.fmt.link
        {
            last.text.push_str(s);
            return;
        }
        self.cur.push(Inline {
            text: s.to_string(),
            bold: self.st.fmt.bold,
            italic: self.st.fmt.italic,
            code: false,
            link: self.st.fmt.link.clone(),
        });
    }

    fn paragraph(&mut self) {
        if self.in_table {
            
            trim(&mut self.cur);
            return;
        }
        let mut inl = std::mem::take(&mut self.cur);
        trim(&mut inl);
        
        let marker = std::mem::take(&mut self.list_marker);
        let item = self.list_item;
        self.list_item = false;
        if !inl.is_empty() && (item || !marker.trim().is_empty()) {
            let ordered = marker.chars().any(|c| c.is_ascii_digit());
            if self.list_ordered != Some(ordered) {
                self.flush_list();
                self.list_ordered = Some(ordered);
            }
            self.list_buf.push((self.list_level, inl));
            return;
        }
        self.flush_list();
        let level = self
            .st
            .heading
            .or_else(|| self.style.and_then(|s| heading_of(self.styles.get(&s).map(String::as_str))))
            .map(|l| l.clamp(1, 6));
        self.flush_table();
        if inl.is_empty() {
            return;
        }
        match level {
            Some(l) => self.out.push(Block::Heading(l, inl)),
            None => self.out.push(Block::Para(inl)),
        }
    }

    fn flush_list(&mut self) {
        if self.list_buf.is_empty() {
            return;
        }
        let items = std::mem::take(&mut self.list_buf);
        let ordered = self.list_ordered.take().unwrap_or(false);
        self.out.push(Block::List { ordered, items });
    }

    fn flush_table(&mut self) {
        if self.rows.is_empty() && self.header_row.is_none() {
            return;
        }
        let header = self.header_row.take();
        let rows = std::mem::take(&mut self.rows);
        self.out.push(Block::table(header, rows));
    }

    fn finish_picture(&mut self) -> Result<(), Error> {
        let (w, h) = self.pic.take().unwrap_or((None, None));
        let hex = std::mem::take(&mut self.pic_hex);
        let bytes = hex_decode(&hex);
        if bytes.is_empty() {
            self.warn("a picture in the document held no picture data and was dropped");
            return Ok(());
        }
        self.budget.admit(bytes.len() as u64)?;
        let Some(_media) = images::media_type(&bytes) else {
            self.warn("a picture in the document is in a format this reader does not know and was dropped");
            return Ok(());
        };
        self.budget.charge(bytes.len() as u64)?;
        self.paragraph();
        self.out.push(Block::Image { alt: String::new(), src: format!("picture-{}", self.out.len() + 1), data: images::image_data(bytes, w, h) });
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Error> {
        self.paragraph();
        self.flush_list();
        self.flush_table();
        Ok(())
    }
}

fn hex_decode(hex: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hex.len() / 2);
    let mut half: Option<u8> = None;
    for &c in hex {
        let v = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            b' ' | b'\r' | b'\n' | b'\t' => continue,
            _ => continue,
        };
        match half.take() {
            Some(hi) => out.push((hi << 4) | v),
            None => half = Some(v),
        }
    }
    out
}

fn take_text(cur: &mut Vec<Inline>) -> String {
    let mut inl = std::mem::take(cur);
    trim(&mut inl);
    let mut s = String::new();
    for i in &inl {
        s.push_str(&i.text);
    }
    s.trim().to_string()
}

fn trim(inl: &mut Vec<Inline>) {
    if let Some(first) = inl.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = inl.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    inl.retain(|i| !i.text.is_empty());
}

fn heading_of(name: Option<&str>) -> Option<u8> {
    let name = name?.trim().to_ascii_lowercase().replace("_20_", " ");
    let rest = name.strip_prefix("heading")?.trim();
    rest.parse::<u8>().ok().filter(|l| (1..=9).contains(l))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Codepage {
    Cp1252,
    Cp1256,
}

impl Codepage {
    fn decode(self, b: u8) -> char {
        match self {
            Codepage::Cp1256 => CP1256[b as usize],
            Codepage::Cp1252 => CP1252[b as usize],
        }
    }
}

static CP1252: [char; 256] = {
    let mut t = ['\u{0}'; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as u8 as char;
        i += 1;
    }
    
    let high: [(usize, char); 27] = [
        (0x80, '\u{20ac}'),
        (0x82, '\u{201a}'),
        (0x83, '\u{192}'),
        (0x84, '\u{201e}'),
        (0x85, '\u{2026}'),
        (0x86, '\u{2020}'),
        (0x87, '\u{2021}'),
        (0x88, '\u{2c6}'),
        (0x89, '\u{2030}'),
        (0x8a, '\u{160}'),
        (0x8b, '\u{2039}'),
        (0x8c, '\u{152}'),
        (0x8e, '\u{17d}'),
        (0x91, '\u{2018}'),
        (0x92, '\u{2019}'),
        (0x93, '\u{201c}'),
        (0x94, '\u{201d}'),
        (0x95, '\u{2022}'),
        (0x96, '\u{2013}'),
        (0x97, '\u{2014}'),
        (0x98, '\u{2dc}'),
        (0x99, '\u{2122}'),
        (0x9a, '\u{161}'),
        (0x9b, '\u{203a}'),
        (0x9c, '\u{153}'),
        (0x9e, '\u{17e}'),
        (0x9f, '\u{178}'),
    ];
    let mut k = 0;
    while k < high.len() {
        t[high[k].0] = high[k].1;
        k += 1;
    }
    t
};

static CP1256: [char; 256] = {
    let mut t = ['\u{0}'; 256];
    let mut i = 0;
    while i < 128 {
        t[i] = i as u8 as char;
        i += 1;
    }
    let high: [char; 128] = [
        '\u{20ac}', '\u{67e}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}',
        '\u{2030}', '\u{679}', '\u{2039}', '\u{152}', '\u{686}', '\u{698}', '\u{688}', '\u{6af}', '\u{2018}',
        '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{6a9}', '\u{2122}', '\u{691}',
        '\u{203a}', '\u{153}', '\u{200c}', '\u{200d}', '\u{6ba}', '\u{a0}', '\u{60c}', '\u{a2}', '\u{a3}', '\u{a4}',
        '\u{a5}', '\u{a6}', '\u{a7}', '\u{a8}', '\u{a9}', '\u{6be}', '\u{ab}', '\u{ac}', '\u{ad}', '\u{ae}', '\u{af}',
        '\u{b0}', '\u{b1}', '\u{b2}', '\u{b3}', '\u{b4}', '\u{b5}', '\u{b6}', '\u{b7}', '\u{b8}', '\u{b9}', '\u{61b}',
        '\u{bb}', '\u{bc}', '\u{bd}', '\u{be}', '\u{61f}', '\u{6c1}', '\u{621}', '\u{622}', '\u{623}', '\u{624}',
        '\u{625}', '\u{626}', '\u{627}', '\u{628}', '\u{629}', '\u{62a}', '\u{62b}', '\u{62c}', '\u{62d}', '\u{62e}',
        '\u{62f}', '\u{630}', '\u{631}', '\u{632}', '\u{633}', '\u{634}', '\u{635}', '\u{636}', '\u{d7}', '\u{637}',
        '\u{638}', '\u{639}', '\u{63a}', '\u{640}', '\u{641}', '\u{642}', '\u{643}', '\u{e0}', '\u{644}', '\u{e2}',
        '\u{645}', '\u{646}', '\u{647}', '\u{648}', '\u{e7}', '\u{e8}', '\u{e9}', '\u{ea}', '\u{eb}', '\u{649}',
        '\u{64a}', '\u{ee}', '\u{ef}', '\u{64b}', '\u{64c}', '\u{64d}', '\u{64e}', '\u{64f}', '\u{650}', '\u{651}',
        '\u{f7}', '\u{652}', '\u{f9}', '\u{fa}', '\u{fb}', '\u{fc}', '\u{200e}', '\u{200f}', '\u{6d2}',
    ];
    let mut k = 0;
    while k < 128 {
        t[128 + k] = high[k];
        k += 1;
    }
    t
};

#[cfg(test)]
mod tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here. unwrap_used and indexing_slicing stay
    // denied: a test that indexes or unwraps can pass on a panic.
    #![allow(clippy::expect_used)]
    #![allow(clippy::panic)]
    use super::*;

    fn text_of(rtf: &[u8]) -> String {
        let parsed = read(rtf, images::ImageLimits::DEFAULT).expect("reads");
        let mut out = String::new();
        for b in &parsed.doc.blocks {
            if let Block::Para(inl) = b {
                for i in inl {
                    out.push_str(&i.text);
                }
            }
        }
        out
    }

    fn words(inl: &[Inline]) -> String {
        inl.iter().map(|i| i.text.as_str()).collect()
    }

    // A footnote is not body text, so a reader that only keeps body text loses
    // it without a word. The note has to arrive somewhere the person converting
    // the file can read it.
    #[test]
    fn a_footnote_reaches_the_document_instead_of_vanishing() {
        let rtf = b"{\\rtf1\\ansi body text{\\footnote the footnote text} more body\\par}";
        let parsed = read(rtf, images::ImageLimits::DEFAULT).expect("reads");
        let Some(Block::Para(first)) = parsed.doc.blocks.first() else {
            panic!("the body is a paragraph, got {:?}", parsed.doc.blocks.first());
        };
        assert_eq!(words(first), "body text more body", "the note is not spliced into the sentence it hangs off");
        let Some(Block::Para(last)) = parsed.doc.blocks.last() else {
            panic!("the note is carried as a paragraph, got {:?}", parsed.doc.blocks.last());
        };
        assert_eq!(words(last), "the footnote text", "the note text survives");
        assert!(
            parsed.doc.blocks.iter().any(|b| matches!(b, Block::Heading(2, inl) if words(inl) == "Notes")),
            "the notes sit under one heading: {:?}",
            parsed.doc.blocks
        );
    }

    // A header, a footer and an annotation are not body text either, and unlike
    // a footnote there is nowhere in the document to put them. Leaving them out
    // is a decision; leaving them out silently is a defect.
    #[test]
    fn a_header_a_footer_and_an_annotation_are_named_out_loud() {
        let rtf = b"{\\rtf1\\ansi the body\\par{\\header Confidential line.}{\\footer Page 1.}{\\annotation a note for the reviewer}}";
        let parsed = read(rtf, images::ImageLimits::DEFAULT).expect("reads");
        assert_eq!(text_of(rtf), "the body", "none of the three is spliced into the body");
        let said = parsed.warnings.join(" | ");
        assert!(said.contains("header"), "the header is named: {said}");
        assert!(said.contains("footer"), "the footer is named: {said}");
        assert!(said.contains("comment"), "the annotation is named: {said}");
    }

    #[test]
    fn a_character_outside_the_basic_plane_keeps_both_halves() {
        let rtf = b"{\\rtf1\\ansi\\uc1 emoji \\u-10179?\\u-8704? after\\par}";
        assert_eq!(text_of(rtf), "emoji \u{1f600} after");
    }

    #[test]
    fn a_character_inside_the_basic_plane_still_reads() {
        let rtf = b"{\\rtf1\\ansi\\uc1 euro \\u8364? after\\par}";
        assert_eq!(text_of(rtf), "euro \u{20ac} after");
    }

    const TINY_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0,
        3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    fn picture_bytes_rtf() -> Vec<u8> {
        let mut rtf = b"{\\rtf1\\ansi text {\\pict\\pngblip\\bin".to_vec();
        rtf.extend_from_slice(TINY_PNG.len().to_string().as_bytes());
        rtf.push(b' ');
        rtf.extend_from_slice(TINY_PNG);
        rtf.extend_from_slice(b"} after\\par}");
        rtf
    }

    #[test]
    fn a_picture_written_as_bytes_is_kept() {
        let parsed = read(&picture_bytes_rtf(), images::ImageLimits::DEFAULT).expect("reads");
        assert!(
            parsed.doc.blocks.iter().any(|b| matches!(b, Block::Image { .. })),
            "blocks: {:?}",
            parsed.doc.blocks.len()
        );
    }

    #[test]
    fn a_picture_group_with_no_picture_says_so() {
        let rtf = b"{\\rtf1\\ansi text {\\pict\\pngblip} after\\par}";
        let parsed = read(rtf, images::ImageLimits::DEFAULT).expect("reads");
        assert!(
            parsed.warnings.iter().any(|w| w.contains("picture")),
            "warnings: {:?}",
            parsed.warnings
        );
    }
}
