// The simple-font encoding tables and the glyph-name mapping used to read text
// out of a PDF, from ISO 32000-1 Annex D. NOT COMPARED: no copy of the standard
// is in this tree, so the encodings are cited and unchecked. The extraction
// logic around them is ours.

use std::collections::HashMap;
use sigha_text::pdf_font::{Base, Cause, CMap, Encoding, PdfFont, be};

/// The font a page draws with, parsed from the document's own objects by the
/// functions below.
type Font = PdfFont;

use crate::Error;
use crate::warn::Warning;
use crate::pdf::{Dict, Obj, Page, Pdf};

/// The deepest chain of nested Form XObjects either path follows. One number
/// for both: the text path and the render path used to cap at 8 and 16, so a
/// document nested 10 deep drew its picture and lost its text, with no warning
/// on either side.
///
/// Measured on this tree's own release build (rustc 1.100.1) with generated
/// chains of nested forms: a 2 MiB thread stack overflows between 1,060 nested
/// forms (survives) and 1,080 (aborts with "has overflowed its stack"); an
/// 8 MiB stack survives 2,048. 2 MiB is the floor because the window renders
/// its previews on spawned threads, which get Rust's default 2 MiB, and nothing
/// in the tree sets a stack size. 256 leaves a 4x margin on that floor and is
/// far past any document that nests forms for a reason.
///
/// Measured on Linux only. Windows gives a spawned thread 1 MiB by default,
/// which puts its overflow near 530 forms by proportion; that 2x margin is an
/// estimate from the stack share, not a measurement, and macOS is unmeasured
/// too. Both are owed.
pub const MAX_FORM_DEPTH: usize = 256;

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    
    pub codes: usize,
    
    pub unmapped: usize,

    /// Glyphs the document itself declares carry no character. Counted apart
    /// from `unmapped` because the remedy is different: there is no font to
    /// fix, the producer dropped the text.
    pub declared_empty: usize,
    
    pub empty_pages: usize,

    /// Forms this reader did not enter because the chain was already at
    /// `MAX_FORM_DEPTH`. Counted apart from damage: nothing is wrong with the
    /// file, the reader stopped.
    pub forms_refused: usize,
    
    pub fonts_with_cmap: usize,
    
    pub fonts_without_cmap: usize,
    
    pub chars: usize,
    
    pub ligature: usize,
    
    pub symbol_tiebreak: usize,
    
    pub length_recovered: usize,
    
    pub rebuilt: bool,
    
    pub fallback: usize,
    
    pub invisible_runs: usize,
    
    pub reverse_mapped: usize,
    
    pub reverse_unmapped: usize,

    /// Content streams refused for asking more bytes than the reader decodes.
    pub streams_over_limit: usize,

    /// Content streams that are damaged and could not be decoded.
    pub streams_damaged: usize,
}

impl Stats {
    /// What the reader had to guess, offered as warnings a route can show.
    /// Carries the numbers and no sentence, so each language builds its own.
    pub fn warnings(&self) -> Vec<Warning> {
        let mut v = Vec::new();
        // The same count readable() uses: a character the reader could not map
        // is as unread as one it had to guess, and a warning that counted only
        // the guesses reported a page with holes in its text as a clean read.
        let guessed = self.unmapped.saturating_add(self.fallback);
        if guessed > 0 {
            v.push(Warning::TextGuessed { guessed, total: self.codes });
        }
        if self.declared_empty > 0 {
            v.push(Warning::TextDeclaredEmpty { missing: self.declared_empty, total: self.codes });
        }
        // A page whose content stream was refused has no text and no reason to
        // show for it. The two causes read differently on purpose: one is a
        // limit this reader sets, the other is a broken stream.
        if self.streams_over_limit > 0 {
            v.push(Warning::StreamsOverLimit { count: self.streams_over_limit });
        }
        if self.streams_damaged > 0 {
            v.push(Warning::StreamsDamaged { count: self.streams_damaged });
        if self.forms_refused > 0 {
            v.push(Warning::FormNestingRefused { count: self.forms_refused });
        }
        }
        v
    }

    
    /// How many characters the reader was asked to read and could not: a code
    /// the font gives no glyph for, a character it had to guess from the
    /// fallback table, or a glyph the document itself declares carries no
    /// character. A count, so a report can say how much of the text was lost;
    /// it is not a judgement, and nothing here decides that a number is too
    /// many.
    pub fn dropped(&self) -> usize {
        self.unmapped
            .saturating_add(self.fallback)
            .saturating_add(self.declared_empty)
    }

    /// How much of the text the reader actually read, as a fraction. A
    /// character it guessed from the fallback table counts against it: a guess
    /// can be wrong, so it is not a character that was read.
    pub fn readable(&self) -> f64 {
        if self.codes == 0 {
            0.0
        } else {
            self.codes.saturating_sub(self.dropped()) as f64 / self.codes as f64
        }
    }
}

pub fn extract(bytes: &[u8]) -> Result<String, Error> {
    Ok(extract_with_stats(bytes)?.0)
}

pub fn extract_with_stats(bytes: &[u8]) -> Result<(String, Stats), Error> {
    let (pages, stats) = extract_pages(bytes)?;
    let mut out = String::new();
    for p in &pages {
        let PageBody::Text(text) = &p.outcome else {
            if let PageBody::Failed(cause) = &p.outcome {
                return Err(Error::Pdf(format!(
                    "page {}: {}",
                    p.page,
                    match cause {
                        PageCause::MissingFont =>
                            "a page draws text with a font that is not in its resources, so its codes cannot be decoded",
                        PageCause::NestingRefused =>
                            "the text is nested deeper than this reader follows, so its text was not read",
                        PageCause::ContentStreamUnreadable =>
                            "the page names a content stream that could not be read",
                    }
                )));
            }
            continue;
        };
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(text);
    }
    Ok((out, stats))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageOutcome {
    pub page: u32,
    pub outcome: PageBody,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PageBody {
    
    Text(String),
    
    NoText,
    
    Failed(PageCause),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageCause {
    
    MissingFont,
    
    ContentStreamUnreadable,

    /// The page's text sits inside a chain of nested forms deeper than
    /// `MAX_FORM_DEPTH`. Nothing is wrong with the file: the reader stopped, so
    /// this cause is about the reader and never about the page.
    NestingRefused,
}

pub fn extract_pages(bytes: &[u8]) -> Result<(Vec<PageOutcome>, Stats), Error> {
    let pdf = Pdf::open(bytes)?;
    let mut stats = Stats::default();
    let mut out: Vec<PageOutcome> = Vec::new();
    let pages = pdf.pages()?;
    for page in &pages {
        let unread_before = pdf.contents_unread.get();
        let refused_before = stats.forms_refused;
        let mut extractor = Extractor::new(&pdf, &mut stats);
        extractor.run(page);
        if let Some(e) = extractor.limit.take() {
            return Err(e);
        }
        let number = page.index as u32 + 1;
        if let Some(cause) = extractor.refusal.take() {
            out.push(PageOutcome { page: number, outcome: PageBody::Failed(cause) });
            continue;
        }
        extractor.drop_hidden_duplicates();
        let text = extractor.finish();
        if text.is_empty() {
            stats.empty_pages += 1;
        }
        let outcome = if !text.is_empty() {
            PageBody::Text(text)
        } else if stats.forms_refused > refused_before {
            // Said before the other empty cases: the text is in the file, one
            // level below where the reader stopped, so this is not a page that
            // draws nothing.
            PageBody::Failed(PageCause::NestingRefused)
        } else if pdf.contents_unread.get() > unread_before {
            PageBody::Failed(PageCause::ContentStreamUnreadable)
        } else {
            PageBody::NoText
        };
        out.push(PageOutcome { page: number, outcome });
    }
    stats.length_recovered = pdf.length_repaired.get();
    stats.rebuilt = pdf.rebuilt;
    stats.streams_over_limit = pdf.streams_too_large.get();
    stats.streams_damaged = pdf.streams_lost.get();
    
    let unread = pdf
        .contents_unread
        .get();
    let none = out.iter().all(|p| match &p.outcome {
        PageBody::Text(t) => t.trim().is_empty(),
        _ => true,
    });
    if none && unread > 0 {
        return Err(Error::Pdf(format!(
            "no text could be read: {unread} page(s) name a content stream that could not be read"
        )));
    }
    Ok((out, stats))
}

pub fn pages(bytes: &[u8]) -> Result<(Vec<crate::pdf_runs::Page>, Stats), Error> {
    let pdf = Pdf::open(bytes)?;
    let mut stats = Stats::default();
    let mut out = Vec::new();
    for page in pdf.pages()? {
        let mut extractor = Extractor::new(&pdf, &mut stats);
        extractor.run(&page);
        if let Some(e) = extractor.limit.take() {
            return Err(e);
        }
        let (lines, rotated) = layout_lines(&extractor.runs);
        let runs = lines
            .into_iter()
            .flat_map(|(line, _)| line)
            .chain(rotated)
            .map(|run| crate::pdf_runs::Run {
                x: run.x as f32,
                end_x: run.end as f32,
                y: run.y as f32,
                size: run.size as f32,
                text: run.text(),
                rot: run.rot,
                blank_after: run.blank_after,
                blank_before: run.blank_before,
                hidden: run.hidden,
            })
            .collect();
        extractor.drop_hidden_duplicates();
        let rules = extractor.take_rules();
        let (width, height) = page_box(&page.dict);
        out.push(crate::pdf_runs::Page {
            number: page.index as u32 + 1,
            width,
            height,
            rotate: page_rotate(&page.dict),
            runs,
            rules,
        });
    }
    stats.length_recovered = pdf.length_repaired.get();
    stats.rebuilt = pdf.rebuilt;
    stats.streams_over_limit = pdf.streams_too_large.get();
    stats.streams_damaged = pdf.streams_lost.get();
    
    let unread = pdf.contents_unread.get();
    if unread > 0 && out.iter().all(|p| p.runs.is_empty() && p.rules.is_empty()) {
        return Err(Error::Pdf(format!(
            "no text could be read: {unread} page(s) name a content stream that could not be read"
        )));
    }
    Ok((out, stats))
}

fn page_box(dict: &Dict) -> (f32, f32) {
    let Some(Obj::Array(a)) = dict.get("MediaBox").cloned() else { return (0.0, 0.0) };
    let n: Vec<f32> = a
        .iter()
        .filter_map(|o| match o {
            Obj::Int(i) => Some(*i as f32),
            Obj::Real(r) => Some(*r as f32),
            _ => { sigha_base::law!(catchall); None },
        })
        .collect();
    if n.len() < 4 {
        return (0.0, 0.0);
    }
    match n.as_slice() {
        [x0, y0, x1, y1, ..] => ((x1 - x0).abs(), (y1 - y0).abs()),
        _ => (0.0, 0.0),
    }
}

fn page_rotate(dict: &Dict) -> i32 {
    let r = dict.int("Rotate").unwrap_or(0) as i32;
    let r = ((r % 360) + 360) % 360;
    match r {
        0 | 90 | 180 | 270 => r,
        _ => 0,
    }
}



fn is_symbol_or_math(s: &str) -> bool {
    let mut it = s.chars();
    let (Some(c), None) = (it.next(), it.next()) else { return false };
    let u = u32::from(c);
    (0x2010..=0x2BFF).contains(&u)
        || (0x0370..=0x03FF).contains(&u)
        || matches!(c, '\u{00A7}' | '\u{00AC}' | '\u{00B0}' | '\u{00B1}' | '\u{00B5}' | '\u{00D7}' | '\u{00F7}')
}



fn simple_widths(pdf: &Pdf<'_>, dict: &Dict) -> (HashMap<u32, f64>, f64) {
        let mut widths = HashMap::new();
        let first = dict.int("FirstChar").unwrap_or(0).max(0) as u32;
        if let Some(Obj::Array(list)) = dict.get("Widths").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) {
            for (i, item) in list.iter().enumerate() {
                let Ok(value) = pdf.resolve(item) else { continue };
                if let Obj::Int(n) = value {
                    widths.insert(first + i as u32, n as f64);
                } else if let Obj::Real(v) = value {
                    widths.insert(first + i as u32, v);
                }
            }
        }
        (widths, 500.0)
    }

fn cid_widths(pdf: &Pdf<'_>, dict: &Dict) -> (HashMap<u32, f64>, f64) {
        let mut widths = HashMap::new();
        let mut default = 1000.0;
        let Some(descendants) = dict.get("DescendantFonts").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) else {
            return (widths, default);
        };
        let Obj::Array(list) = descendants else { return (widths, default) };
        let Some(first) = list.first() else { return (widths, default) };
        let Ok(Obj::Dict(descendant)) = pdf.resolve(first) else { return (widths, default) };
        if let Some(dw) = descendant.int("DW") {
            default = dw as f64;
        }
        let Some(Obj::Array(w)) = descendant.get("W").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) else {
            return (widths, default);
        };
        
        let mut i = 0;
        while i < w.len() {
            let Some(Ok(Obj::Int(start))) = w.get(i).map(|o| pdf.resolve(o)) else {
                i += 1;
                continue;
            };
            match w.get(i + 1).map(|o| pdf.resolve(o)) {
                Some(Ok(Obj::Array(values))) => {
                    for (n, value) in values.iter().enumerate() {
                        match pdf.resolve(value) {
                            Ok(Obj::Int(v)) => {
                                widths.insert(start as u32 + n as u32, v as f64);
                            }
                            Ok(Obj::Real(v)) => {
                                widths.insert(start as u32 + n as u32, v);
                            }
                            _ => {}
                        }
                    }
                    i += 2;
                }
                Some(Ok(Obj::Int(last))) => {
                    let width = match w.get(i + 2).map(|o| pdf.resolve(o)) {
                        Some(Ok(Obj::Int(v))) => v as f64,
                        Some(Ok(Obj::Real(v))) => v,
                        _ => default,
                    };
                    for code in start..=last {
                        widths.insert(code as u32, width);
                    }
                    i += 3;
                }
                _ => i += 1,
            }
        }
        (widths, default)
    }

/// A stream's bytes, or `None` when it cannot be read.
///
/// A stream past a ceiling is not one that could not be read: its bytes are
/// the content, and answering `None` would put a document back together without
/// them and call the result the document. The refusal is left in `limit` for
/// the caller to return.
fn decoded(pdf: &Pdf<'_>, s: &crate::pdf::Stream, limit: &mut Option<Error>) -> Option<Vec<u8>> {
    match pdf.decode_stream(s) {
        Ok(bytes) => Some(bytes),
        Err(e @ Error::Limit { .. }) => {
            *limit = Some(e);
            None
        }
        Err(_) => { sigha_base::law!(catchall); None },
    }
}

fn font_from_dict(pdf: &Pdf<'_>, dict: &Dict, stats: &mut Stats, limit: &mut Option<Error>) -> Font {
        let to_unicode = dict
            .get("ToUnicode")
            .and_then(|o| pdf.resolve(o).ok())
            .and_then(|o| match o {
                Obj::Stream(s) => decoded(pdf, &s, limit),
                _ => { sigha_base::law!(catchall); None },
            })
            .map(|bytes| parse_cmap(&bytes));
        if to_unicode.is_some() {
            stats.fonts_with_cmap += 1;
        } else {
            stats.fonts_without_cmap += 1;
        }
        let two_byte = dict.name("Subtype") == Some("Type0");
        
        let mut codespace: Vec<(usize, u32, u32)> = Vec::new();
        if two_byte
            && let Some(Obj::Stream(s)) = dict.get("Encoding").map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
            && let Some(bytes) = decoded(pdf, &s, limit)
        {
            codespace = parse_codespace(&bytes);
        }
        
        let mut cid_map: Option<HashMap<(usize, u32), u32>> = None;
        let mut cid_to_gid: Option<Vec<u16>> = None;
        let mut gid_to_unicode: Option<HashMap<u32, u32>> = None;
        if two_byte {
            if let Some(Obj::Stream(s)) = dict.get("Encoding").map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
                && let Some(bytes) = decoded(pdf, &s, limit)
            {
                let map = parse_cid_ranges(&bytes);
                if !map.is_empty() {
                    cid_map = Some(map);
                }
            }
            if let Some(descendant) = descendant_font(pdf, dict) {
                if let Some(Obj::Stream(s)) = descendant.get("CIDToGIDMap").map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
                    && let Some(bytes) = decoded(pdf, &s, limit)
                {
                    let mut gids: Vec<u16> = Vec::with_capacity(bytes.len() / 2);
                    for chunk in bytes.as_chunks::<2>().0 {
                        gids.push(u16::from_be_bytes(*chunk));
                    }
                    cid_to_gid = Some(gids);
                }
                if let Some(descriptor) = font_descriptor(pdf, &descendant)
                    && let Some(Obj::Stream(s)) = descriptor.get("FontFile2").map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
                    && let Some(bytes) = decoded(pdf, &s, limit)
                {
                    gid_to_unicode = crate::pdf_truetype::gid_to_unicode(&bytes);
                }
            }
        }
        let (widths, default_width) = if two_byte {
            cid_widths(pdf, dict)
        } else {
            simple_widths(pdf, dict)
        };
        let mut encoding = Encoding::Simple;
        let mut base: Option<Base> = None;
        if let Some(o) = dict.get("Encoding")
            && let Ok(Obj::Name(name)) = pdf.resolve(o)
        {
            
            base = base_encoding(&name).map(Base::Table);
        }
        if !two_byte
            && let Some(Obj::Dict(d)) = dict.get("Encoding").map(|o| pdf.resolve(o).unwrap_or(Obj::Null))
        {
            if let Some(Ok(Obj::Name(name))) = d.get("BaseEncoding").map(|o| pdf.resolve(o)) {
                base = base_encoding(&name).map(Base::Table);
            }
            let mut differences: HashMap<u8, String> = HashMap::new();
            if let Some(Obj::Array(list)) = d.get("Differences").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) {
                let mut code: i64 = 0;
                for item in list {
                    match item {
                        Obj::Int(n) => code = n,
                        Obj::Name(name) => {
                            if (0..=255).contains(&code) {
                                differences.insert(code as u8, name.clone());
                            }
                            code += 1;
                        }
                        _ => {}
                    }
                }
            }
            encoding = Encoding::Differences(differences);
        }
        
        if !two_byte
            && matches!(encoding, Encoding::Simple)
            && let Some(names) = type1_builtin_encoding(pdf, dict, limit)
        {
            let mut differences: HashMap<u8, String> = HashMap::new();
            for (code, name) in names {
                differences.insert(code, name);
            }
            encoding = Encoding::Differences(differences);
        }
        
        let mut type1c_program: Option<Vec<u8>> = None;
        if !two_byte && (base.is_none() || widths.is_empty()) {
            type1c_program = cff_program_data(pdf, dict, limit);
        }
        if !two_byte
            && base.is_none()
            && let Some(names) = type1c_program.as_deref().and_then(type1c_encoding_of)
        {
            base = Some(Base::Named(names));
        }
        
        let mut widths = widths;
        if !two_byte && widths.is_empty() {
            let named = dict.get("BaseFont").map(|o| pdf.resolve(o).unwrap_or(Obj::Null));
            if let Some(Obj::Name(base_font)) = named
                && let Some(face) = sigha_text::std14::face_for(&base_font)
            {
                for code in 0..256u32 {
                    
                    let key = if face.by_code {
                        code
                    } else {
                        simple_encoding(code as u8).chars().next().map_or(0, u32::from)
                    };
                    if let Some(w) = face.width(key) {
                        widths.insert(code, f64::from(w));
                    }
                }
            }
        }
        
        if !two_byte
            && widths.is_empty()
            && let Some(data) = type1c_program
            && let Some(table) = crate::pdf_cff::simple_code_to_gid(pdf, dict, &data)
            && let Some(parsed) = sigha_text::cff::Program::parse(&data)
        {
            for (code, gid) in table.iter().enumerate() {
                if let Some(gid) = gid
                    && let Some(w) = parsed.advance(usize::from(*gid), &data)
                {
                    widths.insert(code as u32, w);
                }
            }
        }
        Font { two_byte, codespace, cid_map, cid_to_gid, gid_to_unicode, to_unicode, encoding, widths, default_width, base }
    }





fn type1_builtin_encoding(pdf: &Pdf<'_>, dict: &Dict, limit: &mut Option<Error>) -> Option<Vec<(u8, String)>> {
    let descriptor = dict.get("FontDescriptor").and_then(|o| pdf.resolve(o).ok())?;
    let Obj::Dict(descriptor) = descriptor else { return None };
    let file = descriptor.get("FontFile").and_then(|o| pdf.resolve(o).ok())?;
    let Obj::Stream(stream) = file else { return None };
    let data = decoded(pdf, &stream, limit)?;
    let head_len = data.windows(5).position(|w| w == b"eexec").unwrap_or(data.len().min(65536));
    let head = String::from_utf8_lossy(data.get(..head_len).unwrap_or(&data)).to_string();
    let at = head.find("/Encoding")?;
    let rest = &head[at + 9..];
    if rest.trim_start().starts_with("StandardEncoding") {
        return None;
    }
    let end = rest.find("readonly def").or_else(|| rest.find(" def\n")).unwrap_or(rest.len());
    let body = &rest[..end];
    let mut out = Vec::new();
    let mut it = body.split_whitespace();
    while let Some(token) = it.next() {
        if token != "dup" {
            continue;
        }
        let code = it.next().and_then(|c| c.parse::<u32>().ok());
        let name = it.next();
        if let (Some(code), Some(name)) = (code, name)
            && code < 256
            && let Some(name) = name.strip_prefix('/')
        {
            out.push((code as u8, name.to_string()));
        }
    }
    if out.is_empty() { None } else { Some(out) }
}




fn decode(font: &Font, code: u32, len: usize) -> Option<(String, Cause)> {
        if let Some(cmap) = &font.to_unicode
            && let Some(s) = cmap.get(len, code)
        {
            // A producer with no character for a glyph says so by mapping its
            // code to U+0000. That is not a character: the page draws a glyph
            // and the text has nothing to put there. Refusing it here puts the
            // loss in the unmapped count, which is where the warning looks,
            // instead of carrying a byte nothing can print into the text.
            if s.chars().all(|c| c == '\u{0}') {
                return Some((String::new(), Cause::NoCharacter));
            }
            return Some((s.to_string(), Cause::Declared));
        }
        if font.two_byte {
            
            if let Some(ch) = font.reverse_char(len, code)
                && let Some(c) = char::from_u32(ch)
            {
                return Some((c.to_string(), Cause::Reverse));
            }
            return None;
        }
        let byte = code as u8;
        if let Encoding::Differences(differences) = &font.encoding
            && let Some(name) = differences.get(&byte)
        {
            let mapped = name_to_unicode(name);
            if !mapped.is_empty() {
                return Some((mapped, Cause::Declared));
            }
            
        }
        
        match &font.base {
            Some(Base::Named(names)) => {
                if let Some(name) = names.get(&byte) {
                    let mapped = name_to_unicode(name);
                    if !mapped.is_empty() {
                        
                        let std = STANDARD.get(usize::from(byte)).copied().unwrap_or(0);
                        if let Some(c) = char::from_u32(std) {
                            let plain = expand_ligature(c);
                            if plain.len() == 1
                                && plain.chars().all(|c| c.is_ascii_alphabetic())
                                && is_symbol_or_math(&mapped)
                            {
                                return Some((plain, Cause::SymbolTieBreak));
                            }
                        }
                        return Some((mapped, Cause::Declared));
                    }
                }
            }
            Some(Base::Table(table)) => {
                let v = table.get(usize::from(byte)).copied().unwrap_or(0);
                if v != 0
                    && let Some(c) = char::from_u32(v)
                {
                    return Some((expand_ligature(c), Cause::Declared));
                }
            }
            None => {
                let v = STANDARD.get(usize::from(byte)).copied().unwrap_or(0);
                if v != 0
                    && let Some(c) = char::from_u32(v)
                {
                    return Some((expand_ligature(c), Cause::Declared));
                }
            }
        }
        
        Some((simple_encoding(byte), Cause::Fallback))
    }

fn parse_cmap(bytes: &[u8]) -> CMap {
    let mut cmap = CMap::default();
    let tokens = lex(bytes);
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        let Tok::Op(op) = token else {
            i += 1;
            continue;
        };
        match op.as_str() {
            
            "begincodespacerange" => {
                i += 1;
                while let Some(token) = tokens.get(i) {
                    if matches!(token, Tok::Op(o) if o == "endcodespacerange") {
                        break;
                    }
                    i += 1;
                }
            }
            "beginbfchar" => {
                i += 1;
                while let Some(token) = tokens.get(i) {
                    if matches!(token, Tok::Op(o) if o == "endbfchar") {
                        break;
                    }
                    match (token, tokens.get(i + 1)) {
                        (Tok::Hex(src), Some(Tok::Hex(dst))) => {
                            cmap.map.insert((src.len(), be(src)), utf16(dst));
                            i += 2;
                        }
                        _ => i += 1,
                    }
                }
            }
            "beginbfrange" => {
                i += 1;
                while let Some(token) = tokens.get(i) {
                    if matches!(token, Tok::Op(o) if o == "endbfrange") {
                        break;
                    }
                    let (Tok::Hex(lo), Some(Tok::Hex(hi))) = (token, tokens.get(i + 1)) else {
                        i += 1;
                        continue;
                    };
                    let (lo_code, hi_code, len) = (be(lo), be(hi), lo.len());
                    i += 2;
                    match tokens.get(i) {
                        Some(Tok::Hex(dst)) => {
                            let base = utf16_bytes(dst);
                            let last = hi_code.min(lo_code.saturating_add(65535));
                            for (n, code) in (lo_code..=last).enumerate() {
                                cmap.map.insert((len, code), increment(&base, n as u32));
                            }
                            i += 1;
                        }
                        Some(Tok::Arr(items)) => {
                            for (n, item) in items.iter().enumerate() {
                                if let Tok::Hex(dst) = item {
                                    let code = lo_code.saturating_add(n as u32);
                                    if code <= hi_code {
                                        cmap.map.insert((len, code), utf16(dst));
                                    }
                                }
                            }
                            i += 1;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    cmap
}


fn parse_codespace(bytes: &[u8]) -> Vec<(usize, u32, u32)> {
    let mut spaces = Vec::new();
    let tokens = lex(bytes);
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        let Tok::Op(op) = token else {
            i += 1;
            continue;
        };
        if op != "begincodespacerange" {
            i += 1;
            continue;
        }
        i += 1;
        while let Some(token) = tokens.get(i) {
            if matches!(token, Tok::Op(o) if o == "endcodespacerange") {
                break;
            }
            match (token, tokens.get(i + 1)) {
                (Tok::Hex(lo), Some(Tok::Hex(hi))) => {
                    spaces.push((lo.len(), be(lo), be(hi)));
                    i += 2;
                }
                _ => i += 1,
            }
        }
    }
    spaces
}

fn parse_cid_ranges(bytes: &[u8]) -> HashMap<(usize, u32), u32> {
    let mut map: HashMap<(usize, u32), u32> = HashMap::new();
    let tokens = lex(bytes);
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        let Tok::Op(op) = token else {
            i += 1;
            continue;
        };
        if op == "begincidchar" {
            i += 1;
            while let Some(token) = tokens.get(i) {
                if matches!(token, Tok::Op(o) if o == "endcidchar") {
                    break;
                }
                match (token, tokens.get(i + 1)) {
                    (Tok::Hex(code), Some(Tok::Num(cid))) => {
                        map.insert((code.len(), be(code)), *cid as u32);
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
        } else if op == "begincidrange" {
            i += 1;
            while let Some(token) = tokens.get(i) {
                if matches!(token, Tok::Op(o) if o == "endcidrange") {
                    break;
                }
                match (token, tokens.get(i + 1), tokens.get(i + 2)) {
                    (Tok::Hex(lo), Some(Tok::Hex(hi)), Some(Tok::Num(first))) => {
                        let (lo_code, hi_code, len) = (be(lo), be(hi), lo.len());
                        // Twenty bytes of CMap can name four billion codes, and this
                        // loop inserted one entry per code until the process died:
                        // a one-kilobyte page took the machine's memory with it. The
                        // bfrange arm above bounds the same span at 65536 for the
                        // same reason; this arm was written without it. Keep the two
                        // together, and check the third when one is added.
                        let last = hi_code.min(lo_code.saturating_add(65535));
                        let mut cid = *first as u32;
                        let mut code = lo_code;
                        while code <= last {
                            map.insert((len, code), cid);
                            if code == last {
                                break;
                            }
                            code += 1;
                            cid += 1;
                        }
                        i += 3;
                    }
                    _ => i += 1,
                }
            }
        } else {
            i += 1;
        }
    }
    map
}

fn descendant_font(pdf: &Pdf<'_>, dict: &Dict) -> Option<Dict> {
    let array = match dict.get("DescendantFonts").map(|o| pdf.resolve(o)) {
        Some(Ok(Obj::Array(a))) => a,
        _ => return None,
    };
    match array.first().map(|o| pdf.resolve(o)) {
        Some(Ok(Obj::Dict(d))) => Some(d),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn font_descriptor(pdf: &Pdf<'_>, descendant: &Dict) -> Option<Dict> {
    match descendant.get("FontDescriptor").map(|o| pdf.resolve(o)) {
        Some(Ok(Obj::Dict(d))) => Some(d),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units = utf16_bytes(bytes);
    String::from_utf16_lossy(&units)
}

fn utf16_bytes(bytes: &[u8]) -> Vec<u16> {
    if let [single] = bytes {
        return vec![u16::from(*single)];
    }
    bytes.as_chunks::<2>().0.iter().map(|[hi, lo]| u16::from_be_bytes([*hi, *lo])).collect()
}

fn increment(base: &[u16], n: u32) -> String {
    let mut units = base.to_vec();
    if let Some(last) = units.last_mut() {
        *last = last.saturating_add(n as u16);
    }
    String::from_utf16_lossy(&units)
}

fn simple_encoding(byte: u8) -> String {
    const WIN_ANSI: [char; 32] = [
        '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
        '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
        '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
        '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
    ];
    match byte {
        0x20..=0x7E => char::from(byte).to_string(),
        0x80..=0x9F => match WIN_ANSI.get(usize::from(byte - 0x80)).copied().unwrap_or('\u{FFFD}') {
            
            '\u{FFFD}' => String::new(),
            c => c.to_string(),
        },
        _ => char::from(byte).to_string(),
    }
}

pub(crate) fn name_to_unicode(name: &str) -> String {
    
    let name = name.split('.').next().unwrap_or(name);
    
    let ligature = match name {
        "ff" => Some("ff"),
        "fi" => Some("fi"),
        "fl" => Some("fl"),
        "ffi" => Some("ffi"),
        "ffl" => Some("ffl"),
        _ => None,
    };
    if let Some(letters) = ligature {
        return letters.to_string();
    }
    
    if name.contains('_') {
        let mut out = String::new();
        for part in name.split('_') {
            let piece = name_to_unicode(part);
            if piece.is_empty() {
                return String::new();
            }
            out.push_str(&piece);
        }
        return out;
    }
    if let Some(hex) = name.strip_prefix("uni")
        && hex.len() >= 4
        && let Ok(code) = u32::from_str_radix(&hex[..4], 16)
        && let Some(c) = char::from_u32(code)
    {
        return c.to_string();
    }
    if let Some(hex) = name.strip_prefix('u')
        && (4..=6).contains(&hex.len())
        && let Ok(code) = u32::from_str_radix(hex, 16)
        && let Some(c) = char::from_u32(code)
    {
        return c.to_string();
    }
    let c = match name {
        
        "asteriskmath" => '\u{2217}',
        "alpha" => '\u{3B1}',
        "phi" => '\u{3C6}',
        "dotlessi" => '\u{131}',
        "space" => ' ',
        "exclam" => '!',
        "quotedbl" => '"',
        "numbersign" => '#',
        "dollar" => '$',
        "percent" => '%',
        "ampersand" => '&',
        "quotesingle" => '\'',
        "parenleft" => '(',
        "parenright" => ')',
        "asterisk" => '*',
        "plus" => '+',
        "comma" => ',',
        "hyphen" => '-',
        "minus" => '\u{2212}',
        "period" => '.',
        "slash" => '/',
        "zero" => '0',
        "one" => '1',
        "two" => '2',
        "three" => '3',
        "four" => '4',
        "five" => '5',
        "six" => '6',
        "seven" => '7',
        "eight" => '8',
        "nine" => '9',
        "colon" => ':',
        "semicolon" => ';',
        "less" => '<',
        "equal" => '=',
        "greater" => '>',
        "question" => '?',
        "at" => '@',
        "bracketleft" => '[',
        "backslash" => '\\',
        "bracketright" => ']',
        "asciicircum" => '^',
        "underscore" => '_',
        "grave" => '`',
        "braceleft" => '{',
        "bar" => '|',
        "braceright" => '}',
        "asciitilde" => '~',
        "quoteleft" => '\u{2018}',
        "quoteright" => '\u{2019}',
        "quotedblleft" => '\u{201C}',
        "quotedblright" => '\u{201D}',
        "endash" => '\u{2013}',
        "emdash" => '\u{2014}',
        "bullet" => '\u{2022}',
        "ellipsis" => '\u{2026}',
        "dagger" => '\u{2020}',
        "daggerdbl" => '\u{2021}',
        "germandbls" => '\u{00DF}',
        "fi" => '\u{FB01}',
        "fl" => '\u{FB02}',
        "ff" => '\u{FB00}',
        "ffi" => '\u{FB03}',
        "ffl" => '\u{FB04}',
        "Euro" => '\u{20AC}',
        "trademark" => '\u{2122}',
        "copyright" => '\u{00A9}',
        "registered" => '\u{00AE}',
        "degree" => '\u{00B0}',
        _ => {
            
            if let Ok(i) = sigha_text::glyph_data::AGL.binary_search_by(|(n, _)| (*n).cmp(name))
                && let Some((_, code)) = sigha_text::glyph_data::AGL.get(i)
                && let Some(c) = char::from_u32(*code)
            {
                return c.to_string();
            }
            if name.len() == 1 {
                return name.to_string();
            }
            return String::new();
        }
    };
    c.to_string()
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(Vec<u8>),
    Hex(Vec<u8>),
    Name(String),
    Op(String),
    Arr(Vec<Tok>),
}

fn lex(bytes: &[u8]) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        match b {
            b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b'\0' => i += 1,
            b'%' => {
                while bytes.get(i).is_some_and(|c| *c != b'\n' && *c != b'\r') {
                    i += 1;
                }
            }
            b'(' => {
                let (s, next) = lex_string(bytes, i);
                out.push(Tok::Str(s));
                i = next;
            }
            b'<' if bytes.get(i + 1) == Some(&b'<') => {
                
                i += 2;
                let mut depth = 1;
                while depth > 0 {
                    match bytes.get(i) {
                        None => break,
                        Some(b'<') if bytes.get(i + 1) == Some(&b'<') => {
                            depth += 1;
                            i += 2;
                        }
                        Some(b'>') if bytes.get(i + 1) == Some(&b'>') => {
                            depth -= 1;
                            i += 2;
                        }
                        Some(_) => i += 1,
                    }
                }
                out.push(Tok::Op(String::new()));
            }
            b'<' => {
                let (hex, next) = lex_hex(bytes, i);
                out.push(Tok::Hex(hex));
                i = next;
            }
            b'[' => {
                let (items, next) = lex_array(bytes, i);
                out.push(Tok::Arr(items));
                i = next;
            }
            b']' | b'>' | b'{' | b'}' => i += 1,
            b'/' => {
                let start = i + 1;
                let mut j = start;
                while bytes.get(j).is_some_and(|c| !is_delim(*c)) {
                    j += 1;
                }
                
                out.push(Tok::Name(unescape_name(bytes.get(start..j).unwrap_or(&[]))));
                i = j;
            }
            _ if b == b'+' || b == b'-' || b == b'.' || b.is_ascii_digit() => {
                let start = i;
                let mut j = i;
                while bytes.get(j).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')) {
                    j += 1;
                }
                let text = String::from_utf8_lossy(bytes.get(start..j).unwrap_or(&[])).into_owned();
                match text.parse::<f64>() {
                    Ok(v) => out.push(Tok::Num(v)),
                    Err(_) => out.push(Tok::Op(text)),
                }
                i = j;
            }
            _ => {
                let start = i;
                let mut j = i;
                while bytes.get(j).is_some_and(|c| !is_delim(*c)) {
                    j += 1;
                }
                let word = String::from_utf8_lossy(bytes.get(start..j).unwrap_or(&[])).into_owned();
                i = j.max(i + 1);
                
                if word == "BI" {
                    i = skip_inline_image(bytes, i);
                } else {
                    out.push(Tok::Op(word));
                }
            }
        }
    }
    out
}

fn unescape_name(raw: &[u8]) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while let Some(&b) = raw.get(i) {
        if b == b'#'
            && let Some(hi) = raw.get(i + 1).and_then(|c| hex_digit(*c))
            && let Some(lo) = raw.get(i + 2).and_then(|c| hex_digit(*c))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_delim(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b'\0' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn lex_hex(bytes: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut digits: Vec<u8> = Vec::new();
    let mut i = start + 1;
    while let Some(&c) = bytes.get(i) {
        if c == b'>' {
            i += 1;
            break;
        }
        if let Some(v) = hex_digit(c) {
            digits.push(v);
        }
        i += 1;
    }
    let mut out = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks(2) {
        out.push(match pair {
            [a, b] => (a << 4) | b,
            [a] => a << 4,
            _ => 0,
        });
    }
    (out, i)
}

fn lex_string(bytes: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut i = start + 1;
    let mut depth = 1;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\\' => {
                i += 1;
                let Some(&escaped) = bytes.get(i) else { break };
                match escaped {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'(' => out.push(b'('),
                    b')' => out.push(b')'),
                    b'\\' => out.push(b'\\'),
                    b'\n' | b'\r' => {}
                    d if d.is_ascii_digit() => {
                        let mut value: u32 = 0;
                        let mut count = 0;
                        while count < 3 {
                            let Some(&digit) = bytes.get(i) else { break };
                            if !digit.is_ascii_digit() {
                                break;
                            }
                            value = value * 8 + u32::from(digit - b'0');
                            i += 1;
                            count += 1;
                        }
                        out.push((value & 0xFF) as u8);
                        continue;
                    }
                    other => out.push(other),
                }
                i += 1;
            }
            b'(' => {
                depth += 1;
                out.push(b'(');
                i += 1;
            }
            b')' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    break;
                }
                out.push(b')');
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    (out, i)
}

fn lex_array(bytes: &[u8], start: usize) -> (Vec<Tok>, usize) {
    let mut items = Vec::new();
    let mut i = start + 1;
    while let Some(&b) = bytes.get(i) {
        match b {
            b']' => return (items, i + 1),
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'(' => {
                let (s, next) = lex_string(bytes, i);
                items.push(Tok::Str(s));
                i = next;
            }
            b'<' => {
                let (hex, next) = lex_hex(bytes, i);
                items.push(Tok::Hex(hex));
                i = next;
            }
            _ => {
                let start = i;
                let mut j = i;
                while bytes.get(j).is_some_and(|c| !is_delim(*c)) {
                    j += 1;
                }
                let text = String::from_utf8_lossy(bytes.get(start..j).unwrap_or(&[])).into_owned();
                if let Ok(v) = text.parse::<f64>() {
                    items.push(Tok::Num(v));
                }
                i = j.max(i + 1);
            }
        }
    }
    (items, i)
}

fn skip_inline_image(bytes: &[u8], mut i: usize) -> usize {
    while let Some(&c) = bytes.get(i) {
        if c == b'I' && bytes.get(i + 1) == Some(&b'D') && (i == 0 || bytes.get(i - 1).is_some_and(|p| is_delim(*p))) {
            i += 2;
            break;
        }
        i += 1;
    }
    while let Some(&c) = bytes.get(i) {
        if c == b'E'
            && bytes.get(i + 1) == Some(&b'I')
            && (i == 0 || bytes.get(i - 1).is_some_and(|p| is_delim(*p)))
            && bytes.get(i + 2).is_none_or(|p| is_delim(*p))
        {
            return i + 2;
        }
        i += 1;
    }
    bytes.len()
}

struct Run {
    x: f64,
    
    end: f64,
    y: f64,
    
    size: f64,
    
    glyphs: Vec<String>,
    
    rot: bool,
    
    blank_after: bool,
    
    blank_before: bool,
    
    hidden: bool,
}

impl Run {
    fn text(&self) -> String {
        self.glyphs.concat()
    }
}

#[derive(Clone, Copy)]
struct GState {
    
    ctm: [f64; 6],
    
    line_width: f64,
    
    stroke_white: bool,
    fill_white: bool,
    
    char_space: f64,
    
    word_space: f64,
    
    h_scale: f64,
    
    render: i32,
}

impl GState {
    fn new(ctm: [f64; 6]) -> GState {
        GState {
            ctm,
            line_width: 1.0,
            stroke_white: false,
            fill_white: false,
            char_space: 0.0,
            word_space: 0.0,
            h_scale: 1.0,
            render: 0,
        }
    }
}

fn push_glyph_text(s: &str) -> String {
    let base = sigha_text::script::presentation_to_base(s);
    let mut it = base.chars();
    if let (Some(first), Some(_)) = (it.next(), it.next())
        && sigha_text::script::is_rtl(first) {
            return base.chars().rev().collect();
        }
    base
}

fn mul(m: [f64; 6], n: [f64; 6]) -> [f64; 6] {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

fn xform(x: f64, y: f64, m: [f64; 6]) -> (f64, f64) {
    (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
}

struct Extractor<'a, 'b> {
    pdf: &'a Pdf<'a>,
    stats: &'b mut Stats,
    runs: Vec<Run>,
    
    fonts: HashMap<String, Font>,
    font: Option<String>,
    
    refusal: Option<PageCause>,
    /// A stream past a ceiling, kept until the extraction can say so: a font
    /// stream that is too large is not a font that could not be read.
    limit: Option<Error>,
    size: f64,
    
    gs: GState,
    
    gstack: Vec<GState>,
    
    subpaths: Vec<(Vec<(f64, f64)>, bool)>,
    rects: Vec<[(f64, f64); 4]>,
    current: Option<(f64, f64)>,
    
    rules: Vec<crate::pdf_runs::Rule>,
}

impl<'a, 'b> Extractor<'a, 'b> {
    fn new(pdf: &'a Pdf<'a>, stats: &'b mut Stats) -> Extractor<'a, 'b> {
        Extractor {
            pdf,
            stats,
            runs: Vec::new(),
            fonts: HashMap::new(),
            font: None,
            refusal: None,
            limit: None,
            size: 12.0,
            gs: GState::new([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
            gstack: Vec::new(),
            subpaths: Vec::new(),
            rects: Vec::new(),
            current: None,
            rules: Vec::new(),
        }
    }

    fn run(&mut self, page: &Page) {
        self.load_fonts(&page.resources);
        if page.contents.is_empty() {
            return;
        }
        self.run_content(&page.contents, &page.resources, 0);
        
        crate::pdf_runs::merge_rules(&mut self.rules);
    }

    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        let m = &self.gs.ctm;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    fn ctm_scale(&self) -> f64 {
        let m = &self.gs.ctm;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt().max(0.01)
    }

    fn paint(&mut self, stroke: bool, fill: bool) {
        let width = (self.gs.line_width * self.ctm_scale()).max(0.2) as f32;
        if stroke && !self.gs.stroke_white {
            for (pts, closed) in &self.subpaths {
                for pair in pts.windows(2) {
                    let [p, q] = pair else { continue };
                    crate::pdf_runs::push_rule(&mut self.rules, (p.0 as f32, p.1 as f32), (q.0 as f32, q.1 as f32), width);
                }
                if *closed && pts.len() > 2 {
                    let (Some(a), Some(b)) = (pts.last().copied(), pts.first().copied()) else { continue };
                    crate::pdf_runs::push_rule(&mut self.rules, (a.0 as f32, a.1 as f32), (b.0 as f32, b.1 as f32), width);
                }
            }
            for r in &self.rects {
                for (k, a) in r.iter().enumerate() {
                    let Some(b) = r.get((k + 1) % 4) else { continue };
                    crate::pdf_runs::push_rule(&mut self.rules, (a.0 as f32, a.1 as f32), (b.0 as f32, b.1 as f32), width);
                }
            }
        }
        if fill && !self.gs.fill_white {
            for r in &self.rects {
                let (x0, y0, x1, y1) = (r[0].0, r[0].1, r[2].0, r[2].1);
                let (bw, bh) = (x1 - x0, y1 - y0);
                
                if bw.min(bh) <= f64::from(crate::pdf_runs::BAR_MAX_THICKNESS) {
                    if bw >= bh {
                        let mid = (y0 + y1) / 2.0;
                        crate::pdf_runs::push_rule(&mut self.rules, (x0 as f32, mid as f32), (x1 as f32, mid as f32), bh.max(0.3) as f32);
                    } else {
                        let mid = (x0 + x1) / 2.0;
                        crate::pdf_runs::push_rule(&mut self.rules, (mid as f32, y0 as f32), (mid as f32, y1 as f32), bw.max(0.3) as f32);
                    }
                }
            }
        }
        self.subpaths.clear();
        self.rects.clear();
        self.current = None;
    }

    fn take_rules(&mut self) -> Vec<crate::pdf_runs::Rule> {
        std::mem::take(&mut self.rules)
    }

    fn load_fonts(&mut self, resources: &Dict) {
        let Some(Obj::Dict(fonts)) = resources.get("Font").map(|o| self.pdf.resolve(o).unwrap_or(Obj::Null)) else {
            return;
        };
        for (name, value) in fonts.entries() {
            if let Obj::Dict(d) = self.pdf.resolve(value).unwrap_or(Obj::Null) {
                self.fonts.insert(name.to_string(), font_from_dict(self.pdf, &d, self.stats, &mut self.limit));
            }
        }
    }

    fn run_content(&mut self, bytes: &[u8], resources: &Dict, depth: usize) {
        if depth > MAX_FORM_DEPTH {
            self.stats.forms_refused += 1;
            return;
        }
        let tokens = lex(bytes);
        let mut operands: Vec<Tok> = Vec::new();
        
        let mut tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut tlm = tm;
        let mut leading = 0.0;
        for token in tokens {
            let Tok::Op(op) = &token else {
                operands.push(token);
                continue;
            };
            match op.as_str() {
                
                "q" => {
                    self.gstack.push(self.gs);
                }
                "Q" => {
                    if let Some(gs) = self.gstack.pop() {
                        self.gs = gs;
                    }
                }
                "cm" => {
                    let n: Vec<f64> = operands.iter().rev().take(6).filter_map(|t| match t {
                        Tok::Num(v) => Some(*v),
                        _ => { sigha_base::law!(catchall); None },
                    }).collect();
                    if let Ok(a) = <[f64; 6]>::try_from(n.as_slice()) {
                        let m = [a[5], a[4], a[3], a[2], a[1], a[0]];
                        
                        self.gs.ctm = mul(m, self.gs.ctm);
                    }
                }
                "w" => {
                    if let Some(Tok::Num(v)) = operands.first() {
                        self.gs.line_width = *v;
                    }
                }
                "G" => self.gs.stroke_white = matches!(operands.first(), Some(Tok::Num(v)) if (*v - 1.0).abs() < 1e-6),
                "g" => self.gs.fill_white = matches!(operands.first(), Some(Tok::Num(v)) if (*v - 1.0).abs() < 1e-6),
                "RG" => {
                    self.gs.stroke_white = operands.iter().take(3).all(|t| matches!(t, Tok::Num(v) if (*v - 1.0).abs() < 1e-6)) && operands.len() >= 3;
                }
                "rg" => {
                    self.gs.fill_white = operands.iter().take(3).all(|t| matches!(t, Tok::Num(v) if (*v - 1.0).abs() < 1e-6)) && operands.len() >= 3;
                }
                "K" => {
                    let v: Vec<f64> = operands.iter().filter_map(|t| match t { Tok::Num(n) => Some(*n), _ => { sigha_base::law!(catchall); None }}).collect();
                    self.gs.stroke_white = matches!(v.as_slice(), [a, b, c, d, ..] if a.abs() < 1e-6 && b.abs() < 1e-6 && c.abs() < 1e-6 && (d - 1.0).abs() < 1e-6);
                }
                "k" => {
                    let v: Vec<f64> = operands.iter().filter_map(|t| match t { Tok::Num(n) => Some(*n), _ => { sigha_base::law!(catchall); None }}).collect();
                    self.gs.fill_white = matches!(v.as_slice(), [a, b, c, d, ..] if a.abs() < 1e-6 && b.abs() < 1e-6 && c.abs() < 1e-6 && (d - 1.0).abs() < 1e-6);
                }
                "m" => {
                    if let (Some(Tok::Num(x)), Some(Tok::Num(y))) = (operands.first(), operands.get(1)) {
                        let p = self.point(*x, *y);
                        self.subpaths.push((vec![p], false));
                        self.current = Some(p);
                    }
                }
                "l" => {
                    if let (Some(Tok::Num(x)), Some(Tok::Num(y))) = (operands.first(), operands.get(1)) {
                        let p = self.point(*x, *y);
                        match self.subpaths.last_mut() {
                            Some((pts, _)) => pts.push(p),
                            None => self.subpaths.push((vec![p], false)),
                        }
                        self.current = Some(p);
                    }
                }
                "c" | "v" | "y" => {
                    
                    let n = operands.len();
                    if let (Some(Tok::Num(x)), Some(Tok::Num(y))) = (operands.get(n.saturating_sub(2)), operands.get(n.saturating_sub(1))) {
                        let p = self.point(*x, *y);
                        if let Some((pts, _)) = self.subpaths.last_mut() {
                            pts.push(p);
                        }
                        self.current = Some(p);
                    }
                }
                "h" => {
                    if let Some((_, closed)) = self.subpaths.last_mut() {
                        *closed = true;
                    }
                    if let Some((pts, _)) = self.subpaths.last() {
                        self.current = pts.first().copied();
                    }
                }
                "re" => {
                    let v: Vec<f64> = operands.iter().filter_map(|t| match t { Tok::Num(n) => Some(*n), _ => { sigha_base::law!(catchall); None }}).collect();
                    if let [x, y, w, h, ..] = v.as_slice() {
                        let (x, y, w, h) = (*x, *y, *w, *h);
                        let corners = [self.point(x, y), self.point(x + w, y), self.point(x + w, y + h), self.point(x, y + h)];
                        self.rects.push(corners);
                        self.current = Some(corners[0]);
                    }
                }
                "S" => self.paint(true, false),
                "s" => {
                    if let Some((_, closed)) = self.subpaths.last_mut() {
                        *closed = true;
                    }
                    self.paint(true, false);
                }
                "f" | "F" | "f*" => self.paint(false, true),
                "B" | "B*" => self.paint(true, true),
                "b" | "b*" => {
                    if let Some((_, closed)) = self.subpaths.last_mut() {
                        *closed = true;
                    }
                    self.paint(true, true);
                }
                "n" => {
                    
                    self.subpaths.clear();
                    self.rects.clear();
                    self.current = None;
                }
                "Tf" => {
                    if let Some(Tok::Name(name)) = operands.first() {
                        self.font = Some(name.clone());
                    }
                    if let Some(Tok::Num(size)) = operands.get(1) {
                        self.size = *size;
                    }
                }
                "Tc" => {
                    if let Some(Tok::Num(v)) = operands.last() {
                        self.gs.char_space = *v;
                    }
                }
                "Tw" => {
                    if let Some(Tok::Num(v)) = operands.last() {
                        self.gs.word_space = *v;
                    }
                }
                "Tz" => {
                    if let Some(Tok::Num(v)) = operands.last() {
                        self.gs.h_scale = *v / 100.0;
                    }
                }
                "Tr" => {
                    if let Some(Tok::Num(v)) = operands.last() {
                        self.gs.render = *v as i32;
                    }
                }
                "Tj" | "'" | "\"" => {
                    if op != "Tj" {
                        tlm = mul([1.0, 0.0, 0.0, 1.0, 0.0, -leading], tlm);
                        tm = tlm;
                    }
                    if op == "\""

                        && let (Some(Tok::Num(aw)), Some(Tok::Num(ac))) =
                            (operands.first(), operands.get(1))
                        {
                            self.gs.word_space = *aw;
                            self.gs.char_space = *ac;
                        }
                    if let Some(bytes) = last_string(&operands) {
                        self.show(bytes, &mut tm);
                    }
                }
                "TJ" => {
                    if let Some(Tok::Arr(items)) = operands.last() {
                        
                        let mut glyphs: Vec<String> = Vec::new();
                        let mut spaces = 0usize;
                        let mut adv_total = 0.0;
                        for item in items {
                            match item {
                                Tok::Str(s) | Tok::Hex(s) => {
                                    let (g, base, sp) = self.decode(s);
                                    adv_total += (base + g.len() as f64 * self.gs.char_space
                                        + sp as f64 * self.gs.word_space) * self.gs.h_scale;
                                    spaces += sp;
                                    glyphs.extend(g);
                                }
                                Tok::Num(adj) => {
                                    adv_total -= adj * self.size * self.gs.h_scale / 1000.0;
                                    if *adj < -150.0 && glyphs.last().map(|g| g.as_str()) != Some(" ") {
                                        glyphs.push(" ".to_string());
                                    }
                                }
                                _ => {}
                            }
                        }
                        let _ = spaces;
                        
                        if !glyphs.is_empty() {
                            self.push_run(glyphs, &tm, adv_total);
                        }
                        tm = mul([1.0, 0.0, 0.0, 1.0, adv_total, 0.0], tm);
                    }
                }
                "Td" | "TD" => {
                    let (tx, ty) = match (operands.first(), operands.get(1)) {
                        (Some(Tok::Num(x)), Some(Tok::Num(y))) => (*x, *y),
                        _ => (0.0, 0.0),
                    };
                    if op == "TD" {
                        leading = -ty;
                    }
                    tlm = mul([1.0, 0.0, 0.0, 1.0, tx, ty], tlm);
                    tm = tlm;
                }
                "Tm" => {
                    let num = |i: usize| match operands.get(i) {
                        Some(Tok::Num(v)) => *v,
                        _ => 0.0,
                    };
                    let m = [num(0), num(1), num(2), num(3), num(4), num(5)];
                    tlm = m;
                    tm = m;
                }
                "T*" => {
                    tlm = mul([1.0, 0.0, 0.0, 1.0, 0.0, -leading], tlm);
                    tm = tlm;
                }
                "TL" => {
                    if let Some(Tok::Num(v)) = operands.first() {
                        leading = *v;
                    }
                }
                "BT" => {
                    tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    tlm = tm;
                }
                "Do" => {
                    if let Some(Tok::Name(name)) = operands.first() {
                        self.form(name, resources, depth);
                    }
                }
                _ => {}
            }
            operands.clear();
        }
    }

    fn form(&mut self, name: &str, resources: &Dict, depth: usize) {
        let Some(Obj::Dict(xobjects)) = resources.get("XObject").map(|o| self.pdf.resolve(o).unwrap_or(Obj::Null)) else {
            return;
        };
        let Some(value) = xobjects.get(name) else { return };
        let Ok(Obj::Stream(stream)) = self.pdf.resolve(value) else { return };
        if stream.dict.name("Subtype") != Some("Form") {
            return;
        }
        let Ok(bytes) = self.pdf.decode_stream(&stream) else { return };
        let inner = stream.dict.get("Resources").and_then(|o| self.pdf.resolve(o).ok()).and_then(|o| o.as_dict().cloned());
        let inner_resources = inner.unwrap_or_else(|| resources.clone());
        
        let mut m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        if let Some(Obj::Array(arr)) = stream.dict.get("Matrix").and_then(|o| self.pdf.resolve(o).ok()) {
            let nums: Vec<f64> = arr.iter().filter_map(|o| match self.pdf.resolve(o).unwrap_or(Obj::Null) {
                Obj::Real(v) => Some(v),
                Obj::Int(i) => Some(i as f64),
                _ => { sigha_base::law!(catchall); None },
            }).collect();
            if let Ok(a) = <[f64; 6]>::try_from(nums.as_slice()) {
                m = a;
            }
        }
        let saved_fonts = std::mem::take(&mut self.fonts);
        let saved_gs = self.gs;
        let saved_font = self.font.take();
        let saved_size = self.size;
        self.size = 12.0;
        self.gs = GState::new(mul(m, saved_gs.ctm));
        self.load_fonts(&inner_resources);
        self.run_content(&bytes, &inner_resources, depth + 1);
        self.fonts = saved_fonts;
        self.gs = saved_gs;
        self.font = saved_font;
        self.size = saved_size;
    }

    fn show(&mut self, bytes: &[u8], tm: &mut [f64; 6]) {
        let (glyphs, base, spaces) = self.decode(bytes);
        let adv = (base + glyphs.len() as f64 * self.gs.char_space + spaces as f64 * self.gs.word_space) * self.gs.h_scale;
        
        if !glyphs.is_empty() {
            self.push_run(glyphs, tm, adv);
        }
        *tm = mul([1.0, 0.0, 0.0, 1.0, adv, 0.0], *tm);
    }

    fn push_run(&mut self, glyphs: Vec<String>, tm: &[f64; 6], adv: f64) {
        let (bx, by) = xform(tm[4], tm[5], self.gs.ctm);
        let text: String = glyphs.concat();
        if text.trim().is_empty() {
            if let Some(prev) = self.runs.last_mut() {
                let tol = (prev.size * 0.35).max(1.0);
                let right_edge = bx + prev.size * 0.28;
                let same_line = (by - prev.y).abs() <= prev.size * 0.1;
                if (bx - prev.end).abs() <= tol || !same_line || !sigha_text::script::has_rtl(&prev.text()) {
                    prev.blank_after = true;
                } else if (right_edge - prev.x).abs() <= tol && bx < prev.x {
                    prev.blank_before = true;
                } else if right_edge < prev.x - tol {
                    
                } else {
                    prev.blank_after = true;
                }
            }
            return;
        }
        
        let end = mul([1.0, 0.0, 0.0, 1.0, adv, 0.0], *tm);
        let (ex, _) = xform(end[4], end[5], self.gs.ctm);
        let scale = (self.gs.ctm[3].abs() * tm[3].abs()).max(0.2);
        let m = mul([tm[0], tm[1], tm[2], tm[3], 0.0, 0.0], self.gs.ctm);
        if self.gs.render == 3 || self.gs.render == 7 {
            self.stats.invisible_runs += 1;
        }
        self.runs.push(Run {
            x: bx,
            end: if ex.abs() > 0.0 { ex } else { bx + 1.0 },
            y: by,
            size: self.size * scale,
            glyphs,
            rot: m[1].abs() > m[0].abs() * 0.5,
            blank_after: false,
            blank_before: false,
            hidden: self.gs.render == 3,
        });
    }

    fn decode(&mut self, bytes: &[u8]) -> (Vec<String>, f64, usize) {
        let Some(font) = self.font.as_ref().and_then(|name| self.fonts.get(name)) else {
            self.stats.codes += bytes.len();
            self.stats.unmapped += bytes.len();
            
            if bytes.iter().all(|b| (0x20..=0x7e).contains(b)) {
                let out: Vec<String> = bytes.iter().map(|&b| char::from(b).to_string()).collect();
                let advance = self.size * 0.5 * bytes.len() as f64;
                return (out, advance, 0);
            }
            if self.refusal.is_none() {
                self.refusal = Some(PageCause::MissingFont);
            }
            return (Vec::new(), 0.0, 0);
        };
        let mut out: Vec<String> = Vec::new();
        let mut advance = 0.0;
        let mut spaces = 0usize;
        for c in sigha_text::pdf_codes::Codes::new(font, bytes) {
            self.stats.codes += 1;
            match decode(font, c.code, c.len) {
                
                Some((s, cause)) if !s.is_empty() => {
                    match cause {
                        Cause::Fallback => self.stats.fallback += 1,
                        Cause::SymbolTieBreak => self.stats.symbol_tiebreak += 1,
                        Cause::Reverse => self.stats.reverse_mapped += 1,
                        Cause::Declared => {}
                        // A declared-empty mapping carries no text, so the arm
                        // above takes it and this one is never reached.
                        Cause::NoCharacter => {}
                    }
                    
                    self.stats.chars += s.chars().count();
                    if s.chars().count() > 1 && font.to_unicode.is_none() {
                        self.stats.ligature += 1;
                    }
                    
                    // A control byte is not text, so dropping it is what a
                    // reader should do and it is not counted as a loss. A
                    // mapping that produced the replacement character is the
                    // document saying it cannot name that character, so it is
                    // counted with the ones the document declares empty.
                    let dropped = s.len() == 1
                        && matches!(s.as_bytes().first(), Some(&b) if (b < 0x20 || b == 0x7F) && !matches!(b, b'\t' | b'\n' | b'\r'));
                    if !dropped {
                        if s.contains('\u{FFFD}') {
                            self.stats.declared_empty += 1;
                        }
                        out.push(push_glyph_text(&s));
                    }
                }
                Some((_, Cause::NoCharacter)) => {
                    self.stats.declared_empty += 1;
                }
                _ => {
                    
                    self.stats.unmapped += 1;
                    if font.has_reverse() {
                        self.stats.reverse_unmapped += 1;
                    }
                }
            }
            if c.code == 32 {
                spaces += 1;
            }
            advance += c.width * self.size / 1000.0;
        }
        (out, advance, spaces)
    }

    fn drop_hidden_duplicates(&mut self) {
        if !self.runs.iter().any(|r| r.hidden) {
            return;
        }
        let visible: Vec<(f64, f64, f64)> = self
            .runs
            .iter()
            .filter(|r| !r.hidden)
            .map(|r| (r.x, r.end.max(r.x), r.y))
            .collect();
        self.runs.retain(|r| {
            if !r.hidden {
                return true;
            }
            let (hx, hx_end) = (r.x, r.end.max(r.x));
            !visible
                .iter()
                .any(|&(vx, vx_end, vy)| (vy - r.y).abs() <= r.size * 0.5 && vx < hx_end && hx < vx_end)
        });
    }

    fn finish(&self) -> String {
        if self.runs.is_empty() {
            return String::new();
        }
        let (lines, rotated) = layout_lines(&self.runs);
        let mut out: Vec<String> = Vec::new();
        for (items, base) in lines {
            let mut line = String::new();
            let mut prev_end: Option<f64> = None;
            let mut prev_blank = false;
            
            for c in items {
                let text = c.text();
                if let Some(pe) = prev_end {
                    let spaced = space_gap(pe, prev_blank, c.blank_before, c.x, c.size);
                    if spaced && !line.ends_with(' ') && !text.starts_with(' ') {
                        line.push(' ');
                    }
                }
                line.push_str(&text);
                prev_end = Some(c.end.max(c.x));
                prev_blank = c.blank_after;
            }
            let line = visual_to_logical_in(&line, base);
            if !line.trim().is_empty() {
                out.push(line);
            }
        }
        for c in rotated {
            let text = c.text();
            if !text.trim().is_empty() {
                out.push(text);
            }
        }
        out.join("\n")
    }
}

#[derive(Clone, Copy, PartialEq)]
enum LineBase {
    Rtl,
    Ltr,
}

fn space_gap(prev_end: f64, prev_blank: bool, blank_before: bool, x: f64, size: f64) -> bool {
    prev_blank || blank_before || x - prev_end > size * 0.18
}

#[cfg(test)]
mod text_operator_tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here. unwrap_used and indexing_slicing stay
    // denied: a test that indexes or unwraps can pass on a panic.
    #![allow(clippy::expect_used, clippy::panic)]
    use super::*;

    fn pdf(content: &str) -> Vec<u8> {
        let mut out = String::new();
        out.push_str("%PDF-1.4\n");
        out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
        out.push_str("2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n");
        out.push_str("3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>\nendobj\n");
        out.push_str("4 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\n");
        out.push_str(&format!(
            "5 0 obj\n<</Length {}>>\nstream\n{}\nendstream\nendobj\n",
            content.len(),
            content
        ));
        out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
        out.into_bytes()
    }

    fn run_starting_with(data: &[u8], ch: &str) -> f32 {
        let (pages, _) = pages(data).expect("the page reads");
        for p in &pages {
            for r in &p.runs {
                if r.text.starts_with(ch) {
                    return r.x;
                }
            }
        }
        panic!("no run starting with {ch}");
    }

    fn first_run_advance(data: &[u8]) -> f32 {
        let (pages, _) = pages(data).expect("the page reads");
        let run = pages
            .first()
            .and_then(|p| p.runs.first())
            .expect("the page has a run");
        run.end_x - run.x
    }

    #[test]
    fn a_tj_adjustment_is_scaled_like_the_glyphs_beside_it() {
        // At 50% width a -1000 adjustment is 1000/1000 * 12 * 0.5 = 6 points,
        // not 12. Compare the same line with and without the adjustment.
        let moved = pdf("BT /F1 12 Tf 50 Tz 1 0 0 1 72 700 Tm [(A) -1000] TJ ET");
        let still = pdf("BT /F1 12 Tf 50 Tz 1 0 0 1 72 700 Tm [(A)] TJ ET");
        let extra = first_run_advance(&moved) - first_run_advance(&still);
        assert!(
            (extra - 6.0).abs() < 0.02,
            "at 50% width a -1000 adjustment adds 6 points of advance, it added {extra}"
        );
    }

    #[test]
    fn the_two_numbers_before_a_quoted_string_are_used() {
        let with = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm 0 10 (A) \" (B) Tj ET");
        let without = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm 0 0 (A) \" (B) Tj ET");
        let moved = run_starting_with(&with, "B") - run_starting_with(&without, "B");
        assert!(
            (moved - 10.0).abs() < 0.02,
            "a character spacing of 10 in the operator moves the next run 10 points, it moved {moved}"
        );
    }
}


#[cfg(test)]
mod guessed_character_tests {
    // A test fails by assertion, so an expect that carries a message and a panic
    // that names the case are allowed here. unwrap_used and indexing_slicing stay
    // denied: a test that indexes or unwraps can pass on a panic.
    #![allow(clippy::expect_used)]
    use super::*;

    fn pdf(content: &str) -> Vec<u8> {
        let mut out = String::new();
        out.push_str("%PDF-1.4\n");
        out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
        out.push_str("2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n");
        out.push_str("3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>\nendobj\n");
        out.push_str("4 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\n");
        out.push_str(&format!(
            "5 0 obj\n<</Length {}>>\nstream\n{}\nendstream\nendobj\n",
            content.len(),
            content
        ));
        out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
        out.into_bytes()
    }

    #[test]
    fn a_refused_stream_is_offered_as_a_warning() {
        let mut stats = Stats::default();
        stats.streams_damaged = 2;
        stats.streams_over_limit = 1;
        let w = stats.warnings();
        assert!(w.contains(&Warning::StreamsDamaged { count: 2 }), "a damaged stream is not reported: {w:?}");
        assert!(w.contains(&Warning::StreamsOverLimit { count: 1 }), "a stream over the limit is not reported: {w:?}");
    }

    #[test]
    fn the_guessed_count_is_offered_as_a_warning() {
        let data = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm <818283> Tj ET");
        let (_text, stats) = extract_with_stats(&data).expect("the page reads");
        assert!(stats.fallback > 0 && stats.codes > 0, "the fixture must guess");
        assert_eq!(
            stats.warnings(),
            vec![Warning::TextGuessed {
                guessed: stats.unmapped + stats.fallback,
                total: stats.codes
            }],
            "the warning carries the reader's own counts, the same ones readable() uses"
        );
        let clean = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm (ABC) Tj ET");
        let (_text, clean_stats) = extract_with_stats(&clean).expect("the page reads");
        assert!(clean_stats.warnings().is_empty(), "nothing was guessed here");
    }

    #[test]
    fn a_character_the_font_does_not_define_is_not_counted_as_readable() {
        // These bytes have no glyph in the standard table, so the reader
        // guesses. A guess is not a character it read.
        let data = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm <818283> Tj ET");
        let (_text, stats) = extract_with_stats(&data).expect("the page reads");
        assert!(
            stats.fallback > 0,
            "these bytes are guesses: fallback {} unmapped {}",
            stats.fallback,
            stats.unmapped
        );
        assert_eq!(
            stats.readable(),
            0.0,
            "every character here was guessed, so none of it was read"
        );
    }

    #[test]
    fn the_characters_that_were_not_read_are_offered_as_a_count() {
        // readable() is a fraction, and a fraction cannot be said in a report
        // without choosing a cut-off for what counts as too little. The count
        // it is built from can be said as it stands.
        let data = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm <818283> Tj ET");
        let (_text, stats) = extract_with_stats(&data).expect("the page reads");
        assert_eq!(stats.codes, 3, "three codes are drawn on this page");
        assert_eq!(stats.dropped(), 3, "all three were guessed");
        let clean = pdf("BT /F1 12 Tf 1 0 0 1 72 700 Tm (ABC) Tj ET");
        let (_text, clean_stats) = extract_with_stats(&clean).expect("the page reads");
        assert_eq!(clean_stats.codes, 3, "three codes are drawn on this page too");
        assert_eq!(clean_stats.dropped(), 0, "nothing was lost here");
        assert_eq!(clean_stats.readable(), 1.0, "and all of it was read");
    }
    #[test]
    fn a_mapping_to_u_0000_is_the_producer_saying_it_has_no_character() {
        // A producer with no character for a glyph maps its code to U+0000.
        // Read as a character, that byte reaches the page as something nothing
        // can print, and the loss lands where no warning looks.
        let mut map = HashMap::new();
        map.insert((2usize, 0x81u32), "\u{0}".to_string());
        map.insert((2usize, 0x14u32), "\u{995}".to_string());
        let font = Font {
            two_byte: true,
            codespace: Vec::new(),
            cid_map: None,
            cid_to_gid: None,
            gid_to_unicode: None,
            to_unicode: Some(CMap { map }),
            encoding: Encoding::Simple,
            widths: HashMap::new(),
            default_width: 500.0,
            base: None,
        };
        assert_eq!(
            decode(&font, 0x81, 2),
            Some((String::new(), Cause::NoCharacter)),
            "U+0000 is the producer saying it has no character, not a character"
        );
        assert_eq!(
            decode(&font, 0x14, 2).map(|(s, _)| s),
            Some("\u{995}".to_string()),
            "a mapping to a real character still reads"
        );
    }
}

pub fn space_between(prev_end: f32, prev_blank: bool, c: &crate::pdf_runs::Run) -> bool {
    space_gap(f64::from(prev_end), prev_blank, c.blank_before, f64::from(c.x), f64::from(c.size))
}

fn split_blocks(runs: Vec<&Run>, depth: u32) -> Vec<Vec<&Run>> {
    if depth > 6 || runs.len() < 16 {
        return vec![runs];
    }
    let mut sizes: Vec<f64> = runs.iter().map(|c| c.size).collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = sizes.get(sizes.len() / 2).copied().unwrap_or(12.0).max(4.0);
    let lines_in = |v: &[&Run]| {
        let mut ys: Vec<i64> = v.iter().map(|c| (c.y / (med * 0.5)).round() as i64).collect();
        ys.sort();
        ys.dedup();
        ys.len()
    };
    
    {
        let mut iv: Vec<(f64, f64)> = runs.iter().map(|c| (c.x, c.end.max(c.x))).collect();
        iv.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut best: Option<(f64, f64)> = None;
        let mut reach = iv.first().map(|e| e.1).unwrap_or(0.0);
        for &(a, b) in iv.iter().skip(1) {
            if a - reach >= med * 1.2 && best.is_none_or(|(s, e)| a - reach > e - s) {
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
        let mut iv: Vec<(f64, f64)> = runs.iter().map(|c| (c.y - 0.3 * c.size, c.y + 0.9 * c.size)).collect();
        iv.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut best: Option<(f64, f64)> = None; 
        let mut low = iv.first().map(|e| e.0).unwrap_or(0.0);
        for &(bot, top) in iv.iter().skip(1) {
            if low - top >= med * 1.5 && best.is_none_or(|(u, l)| low - top > u - l) {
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

fn layout_lines(runs: &[Run]) -> (Vec<(Vec<&Run>, LineBase)>, Vec<&Run>) {
    
    let (rotated, flat): (Vec<&Run>, Vec<&Run>) = runs.iter().partition(|c| c.rot);
    let mut rotated = rotated;
    rotated.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for block in split_blocks(flat, 0) {
        if block.is_empty() {
            continue;
        }
        let mut sorted: Vec<&Run> = block;
        sorted.sort_by(|a, b| {
            b.y.partial_cmp(&a.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut lines: Vec<(f64, Vec<&Run>)> = Vec::new();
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
        
        let edges: Vec<(f64, f64)> = lines
            .iter()
            .map(|(_, items)| {
                let l = items.iter().map(|c| c.x).fold(f64::INFINITY, f64::min);
                let r = items.iter().map(|c| c.end.max(c.x)).fold(f64::NEG_INFINITY, f64::max);
                (l, r)
            })
            .collect();
        let left_edge = edges.iter().map(|e| e.0).fold(f64::INFINITY, f64::min);
        let right_edge = edges.iter().map(|e| e.1).fold(f64::NEG_INFINITY, f64::max);
        let flush_left = edges.iter().filter(|e| e.0 - left_edge <= 1.0).count();
        let flush_right = edges.iter().filter(|e| right_edge - e.1 <= 1.0).count();
        let base = if flush_left > flush_right { LineBase::Ltr } else { LineBase::Rtl };
        
        let tie = flush_left == flush_right;

        for (_, mut items) in lines {
            items.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            
            let line_base = match items.split_last() {
                Some((last, rest))
                    if tie
                        && !rest.is_empty()
                        && matches!(last.text().trim(), "." | "?" | "\u{61f}")
                        && sigha_text::script::line_rtl(&rest.iter().map(|c| c.text()).collect::<Vec<_>>().join(" ")) =>
                {
                    LineBase::Ltr
                }
                _ => base,
            };
            out.push((items, line_base));
        }
    }
    (out, rotated)
}

pub fn visual_to_logical(line: &str) -> String {
    visual_to_logical_in(line, LineBase::Rtl)
}

fn visual_to_logical_in(line: &str, base: LineBase) -> String {
    let line = sigha_text::script::presentation_to_base(line);
    if line.is_empty() {
        return line;
    }
    
    let mut tail = String::new();
    let mut body = line.clone();
    if base == LineBase::Ltr && sigha_text::script::line_rtl(&body) {
        let chars: Vec<char> = body.chars().collect();
        let cut = chars.iter().rposition(|c| c.is_alphanumeric()).map_or(0, |i| i + 1);
        if cut < chars.len() {
            tail = chars.get(cut..).unwrap_or(&[]).iter().collect();
            body = chars.get(..cut).unwrap_or(&[]).iter().collect();
        }
    }
    let out = visual_to_logical_rtl(&body);
    let out = format!("{}{}", out.trim_end(), tail);
    sigha_text::script::tidy_spaces(&out)
}

fn visual_to_logical_rtl(line: &str) -> String {
    if line.is_empty() {
        return String::new();
    }
    
    let dir = if sigha_text::script::line_rtl(line) { sigha_text::bidi::Dir::Rtl } else { sigha_text::bidi::Dir::Ltr };
    let chars: Vec<char> = line.chars().collect();
    let cls: Vec<sigha_text::bidi::Class> = chars.iter().map(|&c| sigha_text::bidi::class_of(c)).collect();
    let br = vec![sigha_text::bidi::Bracket::None; chars.len()];
    let r = sigha_text::bidi::resolve(&cls, &br, dir);
    let order = sigha_text::bidi::reorder(&r.levels);
    
    let out: String = order
        .into_iter()
        .map(|i| {
            let c = chars.get(i).copied().unwrap_or(' ');
            match r.levels.get(i) {
                Some(Some(l)) if l & 1 == 1 => sigha_text::bidi::mirror(c).unwrap_or(c),
                _ => c,
            }
        })
        .collect();
    sigha_text::script::tidy_spaces(&out)
}

fn last_string(operands: &[Tok]) -> Option<&[u8]> {
    match operands.last()? {
        Tok::Str(s) | Tok::Hex(s) => Some(s),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn cff_program_data(pdf: &Pdf<'_>, dict: &Dict, limit: &mut Option<Error>) -> Option<Vec<u8>> {
    let descriptor = dict.get("FontDescriptor").and_then(|o| pdf.resolve(o).ok())?;
    let Obj::Dict(descriptor) = descriptor else { return None };
    let file = descriptor.get("FontFile3").and_then(|o| pdf.resolve(o).ok())?;
    let Obj::Stream(stream) = file else { return None };
    decoded(pdf, &stream, limit)
}

pub(crate) fn type1c_encoding_of(data: &[u8]) -> Option<HashMap<u8, String>> {
    let cff = crate::pdf_cff::parse(data)?;
    let crate::pdf_cff::Codes::Listed(codes) = cff.codes(data)? else {
        return None;
    };
    let mut out = HashMap::new();
    for (code, sid) in codes {
        if let Some(name) = cff.name(sid, data) {
            out.insert(code, name);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

static MACROMAN: [u32; 256] = [
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027,
    0x0028, 0x0029, 0x002A, 0x002B, 0x002C, 0x002D, 0x002E, 0x002F,
    0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037,
    0x0038, 0x0039, 0x003A, 0x003B, 0x003C, 0x003D, 0x003E, 0x003F,
    0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047,
    0x0048, 0x0049, 0x004A, 0x004B, 0x004C, 0x004D, 0x004E, 0x004F,
    0x0050, 0x0051, 0x0052, 0x0053, 0x0054, 0x0055, 0x0056, 0x0057,
    0x0058, 0x0059, 0x005A, 0x005B, 0x005C, 0x005D, 0x005E, 0x005F,
    0x0060, 0x0061, 0x0062, 0x0063, 0x0064, 0x0065, 0x0066, 0x0067,
    0x0068, 0x0069, 0x006A, 0x006B, 0x006C, 0x006D, 0x006E, 0x006F,
    0x0070, 0x0071, 0x0072, 0x0073, 0x0074, 0x0075, 0x0076, 0x0077,
    0x0078, 0x0079, 0x007A, 0x007B, 0x007C, 0x007D, 0x007E, 0x0000,
    0x00C4, 0x00C5, 0x00C7, 0x00C9, 0x00D1, 0x00D6, 0x00DC, 0x00E1,
    0x00E0, 0x00E2, 0x00E4, 0x00E3, 0x00E5, 0x00E7, 0x00E9, 0x00E8,
    0x00EA, 0x00EB, 0x00ED, 0x00EC, 0x00EE, 0x00EF, 0x00F1, 0x00F3,
    0x00F2, 0x00F4, 0x00F6, 0x00F5, 0x00FA, 0x00F9, 0x00FB, 0x00FC,
    0x2020, 0x00B0, 0x00A2, 0x00A3, 0x00A7, 0x2022, 0x00B6, 0x00DF,
    0x00AE, 0x00A9, 0x2122, 0x00B4, 0x00A8, 0x2260, 0x00C6, 0x00D8,
    0x221E, 0x00B1, 0x2264, 0x2265, 0x00A5, 0x00B5, 0x2202, 0x2211,
    0x220F, 0x03C0, 0x222B, 0x00AA, 0x00BA, 0x2126, 0x00E6, 0x00F8,
    0x00BF, 0x00A1, 0x00AC, 0x221A, 0x0192, 0x2248, 0x2206, 0x00AB,
    0x00BB, 0x2026, 0x00A0, 0x00C0, 0x00C3, 0x00D5, 0x0152, 0x0153,
    0x2013, 0x2014, 0x201C, 0x201D, 0x2018, 0x2019, 0x00F7, 0x25CA,
    0x00FF, 0x0178, 0x2044, 0x00A4, 0x2039, 0x203A, 0xFB01, 0xFB02,
    0x2021, 0x00B7, 0x201A, 0x201E, 0x2030, 0x00C2, 0x00CA, 0x00C1,
    0x00CB, 0x00C8, 0x00CD, 0x00CE, 0x00CF, 0x00CC, 0x00D3, 0x00D4,
    0xF8FF, 0x00D2, 0x00DA, 0x00DB, 0x00D9, 0x0131, 0x02C6, 0x02DC,
    0x00AF, 0x02D8, 0x02D9, 0x02DA, 0x00B8, 0x02DD, 0x02DB, 0x02C7,
];

pub(crate) static STANDARD: [u32; 256] = [
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x2019,
    0x0028, 0x0029, 0x002A, 0x002B, 0x002C, 0x002D, 0x002E, 0x002F,
    0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037,
    0x0038, 0x0039, 0x003A, 0x003B, 0x003C, 0x003D, 0x003E, 0x003F,
    0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047,
    0x0048, 0x0049, 0x004A, 0x004B, 0x004C, 0x004D, 0x004E, 0x004F,
    0x0050, 0x0051, 0x0052, 0x0053, 0x0054, 0x0055, 0x0056, 0x0057,
    0x0058, 0x0059, 0x005A, 0x005B, 0x005C, 0x005D, 0x005E, 0x005F,
    0x2018, 0x0061, 0x0062, 0x0063, 0x0064, 0x0065, 0x0066, 0x0067,
    0x0068, 0x0069, 0x006A, 0x006B, 0x006C, 0x006D, 0x006E, 0x006F,
    0x0070, 0x0071, 0x0072, 0x0073, 0x0074, 0x0075, 0x0076, 0x0077,
    0x0078, 0x0079, 0x007A, 0x007B, 0x007C, 0x007D, 0x007E, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x00A1, 0x00A2, 0x00A3, 0x2044, 0x00A5, 0x0192, 0x00A7,
    0x00A4, 0x0027, 0x201C, 0x00AB, 0x2039, 0x203A, 0xFB01, 0xFB02,
    0x0000, 0x2013, 0x2020, 0x2021, 0x00B7, 0x0000, 0x00B6, 0x2022,
    0x201A, 0x201E, 0x201D, 0x00BB, 0x2026, 0x2030, 0x0000, 0x00BF,
    0x0000, 0x0060, 0x00B4, 0x02C6, 0x02DC, 0x00AF, 0x02D8, 0x02D9,
    0x00A8, 0x0000, 0x02DA, 0x00B8, 0x0000, 0x02DD, 0x02DB, 0x02C7,
    0x2014, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x00C6, 0x0000, 0x00AA, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0141, 0x00D8, 0x0152, 0x00BA, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x00E6, 0x0000, 0x0000, 0x0000, 0x0131, 0x0000, 0x0000,
    0x0142, 0x00F8, 0x0153, 0x00DF, 0x0000, 0x0000, 0x0000, 0x0000,
];

pub(crate) fn base_encoding(name: &str) -> Option<&'static [u32; 256]> {
    match name {
        "MacRomanEncoding" => Some(&MACROMAN),
        "StandardEncoding" => Some(&STANDARD),
        _ => None,
    }
}

fn expand_ligature(c: char) -> String {
    match c {
        '\u{FB00}' => "ff".to_string(),
        '\u{FB01}' => "fi".to_string(),
        '\u{FB02}' => "fl".to_string(),
        '\u{FB03}' => "ffi".to_string(),
        '\u{FB04}' => "ffl".to_string(),
        '\u{FB05}' | '\u{FB06}' => "st".to_string(),
        c => c.to_string(),
    }
}
#[cfg(test)]
mod font_stream_limit_tests {
    use super::*;

    /// A one-page document whose font `F1` carries a `/ToUnicode` stream of
    /// `body`, deflated, and a page that draws a glyph with that font.
    fn document(body: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = b"%PDF-1.7\n".to_vec();
        let mut offsets: Vec<usize> = Vec::new();
        let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, n: usize, head: &str, tail: &[u8]| {
            offsets.push(out.len());
            out.extend_from_slice(format!("{n} 0 obj\n{head}\n").as_bytes());
            out.extend_from_slice(tail);
            out.extend_from_slice(b"\nendobj\n");
        };
        obj(&mut out, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>", b"");
        obj(&mut out, &mut offsets, 2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", b"");
        obj(
            &mut out,
            &mut offsets,
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
            b"",
        );
        obj(
            &mut out,
            &mut offsets,
            4,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 6 0 R >>",
            b"",
        );
        let content = b"BT /F1 12 Tf (A) Tj ET";
        obj(
            &mut out,
            &mut offsets,
            5,
            &format!("<< /Length {} >>\nstream\n", content.len()),
            content,
        );
        obj(
            &mut out,
            &mut offsets,
            6,
            &format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", body.len()),
            body,
        );
        let xref_at = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
        for off in &offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n", offsets.len() + 1).as_bytes(),
        );
        out
    }

    /// One literal and then copies of it, each 258 bytes: a few hundred
    /// kilobytes of input that ask for more than `MAX_STREAM` bytes.
    fn bomb() -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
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
        push(&mut out, &mut bit, &mut at, true);
        push(&mut out, &mut bit, &mut at, true);
        push(&mut out, &mut bit, &mut at, false);
        for i in (0..8).rev() {
            push(&mut out, &mut bit, &mut at, (0x71u32 >> i) & 1 == 1);
        }
        for _ in 0..(crate::pdf::MAX_STREAM / 258 + 1) {
            for i in (0..8).rev() {
                push(&mut out, &mut bit, &mut at, (0xC5u32 >> i) & 1 == 1);
            }
            for _ in 0..5 {
                push(&mut out, &mut bit, &mut at, false);
            }
        }
        for _ in 0..7 {
            push(&mut out, &mut bit, &mut at, false);
        }
        if at > 0 {
            out.push(bit);
        }
        out
    }

    #[test]
    fn a_font_stream_past_the_ceiling_leaves_the_extraction_as_a_limit() {
        let bytes = document(&bomb());
        let got = extract(&bytes);
        assert!(
            matches!(got, Err(Error::Limit { what: "bytes in a decoded stream", .. })),
            "a font stream past the ceiling was not refused: {:?}",
            got.map(|t| t.len())
        );
    }

    #[test]
    fn a_font_stream_that_is_damaged_is_still_skipped() {
        let bytes = document(b"this is not a deflate stream at all");
        let got = extract(&bytes);
        assert!(
            got.is_ok(),
            "a damaged font stream stopped the extraction: {got:?}"
        );
    }
}
