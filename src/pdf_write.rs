use crate::model::*;
use crate::script;
use crate::util::Res;
use std::collections::{BTreeMap, BTreeSet};
use crate::text::bidi;

const PAGE_W: f32 = 595.28;
const PAGE_H: f32 = 841.89;
const MARGIN: f32 = 54.0;

struct Font {
    parsed: std::sync::Arc<crate::font_parse::Font>,
    /// The font's GSUB/GPOS tables, parsed once and kept. A `Shaper` without
    /// one parses them itself, and it is made per run of text, so a document
    /// with a handful of runs parsed the same tables a handful of times.
    layout: Option<crate::font_layout::FontLayout>,
    ps_name: String,
    units: f32,
    ascent: f32,
    descent: f32,
    bbox: [f32; 4],
    cap: f32,
    used: BTreeMap<u16, (f32, String)>,
    /// The glyphs that carry a cluster's text, which is what the ToUnicode map
    /// may name. `used` holds every glyph the page draws, because the subset has
    /// to carry every one of them; this holds only the ones that stand for a
    /// character. An Arabic letter's dots are their own zero-advance glyphs in
    /// this face, and naming the letter on the dots as well as on the body is
    /// what made a reader that is not us read the word back doubled.
    carriers: BTreeSet<u16>,
}

fn load_font(bytes: Vec<u8>, origin: &str, fallback_name: &str) -> Res<Font> {
    let parsed = crate::text::font_cache::parsed(&bytes)
        .map_err(|e| format!("font {}: {}", origin, e))?;
    let units = parsed.units_per_em() as f32;
    
    let mut ps_name = fallback_name.to_string();
    if let Some(s) = parsed.postscript_name() {
        let clean: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !clean.is_empty() {
            ps_name = clean;
        }
    }
    let (bx0, by0, bx1, by1) = parsed.global_bbox();
    let k = 1000.0 / units;
    Ok(Font {
        ascent: parsed.ascender() as f32,
        descent: parsed.descender() as f32,
        cap: parsed.capital_height().unwrap_or(parsed.ascender()) as f32,
        bbox: [bx0 as f32 * k, by0 as f32 * k, bx1 as f32 * k, by1 as f32 * k],
        units,
        ps_name,
        parsed,
        layout: None,
        used: BTreeMap::new(),
        carriers: BTreeSet::new(),
    })
}

struct Fonts {
    f: Vec<Font>,
    
    refused: std::rc::Rc<std::cell::RefCell<Option<String>>>,
}

const LATIN: usize = 0;
const LATIN_BOLD: usize = 1;
const ARABIC: usize = 2;
const ARABIC_BOLD: usize = 3;

impl Fonts {
    fn load() -> Res<Fonts> {
        use crate::font_source::{face_styled, Slot};
        let mut f = Vec::new();
        
        let specs = [
            (Slot::Latin, false, "LiberationSans"),
            (Slot::Latin, true, "LiberationSans-Bold"),
            (Slot::Arabic, false, "NotoNaskhArabic"),
            (Slot::Arabic, true, "NotoNaskhArabic-Bold"),
        ];
        for (slot, bold, name) in specs {
            let face = face_styled(slot, bold)
                .map_err(|e| format!("no {} face to embed in this document: {e}", slot.label()))?;
            let origin = face.origin.clone();
            f.push(load_font(face.bytes, &origin, name)?);
        }
        Ok(Fonts { f, refused: Default::default() })
    }

    fn line_box_for(&self, text: &str) -> f32 {
        // the tallest box among the faces this paragraph is drawn with, as a
        // multiple of the size: ascender minus descender plus the face's own
        // line gap. The faces it is drawn with, not the faces this document
        // loaded: an English paragraph does not pay for the Arabic face just
        // because some other paragraph in the document needs it, and a pitch
        // below the box of a face the paragraph does use puts the next line's
        // ascenders inside this one's descenders.
        let arabic = text.chars().any(crate::script::is_rtl);
        self.f
            .iter()
            .enumerate()
            .filter(|(i, _)| arabic || (*i != ARABIC && *i != ARABIC_BOLD))
            .map(|(_, f)| {
                let upm = f.parsed.units_per_em() as f32;
                let upm = if upm > 0.0 { upm } else { 1000.0 };
                (f.parsed.ascender() - f.parsed.descender() + f.parsed.line_gap()) as f32 / upm
            })
            .fold(0.0f32, f32::max)
    }

    fn pick(&self, rtl: bool, bold: bool) -> usize {
        match (rtl, bold) {
            (false, false) => LATIN,
            (false, true) => LATIN_BOLD,
            (true, false) => ARABIC,
            (true, true) => ARABIC_BOLD,
        }
    }

    fn shape(&mut self, idx: usize, text: &str, size: f32, rtl: bool) -> Vec<(u16, f32, f32, f32, String)> {
        let _prof = crate::prof::guard(crate::prof::SHAPE);
        if text.is_empty() {
            return Vec::new();
        }
        let font = &mut self.f[idx];
        if font.layout.is_none() {
            match crate::font_layout::FontLayout::parse(&font.parsed) {
                Ok(l) => font.layout = Some(l),
                Err(e) => {
                    let mut r = self.refused.borrow_mut();
                    if r.is_none() {
                        *r = Some(e);
                    }
                    return Vec::new();
                }
            }
        }
        let shaper = match font.layout.as_ref() {
            Some(l) => crate::shaper::Shaper::with_layout(&font.parsed, text, rtl, l),
            None => crate::shaper::Shaper::new(&font.parsed, text, rtl),
        };
        let shaped = match shaper.shape_positioned_text(text) {
            Ok(v) => v,
            Err(e) => {
                let mut r = self.refused.borrow_mut();
                if r.is_none() {
                    *r = Some(e);
                }
                return Vec::new();
            }
        };
        let scale = size / font.units;
        // One glyph per cluster names the cluster's text: the glyph that carries
        // the pen, or the first glyph when the cluster has none. Every other
        // glyph of that cluster is a component. A component that names the text
        // too is a second copy of the same character to every reader but ours:
        // this face sets an Arabic letter's dots as their own zero-advance
        // glyphs, and naming the letter on the dots as well as on the body is
        // what made poppler 22.02.0 read an exported word back as
        // "الوظي فيف ةة" for الوظيفة while the page itself looked right.
        let mut carrier: BTreeMap<u32, usize> = BTreeMap::new();
        for (i, (_, adv, _, _, _, cluster)) in shaped.iter().enumerate() {
            match carrier.get(cluster) {
                None => {
                    carrier.insert(*cluster, i);
                }
                Some(&held) => {
                    if shaped[held].1 == 0 && *adv != 0 {
                        carrier.insert(*cluster, i);
                    }
                }
            }
        }
        let mut res = Vec::with_capacity(shaped.len());
        // The offsets are not read here on purpose: this loop fills the width
        // table and the ToUnicode map, and neither of those is about where on the
        // page the glyph lands. The loop below this one places each glyph at
        // `x + xo` and `baseline + yo`, so they are used, one loop later, on the
        // same tuple.
        for (i, (gid, adv, _, _, cluster_text, cluster)) in shaped.iter().enumerate() {
            font.used
                .entry(*gid)
                .or_insert((*adv as f32, cluster_text.clone()));
            if carrier.get(cluster) == Some(&i) {
                font.carriers.insert(*gid);
            }
        }
        for (i, (gid, adv, xo, yo, cluster_text, cluster)) in shaped.into_iter().enumerate() {
            let adv_u = adv as f32;
            let actual = if carrier.get(&cluster) == Some(&i) {
                cluster_text
            } else {
                String::new()
            };
            res.push((gid, adv_u * scale, xo as f32 * scale, yo as f32 * scale, actual));
        }
        res
    }

    fn draws(&self, c: char) -> bool {
        let (regular, bold) = if crate::script::is_rtl(c) {
            (ARABIC, ARABIC_BOLD)
        } else {
            (LATIN, LATIN_BOLD)
        };
        let has = |idx: usize| {
            self.f
                .get(idx)
                .is_some_and(|f| f.parsed.glyph_index(c as u32).is_some())
        };
        has(regular) && has(bold)
    }

    fn missing_in(&self, doc: &Doc) -> Vec<(char, usize)> {
        let mut counts: BTreeMap<char, usize> = BTreeMap::new();
        document_chars(doc, &mut counts);
        counts
            .into_iter()
            .filter(|(c, _)| !self.draws(*c))
            .collect()
    }

    fn run_width(&mut self, idx: usize, text: &str, size: f32, rtl: bool) -> f32 {
        self.shape(idx, text, size, rtl)
            .iter()
            .map(|(_, adv, _, _, _)| *adv)
            .sum()
    }
}

fn space_rtl(prev: &str, next: &str, para_rtl: bool) -> bool {
    let (a, b) = (script::has_rtl(prev), script::has_rtl(next));
    if a == b {
        a
    } else {
        para_rtl
    }
}

fn visual_runs(text: &str) -> Vec<(bool, String)> {
    let mut out = bidi::visual_runs(text);
    out.retain(|(_, s)| !s.is_empty());
    if out.is_empty() && !text.is_empty() {
        out.push((script::has_rtl(text), text.to_string()));
    }
    out
}

enum Op {
    
    Text {
        font: usize,
        size: f32,
        italic: bool,
        glyphs: Vec<(u16, f32, f32, f32)>,
        /// The characters this glyph stands for, empty when the glyph is a
        /// component of a cluster whose body glyph already carries them. Written
        /// into the page as /ActualText, because a glyph id is not a function of
        /// the character here: this face sets an Arabic letter as a skeleton plus
        /// its dots, so the same skeleton glyph is the body of ت in one word and
        /// of ي in the next, and no single ToUnicode entry can name both.
        actual: String,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        w: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        gray: f32,
    },
    
    Image {
        idx: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
}

struct PdfImage {
    jpeg: bool,
    
    gray: bool,
    data: Vec<u8>,
    w: u32,
    h: u32,
}

struct Pdf {
    y: f32,
    images: Vec<PdfImage>,
    pages: Vec<Vec<Op>>,
    cur: Vec<Op>,
    measure_cache: BTreeMap<(usize, u32, String), f32>,
}

impl Pdf {
    fn new() -> Pdf {
        Pdf {
            y: PAGE_H - MARGIN,
            images: Vec::new(),
            pages: Vec::new(),
            cur: Vec::new(),
            measure_cache: BTreeMap::new(),
        }
    }

    fn new_page(&mut self) {
        let old = std::mem::take(&mut self.cur);
        let want = old.len();
        if !old.is_empty() || self.pages.is_empty() {
            self.pages.push(old);
        }
        
        self.cur.reserve(want);
        self.y = PAGE_H - MARGIN;
    }

    fn ensure(&mut self, h: f32) {
        if self.y - h < MARGIN + 18.0 {
            self.new_page();
        }
    }

    fn finish(&mut self) {
        if !self.cur.is_empty() || self.pages.is_empty() {
            let page = std::mem::take(&mut self.cur);
            self.pages.push(page);
        }
    }

    fn word_w_dir(&mut self, fonts: &mut Fonts, word: &str, size: f32, bold: bool, rtl: bool) -> f32 {
        let idx = fonts.pick(rtl, bold);
        let key = (idx, (size * 16.0) as u32, word.to_string());
        if let Some(v) = self.measure_cache.get(&key) {
            return *v;
        }
        let w = fonts.run_width(idx, word, size, rtl);
        self.measure_cache.insert(key, w);
        w
    }

    fn word_w(&mut self, fonts: &mut Fonts, word: &str, size: f32, bold: bool) -> f32 {
        let rtl = script::has_rtl(word);
        self.word_w_dir(fonts, word, size, bold, rtl)
    }

    fn space_w(&mut self, fonts: &mut Fonts, size: f32, bold: bool, rtl: bool) -> f32 {
        self.word_w_dir(fonts, " ", size, bold, rtl)
    }

    fn wrap_words(
        &mut self,
        fonts: &mut Fonts,
        words: &[(String, Style)],
        size: f32,
        max_w: f32,
        para_rtl: bool,
    ) -> Vec<Vec<(String, Style)>> {
        let mut lines: Vec<Vec<(String, Style)>> = Vec::new();
        let mut line: Vec<(String, Style)> = Vec::new();
        let mut w = 0.0f32;
        
        let mut pieces: Vec<(String, Style, bool)> = Vec::new();
        // A single token is never cut. Cutting `Percent` gives `Percen` and `t`,
        // and cutting a number gives two numbers; a reader has no way to see that
        // either happened. A token too wide for its column is drawn whole, and
        // the table says so underneath, so nothing here measures the token.
        for (word, st) in words {
            for (pi, piece) in crate::linebreak::pieces(word).into_iter().enumerate() {
                pieces.push((piece.to_string(), *st, pi > 0));
            }
        }
        for (piece, st, glue) in &pieces {
            let ww = self.word_w(fonts, piece, size, st.bold);
            
            let sp = match line.last() {
                
                None => 0.0,
                Some(_) if *glue => 0.0,
                Some((prev, _)) => {
                    
                    self.space_w(fonts, size, false, space_rtl(prev, piece, para_rtl))
                }
            };
            if !line.is_empty() && w + sp + ww > max_w {
                lines.push(std::mem::take(&mut line));
                w = ww;
                line.push((piece.clone(), *st));
            } else if *glue && !line.is_empty() {
                w += ww;
                if let Some(last) = line.last_mut() {
                    last.0.push_str(piece);
                }
            } else {
                w += sp + ww;
                line.push((piece.clone(), *st));
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        if lines.is_empty() {
            lines.push(Vec::new());
        }
        lines
    }

    fn draw_line(
        &mut self,
        fonts: &mut Fonts,
        line: &[(String, Style)],
        size: f32,
        x_left: f32,
        max_w: f32,
        align_rtl: bool,
    ) {
        
        let mut text = String::new();
        let mut flags: Vec<(usize, usize, Style)> = Vec::new(); 
        for (i, (word, st)) in line.iter().enumerate() {
            if i > 0 {
                text.push(' ');
            }
            let start = text.len();
            text.push_str(word);
            flags.push((start, text.len(), *st));
        }
        if text.is_empty() {
            return;
        }
        let total = self.measure(fonts, &text, size, &flags);
        let mut x = if align_rtl {
            x_left + max_w - total
        } else {
            x_left
        };
        let baseline = self.y;
        let runs = visual_runs(&text);
        let offsets = run_offsets(&text, &runs);
        for ((rtl, run), base) in runs.iter().zip(offsets) {
            
            let mut spans = style_spans(&text, base, run, &flags);
            if *rtl {
                spans.reverse();
            }
            for (span, st) in spans {
                let mut segs = font_segments(&span);
                if *rtl {
                    segs.reverse();
                }
                for (seg, arabic, seg_rtl) in segs {
                    let idx = fonts.pick(arabic, st.bold);
                    for (gid, adv, xo, yo, actual) in fonts.shape(idx, &seg, size, seg_rtl) {
                        self.cur.push(Op::Text {
                            font: idx,
                            size,
                            italic: st.italic,
                            glyphs: vec![(gid, x + xo, baseline + yo, adv)],
                            actual,
                        });
                        x += adv;
                    }
                }
            }
        }
    }

    fn measure(
        &mut self,
        fonts: &mut Fonts,
        text: &str,
        size: f32,
        flags: &[(usize, usize, Style)],
    ) -> f32 {
        let mut sum = 0.0;
        let runs = visual_runs(text);
        let offsets = run_offsets(text, &runs);
        for ((rtl, run), base) in runs.iter().zip(offsets) {
            let mut spans = style_spans(text, base, run, flags);
            if *rtl {
                spans.reverse();
            }
            for (span, st) in spans {
                let mut segs = font_segments(&span);
                if *rtl {
                    segs.reverse();
                }
                for (seg, arabic, seg_rtl) in segs {
                    let idx = fonts.pick(arabic, st.bold);
                    sum += fonts.run_width(idx, &seg, size, seg_rtl);
                }
            }
        }
        sum
    }

    fn vrule(&mut self, x: f32, y1: f32, y2: f32, w: f32) {
        self.cur.push(Op::Line {
            x1: x,
            y1,
            x2: x,
            y2,
            w,
        });
    }

    fn rule(&mut self, x1: f32, x2: f32, y: f32, w: f32) {
        self.cur.push(Op::Line {
            x1,
            y1: y,
            x2,
            y2: y,
            w,
        });
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, gray: f32) {
        self.cur.push(Op::Rect { x, y, w, h, gray });
    }

    fn add_image(&mut self, img: PdfImage) -> usize {
        if let Some(i) = self
            .images
            .iter()
            .position(|e| e.jpeg == img.jpeg && e.gray == img.gray && e.w == img.w && e.h == img.h && e.data == img.data)
        {
            return i;
        }
        self.images.push(img);
        self.images.len() - 1
    }
}

fn font_segments(run: &str) -> Vec<(String, bool, bool)> {
    let mut out: Vec<(String, bool, bool)> = Vec::new();
    for c in run.chars() {
        
        let (arabic, rtl) = if c.is_whitespace() {
            out.last().map(|(_, a, r)| (*a, *r)).unwrap_or((false, false))
        } else if is_number(c) {
            (script::is_rtl(c), false)
        } else {
            (script::is_rtl(c), script::is_rtl(c))
        };
        match out.last_mut() {
            Some((s, a, r)) if *a == arabic && *r == rtl => s.push(c),
            _ => out.push((c.to_string(), arabic, rtl)),
        }
    }
    out
}

fn is_number(c: char) -> bool {
    matches!(
        c,
        '0'..='9' | '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}' | '\u{066B}' | '\u{066C}'
    )
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
}

fn style_at(flags: &[(usize, usize, Style)], pos: usize) -> Style {
    for (s, e, b) in flags {
        if pos >= *s && pos < *e {
            return *b;
        }
    }
    flags.first().map(|f| f.2).unwrap_or_default()
}

fn style_spans(text: &str, base: usize, run: &str, flags: &[(usize, usize, Style)]) -> Vec<(String, Style)> {
    let mut out: Vec<(String, Style)> = Vec::new();
    for (off, ch) in run.char_indices() {
        let st = style_at(flags, base + off);
        match out.last_mut() {
            Some((s, last)) if *last == st => s.push(ch),
            _ => out.push((ch.to_string(), st)),
        }
    }
    let _ = text;
    out
}

fn run_offsets(text: &str, runs: &[(bool, String)]) -> Vec<usize> {
    let mut placed = vec![false; runs.len()];
    let mut offsets = vec![0usize; runs.len()];
    let mut pos = 0usize;
    while pos < text.len() {
        let mut hit = None;
        for (i, (_, r)) in runs.iter().enumerate() {
            if !placed[i] && text[pos..].starts_with(r.as_str()) {
                hit = Some(i);
                break;
            }
        }
        match hit {
            Some(i) => {
                placed[i] = true;
                offsets[i] = pos;
                pos += runs[i].1.len();
            }
            None => pos += text[pos..].chars().next().map(|c| c.len_utf8()).unwrap_or(1),
        }
    }
    offsets
}

struct Ctx {
    
    ordered_run: u64,
    pdf: Pdf,
    fonts: Fonts,
    
    replaced: Vec<sigha_formats::warn::ReplacedPicture>,
}

impl Ctx {
    fn words_of(inlines: &[Inline]) -> Vec<(String, Style)> {
        let mut out: Vec<(String, Style)> = Vec::new();
        for inl in inlines {
            let st = Style { bold: inl.bold, italic: inl.italic };
            for w in inl.text.split_whitespace() {
                out.push((w.to_string(), st));
            }
        }
        out
    }

    /// The distance from one line of this paragraph to the next. The paragraph
    /// is the unit and not the line: the lines of a paragraph share one pitch,
    /// so a paragraph that mixes the two faces takes the taller one for all of
    /// its lines rather than setting them at two different distances.
    fn pitch(&self, text: &str, size: f32) -> f32 {
        size * self.fonts.line_box_for(text)
    }

    fn para(
        &mut self,
        inlines: &[Inline],
        size: f32,
        leading: f32,
        bold: bool,
        indent: f32,
        marker: Option<&str>,
    ) -> bool {
        let mut words = Self::words_of(inlines);
        let text = text_of(inlines);
        let rtl = script::line_rtl(&text);
        if words.is_empty() {
            return rtl;
        }
        if bold {
            for w in words.iter_mut() {
                w.1.bold = true;
            }
        }
        
        let indent = match marker {
            Some(m) => {
                let marker_w = self.pdf.word_w(&mut self.fonts, m, size, false);
                let mx = match crate::text::list::side(rtl) {
                    crate::text::list::Side::Right => PAGE_W - MARGIN - indent - marker_w,
                    crate::text::list::Side::Left => MARGIN + indent,
                };
                self.pdf.ensure(leading);
                let y = self.pdf.y;
                let mline = vec![(m.to_string(), Style::default())];
                self.pdf.draw_line(&mut self.fonts, &mline, size, mx, marker_w, false);
                self.pdf.y = y;
                indent + marker_w + 5.0
            }
            None => indent,
        };
        
        let (x_left, max_w) = if rtl {
            (MARGIN, PAGE_W - 2.0 * MARGIN - indent)
        } else {
            (MARGIN + indent, PAGE_W - MARGIN - MARGIN - indent)
        };
        let lines = self.pdf.wrap_words(&mut self.fonts, &words, size, max_w, rtl);
        for line in lines {
            self.pdf.ensure(leading);
            let y = self.pdf.y;
            self.pdf.draw_line(&mut self.fonts, &line, size, x_left, max_w, rtl);
            self.pdf.y = y - leading;
        }
        rtl
    }

    fn heading(&mut self, level: u8, inlines: &[Inline]) {
        let size = match level {
            1 => 20.0,
            2 => 17.0,
            3 => 15.0,
            4 => 13.5,
            5 => 12.5,
            _ => 12.0,
        };
        let before = if level <= 2 { 14.0 } else { 10.0 };
        let after = 5.0;
        if self.pdf.y < PAGE_H - MARGIN - 1.0 {
            self.pdf.y -= before;
        }
        let leading = self.pitch(&text_of(inlines), size);
        self.pdf.ensure(leading + after + 4.0);
        self.para(inlines, size, leading, true, 0.0, None);
        self.pdf.y -= after;
    }

    fn list(&mut self, ordered: bool, items: &[(u8, Vec<Inline>)]) {
        let size = 11.0;
        for (level, inl) in items {
            let leading = self.pitch(&text_of(inl), size);
            if ordered {
                self.ordered_run += 1;
            }
            let n = self.ordered_run;
            let indent = 10.0 + (*level as f32) * 16.0;
            let marker = if ordered {
                crate::text::list::numbered(n as usize)
            } else {
                crate::text::list::bullet()
            };
            
            self.para(inl, size, leading, false, indent, Some(&marker.text));
        }
        self.pdf.y -= 3.0;
    }

    fn code(&mut self, code: &str) {
        let size = 9.0;
        let leading = self.pitch(code, size);
        for line in code.lines() {
            self.pdf.ensure(leading + 4.0);
            let y = self.pdf.y;
            self.pdf.rect(MARGIN, y - 3.0, PAGE_W - 2.0 * MARGIN, leading, 0.93);
            let words: Vec<(String, Style)> = if line.trim().is_empty() {
                Vec::new()
            } else {
                vec![(line.to_string(), Style::default())]
            };
            if !words.is_empty() {
                self.pdf.draw_line(
                    &mut self.fonts,
                    &words,
                    size,
                    MARGIN + 6.0,
                    PAGE_W - 2.0 * MARGIN - 12.0,
                    false,
                );
            }
            self.pdf.y = y - leading;
        }
        self.pdf.y -= 4.0;
    }

    fn quote(&mut self, inlines: &[Inline]) {
        let start_y = self.pdf.y;
        
        let leading = self.pitch(&text_of(inlines), 11.0);
        let rtl = self.para(inlines, 11.0, leading, false, 14.0, None);
        let end_y = self.pdf.y + 4.0;
        let x = if rtl {
            PAGE_W - MARGIN - 3.0
        } else {
            MARGIN + 3.0
        };
        self.pdf.cur.push(Op::Line {
            x1: x,
            y1: start_y + 4.0,
            x2: x,
            y2: end_y,
            w: 1.5,
        });
        self.pdf.y -= 5.0;
    }

    fn table(&mut self, header: &Option<Vec<String>>, rows: &[Vec<String>]) {
        let size = 9.5;
        let mut table_text = String::new();
        for row in header.iter().chain(rows.iter()) {
            for cell in row {
                table_text.push_str(cell);
                table_text.push(' ');
            }
        }
        let leading = self.pitch(&table_text, size);
        
        const CELL_INSET: f32 = 6.0;
        let cols = header
            .as_ref()
            .map(|h| h.len())
            .unwrap_or(0)
            .max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
        if cols == 0 {
            return;
        }
        let avail = PAGE_W - 2.0 * MARGIN;
        
        let mut widths = vec![30.0f32; cols];
        let mut all: Vec<&Vec<String>> = Vec::new();
        if let Some(h) = header {
            all.push(h);
        }
        for r in rows {
            all.push(r);
        }
        for (ci, w) in widths.iter_mut().enumerate() {
            let mut max = 0.0f32;
            for (ri, r) in all.iter().enumerate() {
                if let Some(c) = r.get(ci) {
                    
                    let bold = header.is_some() && ri == 0;
                    let ww = self
                        .pdf
                        .word_w(&mut self.fonts, &c.replace(' ', "\u{a0}"), size, bold);
                    max = max.max(ww);
                }
            }
            
            *w = (max + 2.0 * CELL_INSET).max(24.0);
        }
        let total: f32 = widths.iter().sum();
        if total > avail {
            let k = avail / total;
            for w in widths.iter_mut() {
                *w *= k;
            }
        }
        let table_w: f32 = widths.iter().sum();

        // A column narrower than its widest token sets that column's text
        // smaller, down to a floor, rather than cutting the token. If the token
        // still does not fit at the floor it is drawn whole and named under the
        // table, because a silently overflowing cell is its own kind of lie.
        const SIZE_FLOOR: f32 = 0.65;
        let mut scale = vec![1.0f32; cols];
        let mut overflow: Vec<String> = Vec::new();
        for (ci, col_w) in widths.iter().enumerate() {
            let mut widest = 0.0f32;
            let mut word = String::new();
            for (ri, r) in all.iter().enumerate() {
                let bold = header.is_some() && ri == 0;
                if let Some(c) = r.get(ci) {
                    for t in c.split_whitespace() {
                        let w = self.pdf.word_w(&mut self.fonts, t, size, bold);
                        if w > widest {
                            widest = w;
                            word = t.to_string();
                        }
                    }
                }
            }
            let room = (col_w - 2.0 * CELL_INSET).max(1.0);
            if widest > room {
                scale[ci] = (room / widest).clamp(SIZE_FLOOR, 1.0);
                if widest * SIZE_FLOOR > room && !overflow.contains(&word) {
                    overflow.push(word);
                }
            }
        }

        let emit_row = |ctx: &mut Ctx, cells: &[String], bold: bool| {
            let mut cell_lines: Vec<Vec<Vec<(String, Style)>>> = Vec::new();
            let mut tallest = leading;
            for (ci, col_w) in widths.iter().enumerate().take(cols) {
                let col_size = size * scale[ci];
                let col_leading = leading * scale[ci];
                let txt = cells.get(ci).cloned().unwrap_or_default();
                let words: Vec<(String, Style)> = txt
                    .split_whitespace()
                    .map(|w| (w.to_string(), Style { bold, italic: false }))
                    .collect();
                let lines = if words.is_empty() {
                    vec![Vec::new()]
                } else {
                    let cell_rtl = script::line_rtl(&txt);
                    ctx.pdf.wrap_words(
                        &mut ctx.fonts,
                        &words,
                        col_size,
                        col_w - 2.0 * CELL_INSET,
                        cell_rtl,
                    )
                };
                tallest = tallest.max(lines.len() as f32 * col_leading);
                cell_lines.push(lines);
            }
            let h = tallest + 6.0;
            ctx.pdf.ensure(h + 2.0);
            let top = ctx.pdf.y;
            for (ci, col_w) in widths.iter().enumerate().take(cols) {
                let x = MARGIN + widths[..ci].iter().sum::<f32>();
                let col_size = size * scale[ci];
                let col_leading = leading * scale[ci];
                let mut y = top - col_leading + 3.0;
                for line in &cell_lines[ci] {
                    if !line.is_empty() {
                        let rtl = line
                            .first()
                            .map(|(w, _)| script::has_rtl(w))
                            .unwrap_or(false);
                        ctx.pdf.y = y;
                        ctx.pdf.draw_line(
                            &mut ctx.fonts,
                            line,
                            col_size,
                            x + CELL_INSET,
                            col_w - 2.0 * CELL_INSET,
                            rtl,
                        );
                    }
                    y -= col_leading;
                }
                ctx.pdf.vrule(x, top, top - h, 0.3);
            }
            ctx.pdf.vrule(MARGIN + table_w, top, top - h, 0.3);
            ctx.pdf.y = top - h;
        };

        if let Some(h) = header {
            emit_row(self, h, true);
            let y = self.pdf.y + 4.0;
            self.pdf.rule(MARGIN, MARGIN + table_w, y, 0.8);
            self.pdf.y -= 2.0;
        }
        for r in rows {
            emit_row(self, r, false);
            self.pdf.rule(MARGIN, MARGIN + table_w, self.pdf.y + 3.0, 0.35);
            self.pdf.y -= 2.0;
        }
        if !overflow.is_empty() {
            let msg = format!(
                "{} does not fit its column at the smallest size this table sets, so it is shown whole rather than cut in two.",
                overflow.join(", ")
            );
            self.para(&crate::model::plain(&msg), 8.5, 11.0, false, 0.0, None);
        }
        self.pdf.y -= 6.0;
    }

    fn block(&mut self, b: &Block) {
        if !matches!(b, Block::List { .. }) {
            self.ordered_run = 0;
        }
        match b {
            Block::Heading(l, i) => self.heading(*l, i),
            Block::Para(i) => {
                let leading = self.pitch(&text_of(i), 11.0);
                self.pdf.ensure(leading);
                self.para(i, 11.0, leading, false, 0.0, None);
                self.pdf.y -= 6.0;
            }
            Block::List { ordered, items } => self.list(*ordered, items),
            Block::Code(c) => self.code(c),
            Block::Quote(i) => self.quote(i),
            Block::Table { header, rows, .. } => {
                let (h, r) = Block::table_text(header, rows);
                self.table(&h, &r)
            }
            Block::Rule => {
                self.pdf.ensure(14.0);
                self.pdf.y -= 4.0;
                self.pdf.rule(MARGIN, PAGE_W - MARGIN, self.pdf.y, 0.6);
                self.pdf.y -= 10.0;
            }
            Block::Image { alt, src, data } => {
                
                if let Some(d) = data {
                    let decoded = decode_image(d);
                    if decoded.is_none() {
                        
                        self.replaced.push(sigha_formats::warn::ReplacedPicture {
                            part: src.clone(),
                            media_type: d.media_type.clone(),
                            page: (self.pdf.pages.len() + 1) as u32,
                        });
                    }
                    if let Some((img, nat_w, nat_h)) = decoded {
                        let max_w = PAGE_W - 2.0 * MARGIN;
                        
                        let want_w = match d.width_emu {
                            Some(emu) => emu as f32 * 72.0 / 914400.0,
                            None => nat_w,
                        };
                        let want_h = match d.height_emu {
                            Some(emu) => emu as f32 * 72.0 / 914400.0,
                            None => nat_h,
                        };
                        
                        let k = (max_w / want_w.max(1.0)).min(1.0);
                        let (w, h) = (want_w * k, want_h * k);
                        self.pdf.ensure(h + 8.0);
                        let idx = self.pdf.add_image(img);
                        let y = self.pdf.y - h;
                        self.pdf.cur.push(Op::Image {
                            idx,
                            x: MARGIN,
                            y,
                            w,
                            h,
                        });
                        
                        self.pdf.y = y - 12.0;
                        return;
                    }
                }
                
                let caption = plain(&format!("[image: {}] {}", alt, src));
                let leading = self.pitch(&text_of(&caption), 10.0);
                self.para(&caption, 10.0, leading, false, 0.0, None);
                self.pdf.y -= 4.0;
            }
        }
    }
}

struct Objs {
    items: Vec<Option<Vec<u8>>>,
}

impl Objs {
    fn new() -> Objs {
        Objs { items: Vec::new() }
    }
    fn reserve(&mut self) -> usize {
        self.items.push(None);
        self.items.len()
    }
    fn add(&mut self, body: Vec<u8>) -> usize {
        self.items.push(Some(body));
        self.items.len()
    }
    fn set(&mut self, n: usize, body: Vec<u8>) {
        self.items[n - 1] = Some(body);
    }
}

fn num(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

fn hex4(gid: u16) -> String {
    format!("{:04X}", gid)
}

/// A PDF text string as UTF-16BE hex with a byte-order mark, which is how a
/// string of Arabic goes into /ActualText: PDFDocEncoding holds no Arabic, and
/// a literal string would have to be escaped byte by byte.
fn push_utf16_hex(s: &mut Vec<u8>, text: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    s.push(b'<');
    for unit in std::iter::once(0xFEFFu16).chain(text.encode_utf16()) {
        for shift in [12u8, 8, 4, 0] {
            s.push(HEX[((unit >> shift) & 0xF) as usize]);
        }
    }
    s.push(b'>');
}

fn push_hex4(s: &mut Vec<u8>, gid: u16) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    s.push(b'<');
    for shift in [12u16, 8, 4, 0] {
        s.push(HEX[((gid >> shift) & 0xF) as usize]);
    }
    s.push(b'>');
}

fn decode_image(d: &ImageData) -> Option<(PdfImage, f32, f32)> {
    let mut jpeg = d.bytes.starts_with(&[0xFF, 0xD8]);
    
    let mut img = crate::imgconv::decode_bytes("embedded picture", &d.bytes).ok()?;
    
    if jpeg
        && let Some(o) = crate::imgconv::exif_orientation(&d.bytes)
            && o != 1 {
                let (rw, rh) = (img.width() as f64, img.height() as f64);
                let swaps = (rw - rh).abs() > 0.5 && exif_swaps(&d.bytes);
                let turn = match (d.width_emu, d.height_emu) {
                    (Some(fw), Some(fh)) if swaps && fw > 0 && fh > 0 => {
                        
                        let frame = (fw as f64 / fh as f64).ln();
                        let raw = (rw / rh).ln();
                        let turned = (rh / rw).ln();
                        let (to_turned, to_raw) = ((frame - turned).abs(), (frame - raw).abs());
                        
                        to_turned <= to_raw * (1.0 + 1e-9)
                    }
                    _ => true,
                };
                if turn {
                    img = img.orient(o);
                    jpeg = false;
                }
            }
    let (pw, ph) = (img.width(), img.height());
    if pw == 0 || ph == 0 {
        return None;
    }
    let nat = (pw as f32 * 72.0 / 96.0, ph as f32 * 72.0 / 96.0);
    if jpeg {
        
        match crate::jpeg_read::frame_shape(&d.bytes) {
            Some((1, _)) | Some((3, _)) => {}
            _ => jpeg = false,
        }
    }
    if jpeg {
        let gray = matches!(
            img.color(),
            crate::pix::Color::L8 | crate::pix::Color::La8 | crate::pix::Color::L16
        );
        return Some((
            PdfImage {
                jpeg: true,
                gray,
                data: d.bytes.clone(),
                w: pw,
                h: ph,
            },
            nat.0,
            nat.1,
        ));
    }
    let rgba = img.to_rgba8();
    let mut rgb: Vec<u8> = Vec::with_capacity((pw as usize) * (ph as usize) * 3);
    for p in rgba.pixels() {
        let a = p[3] as u32;
        let over_white = |c: u8| -> u8 { ((c as u32 * a + 255 * (255 - a)) / 255) as u8 };
        rgb.push(over_white(p[0]));
        rgb.push(over_white(p[1]));
        rgb.push(over_white(p[2]));
    }
    Some((
        PdfImage {
            jpeg: false,
            gray: false,
            data: rgb,
            w: pw,
            h: ph,
        },
        nat.0,
        nat.1,
    ))
}

fn exif_swaps(bytes: &[u8]) -> bool {
    matches!(crate::imgconv::exif_orientation(bytes), Some(5..=8))
}

fn stream_obj(
    dict: &str,
    data: &[u8],
    compress: bool,
    scratch: &mut crate::base::deflate::Scratch,
) -> Vec<u8> {
    let mut out = Vec::new();
    if compress {
        
        let comp = crate::base::deflate::zlib::compress_with(data, scratch);
        out.extend_from_slice(
            format!("<< {} /Filter /FlateDecode /Length {} >>\nstream\n", dict, comp.len())
                .as_bytes(),
        );
        out.extend_from_slice(&comp);
        out.extend_from_slice(b"\nendstream");
        return out;
    }
    out.extend_from_slice(format!("<< {} /Length {} >>\nstream\n", dict, data.len()).as_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

fn content_stream(pages: &[Op], s: &mut Vec<u8>) {
    s.clear();
    let mut cur_font = usize::MAX;
    let mut cur_size = 0.0f32;
    for op in pages {
        match op {
            Op::Text {
                font,
                size,
                italic,
                glyphs,
                actual,
            } => {
                if glyphs.is_empty() {
                    continue;
                }
                // The span carries what this glyph says, so a reader that is not
                // us reads the word rather than the glyph ids. An empty one is a
                // component - the dots of a letter - and says nothing at all.
                s.extend_from_slice(b"/Span << /ActualText ");
                push_utf16_hex(s, actual);
                s.extend_from_slice(b" >> BDC\n");
                s.extend_from_slice(b"BT\n");
                if *font != cur_font || (*size - cur_size).abs() > 0.01 {
                    s.extend_from_slice(format!("/F{} {} Tf\n", font + 1, num(*size)).as_bytes());
                    cur_font = *font;
                    cur_size = *size;
                }
                let first = &glyphs[0];
                
                let shear = if *italic { "0.21" } else { "0" };
                s.extend_from_slice(
                    format!(
                        "1 0 {shear} 1 {} {} Tm\n[",
                        num(first.1),
                        num(first.2)
                    )
                    .as_bytes(),
                );
                push_hex4(s, first.0);
                let mut prev_end = first.1 + first.3;
                for g in glyphs.iter().skip(1) {
                    let delta = g.1 - prev_end;
                    if delta.abs() > 0.02 {
                        let adj = -delta * 1000.0 / size.max(0.01);
                        s.extend_from_slice(format!(" {} ", num(adj)).as_bytes());
                    }
                    push_hex4(s, g.0);
                    prev_end = g.1 + g.3;
                }
                s.extend_from_slice(b"] TJ\nET\nEMC\n");
            }
            Op::Line { x1, y1, x2, y2, w } => {
                s.extend_from_slice(
                    format!(
                        "{} w 0.35 G {} {} m {} {} l S\n",
                        num(*w),
                        num(*x1),
                        num(*y1),
                        num(*x2),
                        num(*y2)
                    )
                    .as_bytes(),
                );
            }
            Op::Image { idx, x, y, w, h } => {
                
                s.extend_from_slice(
                    format!(
                        "q\n{} 0 0 {} {} {} cm\n/Im{} Do\nQ\n",
                        num(*w),
                        num(*h),
                        num(*x),
                        num(*y),
                        idx
                    )
                    .as_bytes(),
                );
            }
            Op::Rect { x, y, w, h, gray } => {
                s.extend_from_slice(
                    format!(
                        "{} g {} {} {} {} re f 0 g\n",
                        num(*gray),
                        num(*x),
                        num(*y),
                        num(*w),
                        num(*h)
                    )
                    .as_bytes(),
                );
            }
        }
    }
}

fn widths_array(font: &Font) -> String {
    let mut out = String::from("[");
    let mut prev: Option<u16> = None;
    let mut open = false;
    for (gid, (adv, _)) in &font.used {
        let w = (adv * 1000.0 / font.units).round() as i32;
        match prev {
            Some(p) if *gid == p + 1 && open => {
                out.push_str(&format!(" {}", w));
            }
            _ => {
                if open {
                    out.push(']');
                }
                out.push_str(&format!(" {} [{}", gid, w));
                open = true;
            }
        }
        prev = Some(*gid);
    }
    if open {
        out.push(']');
    }
    out.push(']');
    out
}

fn to_unicode_cmap(font: &Font) -> Vec<u8> {
    let mut s = String::new();
    s.push_str("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n");
    s.push_str("/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n");
    s.push_str("/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n");
    s.push_str("1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
    let entries: Vec<(u16, String)> = font
        .used
        .iter()
        
        .filter(|(g, (_, txt))| **g != 0 && !txt.is_empty() && font.carriers.contains(g))
        .map(|(g, (_, txt))| (*g, txt.clone()))
        .collect();
    for chunk in entries.chunks(100) {
        s.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (gid, txt) in chunk {
            let hex: String = txt
                .encode_utf16()
                .map(|u| format!("{:04X}", u))
                .collect::<Vec<_>>()
                .join("");
            s.push_str(&format!("<{}> <{}>\n", hex4(*gid), hex));
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s.into_bytes()
}

pub fn missing_characters(doc: &Doc) -> Vec<(char, usize)> {
    match Fonts::load() {
        Ok(fonts) => fonts.missing_in(doc),
        Err(_) => Vec::new(),
    }
}

fn document_chars(doc: &Doc, out: &mut BTreeMap<char, usize>) {
    fn add(out: &mut BTreeMap<char, usize>, s: &str) {
        for c in s.chars() {
            if c.is_whitespace() || c.is_control() {
                continue;
            }
            *out.entry(c).or_insert(0) += 1;
        }
    }
    fn inlines(out: &mut BTreeMap<char, usize>, inl: &[Inline]) {
        for i in inl {
            add(out, &i.text);
        }
    }
    if let Some(t) = &doc.title {
        add(out, t);
    }
    for b in &doc.blocks {
        match b {
            Block::Heading(_, inl) | Block::Para(inl) | Block::Quote(inl) => inlines(out, inl),
            Block::List { items, .. } => {
                for (_, inl) in items {
                    inlines(out, inl);
                }
            }
            Block::Code(s) => add(out, s),
            Block::Table { header, rows, .. } => {
                for c in header.iter().flatten() {
                    add(out, &c.text);
                }
                for r in rows {
                    for c in r {
                        add(out, &c.text);
                    }
                }
            }
            Block::Rule | Block::Image { .. } => {}
        }
    }
}

fn claimed_script(c: char) -> bool {
    let cp = c as u32;
    crate::script::is_latin_letter(c)
        || crate::script::is_arabic_letter(c)
        || (0x1E00..=0x1EFF).contains(&cp) 
        || (0xA640..=0xA7FF).contains(&cp) 
        || (0x1F00..=0x1FFF).contains(&cp) 
}

fn coverage_refusal(gaps: &[(char, usize)]) -> String {
    let total: usize = gaps.iter().map(|(_, n)| *n).sum();
    let mut listed: Vec<String> = gaps
        .iter()
        .take(8)
        .map(|(c, n)| format!("{:?} x{} ({:04X})", c, n, *c as u32))
        .collect();
    if gaps.len() > 8 {
        listed.push(format!("and {} more", gaps.len() - 8));
    }
    format!(
        "pdf: {} character{} in a script this writer ships a face for, which the faces cannot draw: \
         {} - refused rather than drawn as boxes, the same way an uncovered script is",
        total,
        if total == 1 { "" } else { "s" },
        listed.join(", ")
    )
}

/// One stroke on a page: two points and the colour it is drawn in.
pub struct PageLine {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// The line's width in points, taken from the shape it came from. A constant
    /// here draws a width that is not the drawing's width: every line in every
    /// drawing came out at a third of a pixel.
    pub w: f32,
    pub rgb: [u8; 3],
}

/// One filled polygon on the page: a closed path filled by the nonzero winding
/// rule, which is what a glyph's contours are drawn by.
pub struct PageFill {
    /// The subpaths of one filled shape. A glyph's outer contour and its counter
    /// are two subpaths of one path: filled separately, the counter would come out
    /// as a filled disc, which is what a filled O looked like.
    pub subpaths: Vec<Vec<(f32, f32)>>,
    pub rgb: [u8; 3],
}

/// Write one page of strokes.
///
/// This is not the document writer with a flag: a laid-out document and a drawing
/// are different things. A document arrives as blocks to be laid out in a column
/// with fonts; a drawing arrives already placed, in its own coordinates, and what
/// it needs is a page whose lines are lines. No font is embedded, so no text is
/// written here: the caller's loss table says what the drawing's text was.
///
/// The coordinates are the caller's, in PDF points with y up.
pub fn render_page(lines: &[PageLine], page: (f32, f32), out: &str) -> Res<()> {
    render_page_filled(lines, &[], page, out)
}

/// Write one page of strokes and filled shapes.
///
/// A letter in a drawing is a shape, not an outline of one: its contours are
/// filled by the nonzero winding rule, so the counter of an O stays open because
/// its hole runs the other way round. Filling is also what makes a page of text
/// small: a glyph is one path of a few dozen points rather than a run of quads.
pub fn render_page_filled(lines: &[PageLine], fills: &[PageFill], page: (f32, f32), out: &str) -> Res<()> {
    let (w, h) = (page.0.max(1.0), page.1.max(1.0));
    let mut content = String::with_capacity(24 * lines.len() + 32);
    content.push_str("1 J\n");
    let mut current: Option<[u8; 3]> = None;
    let mut current_w: f32 = -1.0;
    for l in lines {
        if (l.w - current_w).abs() > 1e-4 {
            content.push_str(&format!("{:.4} w\n", l.w.max(0.02)));
            current_w = l.w;
        }
        if current != Some(l.rgb) {
            content.push_str(&format!(
                "{:.4} {:.4} {:.4} RG\n",
                l.rgb[0] as f32 / 255.0,
                l.rgb[1] as f32 / 255.0,
                l.rgb[2] as f32 / 255.0
            ));
            current = Some(l.rgb);
        }
        content.push_str(&format!(
            "{:.3} {:.3} m {:.3} {:.3} l S\n",
            l.x0, l.y0, l.x1, l.y1
        ));
    }

    let mut fill_rgb: Option<[u8; 3]> = None;
    for f in fills {
        if f.subpaths.iter().all(|p| p.len() < 3) {
            continue;
        }
        if fill_rgb != Some(f.rgb) {
            content.push_str(&format!(
                "{:.4} {:.4} {:.4} rg\n",
                f.rgb[0] as f32 / 255.0,
                f.rgb[1] as f32 / 255.0,
                f.rgb[2] as f32 / 255.0
            ));
            fill_rgb = Some(f.rgb);
        }
        for sub in &f.subpaths {
            if sub.len() < 3 {
                continue;
            }
            for (i, (x, y)) in sub.iter().enumerate() {
                content.push_str(&format!("{:.3} {:.3} {}\n", x, y, if i == 0 { "m" } else { "l" }));
            }
            content.push_str("h\n");
        }
        content.push_str("f\n");
    }

    let mut buf = String::from("%PDF-1.4\n");
    let mut offsets: Vec<usize> = Vec::new();
    let obj = |buf: &mut String, offsets: &mut Vec<usize>, body: &str| {
        offsets.push(buf.len());
        buf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", offsets.len()));
    };
    obj(&mut buf, &mut offsets, "<< /Type /Catalog /Pages 2 0 R >>");
    obj(&mut buf, &mut offsets, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    obj(
        &mut buf,
        &mut offsets,
        &format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Contents 4 0 R /Resources << >> >>"),
    );
    obj(
        &mut buf,
        &mut offsets,
        &format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
    );
    let xref = buf.len();
    buf.push_str(&format!("xref\n0 {}\n", offsets.len() + 1));
    buf.push_str("0000000000 65535 f \n");
    for o in &offsets {
        buf.push_str(&format!("{o:010} 00000 n \n"));
    }
    buf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        offsets.len() + 1
    ));
    std::fs::write(out, buf).map_err(|e| format!("{out}: {e}"))?;
    Ok(())
}

pub fn render(doc: &Doc, out: &str) -> Res<Report> {
    render_with(doc, out, false, &mut |p| {
        crate::progress::set(p, crate::progress::Stage::Assembling)
    })
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    
    pub pictures_replaced: Vec<sigha_formats::warn::ReplacedPicture>,

    /// The faces the text was actually drawn with, by PostScript name, in the
    /// order the slots are tried. A PDF this program writes is always set in a
    /// face this program carries - never in the face the source document names,
    /// because a source that names a face rarely carries it and this program
    /// resolves a face by script, not by name - so the route can say which
    /// faces the document came out in.
    pub faces: Vec<String>,
}

pub fn render_allowing_missing(doc: &Doc, out: &str) -> Res<Report> {
    render_with(doc, out, true, &mut |p| {
        crate::progress::set(p, crate::progress::Stage::Assembling)
    })
}

/// Lays the blocks out and says how much of the document is done as it goes.
///
/// A conversion of a long document is a bar and nothing else: a person watching
/// it has no other sign that the work is still moving, and a bar that sits at
/// the value it started at says the opposite. The report is a closure rather
/// than a call into the progress cell so the sequence can be checked without a
/// second thread watching a global.
fn layout(ctx: &mut Ctx, blocks: &[Block], from: f32, to: f32, report: &mut dyn FnMut(f32)) {
    let total = blocks.len().max(1);
    for (i, b) in blocks.iter().enumerate() {
        ctx.block(b);
        report(layout_fraction(from, to, i + 1, total));
    }
}

/// The share of the span a number of finished blocks is worth: it starts at
/// `from`, ends at `to`, and never goes backwards.
fn layout_fraction(from: f32, to: f32, done: usize, total: usize) -> f32 {
    let span = (to - from).max(0.0);
    let share = if total == 0 {
        1.0
    } else {
        (done as f32 / total as f32).clamp(0.0, 1.0)
    };
    from + span * share
}

/// The body of `render`, and where its progress goes.
///
/// The bar is a parameter rather than a call into the cell, for the reason
/// `layout`'s report is one: the caller that wants to check the sequence owns
/// it. The cell is one per process and the lib's tests share the process, so a
/// test that read the cell could read a render running in another thread.
fn render_with(
    doc: &Doc,
    out: &str,
    allow_missing: bool,
    report: &mut dyn FnMut(f32),
) -> Res<Report> {
    
    let prof = crate::prof::on();
    let shape0 = crate::prof::stage_ns(crate::prof::SHAPE);
    let t0 = if prof { Some(std::time::Instant::now()) } else { None };
    let fonts = Fonts::load()?;
    let refused = fonts.refused.clone();
    
    if !allow_missing {
        let gaps: Vec<(char, usize)> = fonts
            .missing_in(doc)
            .into_iter()
            .filter(|(c, _)| claimed_script(*c))
            .collect();
        if !gaps.is_empty() {
            return Err(coverage_refusal(&gaps));
        }
    }
    let t_fonts = t0.map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
    let mut ctx = Ctx {
        pdf: Pdf::new(),
        fonts,
        ordered_run: 0,
        replaced: Vec::new(),
    };
    // A document with a title and no first-level heading is laid out twice: once
    // as it came, then again with the title as a heading. The bar covers both,
    // so it does not reach the end of the first pass and then sit there.
    let second_pass = doc
        .title
        .as_ref()
        .map(|_| !doc.blocks.iter().any(|b| matches!(b, Block::Heading(1, _))))
        .unwrap_or(false);
    let (first_to, second_to) = if second_pass { (0.45, 0.80) } else { (0.80, 0.80) };
    layout(&mut ctx, &doc.blocks, 0.10, first_to, report);
    if let Some(t) = &doc.title {
        
        let has_h1 = doc
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Heading(1, _)));
        if !has_h1 {
            let mut blocks = doc.blocks.clone();
            blocks.insert(0, Block::Heading(1, plain(t)));
            let mut ctx2 = Ctx {
                pdf: Pdf::new(),
                fonts: ctx.fonts,
                ordered_run: 0,
                replaced: Vec::new(),
            };
            layout(&mut ctx2, &blocks, 0.45, second_to, report);
            ctx = ctx2;
        }
    }
    let t_blocks = t0.map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
    if prof {
        
        let shaped = crate::prof::stage_ns(crate::prof::SHAPE).saturating_sub(shape0);
        let blocks_ns = (t_blocks * 1e6) as u64;
        crate::prof::add(crate::prof::LAYOUT, blocks_ns.saturating_sub(shaped));
    }
    ctx.pdf.finish();
    let t_finish = t0.map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
    let mut fonts = ctx.fonts;
    
    if let Some(why) = refused.borrow_mut().take() {
        return Err(why);
    }
    report(0.85);
    let _w = crate::prof::guard(crate::prof::WRITE);
    let r = write_pdf(out, &ctx.pdf.pages, &mut fonts, &ctx.pdf.images);
    drop(_w);
    if r.is_ok() {
        report(1.0);
    }
    let report = Report {
        pictures_replaced: std::mem::take(&mut ctx.replaced),
        faces: fonts
            .f
            .iter()
            .filter(|f| !f.used.is_empty())
            .map(|f| f.ps_name.clone())
            .collect(),
    };
    if let Some(t0) = t0 {
        let t_all = t0.elapsed().as_secs_f64() * 1000.0;
        if std::env::var_os("SIGHA_PDF_VERBOSE_PROF").is_some() {
            eprintln!(
                "pdfprof\tfonts {t_fonts:.1}\tblocks {:.1}\tfinish {:.1}\twrite {:.1}\ttotal {t_all:.1}",
                t_blocks - t_fonts,
                t_finish - t_blocks,
                t_all - t_finish
            );
        }
    }
    r.map(|()| report)
}

fn missing_glyph(pages: &[Vec<Op>], carried: &[BTreeSet<u16>], names: &[String]) -> Option<String> {
    for page in pages {
        for op in page {
            if let Op::Text { font, glyphs, .. } = op {
                for (gid, _, _, _) in glyphs {
                    let kept = carried.get(*font).is_some_and(|s| s.contains(gid));
                    if !kept {
                        let name = names.get(*font).map(|s| s.as_str()).unwrap_or("?");
                        return Some(format!(
                            "pdf: font {} draws glyph {} that its subset does not carry",
                            name, gid
                        ));
                    }
                }
            }
        }
    }
    None
}

fn whole_fonts() -> bool {
    std::env::var_os("SIGHA_PDF_WHOLE_FONTS").is_some()
}

fn write_pdf(out: &str, pages: &[Vec<Op>], fonts: &mut Fonts, images: &[PdfImage]) -> Res<()> {
    let mut scratch = crate::base::deflate::Scratch::new();
    let mut objs = Objs::new();
    let catalog = objs.reserve();
    let pages_num = objs.reserve();

    let mut font_nums: Vec<Option<usize>> = vec![None; fonts.f.len()];
    let mut carried: Vec<BTreeSet<u16>> = vec![BTreeSet::new(); fonts.f.len()];
    for i in 0..fonts.f.len() {
        if fonts.f[i].used.is_empty() {
            continue;
        }
        let f = &fonts.f[i];
        
        let (program, kept) = if whole_fonts() {
            let all = (0..f.parsed.num_glyphs()).collect::<BTreeSet<u16>>();
            (f.parsed.bytes().to_vec(), all)
        } else {
            let drawn: Vec<(u16, char)> = f
                .used
                .iter()
                .map(|(gid, (_, ch))| (*gid, ch.chars().next().unwrap_or('\0')))
                .collect();
            let sub = crate::font_subset::subset(f.parsed.bytes(), &drawn)
                .map_err(|e| format!("pdf: font {}: {}", f.ps_name, e))?;
            (sub.program, sub.kept)
        };
        let ff = objs.add(stream_obj(
            &format!("/Length1 {}", program.len()),
            &program,
            true,
            &mut scratch,
        ));
        carried[i] = kept;
        let desc = objs.add(
            format!(
                "<< /Type /FontDescriptor /FontName /{} /Flags 4 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {} 0 R >>",
                f.ps_name,
                num(f.bbox[0]),
                num(f.bbox[1]),
                num(f.bbox[2]),
                num(f.bbox[3]),
                num(f.ascent * 1000.0 / f.units),
                num(f.descent * 1000.0 / f.units),
                num(f.cap * 1000.0 / f.units),
                ff
            )
            .into_bytes(),
        );
        let cid = objs.add(
            format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 1000 /W {} /CIDToGIDMap /Identity >>",
                f.ps_name,
                desc,
                widths_array(f)
            )
            .into_bytes(),
        );
        let tu = objs.add(stream_obj("", &to_unicode_cmap(f), true, &mut scratch));
        let t0 = objs.add(
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
                f.ps_name, cid, tu
            )
            .into_bytes(),
        );
        font_nums[i] = Some(t0);
    }

    let names: Vec<String> = fonts.f.iter().map(|f| f.ps_name.clone()).collect();
    if let Some(why) = missing_glyph(pages, &carried, &names) {
        return Err(why);
    }

    let mut image_nums: Vec<usize> = Vec::new();
    for im in images {
        let body = if im.jpeg {
            let mut out = Vec::new();
            out.extend_from_slice(
                format!(
                    "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
                    im.w,
                    im.h,
                    if im.gray { "DeviceGray" } else { "DeviceRGB" },
                    im.data.len()
                )
                .as_bytes(),
            );
            out.extend_from_slice(&im.data);
            out.extend_from_slice(b"\nendstream");
            out
        } else {
            stream_obj(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8",
                    im.w, im.h
                ),
                &im.data,
                true,
                &mut scratch,
            )
        };
        image_nums.push(objs.add(body));
    }

    let mut page_nums = Vec::new();
    let mut content_buf: Vec<u8> = Vec::new();
    for page in pages {
        content_stream(page, &mut content_buf);
        let cnum = objs.add(stream_obj("", &content_buf, true, &mut scratch));
        let mut res = String::from("/Font << ");
        for (i, n) in font_nums.iter().enumerate() {
            if let Some(n) = n {
                res.push_str(&format!("/F{} {} 0 R ", i + 1, n));
            }
        }
        res.push_str(">>");
        if !image_nums.is_empty() {
            res.push_str(" /XObject << ");
            for (i, n) in image_nums.iter().enumerate() {
                res.push_str(&format!("/Im{} {} 0 R ", i, n));
            }
            res.push_str(">>");
        }
        let pnum = objs.add(
            format!(
                "<< /Type /Page /Parent {} 0 R /MediaBox [0 0 {} {}] /Resources << {} >> /Contents {} 0 R >>",
                pages_num,
                num(PAGE_W),
                num(PAGE_H),
                res,
                cnum
            )
            .into_bytes(),
        );
        page_nums.push(pnum);
    }

    let kids: Vec<String> = page_nums.iter().map(|n| format!("{} 0 R", n)).collect();
    objs.set(
        pages_num,
        format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            page_nums.len(),
            kids.join(" ")
        )
        .into_bytes(),
    );
    objs.set(
        catalog,
        format!("<< /Type /Catalog /Pages {} 0 R >>", pages_num).into_bytes(),
    );

    let mut buf: Vec<u8> = Vec::new();
    buf.extend_from_slice(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n");
    let mut offsets: Vec<usize> = vec![0; objs.items.len() + 1];
    for (i, item) in objs.items.iter().enumerate() {
        let n = i + 1;
        let body = item.as_ref().ok_or_else(|| format!("pdf: object {} was never set", n))?;
        offsets[n] = buf.len();
        buf.extend_from_slice(format!("{} 0 obj\n", n).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = buf.len();
    let count = objs.items.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {}\n", count).as_bytes());
    buf.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1).take(count - 1) {
        buf.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {} 0 R >>\nstartxref\n{}\n%%EOF\n",
            count, catalog, xref_pos
        )
        .as_bytes(),
    );

    crate::util::ensure_parent(out)?;
    crate::util::write_new(out, &buf)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The route says which faces a written PDF's text came out in, so the
    /// report has to carry them: the faces actually drawn with, not the four the
    /// writer loads.
    #[test]
    fn the_report_names_the_faces_the_text_came_out_in() {
        let mut doc = Doc::default();
        doc.blocks.push(Block::Para(vec![Inline::new("a line of latin text")]));
        let dir = std::env::temp_dir().join(format!("sigha-pdf-faces-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temp directory");
        let out = dir.join("faces.pdf");
        let report = render(&doc, &out.to_string_lossy()).expect("the document writes");
        assert!(
            report.faces.iter().any(|f| f.contains("Liberation")),
            "the face the text was set in is named: {:?}",
            report.faces
        );
        assert!(
            !report.faces.iter().any(|f| f.contains("Naskh")),
            "a latin document does not name the arabic face it never drew with: {:?}",
            report.faces
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn baselines(doc: &Doc) -> Vec<f32> {
        let fonts = Fonts::load().expect("a face for each slot");
        let mut ctx = Ctx {
            pdf: Pdf::new(),
            fonts,
            ordered_run: 0,
            replaced: Vec::new(),
        };
        for b in &doc.blocks {
            ctx.block(b);
        }
        ctx.pdf.finish();
        let mut ys: Vec<f32> = Vec::new();
        for page in &ctx.pdf.pages {
            for op in page {
                if let Op::Text { glyphs, .. } = op {
                    let Some(g) = glyphs.first() else { continue };
                    let y = g.2;
                    let seen = ys.last().map(|l| (l - y).abs() <= 0.5).unwrap_or(false);
                    if !seen {
                        ys.push(y);
                    }
                }
            }
        }
        ys
    }

    // The marker's side is the paragraph's resolved direction, not the side of
    // the first strong letter in it. A paragraph that opens with a latin word
    // and is mostly arabic resolves to the right, and its marker has to follow
    // the paragraph: deciding from the first letter puts the marker on the
    // other side of the page from the words it introduces.
    #[test]
    fn a_marker_stands_on_the_paragraph_side_not_on_the_side_of_its_first_letter() {
        // The paragraph opens with an Arabic letter and is mostly Latin after
        // it: P2 puts it on the right, and the marker has to follow the
        // paragraph rather than the majority of its letters.
        let text = "\u{62a}\u{642}\u{631}\u{64a}\u{631} final report 2026.pdf";
        assert!(
            !crate::script::has_rtl("report"),
            "the words after the first one are latin"
        );
        assert!(
            crate::script::line_rtl(text),
            "the paragraph as a whole resolves to the right"
        );

        let fonts = Fonts::load().expect("a face for each slot");
        let mut ctx = Ctx {
            pdf: Pdf::new(),
            fonts,
            ordered_run: 0,
            replaced: Vec::new(),
        };
        ctx.block(&Block::List {
            ordered: false,
            items: vec![(0, plain(text))],
        });
        ctx.pdf.finish();

        let marker_x = ctx
            .pdf
            .pages
            .iter()
            .flat_map(|p| p.iter())
            .find_map(|op| match op {
                Op::Text { glyphs, .. } => glyphs.first().map(|g| g.1),
                _ => None,
            })
            .expect("the marker is drawn");
        assert!(
            marker_x > PAGE_W / 2.0,
            "the marker stands on the paragraph's side, and it is at {marker_x}"
        );
    }

    // A space between an Arabic run and a following number is drawn with the
    // width the face's own table gives it, and it is in the line rather than
    // merely in the string: the same line without the space is narrower by
    // exactly that width. The advance is read out of the face here instead of
    // being written down, so a change to the advance path fails this rather
    // than passing it, and the witness is where the glyphs landed, not what
    // the line says.
    // The conversion asks for the same faces at more than one place, and the
    // cache is the thing that keeps that from being a parse each. Whatever was
    // already warm, a second document must not parse a face the first one
    // already parsed.
    #[test]
    fn a_second_document_parses_no_face_the_first_one_parsed() {
        let _first = Fonts::load().expect("faces for the first document");
        let after_first = crate::text::font_cache::parses();
        let second = Fonts::load().expect("faces for the second document");
        let after_second = crate::text::font_cache::parses();
        println!(
            "writer faces: {} faces, {after_first} parses after the first document, {after_second} after the second",
            second.f.len()
        );
        assert_eq!(
            after_second, after_first,
            "the second document parsed a face the first one had already parsed"
        );
    }

    #[test]
    fn a_space_between_an_arabic_run_and_a_number_is_drawn_with_its_face_width() {
        let space = |slot| {
            let f = crate::font_source::face(slot).expect("a face");
            let p = crate::font_parse::Font::parse_owned(std::sync::Arc::from(f.bytes))
                .expect("a parsed face");
            let gid = p.glyph_index(' ' as u32).expect("a space glyph");
            let adv = p.glyph_hor_advance(gid).expect("a space advance") as f32;
            (gid, adv, p.units_per_em() as f32)
        };
        let latin = space(crate::font_source::Slot::Latin);
        let arabic = space(crate::font_source::Slot::Arabic);

        let drawn = |text: &str| -> Vec<(usize, f32, u16, f32, f32)> {
            let fonts = Fonts::load().expect("a face for each slot");
            let mut ctx = Ctx {
                pdf: Pdf::new(),
                fonts,
                ordered_run: 0,
                replaced: Vec::new(),
            };
            ctx.block(&Block::Para(plain(text)));
            ctx.pdf.finish();
            let mut out = Vec::new();
            for page in &ctx.pdf.pages {
                for op in page {
                    if let Op::Text { font, size, glyphs, .. } = op {
                        for g in glyphs {
                            out.push((*font, *size, g.0, g.1, g.3));
                        }
                    }
                }
            }
            out
        };

        let with = drawn("\u{628}\u{646}\u{62f} 2026");
        let without = drawn("\u{628}\u{646}\u{62f}2026");
        assert!(!with.is_empty() && !without.is_empty(), "nothing was drawn");

        let edge = |g: &[(usize, f32, u16, f32, f32)]| {
            let left = g.iter().map(|x| x.3).fold(f32::MAX, f32::min);
            let right = g.iter().map(|x| x.3 + x.4).fold(f32::MIN, f32::max);
            right - left
        };

        let spaces: Vec<&(usize, f32, u16, f32, f32)> = with
            .iter()
            .filter(|g| g.2 == latin.0 || g.2 == arabic.0)
            .collect();
        assert_eq!(
            spaces.len(),
            1,
            "the line drew {} space glyphs, and it has one space",
            spaces.len()
        );
        let s = spaces[0];
        // Both faces give their space the same glyph id, so the id does not say
        // which face drew it. What the line has to show is that the space is drawn
        // at the width a face states, not at a width the fallback invented: the
        // two faces state different widths and the drawn one has to be one of
        // them.
        let want_latin = latin.1 * s.1 / latin.2;
        let want_arabic = arabic.1 * s.1 / arabic.2;
        assert!(
            (s.4 - want_latin).abs() < 0.02 || (s.4 - want_arabic).abs() < 0.02,
            "the space is drawn {} wide where the Latin face says {} and the Arabic face says {} at {} pt",
            s.4,
            want_latin,
            want_arabic,
            s.1
        );
        assert!(
            (edge(&with) - edge(&without) - s.4).abs() < 0.02,
            "the line with the space is {} wide and without it {} wide, a difference of {} where the space is drawn {}",
            edge(&with),
            edge(&without),
            edge(&with) - edge(&without),
            s.4
        );
    }

    // The box a face asks for, read out of the face itself: ascender minus
    // descender plus the line gap, as a multiple of the size. Read rather than
    // written down, so the day a face changes the test follows it instead of
    // becoming the thing that is wrong.
    fn face_box(slot: crate::font_source::Slot) -> f32 {
        let f = crate::font_source::face(slot).expect("a face");
        let p = crate::font_parse::Font::parse_owned(std::sync::Arc::from(f.bytes))
            .expect("a parsed face");
        let upm = p.units_per_em() as f32;
        (p.ascender() - p.descender() + p.line_gap()) as f32 / upm
    }

    // Where the drawn baselines of a document are, and the size they were drawn
    // at, taken from the ops rather than from the layout that produced them.
    fn drawn_baselines(doc: &Doc, only: Option<usize>) -> (Vec<f32>, f32) {
        let fonts = Fonts::load().expect("a face for each slot");
        let mut ctx = Ctx {
            pdf: Pdf::new(),
            fonts,
            ordered_run: 0,
            replaced: Vec::new(),
        };
        for b in &doc.blocks {
            ctx.block(b);
        }
        ctx.pdf.finish();
        let mut ys: Vec<f32> = Vec::new();
        let mut size = 0.0f32;
        for page in &ctx.pdf.pages {
            for op in page {
                if let Op::Text { font, size: s, glyphs, .. } = op
                    && only.map(|want| want == *font).unwrap_or(true) {
                        for g in glyphs {
                            if !ys.iter().any(|y| (y - g.2).abs() <= 0.5) {
                                ys.push(g.2);
                            }
                            size = *s;
                        }
                    }
            }
        }
        ys.sort_by(|a, b| b.partial_cmp(a).unwrap());
        (ys, size)
    }

    fn doc_of(blocks: Vec<Block>) -> Doc {
        Doc {
            title: None,
            date1904: false,
            blocks,
        }
    }

    const ENGLISH: &str = "The committee read the draft twice and asked for two changes before the \
        numbers could be agreed, which pushed the report past the end of the quarter and into the \
        next one, where the same questions were asked again and answered in the same order.";

    // A paragraph with no Arabic in it is set at the Latin face's box, and it is
    // the same distance whether or not the document also carries an Arabic
    // paragraph. The second half is the one that catches a fix that takes the
    // tallest face in the document instead of the tallest face in the paragraph.
    #[test]
    fn an_english_paragraph_is_set_at_the_english_face_box() {
        let arabic = Block::Para(plain(
            "\u{628}\u{646}\u{62f} \u{627}\u{644}\u{645}\u{62c}\u{645}\u{648}\u{639} \
             \u{627}\u{644}\u{641}\u{627}\u{62a}\u{648}\u{631}\u{629} \
             \u{648}\u{627}\u{644}\u{628}\u{646}\u{62f} \u{627}\u{644}\u{62b}\u{627}\u{646}\u{64a} \
             \u{648}\u{627}\u{644}\u{634}\u{631}\u{637} \u{627}\u{644}\u{623}\u{648}\u{644} \
             \u{648}\u{627}\u{644}\u{62b}\u{627}\u{644}\u{62b}",
        ));
        let alone = doc_of(vec![Block::Para(plain(ENGLISH))]);
        let beside = doc_of(vec![arabic, Block::Para(plain(ENGLISH))]);

        for (name, doc) in [("alone", &alone), ("beside an Arabic paragraph", &beside)] {
            let (ys, size) = drawn_baselines(doc, Some(LATIN));
            assert!(
                ys.len() >= 3,
                "{name}: the English paragraph drew {} lines, and the case needs three",
                ys.len()
            );
            let want = face_box(crate::font_source::Slot::Latin) * size;
            for pair in ys.windows(2) {
                let d = (pair[0] - pair[1]).abs();
                assert!(
                    (d - want).abs() < 0.05,
                    "{name}: two English lines are {d} apart where the Latin face asks for {want} at {size} pt"
                );
            }
        }
    }

    // A paragraph that mixes the two faces takes the taller face for all of its
    // lines. The paragraph is the unit: a rule that took the faces of each line
    // would set the Arabic line and the English line at two different distances
    // and the block would come apart.
    #[test]
    fn a_paragraph_that_mixes_the_two_faces_takes_the_taller_one_for_every_line() {
        // Long enough to wrap with the faces in the tree: the Arabic face here is
        // narrower than the one this test used to find on the machine, so one unit
        // fitted on a line and the two baselines it drew were the Arabic and the
        // Latin baseline of the same line, not two lines.
        let unit = "\u{628}\u{646}\u{62f} \u{627}\u{644}\u{645}\u{62c}\u{645}\u{648}\u{639} {ENGLISH}";
        let mixed = [unit; 6].join(" ");
        let doc = doc_of(vec![Block::Para(plain(&mixed))]);
        let (ys, size) = drawn_baselines(&doc, None);
        assert!(
            ys.len() >= 3,
            "the mixed paragraph drew {} baselines, and the case needs two lines",
            ys.len()
        );
        let want = face_box(crate::font_source::Slot::Arabic) * size;
        // The largest distance between drawn baselines is the line pitch. The
        // smaller ones are the Arabic and the Latin baseline of one line, which
        // differ because the two faces sit differently on the baseline.
        // Two faces sit differently on one baseline, so a mixed line draws two
        // baselines. Anything closer to the previous one than half the box is the
        // other face on the same line; what is left is one entry per line.
        let mut lines: Vec<f32> = Vec::new();
        for y in &ys {
            match lines.last() {
                Some(last) if (last - y).abs() < want / 2.0 => {}
                _ => lines.push(*y),
            }
        }
        assert!(
            lines.len() >= 2,
            "the paragraph drew {} line(s) from {ys:?}",
            lines.len()
        );
        for pair in lines.windows(2) {
            let d = (pair[0] - pair[1]).abs();
            assert!(
                (d - want).abs() < 0.05,
                "two lines of a mixed paragraph are {d} apart where the Arabic face asks for {want} at {size} pt"
            );
        }
    }

    fn three_lines() -> Doc {
        Doc {
            title: None,
            date1904: false,
            blocks: vec![Block::List {
                ordered: false,
                items: vec![
                    (0, plain("alpha")),
                    (0, plain("bravo")),
                    (0, plain("charlie")),
                ],
            }],
        }
    }

    #[test]
    fn two_list_lines_stand_at_least_one_line_box_apart() {
        let fonts = Fonts::load().expect("a face for each slot");
        // the box of the face the line is drawn with, not the box of the tallest
        // face the document loaded: an item with no Arabic in it stands at the
        // Latin face's box and does not pay for the Arabic one
        let latin_box = fonts.line_box_for("alpha");
        let arabic_box = fonts.line_box_for("\u{628}\u{646}\u{62f}");
        let need = 11.0 * latin_box;
        assert!(
            arabic_box > latin_box,
            "the Arabic face's box is {arabic_box:.3} of the size against the Latin face's \
             {latin_box:.3}, and the taller of the two is what a paragraph that uses it must clear"
        );
        let ys = baselines(&three_lines());
        assert!(ys.len() >= 3, "three list lines, got {ys:?}");
        for pair in ys.windows(2) {
            let pitch = pair[0] - pair[1];
            assert!(
                pitch + 0.05 >= need,
                "pitch {pitch:.3} is under the {need:.3} box of the face the line is drawn in"
            );
        }
    }

    #[test]
    fn layout_reports_a_rising_series_that_ends_at_its_target() {
        let fonts = Fonts::load().expect("a face for each slot");
        let mut ctx = Ctx {
            pdf: Pdf::new(),
            fonts,
            ordered_run: 0,
            replaced: Vec::new(),
        };
        let blocks: Vec<Block> = (0..8).map(|i| Block::Para(plain(&format!("line {i}")))).collect();
        let mut seen: Vec<f32> = Vec::new();
        layout(&mut ctx, &blocks, 0.10, 0.80, &mut |p| seen.push(p));
        assert_eq!(seen.len(), 8, "one report per block");
        assert!(seen.windows(2).all(|w| w[1] > w[0]), "never still, never back: {seen:?}");
        assert!(seen[0] > 0.10 && seen[0] < 0.30, "first step is small: {seen:?}");
        assert!((seen[7] - 0.80).abs() < 1e-5, "ends at its target: {seen:?}");
    }

    // The bar is read where this render reports it, not out of the cell. The
    // cell is one per process and the lib's tests share the process, so a
    // render in another thread can write its own 0.85 between this render's 1.0
    // and a read of the cell - which is what windows reported as
    // `the bar ends at one, got 0.85` in run 48924196549. The render's own
    // sequence cannot be moved by anyone else, and it is the sequence the cell
    // is fed from.
    #[test]
    fn a_whole_render_ends_the_bar_at_one() {
        let doc = Doc {
            title: Some("t".into()),
            date1904: false,
            blocks: (0..5).map(|i| Block::Para(plain(&format!("para {i}")))).collect(),
        };
        let out = std::env::temp_dir().join(format!("sigha-prog-{}.pdf", std::process::id()));
        let mut seen: Vec<f32> = Vec::new();
        render_with(&doc, out.to_str().unwrap(), false, &mut |p| seen.push(p)).expect("renders");
        let _ = std::fs::remove_file(&out);
        let last = *seen.last().expect("a render reports at least once");
        assert!((last - 1.0).abs() < 1e-6, "the bar ends at one, got {last}");
        assert!(
            seen.windows(2).all(|w| w[1] >= w[0]),
            "never back, so the end is the end: {seen:?}"
        );
    }
}
