use crate::font_parse::Font;
use crate::shaping_data::{
    gc, JoiningType, CCC_RANGES, COMPOSE, DECOMP, GC_RANGES, JOINING_EXPLICIT_U, JOINING_RANGES,
};

pub const MASK_GLOBAL: u32 = 1;

pub mod action {
    pub const ISOL: u8 = 0;
    pub const FINA: u8 = 1;
    pub const FIN2: u8 = 2;
    pub const FIN3: u8 = 3;
    pub const MEDI: u8 = 4;
    pub const MED2: u8 = 5;
    pub const INIT: u8 = 6;
    pub const NONE: u8 = 7;
}

pub fn is_default_ignorable(cp: u32) -> bool {
    matches!(cp,
        0x00AD | 0x034F | 0x061C | 0x115F..=0x1160 | 0x17B4..=0x17B5
        | 0x180B..=0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F
        | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

pub const MASK_RTLM: u32 = 1 << 9;

fn mirror_of(cp: u32) -> Option<u32> {
    char::from_u32(cp).and_then(crate::base::bidi::mirror).map(|c| c as u32)
}

pub const fn action_mask(a: u8) -> u32 {
    if a < action::NONE {
        1 << (1 + a)
    } else {
        0
    }
}

#[derive(Clone, Debug)]
pub struct GlyphInfo {
    pub cp: u32,
    pub gid: u16,
    pub mapped: bool,
    pub cluster: u32,
    pub mask: u32,
    action: u8,
    gc: u8,
    ccc: u8,
    pub x_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

pub fn unsupported_script(text: &str) -> Option<&'static str> {
    for c in text.chars() {
        let cp = c as u32;
        let name = match cp {
            0x0900..=0x097F => "Devanagari",
            0x0980..=0x09FF => "Bengali",
            0x0A00..=0x0A7F => "Gurmukhi",
            0x0A80..=0x0AFF => "Gujarati",
            0x0B00..=0x0B7F => "Oriya",
            0x0B80..=0x0BFF => "Tamil",
            0x0C00..=0x0C7F => "Telugu",
            0x0C80..=0x0CFF => "Kannada",
            0x0D00..=0x0D7F => "Malayalam",
            0x0D80..=0x0DFF => "Sinhala",
            0x0E00..=0x0E7F => "Thai",
            0x0E80..=0x0EFF => "Lao",
            0x0F00..=0x0FFF => "Tibetan",
            0x1000..=0x109F => "Myanmar",
            0x1780..=0x17FF => "Khmer",
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF => "Han",
            0x1100..=0x11FF => "Hangul Jamo",
            0xAC00..=0xD7AF => "Hangul",
            _ => continue,
        };
        return Some(name);
    }
    None
}

fn find<T: Copy>(table: &[(u32, u32, T)], cp: u32) -> Option<T> {
    table
        .binary_search_by(|(a, b, _)| {
            if cp < *a {
                std::cmp::Ordering::Greater
            } else if cp > *b {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .ok()
        .map(|i| table[i].2)
}

pub fn gc_of(cp: u32) -> u8 {
    find(GC_RANGES, cp).unwrap_or(gc::UNASSIGNED)
}

pub fn ccc_of(cp: u32) -> u8 {
    find(CCC_RANGES, cp).unwrap_or(0)
}

fn decomp_of(cp: u32) -> Option<[u32; 2]> {
    DECOMP
        .binary_search_by_key(&cp, |(c, _)| *c)
        .ok()
        .map(|i| DECOMP[i].1)
}

fn compose_of(a: u32, b: u32) -> Option<u32> {
    COMPOSE
        .binary_search_by_key(&(a, b), |(x, y, _)| (*x, *y))
        .ok()
        .map(|i| COMPOSE[i].2)
}

pub fn is_mark(gc: u8) -> bool {
    gc == gc::NON_SPACING_MARK || gc == gc::SPACING_MARK || gc == gc::ENCLOSING_MARK
}

fn is_variation_selector(cp: u32) -> bool {
    (0xFE00..=0xFE0F).contains(&cp) || (0xE0100..=0xE01DF).contains(&cp)
}

const TRANSPARENT: u8 = 7;

fn joining_type(cp: u32, gc: u8) -> u8 {
    match find(JOINING_RANGES, cp) {
        Some(JoiningType::L) => 1,
        Some(JoiningType::R) => 2,
        Some(JoiningType::D) | Some(JoiningType::C) => 3,
        Some(JoiningType::T) => TRANSPARENT,
        Some(JoiningType::U) => 0, 
        None => {
            if JOINING_EXPLICIT_U
                .iter()
                .any(|(a, b)| *a <= cp && cp <= *b)
            {
                0
            } else if gc == gc::NON_SPACING_MARK || gc == gc::ENCLOSING_MARK || gc == gc::FORMAT {
                TRANSPARENT
            } else {
                0
            }
        }
    }
}

#[rustfmt::skip]
const STATE_TABLE: [[(u8, u8, u8); 6]; 7] = [
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::NONE, action::ISOL, 1),
        (action::NONE, action::ISOL, 2),
        (action::NONE, action::ISOL, 1),
        (action::NONE, action::ISOL, 6),
    ],
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::NONE, action::ISOL, 1),
        (action::NONE, action::ISOL, 2),
        (action::NONE, action::FIN2, 5),
        (action::NONE, action::ISOL, 6),
    ],
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::INIT, action::FINA, 1),
        (action::INIT, action::FINA, 3),
        (action::INIT, action::FINA, 4),
        (action::INIT, action::FINA, 6),
    ],
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::MEDI, action::FINA, 1),
        (action::MEDI, action::FINA, 3),
        (action::MEDI, action::FINA, 4),
        (action::MEDI, action::FINA, 6),
    ],
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::MED2, action::ISOL, 1),
        (action::MED2, action::ISOL, 2),
        (action::MED2, action::FIN2, 5),
        (action::MED2, action::ISOL, 6),
    ],
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::ISOL, action::ISOL, 1),
        (action::ISOL, action::ISOL, 2),
        (action::ISOL, action::FIN2, 5),
        (action::ISOL, action::ISOL, 6),
    ],
    
    [
        (action::NONE, action::NONE, 0),
        (action::NONE, action::ISOL, 2),
        (action::NONE, action::ISOL, 1),
        (action::NONE, action::ISOL, 2),
        (action::NONE, action::FIN3, 5),
        (action::NONE, action::ISOL, 6),
    ],
];

const MODIFIER_COMBINING_MARKS: &[u32] = &[
    0x0654, 0x0655, 0x0658, 0x06DC, 0x06E3, 0x06E7, 0x06E8, 0x08CA, 0x08CB, 0x08CD, 0x08CE,
    0x08CF, 0x08D3, 0x08F3, 0x10EF4, 0x10EF6, 0x10EF9,
];

const HEBREW_MODIFIED_CCC: [u8; 17] = [
    22, 15, 16, 17, 23, 18, 19, 20, 21, 14, 24, 12, 25, 13, 10, 11, 26,
];

const ARABIC_MODIFIED_CCC: [u8; 7] = [28, 29, 30, 31, 32, 33, 27];

pub fn modified_ccc_of(cp: u32) -> u8 {
    match ccc_of(cp) {
        10..=26 => HEBREW_MODIFIED_CCC[(ccc_of(cp) - 10) as usize],
        27..=33 => ARABIC_MODIFIED_CCC[(ccc_of(cp) - 27) as usize],
        84 => 4,
        91 => 5,
        103 => 3,
        130 => 132,
        c => c,
    }
}

const MAX_COMBINING_MARKS: usize = 32;

pub struct Shaper<'f> {
    pub font: &'f Font,
    
    pub layout: Option<&'f crate::font_layout::FontLayout>,
    
    pub arabic: bool,
    pub rtl: bool,
    
    pub script_tag: [u8; 4],
}

impl<'f> Shaper<'f> {
    pub fn new(font: &'f Font, text: &str, rtl: bool) -> Self {
        let arabic = text.chars().any(|c| {
            matches!(c as u32, 0x600..=0x6FF | 0x750..=0x77F | 0x8A0..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
        });
        
        let script_tag = if arabic {
            *b"arab"
        } else if text.chars().any(|c| matches!(c as u32, 0x400..=0x4FF | 0x500..=0x52F)) {
            *b"cyrl"
        } else if text.chars().any(|c| matches!(c as u32, 0x370..=0x3FF | 0x1F00..=0x1FFF)) {
            *b"grek"
        } else if text.chars().any(|c| c.is_alphabetic()) {
            *b"latn"
        } else {
            *b"DFLT"
        };
        Shaper {
            layout: None,
            font,
            arabic,
            rtl,
            script_tag,
        }
    }

    pub fn with_layout(
        font: &'f Font,
        text: &str,
        rtl: bool,
        layout: &'f crate::font_layout::FontLayout,
    ) -> Self {
        Shaper {
            layout: Some(layout),
            ..Shaper::new(font, text, rtl)
        }
    }

    fn glyph(&self, cp: u32) -> Option<u16> {
        self.font.glyph_index(cp)
    }

    fn info(&self, cp: u32, cluster: u32) -> GlyphInfo {
        GlyphInfo {
            cp,
            gid: 0,
            mapped: false,
            cluster,
            mask: MASK_GLOBAL,
            action: action::NONE,
            gc: gc_of(cp),
            ccc: ccc_of(cp),
            x_advance: 0,
            x_offset: 0,
            y_offset: 0,
        }
    }

    pub fn shape_ids(&self, text: &str) -> Vec<u16> {
        let mut buf: Vec<GlyphInfo> = text
            .char_indices()
            .map(|(i, c)| self.info(c as u32, i as u32))
            .collect();
        if buf.is_empty() {
            return Vec::new();
        }
        self.insert_dotted_circle(&mut buf);
        let effective_rtl = self.ensure_native_direction(&mut buf);
        buf = self.normalize(buf);
        if self.arabic {
            self.arabic_joining(&mut buf);
        }
        for info in &mut buf {
            if !info.mapped {
                info.gid = self.glyph(info.cp).unwrap_or(0);
                info.mapped = true;
            }
        }
        if let Some(space) = self.glyph(0x20) {
            for info in &mut buf {
                if is_default_ignorable(info.cp) {
                    info.gid = space;
                }
            }
        }
        if effective_rtl {
            buf.reverse();
        }
        buf.iter().map(|i| i.gid).collect()
    }

    fn shape_buffer(&self, text: &str) -> Result<(Vec<GlyphInfo>, bool), String> {
        if let Some(name) = unsupported_script(text) {
            return Err(format!(
                "{name} is not a script this shaper covers: it supports Latin, Cyrillic, and Arabic, and \
                 a script it does not cover is refused here rather than shaped wrongly"
            ));
        }
        let mut buf: Vec<GlyphInfo> = text
            .char_indices()
            .map(|(i, c)| self.info(c as u32, i as u32))
            .collect();
        if buf.is_empty() {
            return Ok((Vec::new(), self.rtl));
        }
        self.insert_dotted_circle(&mut buf);
        let effective_rtl = self.ensure_native_direction(&mut buf);
        if effective_rtl {
            self.rotate_chars(&mut buf);
        }
        buf = self.normalize(buf);
        if self.arabic {
            self.arabic_joining(&mut buf);
        }
        for info in &mut buf {
            if !info.mapped {
                info.gid = self.glyph(info.cp).unwrap_or(0);
                info.mapped = true;
            }
        }
        let owned_layout;
        let layout: &crate::font_layout::FontLayout = match self.layout {
            Some(l) => l,
            None => {
                owned_layout = crate::font_layout::FontLayout::parse(self.font)?;
                &owned_layout
            }
        };
        if let (Some(data), Some(gsub)) = (self.font.table(b"GSUB"), layout.gsub.as_ref()) {
            crate::shaper_gsub::apply_gsub(data, gsub, layout.gdef.as_ref(), &self.script_tag, &mut buf)?;
        }
        
        if let Some(space) = self.glyph(0x20) {
            for info in &mut buf {
                if is_default_ignorable(info.cp) {
                    info.gid = space;
                }
            }
        }
        Ok((buf, effective_rtl))
    }

    pub fn shape_ids_gsub(&self, text: &str) -> Result<Vec<u16>, String> {
        let (mut buf, effective_rtl) = self.shape_buffer(text)?;
        if effective_rtl {
            buf.reverse();
        }
        Ok(buf.iter().map(|i| i.gid).collect())
    }

    pub fn shape_positioned(&self, text: &str) -> Result<Vec<(u16, i32, i32, i32)>, String> {
        let (mut buf, effective_rtl) = self.shape_buffer(text)?;
        self.position(&mut buf, effective_rtl)?;
        if effective_rtl {
            buf.reverse();
        }
        Ok(buf
            .iter()
            .map(|i| (i.gid, i.x_advance, i.x_offset, i.y_offset))
            .collect())
    }

    pub fn shape_positioned_cp(&self, text: &str) -> Result<Vec<(u16, i32, i32, i32, u32)>, String> {
        let (mut buf, effective_rtl) = self.shape_buffer(text)?;
        self.position(&mut buf, effective_rtl)?;
        if effective_rtl {
            buf.reverse();
        }
        Ok(buf
            .iter()
            .map(|i| (i.gid, i.x_advance, i.x_offset, i.y_offset, i.cp))
            .collect())
    }

    /// The shaped run with each glyph's cluster, and the text that cluster
    /// stands for. One cluster can be several glyphs - an Arabic letter is a
    /// skeleton glyph and its dots, and the dots carry no advance - and every
    /// glyph of the cluster carries the same text here. A caller that writes a
    /// mapping from glyph to text has to give that text to one glyph of the
    /// cluster and nothing to the rest, or the text comes back out of the file
    /// once per glyph.
    pub fn shape_positioned_cluster(
        &self,
        text: &str,
    ) -> Result<Vec<(u16, i32, i32, i32, String, u32)>, String> {
        let (mut buf, effective_rtl) = self.shape_buffer(text)?;
        self.position(&mut buf, effective_rtl)?;
        if effective_rtl {
            buf.reverse();
        }
        let mut starts: Vec<u32> = buf.iter().map(|i| i.cluster).collect();
        starts.sort_unstable();
        starts.dedup();
        Ok(buf
            .iter()
            .map(|i| {
                let from = i.cluster as usize;
                let to = starts
                    .iter()
                    .find(|&&c| c > i.cluster)
                    .map_or(text.len(), |&c| c as usize);
                
                let slice = text.get(from..to).filter(|t| !t.is_empty());
                
                let inserted_circle = i.cp == 0x25CC && slice.is_some_and(|t| !t.contains('\u{25CC}'));
                let own = match slice {
                    Some(t) if !inserted_circle => Some(t.to_string()),
                    _ => char::from_u32(i.cp).map(|c| c.to_string()),
                }
                .unwrap_or_default();
                (i.gid, i.x_advance, i.x_offset, i.y_offset, own, i.cluster)
            })
            .collect())
    }

    pub fn shape_positioned_text(
        &self,
        text: &str,
    ) -> Result<Vec<(u16, i32, i32, i32, String)>, String> {
        Ok(self
            .shape_positioned_cluster(text)?
            .into_iter()
            .map(|(gid, adv, xo, yo, own, _)| (gid, adv, xo, yo, own))
            .collect())
    }

    fn position(&self, buf: &mut [GlyphInfo], rtl: bool) -> Result<(), String> {
        
        for info in buf.iter_mut() {
            info.x_advance = i32::from(self.font.glyph_hor_advance(info.gid).unwrap_or(0));
        }
        
        let owned_layout;
        let layout: &crate::font_layout::FontLayout = match self.layout {
            Some(l) => l,
            None => {
                owned_layout = crate::font_layout::FontLayout::parse(self.font)?;
                &owned_layout
            }
        };
        if let (Some(data), Some(gpos)) = (self.font.table(b"GPOS"), layout.gpos.as_ref()) {
            
            if rtl {
                buf.reverse();
            }
            crate::shaper_gpos::apply_gpos(data, gpos, layout.gdef.as_ref(), &self.script_tag, rtl, buf)?;
            
            if crate::shaper_gpos::kern_lookups(gpos, &self.script_tag).is_empty()
                && crate::shaper_gpos::kern_lookups(gpos, b"DFLT").is_empty()
                && let Some(legacy) = self.font.table(b"kern") {
                    crate::shaper_gpos::apply_kern_fallback(legacy, buf);
                }
            if rtl {
                buf.reverse();
            }
            
            #[cfg(feature = "devtools")]
            let t_marks = std::time::Instant::now();
            crate::shaper_gpos::apply_marks(data, gpos, layout.gdef.as_ref(), &self.script_tag, buf, &layout.mark_indexes)?;
            #[cfg(feature = "devtools")]
            crate::shaper_gpos::GPOS_MARKS_NS.fetch_add(
                t_marks.elapsed().as_nanos() as u64,
                std::sync::atomic::Ordering::Relaxed,
            );
            crate::shaper_gpos::apply_cursive(data, gpos, layout.gdef.as_ref(), &self.script_tag, rtl, buf)?;
        }
        crate::shaper_gpos::zero_mark_widths(layout.gdef.as_ref(), buf);
        
        for info in buf.iter_mut() {
            if is_default_ignorable(info.cp) {
                info.x_advance = 0;
            }
        }
        Ok(())
    }

    fn insert_dotted_circle(&self, buf: &mut Vec<GlyphInfo>) {
        if is_mark(buf[0].gc) && self.glyph(0x25CC).is_some() {
            let mut dot = self.info(0x25CC, buf[0].cluster);
            dot.mapped = false;
            buf.insert(0, dot);
        }
    }

    fn rotate_chars(&self, buf: &mut [GlyphInfo]) {
        for info in buf.iter_mut() {
            if let Some(m) = mirror_of(info.cp)
                && self.glyph(m).is_some() {
                    info.cp = m;
                    info.gc = gc_of(m);
                    info.ccc = ccc_of(m);
                    continue;
                }
            info.mask |= MASK_RTLM;
        }
    }

    fn ensure_native_direction(&self, buf: &mut [GlyphInfo]) -> bool {
        if !self.arabic {
            return self.rtl;
        }
        let mut hor_rtl = true;
        if !self.rtl {
            let mut found_number = false;
            let mut found_letter = false;
            for info in buf.iter() {
                if info.gc == gc::DECIMAL_NUMBER {
                    found_number = true;
                } else if matches!(
                    info.gc,
                    gc::UPPERCASE_LETTER
                        | gc::LOWERCASE_LETTER
                        | gc::TITLECASE_LETTER
                        | gc::MODIFIER_LETTER
                        | gc::OTHER_LETTER
                ) {
                    found_letter = true;
                    break;
                }
            }
            if found_number && !found_letter {
                hor_rtl = false;
            }
        }
        if self.rtl != hor_rtl {
            buf.reverse();
            return hor_rtl;
        }
        self.rtl
    }

    fn decompose(&self, shortest: bool, cp: u32, cluster: u32, out: &mut Vec<GlyphInfo>) -> u32 {
        let Some([a, b]) = decomp_of(cp) else {
            return 0;
        };
        let a_glyph = self.glyph(a);
        let b_glyph = if b != 0 {
            match self.glyph(b) {
                Some(g) => Some(g),
                None => return 0,
            }
        } else {
            None
        };
        if !shortest || a_glyph.is_none() {
            let ret = self.decompose(shortest, a, cluster, out);
            if ret != 0 {
                if let Some(g) = b_glyph {
                    let mut m = self.info(b, cluster);
                    m.gid = g;
                    m.mapped = true;
                    out.push(m);
                    return ret + 1;
                }
                return ret;
            }
        }
        if let Some(g) = a_glyph {
            let mut m = self.info(a, cluster);
            m.gid = g;
            m.mapped = true;
            out.push(m);
            if let Some(g) = b_glyph {
                let mut m = self.info(b, cluster);
                m.gid = g;
                m.mapped = true;
                out.push(m);
                return 2;
            }
            return 1;
        }
        0
    }

    fn decompose_current(&self, shortest: bool, info: &GlyphInfo, out: &mut Vec<GlyphInfo>) {
        let u = info.cp;
        let glyph = self.glyph(u);
        if (!shortest || glyph.is_none())
            && self.decompose(shortest, u, info.cluster, out) > 0 {
                return;
            }
        if let Some(g) = glyph {
            let mut m = info.clone();
            m.gid = g;
            m.mapped = true;
            out.push(m);
            return;
        }
        
        if info.gc == gc::SPACE_SEPARATOR
            && let Some(g) = self.glyph(0x20) {
                let mut m = info.clone();
                m.gid = g;
                m.mapped = true;
                out.push(m);
                return;
            }
        
        if u == 0x2011
            && let Some(g) = self.glyph(0x2010) {
                let mut m = info.clone();
                m.gid = g;
                m.mapped = true;
                out.push(m);
                return;
            }
        let mut m = info.clone();
        m.gid = 0;
        m.mapped = true;
        out.push(m);
    }

    fn normalize(&self, buf: Vec<GlyphInfo>) -> Vec<GlyphInfo> {
        
        let mut all_simple = !buf.iter().any(|g| is_mark(g.gc));
        let mut out: Vec<GlyphInfo> = Vec::with_capacity(buf.len());
        let mut idx = 0;
        let len = buf.len();
        loop {
            let mut end = idx + 1;
            while end < len && is_mark(buf[end].gc) {
                end += 1;
            }
            if end < len {
                end -= 1;
            }
            
            while idx < end {
                match self.glyph(buf[idx].cp) {
                    Some(g) => {
                        let mut m = buf[idx].clone();
                        m.gid = g;
                        m.mapped = true;
                        out.push(m);
                        idx += 1;
                    }
                    None => {
                        self.decompose_current(true, &buf[idx], &mut out);
                        idx += 1;
                    }
                }
            }
            if idx == len {
                break;
            }
            all_simple = false;
            let mut end = idx + 1;
            while end < len && is_mark(buf[end].gc) {
                end += 1;
            }
            
            let has_vs = buf[idx..end].iter().any(|i| is_variation_selector(i.cp));
            while idx < end {
                if has_vs {
                    let mut m = buf[idx].clone();
                    m.gid = self.glyph(m.cp).unwrap_or(0);
                    m.mapped = true;
                    out.push(m);
                } else {
                    self.decompose_current(false, &buf[idx], &mut out);
                }
                idx += 1;
            }
            if idx >= len {
                break;
            }
        }
        let mut buf = out;

        if !all_simple {
            let mut i = 0;
            let len = buf.len();
            while i < len {
                if buf[i].ccc == 0 {
                    i += 1;
                    continue;
                }
                let mut end = i + 1;
                while end < len && buf[end].ccc != 0 {
                    end += 1;
                }
                if end - i <= MAX_COMBINING_MARKS {
                    let cps: Vec<u32> = buf[i..end].iter().map(|m| m.cp).collect();
                    let perm = mark_run_permutation(&cps, self.arabic);
                    if perm.iter().enumerate().any(|(k, &p)| k != p) {
                        let run: Vec<GlyphInfo> = buf[i..end].to_vec();
                        for (k, &p) in perm.iter().enumerate() {
                            buf[i + k] = run[p].clone();
                        }
                    }
                }
                i = end + 1;
            }
        }

        if all_simple {
            return buf;
        }
        let mut out: Vec<GlyphInfo> = Vec::with_capacity(buf.len());
        out.push(buf[0].clone());
        let mut starter = 0;
        for cur in &buf[1..] {
            let last_ccc = out[out.len() - 1].ccc;
            if is_mark(cur.gc) && (starter == out.len() - 1 || last_ccc < cur.ccc)
                && let Some(composed) = compose_of(out[starter].cp, cur.cp)
                    && let Some(g) = self.glyph(composed) {
                        let s = &mut out[starter];
                        s.cp = composed;
                        s.gid = g;
                        s.mapped = true;
                        s.gc = gc_of(composed);
                        s.ccc = ccc_of(composed);
                        continue;
                    }
            out.push(cur.clone());
            if cur.ccc == 0 {
                starter = out.len() - 1;
            }
        }
        out
    }

    fn arabic_joining(&self, buf: &mut [GlyphInfo]) {
        let mut prev: Option<usize> = None;
        let mut state = 0usize;
        for i in 0..buf.len() {
            let t = joining_type(buf[i].cp, buf[i].gc);
            if t == TRANSPARENT {
                buf[i].action = action::NONE;
                continue;
            }
            let entry = STATE_TABLE[state][t as usize];
            if entry.0 != action::NONE
                && let Some(p) = prev {
                    buf[p].action = entry.0;
                }
            buf[i].action = entry.1;
            prev = Some(i);
            state = entry.2 as usize;
        }
        for info in buf.iter_mut() {
            info.mask |= action_mask(info.action);
        }
    }
}

pub fn mark_run_permutation(marks: &[u32], arabic: bool) -> Vec<usize> {
    let mut run: Vec<usize> = (0..marks.len()).collect();
    run.sort_by_key(|&k| modified_ccc_of(marks[k]));
    if !arabic {
        return run;
    }
    let mut start = 0;
    let mut i = 0;
    for cc in [220u8, 230] {
        while i < run.len() && ccc_of(marks[run[i]]) < cc {
            i += 1;
        }
        if i == run.len() {
            break;
        }
        if ccc_of(marks[run[i]]) > cc {
            continue;
        }
        let mut j = i;
        while j < run.len()
            && ccc_of(marks[run[j]]) == cc
            && MODIFIER_COMBINING_MARKS.contains(&marks[run[j]])
        {
            j += 1;
        }
        if i == j {
            continue;
        }
        let mut next = Vec::with_capacity(run.len());
        next.extend_from_slice(&run[..start]);
        next.extend_from_slice(&run[i..j]);
        next.extend_from_slice(&run[start..i]);
        next.extend_from_slice(&run[j..]);
        run = next;
        start += j - i;
        i = j;
    }
    run
}
