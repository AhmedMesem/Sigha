




















use std::collections::HashMap;
use std::rc::Rc;

use crate::util::Res;



const SS: u32 = super::raster::SS;








pub struct Font {
    font: crate::font_parse::Font,
    layout: crate::font_layout::FontLayout,
}

impl Font {
    
    
    pub fn from_bytes(data: Vec<u8>) -> Res<Font> {
        let font = crate::font_parse::Font::parse_owned(std::sync::Arc::from(data))
            .map_err(|e| format!("font parse: {e}"))?;
        let layout = crate::font_layout::FontLayout::parse(&font)
            .map_err(|e| format!("font layout: {e}"))?;
        Ok(Font { font, layout })
    }

    
    
    
    pub fn has_glyph(&self, c: char) -> bool {
        self.font.glyph_index(c as u32).is_some()
    }

    
    
    fn ink_box(&self, gid: u16) -> Option<InkBox> {
        struct Null;
        impl crate::core::font::OutlineSink for Null {
            fn move_to(&mut self, _: f32, _: f32) {}
            fn line_to(&mut self, _: f32, _: f32) {}
            fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
            fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
            fn close(&mut self) {}
        }
        let b = self.font.outline(gid, &mut Null)?;
        Some(InkBox {
            x_min: b.x_min as i16,
            y_min: b.y_min as i16,
            x_max: b.x_max as i16,
            y_max: b.y_max as i16,
        })
    }
}


#[derive(Clone, Copy, Debug, PartialEq)]
struct InkBox {
    x_min: i16,
    y_min: i16,
    x_max: i16,
    y_max: i16,
}












pub fn fonts_cover_all(samples: &[&str]) -> Vec<bool> {
    let read = |slot| crate::font_source::face(slot).map(|f| Font::from_bytes(f.bytes));
    let latin = read(crate::font_source::Slot::Latin);
    let arabic = read(crate::font_source::Slot::Arabic);
    let (Ok(Ok(latin)), Ok(Ok(arabic))) = (latin, arabic) else {
        
        
        
        
        return vec![false; samples.len()];
    };
    samples
        .iter()
        .map(|s| {
            s.chars()
                .filter(|c| !c.is_whitespace())
                .all(|c| latin.has_glyph(c) || arabic.has_glyph(c))
        })
        .collect()
}

pub struct Fonts {
    pub arabic: Font,
    pub latin: Font,
}





const ENGINE_FACE_OF_SHAPER: [u8; 2] = [1 , 0 ];


#[derive(Clone, Copy, Debug)]
pub struct ShapedGlyph {
    pub font: u8,
    pub gid: u16,
    
    pub x: f32,
    
    
    
    pub y: f32,
}


pub struct ShapedRun {
    pub glyphs: Vec<ShapedGlyph>,
    
    pub advance: f32,
}



pub struct GlyphRaster {
    
    pub w: u32,
    pub h: u32,
    pub cov: Vec<u8>,
    
    
    pub x_off: f32,
    pub y_off: f32,
}

use super::raster::Edge;

#[derive(Hash, PartialEq, Eq)]
struct GlyphKey(u8, u16, u32);

#[derive(Hash, PartialEq, Eq)]
struct RunKey(String, u32, u32, u32);

pub struct TextEngine {
    fonts: Fonts,
    runs: HashMap<RunKey, Rc<ShapedRun>>,
    edges: HashMap<GlyphKey, Rc<Vec<Edge>>>,
    rasters: HashMap<GlyphKey, Rc<GlyphRaster>>,
    
    pub stats: EngineStats,
}

#[derive(Default, Clone, Copy)]
pub struct EngineStats {
    pub shape_misses: u32,
    pub edge_misses: u32,
    pub raster_misses: u32,
    
    
    
    pub shape_ms: f32,
    pub raster_ms: f32,
}

impl TextEngine {
    pub fn new(fonts: Fonts) -> TextEngine {
        TextEngine {
            fonts,
            runs: HashMap::new(),
            edges: HashMap::new(),
            rasters: HashMap::new(),
            stats: EngineStats::default(),
        }
    }

    fn face(&self, which: u8) -> &Font {
        match which {
            0 => &self.fonts.arabic,
            _ => &self.fonts.latin,
        }
    }

    
    pub fn glyph_key(font: u8, gid: u16, px: f32, scale: f32) -> u64 {
        (font as u64) << 48 | (gid as u64) << 32 | size_q(px, scale) as u64
    }
}


fn size_q(px: f32, scale: f32) -> u32 {
    (px * scale * SS as f32 * 2.0).round().max(1.0) as u32
}


fn dir_q(d: crate::core::bidi::Dir) -> u32 {
    match d {
        crate::core::bidi::Dir::Ltr => 0,
        crate::core::bidi::Dir::Rtl => 1,
        crate::core::bidi::Dir::Auto => 2,
    }
}



impl TextEngine {
    
    
    pub fn line_height(&self, px: f32) -> f32 {
        let f = self.face(0);
        let upm = f.font.units_per_em() as f32;
        (f.font.ascender() - f.font.descender() + f.font.line_gap()) as f32 * px / upm
    }

    
    pub fn ascent(&self, px: f32) -> f32 {
        let f = self.face(0);
        f.font.ascender() as f32 * px / f.font.units_per_em() as f32
    }

    
    
    pub fn measure(&mut self, text: &str, dir: crate::core::bidi::Dir, px: f32, scale: f32) -> (f32, f32) {
        let run = self.shape_run(text, dir, px, scale);
        (run.advance, self.line_height(px))
    }

    
    
    pub fn shape_run(&mut self, text: &str, dir: crate::core::bidi::Dir, px: f32, scale: f32) -> Rc<ShapedRun> {
        let t0 = std::time::Instant::now();
        let out = self.shape_run_inner(text, dir, px, scale);
        self.stats.shape_ms += t0.elapsed().as_secs_f32() * 1000.0;
        out
    }

    
    
    pub fn take_frame_timings(&mut self) -> (f32, f32) {
        let t = (self.stats.shape_ms, self.stats.raster_ms);
        self.stats.shape_ms = 0.0;
        self.stats.raster_ms = 0.0;
        t
    }

    fn shape_run_inner(&mut self, text: &str, dir: crate::core::bidi::Dir, px: f32, scale: f32) -> Rc<ShapedRun> {
        let key = RunKey(
            text.to_string(),
            dir_q(dir),
            (px * 4.0).round() as u32,
            (scale * 64.0).round() as u32,
        );
        if let Some(hit) = self.runs.get(&key) {
            return hit.clone();
        }
        self.stats.shape_misses += 1;
        let run = Rc::new(self.shape_uncached(text, dir, px, scale));
        self.runs.insert(key, run.clone());
        run
    }

    fn shape_uncached(&self, text: &str, dir: crate::core::bidi::Dir, px: f32, scale: f32) -> ShapedRun {
        
        
        
        
        let size_dev = px * scale;
        let faces = [
            (&self.fonts.latin.font, &self.fonts.latin.layout),
            (&self.fonts.arabic.font, &self.fonts.arabic.layout),
        ];
        let mut glyphs: Vec<ShapedGlyph> = Vec::new();
        let mut pen = 0.0f32;
        for (_rtl, run) in crate::text_tex::shaped_runs(text, size_dev, dir, &faces) {
            for g in run {
                glyphs.push(ShapedGlyph {
                    font: ENGINE_FACE_OF_SHAPER[g.font],
                    gid: g.gid,
                    x: pen + g.offset,
                    y: -g.y_off,
                });
                pen += g.advance;
            }
        }
        ShapedRun {
            glyphs,
            advance: pen / scale,
        }
    }
}



impl TextEngine {
    
    pub fn glyph_raster(&mut self, font: u8, gid: u16, px: f32, scale: f32) -> Rc<GlyphRaster> {
        let t0 = std::time::Instant::now();
        let r = self.glyph_raster_inner(font, gid, px, scale);
        self.stats.raster_ms += t0.elapsed().as_secs_f32() * 1000.0;
        r
    }

    fn glyph_raster_inner(&mut self, font: u8, gid: u16, px: f32, scale: f32) -> Rc<GlyphRaster> {
        let key = GlyphKey(font, gid, size_q(px, scale));
        if let Some(hit) = self.rasters.get(&key) {
            return hit.clone();
        }
        self.stats.raster_misses += 1;
        let r = Rc::new(self.raster_uncached(font, gid, px, scale));
        self.rasters.insert(key, r.clone());
        r
    }

    fn raster_uncached(&mut self, font: u8, gid: u16, px: f32, scale: f32) -> GlyphRaster {
        let face = self.face(font);
        let size_dev = px * scale;
        let d = size_dev / face.font.units_per_em() as f32;

        let Some(bb) = face.ink_box(gid) else {
            return GlyphRaster {
                w: 0,
                h: 0,
                cov: Vec::new(),
                x_off: 0.0,
                y_off: 0.0,
            };
        };
        
        let min_x = (bb.x_min as f32 * d).floor() - 1.0;
        let max_x = (bb.x_max as f32 * d).ceil() + 1.0;
        let min_y = (-bb.y_max as f32 * d).floor() - 1.0;
        let max_y = (-bb.y_min as f32 * d).ceil() + 1.0;
        let w_img = (max_x - min_x).max(0.0) as u32;
        let h_img = (max_y - min_y).max(0.0) as u32;
        if w_img == 0 || h_img == 0 {
            return GlyphRaster {
                w: 0,
                h: 0,
                cov: Vec::new(),
                x_off: 0.0,
                y_off: 0.0,
            };
        }

        let edges = self.glyph_edges(font, gid, px, scale);
        
        let dx = -min_x * SS as f32;
        let dy = -min_y * SS as f32;
        let cov = super::raster::fill_edges(&edges, w_img, h_img, dx, dy);

        GlyphRaster {
            w: w_img,
            h: h_img,
            cov,
            x_off: min_x,
            y_off: min_y,
        }
    }

    
    
    
    fn glyph_edges(&mut self, font: u8, gid: u16, px: f32, scale: f32) -> Rc<Vec<Edge>> {
        let key = GlyphKey(font, gid, size_q(px, scale));
        if let Some(hit) = self.edges.get(&key) {
            return hit.clone();
        }
        self.stats.edge_misses += 1;
        let f = self.face(font);
        let size_ss = key.2 as f32 / 2.0;
        let s = size_ss / f.font.units_per_em() as f32;
        let mut b = Flatten {
            s,
            edges: Vec::new(),
            cur: (0.0, 0.0),
            start: (0.0, 0.0),
        };
        f.font.outline(gid, &mut b);
        let out = Rc::new(b.edges);
        self.edges.insert(key, out.clone());
        out
    }
}





struct Flatten {
    s: f32,
    edges: Vec<Edge>,
    cur: (f32, f32),
    start: (f32, f32),
}

impl Flatten {
    fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.s, -y * self.s)
    }

    fn seg(&mut self, to: (f32, f32)) {
        self.edges.push(Edge {
            x0: self.cur.0,
            y0: self.cur.1,
            x1: to.0,
            y1: to.1,
        });
        self.cur = to;
    }

    fn quad(&mut self, c: (f32, f32), to: (f32, f32), depth: u32) {
        let (x0, y0) = self.cur;
        let chord = ((to.0 - x0).powi(2) + (to.1 - y0).powi(2)).sqrt();
        let ctrl = ((c.0 - x0).powi(2) + (c.1 - y0).powi(2)).sqrt()
            + ((to.0 - c.0).powi(2) + (to.1 - c.1).powi(2)).sqrt();
        if depth >= 12 || ctrl - chord < 0.5 {
            self.seg(to);
            return;
        }
        let m01 = ((x0 + c.0) / 2.0, (y0 + c.1) / 2.0);
        let m12 = ((c.0 + to.0) / 2.0, (c.1 + to.1) / 2.0);
        let mid = ((m01.0 + m12.0) / 2.0, (m01.1 + m12.1) / 2.0);
        self.quad(m01, mid, depth + 1);
        self.quad(m12, to, depth + 1);
    }

    fn cubic(&mut self, c1: (f32, f32), c2: (f32, f32), to: (f32, f32), depth: u32) {
        let (x0, y0) = self.cur;
        let chord = ((to.0 - x0).powi(2) + (to.1 - y0).powi(2)).sqrt();
        let ctrl = ((c1.0 - x0).powi(2) + (c1.1 - y0).powi(2)).sqrt()
            + ((c2.0 - c1.0).powi(2) + (c2.1 - c1.1).powi(2)).sqrt()
            + ((to.0 - c2.0).powi(2) + (to.1 - c2.1).powi(2)).sqrt();
        if depth >= 12 || ctrl - chord < 0.5 {
            self.seg(to);
            return;
        }
        let a = ((x0 + c1.0) / 2.0, (y0 + c1.1) / 2.0);
        let b = ((c1.0 + c2.0) / 2.0, (c1.1 + c2.1) / 2.0);
        let c = ((c2.0 + to.0) / 2.0, (c2.1 + to.1) / 2.0);
        let ab = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let bc = ((b.0 + c.0) / 2.0, (b.1 + c.1) / 2.0);
        let mid = ((ab.0 + bc.0) / 2.0, (ab.1 + bc.1) / 2.0);
        self.cubic(a, ab, mid, depth + 1);
        self.cubic(bc, c, to, depth + 1);
    }
}

impl crate::core::font::OutlineSink for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.cur = p;
        self.start = p;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.seg(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let c = self.pt(x1, y1);
        let p = self.pt(x, y);
        self.quad(c, p, 0);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let c1 = self.pt(x1, y1);
        let c2 = self.pt(x2, y2);
        let p = self.pt(x, y);
        self.cubic(c1, c2, p, 0);
    }
    fn close(&mut self) {
        self.seg(self.start);
    }
}

