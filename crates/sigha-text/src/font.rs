use std::collections::HashMap;

pub struct Font {
    data: std::sync::Arc<[u8]>,
    tables: HashMap<[u8; 4], (usize, usize)>,
    units_per_em: u16,
    ascender: i16,
    descender: i16,
    num_glyphs: u16,
    num_hmetrics: u16,
    index_to_loc: i16,
    cmap: (usize, usize),
    cmap_kind: CmapKind,
    
    symbolic: bool,
    loca: (usize, usize),
    glyf: (usize, usize),
    hmtx: (usize, usize),
    
    cff: Option<(crate::cff::Program, usize, usize)>,
}

#[derive(Clone, Copy, PartialEq)]
enum CmapKind {
    Format4,
    Format12,
    
    Format0,
    Format6,
}

fn rank_of(kind: CmapKind, pid: u16) -> u8 {
    match (kind, pid) {
        (CmapKind::Format12, _) => 3,
        (CmapKind::Format4, 3) => 2,
        (CmapKind::Format4, _) => 1,
        _ => 0,
    }
}

pub fn be16(d: &[u8], o: usize) -> Option<u16> {
    sigha_base::buf::be16_at(d, o)
}

pub fn be32(d: &[u8], o: usize) -> Option<u32> {
    sigha_base::buf::be32_at(d, o)
}

fn tag(d: &[u8], o: usize) -> Option<[u8; 4]> {
    Some([*d.get(o)?, *d.get(o + 1)?, *d.get(o + 2)?, *d.get(o + 3)?])
}

impl Font {
    
    pub fn parse_owned(owned: std::sync::Arc<[u8]>) -> Result<Font, String> {
        let data: &[u8] = &owned;
        let num_tables = be16(data, 4).ok_or("font: short header")? as usize;
        let mut tables = HashMap::new();
        for i in 0..num_tables {
            let rec = 12 + i * 16;
            let t = tag(data, rec).ok_or("font: short table directory")?;
            let off = be32(data, rec + 8).ok_or("font: short table directory")? as usize;
            let len = be32(data, rec + 12).ok_or("font: short table directory")? as usize;
            if off.checked_add(len).map(|e| e <= data.len()) != Some(true) {
                return Err(format!("font: table {:?} out of bounds", String::from_utf8_lossy(&t)));
            }
            tables.insert(t, (off, len));
        }
        let get = |t: &[u8; 4]| -> Result<(usize, usize), String> {
            tables.get(t).copied().ok_or_else(|| {
                format!("font: no {} table", String::from_utf8_lossy(t))
            })
        };
        
        let cff = if tables.contains_key(b"glyf") && tables.contains_key(b"loca") {
            None
        } else if let Some(&(o, l)) = tables.get(b"CFF ") {
            let table = data.get(o..o + l).ok_or("font: CFF table out of bounds")?;
            let program = crate::cff::Program::parse(table).ok_or("font: CFF table unreadable")?;
            Some((program, o, l))
        } else {
            return Err("font: no glyf outlines (CFF2 and other outline formats are not supported)".into());
        };
        let head = get(b"head")?;
        let maxp = get(b"maxp")?;
        let hhea = get(b"hhea")?;
        let hmtx = get(b"hmtx")?;
        let (loca, glyf) = if cff.is_some() { ((0, 0), (0, 0)) } else { (get(b"loca")?, get(b"glyf")?) };
        let cmap = get(b"cmap")?;

        let units_per_em = be16(data, head.0 + 18).ok_or("font: head")?;
        let index_to_loc = be16(data, head.0 + 50).ok_or("font: head")? as i16;
        let num_glyphs = be16(data, maxp.0 + 4).ok_or("font: maxp")?;
        let ascender = be16(data, hhea.0 + 4).ok_or("font: hhea")? as i16;
        let descender = be16(data, hhea.0 + 6).ok_or("font: hhea")? as i16;
        let num_hmetrics = be16(data, hhea.0 + 34).ok_or("font: hhea")?;

        let n = be16(data, cmap.0 + 2).ok_or("font: cmap")? as usize;
        let mut best: Option<(CmapKind, usize, usize)> = None;
        let mut best_rank = 0u8;
        let mut best_symbolic = false;
        for i in 0..n {
            let rec = cmap.0 + 4 + i * 8;
            let pid = be16(data, rec).ok_or("font: cmap")?;
            let eid = be16(data, rec + 2).ok_or("font: cmap")?;
            let off = be32(data, rec + 4).ok_or("font: cmap")? as usize;
            let sub = cmap.0 + off;
            let format = be16(data, sub).ok_or("font: cmap")?;
            let unicode = matches!((pid, eid), (3, 1) | (3, 10) | (0, 3) | (0, 4) | (0, 6));
            
            let byte_enc = matches!((pid, eid), (1, 0) | (3, 0));
            if !unicode && !byte_enc {
                continue;
            }
            let kind = match (format, unicode) {
                (4, true) => CmapKind::Format4,
                (12, true) => CmapKind::Format12,
                (0, _) if byte_enc => CmapKind::Format0,
                (6, _) if byte_enc => CmapKind::Format6,
                _ => continue,
            };
            let rank = rank_of(kind, pid);
            // Named, not `_`: `CmapKind` has four variants and three are named
            // above, so a wildcard here hid the fourth and would go on hiding a
            // fifth. This is the only arm in the tree that was one variant wide.
            let len = match kind {
                CmapKind::Format4 | CmapKind::Format0 | CmapKind::Format6 => {
                    be16(data, sub + 2).ok_or("font: cmap")? as usize
                }
                CmapKind::Format12 => be32(data, sub + 4).ok_or("font: cmap")? as usize,
            };
            if sub + len > data.len() {
                continue;
            }
            if best.is_none() || rank > best_rank {
                best = Some((kind, sub, len));
                best_rank = rank;
                best_symbolic = pid == 3 && eid == 0;
            }
        }
        let (cmap_kind, cmap_off, _) = best.ok_or("font: no Unicode cmap")?;
        let symbolic = best_symbolic;

        Ok(Font {
            data: owned,
            tables,
            units_per_em,
            ascender,
            descender,
            num_glyphs,
            num_hmetrics,
            index_to_loc,
            cmap: (cmap_off, 0),
            cmap_kind,
            symbolic,
            loca,
            glyf,
            hmtx,
            cff,
        })
    }

    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }
    pub fn ascender(&self) -> i16 {
        self.ascender
    }
    pub fn descender(&self) -> i16 {
        self.descender
    }
    
    pub fn line_gap(&self) -> i16 {
        self.table(b"hhea").and_then(|t| be16(t, 8)).map_or(0, |v| v as i16)
    }
    pub fn num_glyphs(&self) -> u16 {
        self.num_glyphs
    }
    pub fn has_table(&self, t: &[u8; 4]) -> bool {
        self.tables.contains_key(t)
    }

    pub fn parse(data: &[u8]) -> Result<Font, String> {
        Self::parse_owned(std::sync::Arc::from(data))
    }

    pub fn global_bbox(&self) -> (i16, i16, i16, i16) {
        let h = self.tables.get(b"head").map_or(0, |t| t.0);
        let r = |o: usize| be16(&self.data, h + o).map_or(0, |v| v as i16);
        (r(36), r(38), r(40), r(42))
    }

    pub fn capital_height(&self) -> Option<i16> {
        let &(o, l) = self.tables.get(b"OS/2")?;
        let t = self.data.get(o..o.checked_add(l)?)?;
        let need = match be16(t, 0)? {
            0..=1 => return None,
            2..=4 => 96,
            _ => 100,
        };
        if t.len() < need {
            return None;
        }
        be16(t, 88).map(|v| v as i16)
    }

    #[allow(clippy::indexing_slicing)]
    pub fn postscript_name(&self) -> Option<String> {
        let &(o, l) = self.tables.get(b"name")?;
        let t = self.data.get(o..o.checked_add(l)?)?;
        let count = usize::from(be16(t, 2)?);
        let storage = usize::from(be16(t, 4)?);
        for i in 0..count {
            let r = 6 + i * 12;
            let (pid, eid) = (be16(t, r)?, be16(t, r + 2)?);
            let (id, len, off) = (be16(t, r + 6)?, usize::from(be16(t, r + 8)?), usize::from(be16(t, r + 10)?));
            let Some(raw) = t.get(storage + off..storage + off + len) else { return None };
            if id != 6 || !(pid == 0 || (pid == 3 && eid <= 1)) {
                continue;
            }
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            if let Ok(name) = String::from_utf16(&units) {
                return Some(name);
            }
        }
        None
    }

    pub fn gid_for_cid(&self, cid: u32) -> Option<u16> {
        let (program, _, _) = self.cff.as_ref()?;
        u16::try_from(program.gid_for_cid(cid)?).ok()
    }

    pub fn cff_is_cid_keyed(&self) -> bool {
        self.cff.as_ref().is_some_and(|(program, _, _)| program.is_cid())
    }

    pub fn is_cff(&self) -> bool {
        self.cff.is_some()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn table(&self, t: &[u8; 4]) -> Option<&[u8]> {
        let (off, len) = *self.tables.get(t)?;
        self.data.get(off..off + len)
    }

    fn map_format4(&self, cp: u32) -> Option<u16> {
        if cp > 0xffff {
            return None;
        }
        let d: &[u8] = &self.data;
        let base = self.cmap.0;
        let seg_x2 = be16(d, base + 6)? as usize;
        let ends = base + 14;
        let starts = ends + seg_x2 + 2;
        let deltas = starts + seg_x2;
        let ranges = deltas + seg_x2;
        let cp = cp as u16;
        for i in 0..seg_x2 / 2 {
            let end = be16(d, ends + i * 2)?;
            if cp > end {
                continue;
            }
            let start = be16(d, starts + i * 2)?;
            if cp < start {
                return None;
            }
            let delta = be16(d, deltas + i * 2)?;
            let ro = be16(d, ranges + i * 2)? as usize;
            if ro == 0 {
                return Some(cp.wrapping_add(delta));
            }
            let addr = ranges + i * 2 + ro + (cp - start) as usize * 2;
            let gid = be16(d, addr)?;
            if gid == 0 {
                return None;
            }
            return Some(gid.wrapping_add(delta));
        }
        None
    }

    fn map_format12(&self, cp: u32) -> Option<u16> {
        let d: &[u8] = &self.data;
        let base = self.cmap.0;
        let n = be32(d, base + 12)? as usize;
        let (mut lo, mut hi) = (0usize, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let g = base + 16 + mid * 12;
            let start = be32(d, g)?;
            let end = be32(d, g + 4)?;
            if cp < start {
                hi = mid;
            } else if cp > end {
                lo = mid + 1;
            } else {
                let sg = be32(d, g + 8)?;
                // A glyph id at or past numGlyphs is not a glyph: the cmap entry is treated as
                // absent, so the caller falls through to the next font in the fallback chain
                // rather than drawing a glyph the font never assigned to this code point.
                let gid = sg + (cp - start);
                if gid >= self.num_glyphs as u32 {
                    return None;
                }
                return Some(gid as u16);
            }
        }
        None
    }

    fn map_format0(&self, code: u32) -> Option<u16> {
        if code > 0xff {
            return None;
        }
        // Format 0 is a 256-entry array of single bytes: one glyph id per code,
        // not a pair of bytes per code. Read as pairs, every code past the
        // first lands on an entry that belongs to another code, which is how a
        // subset font's glyphs came out as .notdef boxes.
        self.data.get(self.cmap.0 + 6 + code as usize).map(|g| u16::from(*g))
    }

    fn map_format6(&self, code: u32) -> Option<u16> {
        let d: &[u8] = &self.data;
        let base = self.cmap.0;
        let first = be16(d, base + 6)? as u32;
        let count = be16(d, base + 8)? as u32;
        if code < first || code >= first + count {
            return None;
        }
        be16(d, base + 10 + (code - first) as usize * 2)
    }

    pub fn cmap_is_byte_indexed(&self) -> bool {
        matches!(self.cmap_kind, CmapKind::Format0 | CmapKind::Format6)
    }

    pub fn glyph_index_by_code(&self, code: u32) -> Option<u16> {
        self.glyph_index(code)
    }

    pub fn glyph_index(&self, cp: u32) -> Option<u16> {
        
        let cp = if self.symbolic && cp >= 0xf000 { cp & 0xff } else { cp };
        let g = match self.cmap_kind {
            CmapKind::Format0 => self.map_format0(cp),
            CmapKind::Format6 => self.map_format6(cp),
            CmapKind::Format4 => self.map_format4(cp),
            CmapKind::Format12 => self.map_format12(cp),
        }?;
        if g < self.num_glyphs {
            Some(g)
        } else {
            None
        }
    }

    pub fn glyph_hor_advance(&self, gid: u16) -> Option<u16> {
        if gid >= self.num_glyphs {
            return None;
        }
        let n = self.num_hmetrics;
        let i = if gid < n { gid } else { n.checked_sub(1)? };
        be16(&self.data, self.hmtx.0 + i as usize * 4)
    }

    pub fn glyph_lsb_bbox(&self, gid: u16) -> (i16, Option<(i16, i16, i16, i16)>) {
        let d: &[u8] = &self.data;
        let n = self.num_hmetrics;
        let lsb = if gid < n {
            be16(d, self.hmtx.0 + gid as usize * 4 + 2).map(|v| v as i16)
        } else {
            let extra = gid as usize - n as usize;
            be16(d, self.hmtx.0 + n as usize * 4 + extra * 2).map(|v| v as i16)
        }
        .unwrap_or(0);
        (lsb, self.glyph_bbox(gid))
    }

    fn loca_offset(&self, i: u16) -> Option<usize> {
        if self.cff.is_some() {
            return None; 
        }
        let o = self.loca.0 + i as usize * if self.index_to_loc == 0 { 2 } else { 4 };
        if self.index_to_loc == 0 {
            Some(be16(&self.data, o)? as usize * 2)
        } else {
            Some(be32(&self.data, o)? as usize)
        }
    }

    pub fn glyph_bbox(&self, gid: u16) -> Option<(i16, i16, i16, i16)> {
        if gid >= self.num_glyphs {
            return None;
        }
        if self.cff.is_some() {
            
            let b = self.outline(gid, &mut NullSink)?;
            let t = |v: f32| (v.is_finite() && v >= f32::from(i16::MIN) && v <= f32::from(i16::MAX)).then_some(v as i16);
            return Some((t(b.x_min)?, t(b.y_min)?, t(b.x_max)?, t(b.y_max)?));
        }
        let start = self.loca_offset(gid)?;
        let end = self.loca_offset(gid + 1)?;
        if end <= start {
            return None; 
        }
        let g = self.glyf.0 + start;
        if g + 10 > self.data.len() {
            return None;
        }
        
        if be16(&self.data, g)? == 0 {
            return None;
        }
        let bbox = (
            be16(&self.data, g + 2)? as i16,
            be16(&self.data, g + 4)? as i16,
            be16(&self.data, g + 6)? as i16,
            be16(&self.data, g + 8)? as i16,
        );
        
        if bbox == (0, 0, 0, 0) && self.outline(gid, &mut NullSink).is_none() {
            return None;
        }
        Some(bbox)
    }

    pub fn glyph_data(&self, gid: u16) -> &[u8] {
        if gid >= self.num_glyphs {
            return &[];
        }
        match (self.loca_offset(gid), self.loca_offset(gid + 1)) {
            (Some(s), Some(e)) if e > s => {
                self.data.get(self.glyf.0 + s..self.glyf.0 + e).unwrap_or(&[])
            }
            _ => &[],
        }
    }

    pub fn glyph_header(&self, gid: u16) -> Option<(i16, usize, usize)> {
        let start = self.loca_offset(gid)?;
        let end = self.loca_offset(gid + 1)?;
        if end <= start {
            return None;
        }
        let n = be16(&self.data, self.glyf.0 + start)? as i16;
        Some((n, self.glyf.0 + start, end - start))
    }
}

pub trait OutlineSink {
    fn move_to(&mut self, x: f32, y: f32);
    fn line_to(&mut self, x: f32, y: f32);
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32);
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32);
    fn close(&mut self);
}

struct NullSink;

impl OutlineSink for NullSink {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bbox {
    pub x_min: f32,
    pub y_min: f32,
    pub x_max: f32,
    pub y_max: f32,
}

#[derive(Clone, Copy)]
struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

impl Affine {
    
    fn combine(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }
    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
}

const MAX_COMPONENT_DEPTH: u8 = 32;

struct Contour<'s> {
    sink: &'s mut dyn OutlineSink,
    xf: Affine,
    bbox: Option<Bbox>,
    first_on: Option<(f32, f32)>,
    first_off: Option<(f32, f32)>,
    last_off: Option<(f32, f32)>,
}

fn mid(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 + 0.5 * (b.0 - a.0), a.1 + 0.5 * (b.1 - a.1))
}

impl Contour<'_> {
    fn grow(&mut self, x: f32, y: f32) {
        self.bbox = Some(match self.bbox {
            None => Bbox { x_min: x, y_min: y, x_max: x, y_max: y },
            Some(b) => Bbox {
                x_min: b.x_min.min(x),
                y_min: b.y_min.min(y),
                x_max: b.x_max.max(x),
                y_max: b.y_max.max(y),
            },
        });
    }
    fn move_to(&mut self, p: (f32, f32)) {
        let (x, y) = self.xf.apply(p.0, p.1);
        self.grow(x, y);
        self.sink.move_to(x, y);
    }
    fn line_to(&mut self, p: (f32, f32)) {
        let (x, y) = self.xf.apply(p.0, p.1);
        self.grow(x, y);
        self.sink.line_to(x, y);
    }
    fn quad_to(&mut self, c: (f32, f32), p: (f32, f32)) {
        let (x1, y1) = self.xf.apply(c.0, c.1);
        let (x, y) = self.xf.apply(p.0, p.1);
        self.grow(x1, y1);
        self.grow(x, y);
        self.sink.quad_to(x1, y1, x, y);
    }

    fn point(&mut self, p: (f32, f32), on_curve: bool, last: bool) {
        if self.first_on.is_none() {
            if on_curve {
                self.first_on = Some(p);
                self.move_to(p);
            } else if let Some(off) = self.first_off {
                let m = mid(off, p);
                self.first_on = Some(m);
                self.last_off = Some(p);
                self.move_to(m);
            } else {
                self.first_off = Some(p);
            }
        } else {
            match (self.last_off, on_curve) {
                (Some(off), true) => {
                    self.last_off = None;
                    self.quad_to(off, p);
                }
                (Some(off), false) => {
                    self.last_off = Some(p);
                    self.quad_to(off, mid(off, p));
                }
                (None, true) => self.line_to(p),
                (None, false) => self.last_off = Some(p),
            }
        }
        if last {
            self.finish();
        }
    }

    fn finish(&mut self) {
        if let (Some(off1), Some(off2)) = (self.first_off, self.last_off) {
            self.last_off = None;
            self.quad_to(off2, mid(off2, off1));
        }
        if let (Some(p), Some(off1)) = (self.first_on, self.first_off) {
            self.quad_to(off1, p);
        } else if let (Some(p), Some(off2)) = (self.first_on, self.last_off) {
            self.quad_to(off2, p);
        } else if let Some(p) = self.first_on {
            self.line_to(p);
        }
        self.first_on = None;
        self.first_off = None;
        self.last_off = None;
        self.sink.close();
    }
}

fn i8_at(d: &[u8], o: usize) -> Option<i8> {
    Some(*d.get(o)? as i8)
}

fn f2dot14(d: &[u8], o: usize) -> Option<f32> {
    Some(f32::from(be16(d, o)? as i16) / 16384.0)
}

impl Font {
    
    pub fn outline(&self, gid: u16, sink: &mut dyn OutlineSink) -> Option<Bbox> {
        if let Some((program, o, l)) = &self.cff {
            let table = self.data.get(*o..o.checked_add(*l)?)?;
            return program.outline(usize::from(gid), table, sink);
        }
        let mut c = Contour {
            sink,
            xf: IDENTITY,
            bbox: None,
            first_on: None,
            first_off: None,
            last_off: None,
        };
        
        if self.glyph_data(gid).is_empty() {
            return None;
        }
        self.outline_into(gid, 0, &mut c)?;
        c.bbox
    }

    fn outline_into(&self, gid: u16, depth: u8, c: &mut Contour) -> Option<()> {
        sigha_guardmax::note(sigha_guardmax::FONT_COMPONENT_DEPTH, u64::from(depth));
        if depth >= MAX_COMPONENT_DEPTH {
            return None;
        }
        let g = self.glyph_data(gid);
        let n = be16(g, 0)? as i16;
        if n > 0 {
            self.simple_into(g, n as usize, c)
        } else if n < 0 {
            let mut o = 10usize;
            loop {
                let flags = be16(g, o)?;
                let comp = be16(g, o + 2)?;
                o += 4;
                let (mut e, mut f) = (0.0f32, 0.0f32);
                if flags & 0x0002 != 0 {
                    if flags & 0x0001 != 0 {
                        e = f32::from(be16(g, o)? as i16);
                        f = f32::from(be16(g, o + 2)? as i16);
                        o += 4;
                    } else {
                        e = f32::from(i8_at(g, o)?);
                        f = f32::from(i8_at(g, o + 1)?);
                        o += 2;
                    }
                }
                let mut t = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e, f };
                if flags & 0x0080 != 0 {
                    t.a = f2dot14(g, o)?;
                    t.b = f2dot14(g, o + 2)?;
                    t.c = f2dot14(g, o + 4)?;
                    t.d = f2dot14(g, o + 6)?;
                    o += 8;
                } else if flags & 0x0040 != 0 {
                    t.a = f2dot14(g, o)?;
                    t.d = f2dot14(g, o + 2)?;
                    o += 4;
                } else if flags & 0x0008 != 0 {
                    t.a = f2dot14(g, o)?;
                    t.d = t.a;
                    o += 2;
                }
                
                if !self.glyph_data(comp).is_empty() {
                    let saved = c.xf;
                    c.xf = saved.combine(t);
                    let r = self.outline_into(comp, depth + 1, c);
                    c.xf = saved;
                    r?;
                }
                if flags & 0x0020 == 0 {
                    break;
                }
            }
            Some(())
        } else {
            Some(())
        }
    }

    fn simple_into(&self, g: &[u8], contours: usize, c: &mut Contour) -> Option<()> {
        let end_of = |i: usize| be16(g, 10 + i * 2).map(usize::from);
        let total = end_of(contours - 1)? + 1;
        if total == 1 {
            return Some(());
        }
        let ins_at = 10 + contours * 2;
        let ins = usize::from(be16(g, ins_at)?);
        let mut o = ins_at + 2 + ins;
        
        let mut flags: Vec<u8> = Vec::with_capacity(total);
        while flags.len() < total {
            let f = *g.get(o)?;
            o += 1;
            flags.push(f);
            if f & 0x08 != 0 {
                let rep = *g.get(o)?;
                o += 1;
                for _ in 0..rep {
                    if flags.len() >= total {
                        return None;
                    }
                    flags.push(f);
                }
            }
        }
        let mut coords = |short: u8, same: u8| -> Option<Vec<i16>> {
            let mut v = Vec::with_capacity(total);
            let mut prev = 0i16;
            for &f in &flags {
                let d: i16 = if f & short != 0 {
                    let b = i16::from(*g.get(o)?);
                    o += 1;
                    if f & same != 0 { b } else { -b }
                } else if f & same != 0 {
                    0
                } else {
                    let w = be16(g, o)? as i16;
                    o += 2;
                    w
                };
                prev = prev.wrapping_add(d);
                v.push(prev);
            }
            Some(v)
        };
        let xs = coords(0x02, 0x10)?;
        let ys = coords(0x04, 0x20)?;
        let mut next_end = 0usize;
        let mut ends = Vec::with_capacity(contours);
        for i in 0..contours {
            ends.push(end_of(i)?);
        }
        for i in 0..total {
            let last = ends.get(next_end).copied() == Some(i);
            if last {
                next_end += 1;
            }
            let p = (f32::from(*xs.get(i)?), f32::from(*ys.get(i)?));
            c.point(p, flags.get(i).copied()? & 0x01 != 0, last);
        }
        Some(())
    }
}

pub fn is_cff_sfnt(data: &[u8]) -> bool {
    let Some(n) = be16(data, 4) else { return false };
    let signature = data.get(0..4) == Some(b"OTTO".as_slice());
    let has_cff_table = (0..n as usize).any(|i| {
        matches!(tag(data, 12 + i * 16), Some(t) if &t == b"CFF " || &t == b"CFF2")
    });
    has_cff_table || (signature && n > 0 && !has_glyf_table(data, n))
}

fn is_unsupported_outlines(data: &[u8]) -> bool {
    let Some(n) = be16(data, 4) else { return false };
    let has = |t: &[u8; 4]| (0..n as usize).any(|i| tag(data, 12 + i * 16).as_ref() == Some(t));
    if has(b"glyf") || has(b"CFF ") {
        return false;
    }
    has(b"CFF2") || (data.get(0..4) == Some(b"OTTO".as_slice()) && n > 0)
}

fn has_glyf_table(data: &[u8], n: u16) -> bool {
    (0..n as usize).any(|i| matches!(tag(data, 12 + i * 16), Some(t) if &t == b"glyf"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontRefusal {
    Cff,
    Collection,
    Unreadable,
}

pub fn refusal_of(data: &[u8]) -> FontRefusal {
    if is_unsupported_outlines(data) {
        FontRefusal::Cff
    } else if data.get(0..4) == Some(b"ttcf".as_slice()) {
        FontRefusal::Collection
    } else {
        FontRefusal::Unreadable
    }
}
