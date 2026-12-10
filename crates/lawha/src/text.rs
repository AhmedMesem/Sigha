use std::collections::HashMap;
use std::rc::Rc;

use fileconv::util::Res;

const SS: u32 = fileconv::base::raster::SS;

/// The device size below which a glyph's coverage is lifted, because below it a
/// stem is narrower than a pixel and cannot cover one.
pub const SMALL_TEXT_DEV: f32 = 14.0;

/// Lift a coverage value at small sizes. Empty and full stay where they are;
/// what moves is the middle, where a stem's coverage lands when the stem is
/// narrower than the pixel it sits on. The exponent is 0.75: a stem at half
/// coverage reads at 0.6, which is a dark core, and a stem already at 0.9 is
/// barely touched.
pub fn small_text_coverage(c: u8) -> u8 {
    let f = c as f32 / 255.0;
    (f.powf(0.75) * 255.0).round().clamp(0.0, 255.0) as u8
}

pub struct Font {
    font: fileconv::font_parse::Font,
    layout: fileconv::font_layout::FontLayout,
}

impl Font {
    
    pub fn from_bytes(data: Vec<u8>) -> Res<Font> {
        let font = fileconv::font_parse::Font::parse_owned(std::sync::Arc::from(data))
            .map_err(|e| format!("font parse: {e}"))?;
        let layout = fileconv::font_layout::FontLayout::parse(&font)
            .map_err(|e| format!("font layout: {e}"))?;
        Ok(Font { font, layout })
    }

    pub fn has_glyph(&self, c: char) -> bool {
        self.font.glyph_index(c as u32).is_some()
    }

    fn ink_box(&self, gid: u16) -> Option<InkBox> {
        struct Null;
        impl fileconv::base::font::OutlineSink for Null {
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
    let read = |slot| fileconv::font_source::face(slot).map(|f| Font::from_bytes(f.bytes));
    let latin = read(fileconv::font_source::Slot::Latin);
    let arabic = read(fileconv::font_source::Slot::Arabic);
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
    /// The fixed-advance face the terminal grid draws with. `None` when this
    /// machine has no face that can hold a grid, which the terminal says out
    /// loud instead of drawing a broken one.
    pub mono: Option<Font>,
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

    /// The runs the glyphs came from, in the order they are drawn: which way
    /// each one runs, where it starts on the line, and which glyphs are its own.
    pub runs: Vec<RunSpan>,
}

/// One run of one direction inside a shaped line.
pub struct RunSpan {
    pub rtl: bool,
    /// Index of the run's first glyph in `ShapedRun::glyphs`.
    pub first: usize,
    pub count: usize,
    /// Where the run starts, measured from the start of the line.
    pub start: f32,
    /// How far the run advances the pen.
    pub advance: f32,
}

pub struct GlyphRaster {
    
    pub w: u32,
    pub h: u32,
    pub cov: Vec<u8>,
    
    pub x_off: f32,
    pub y_off: f32,
}

use fileconv::base::raster::Edge;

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
    /// The scripts a line asked for that no face could draw, so the window can
    /// say which one instead of showing a gap in silence.
    lost: std::cell::RefCell<std::collections::BTreeSet<String>>,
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
            lost: std::cell::RefCell::new(std::collections::BTreeSet::new()),
            runs: HashMap::new(),
            edges: HashMap::new(),
            rasters: HashMap::new(),
            stats: EngineStats::default(),
        }
    }

    fn face(&self, which: u8) -> &Font {
        match which {
            0 => &self.fonts.arabic,
            2 => self.fonts.mono.as_ref().unwrap_or(&self.fonts.latin),
            _ => &self.fonts.latin,
        }
    }

    /// The cell of a grid at this size: one character's advance and one line's
    /// height, both from the mono face. `None` when the face cannot hold a grid,
    /// which is the terminal's reason to refuse rather than draw one badly.
    pub fn mono_cell(&self, px: f32) -> Option<(f32, f32)> {
        let mono = self.fonts.mono.as_ref()?;
        let mut want: Option<u16> = None;
        for c in "iMl1W0m".chars() {
            let g = mono.font.glyph_index(c as u32)?;
            let a = mono.font.glyph_hor_advance(g)?;
            match want {
                None => want = Some(a),
                Some(w) if w == a => {}
                _ => return None,
            }
        }
        let upm = mono.font.units_per_em() as f32;
        let adv = want? as f32 * px / upm;
        let line = (mono.font.ascender() - mono.font.descender() + mono.font.line_gap()) as f32
            * px
            / upm;
        if adv <= 0.0 || line <= 0.0 {
            return None;
        }
        Some((adv, line))
    }

    /// How far above the baseline the top of a line sits, for the mono face.
    pub fn mono_ascent(&self, px: f32) -> Option<f32> {
        let mono = self.fonts.mono.as_ref()?;
        let upm = mono.font.units_per_em() as f32;
        let a = mono.font.ascender() as f32 * px / upm;
        if a > 0.0 { Some(a) } else { None }
    }

    /// The glyph for a character in the mono face.
    pub fn mono_gid(&self, c: char) -> Option<u16> {
        self.fonts.mono.as_ref()?.font.glyph_index(c as u32)
    }

    /// Whether the mono face can draw this character at all.
    pub fn mono_has(&self, c: char) -> bool {
        self.fonts.mono.as_ref().map(|f| f.has_glyph(c)).unwrap_or(false)
    }

    pub fn glyph_key(font: u8, gid: u16, px: f32, scale: f32) -> u64 {
        (font as u64) << 48 | (gid as u64) << 32 | size_q(px, scale) as u64
    }
}

fn size_q(px: f32, scale: f32) -> u32 {
    (px * scale * SS as f32 * 2.0).round().max(1.0) as u32
}

fn dir_q(d: fileconv::base::bidi::Dir) -> u32 {
    match d {
        fileconv::base::bidi::Dir::Ltr => 0,
        fileconv::base::bidi::Dir::Rtl => 1,
        fileconv::base::bidi::Dir::Auto => 2,
    }
}

impl TextEngine {
    
    /// Whether a piece of text is drawn with the Arabic face at all. Arabic
    /// script is drawn with it, and everything else, including the digits and
    /// the Latin words inside an Arabic paragraph, with the Latin face.
    pub fn uses_arabic(text: &str) -> bool {
        text.chars().any(fileconv::script::is_rtl)
    }

    /// The box one line of a face occupies at this size: its ascender, its
    /// descender and its line gap.
    fn face_box(&self, which: u8, px: f32) -> f32 {
        let f = self.face(which);
        let upm = f.font.units_per_em() as f32;
        (f.font.ascender() - f.font.descender() + f.font.line_gap()) as f32 * px / upm
    }

    fn face_ascent(&self, which: u8, px: f32) -> f32 {
        let f = self.face(which);
        f.font.ascender() as f32 * px / f.font.units_per_em() as f32
    }

    /// The box one line of this text occupies: the tallest of the faces the
    /// text is drawn with. The text is the paragraph and not the line, because
    /// the lines of a paragraph share one pitch: a height taken from each line
    /// on its own makes a paragraph that mixes the two faces ragged.
    pub fn line_height(&self, text: &str, px: f32) -> f32 {
        self.line_box(Self::uses_arabic(text), px)
    }

    /// The box one line occupies when the Arabic face is one of the faces it is
    /// drawn with. A caller that knows the answer from elsewhere, such as a
    /// scene holding the two factors rather than the text, asks this.
    pub fn line_box(&self, arabic: bool, px: f32) -> f32 {
        let latin = self.face_box(1, px);
        if arabic {
            self.face_box(0, px).max(latin)
        } else {
            latin
        }
    }

    /// The baseline the same faces stand on.
    pub fn ascent(&self, text: &str, px: f32) -> f32 {
        let latin = self.face_ascent(1, px);
        if Self::uses_arabic(text) {
            self.face_ascent(0, px).max(latin)
        } else {
            latin
        }
    }

    pub fn measure(&mut self, text: &str, dir: fileconv::base::bidi::Dir, px: f32, scale: f32) -> (f32, f32) {
        let run = self.shape_run(text, dir, px, scale);
        (run.advance, self.line_height(text, px))
    }

    pub fn shape_run(&mut self, text: &str, dir: fileconv::base::bidi::Dir, px: f32, scale: f32) -> Rc<ShapedRun> {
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

    fn shape_run_inner(&mut self, text: &str, dir: fileconv::base::bidi::Dir, px: f32, scale: f32) -> Rc<ShapedRun> {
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

    /// What the last frame could not draw, named by script, and forget it: the
    /// window asks once a frame and says it in the status line.
    pub fn take_lost(&self) -> Vec<String> {
        let mut lost = self.lost.borrow_mut();
        let out: Vec<String> = lost.iter().cloned().collect();
        lost.clear();
        out
    }

    fn shape_uncached(&self, text: &str, dir: fileconv::base::bidi::Dir, px: f32, scale: f32) -> ShapedRun {
        
        let size_dev = px * scale;
        let faces = [
            (&self.fonts.latin.font, &self.fonts.latin.layout),
            (&self.fonts.arabic.font, &self.fonts.arabic.layout),
        ];
        let mut glyphs: Vec<ShapedGlyph> = Vec::new();
        let mut runs: Vec<RunSpan> = Vec::new();
        let mut pen = 0.0f32;
        let shaped = fileconv::text_tex::shaped_runs(text, size_dev, dir, &faces);
        if !shaped.lost.is_empty() {
            // The script's name, not the shaper's whole sentence: the status bar
            // has room for a name and a person can act on a name.
            let name = fileconv::shaper::unsupported_script(text)
                .map(str::to_string)
                .unwrap_or_else(|| shaped.lost[0].clone());
            self.lost.borrow_mut().insert(name);
        }
        for (rtl, run) in shaped.runs {
            let first = glyphs.len();
            let start = pen;
            for g in run {
                glyphs.push(ShapedGlyph {
                    font: ENGINE_FACE_OF_SHAPER[g.font],
                    gid: g.gid,
                    x: pen + g.offset,
                    y: -g.y_off,
                });
                pen += g.advance;
            }
            runs.push(RunSpan {
                rtl,
                first,
                count: glyphs.len() - first,
                start: start / scale,
                advance: (pen - start) / scale,
            });
        }
        ShapedRun {
            glyphs,
            advance: pen / scale,
            runs,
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
        let mut cov = fileconv::base::raster::fill_edges(&edges, w_img, h_img, dx, dy);
        if size_dev < SMALL_TEXT_DEV {
            for c in cov.iter_mut() {
                *c = small_text_coverage(*c);
            }
        }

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

impl fileconv::base::font::OutlineSink for Flatten {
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

#[cfg(test)]
mod run_tests {
    use super::*;
    use fileconv::base::bidi::Dir;
    use crate::text::{Font, Fonts, TextEngine};

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts {
            mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    const MIXED: &str = "PDF 2026 — البند المختلط";

    // A line the window cannot draw is named, so the status bar can say which
    // script was not drawn. Twice in a frame is still one name, and taking it
    // empties it: the sentence belongs to the frame, not to the session.
    #[test]
    fn a_line_missing_its_script_is_named_once_for_the_window() {
        let mut e = engine();
        assert!(e.take_lost().is_empty(), "nothing lost before anything is shaped");
        e.shape_run("\u{0E81}\u{0E82}", Dir::Ltr, 14.0, 1.0);
        e.shape_run("\u{0E81}\u{0E82}", Dir::Ltr, 14.0, 1.0);
        assert_eq!(e.take_lost(), vec!["Lao".to_string()]);
        assert!(e.take_lost().is_empty(), "the name was taken, not just read");
    }

    // A run whose glyphs need two faces stays one run. The face split happens
    // inside a run, at face_segments, and the run list is the bidi pass's alone.
    #[test]
    fn a_run_that_needs_two_faces_is_still_one_run() {
        let mut e = engine();
        let s = "بند ← 2026";
        let r = e.shape_run(s, Dir::Ltr, 14.0, 1.0);

        assert_eq!(r.runs.len(), 2, "runs: {:?}", r.runs.iter().map(|x| (x.first, x.count)).collect::<Vec<_>>());

        // the second run is drawn with both faces, and the faces alternate inside it
        let second = &r.runs[1];
        let faces: Vec<u8> = r.glyphs[second.first..second.first + second.count]
            .iter()
            .map(|g| g.font)
            .collect();
        let mut distinct = faces.clone();
        distinct.dedup();
        assert!(
            distinct.len() > 1,
            "the run was expected to need two faces, drew {:?}",
            faces
        );

        // and the glyphs stay in the order the shaper put them: nothing is
        // reordered by the face split, which is what makes the two compatible
        let mut seen = Vec::new();
        for x in &r.runs {
            seen.extend(x.first..x.first + x.count);
        }
        let want: Vec<usize> = (0..r.glyphs.len()).collect();
        assert_eq!(seen, want, "the runs no longer cover the glyphs in order");
    }

    #[test]
    fn a_mixed_line_keeps_its_runs_in_the_order_they_are_drawn() {
        let mut e = engine();
        let r = e.shape_run(MIXED, Dir::Ltr, 14.0, 1.0);

        let list: Vec<(bool, usize, usize, f32)> =
            r.runs.iter().map(|x| (x.rtl, x.first, x.count, x.start)).collect();
        for x in &r.runs {
            println!("R rtl={} first={} count={} start={:.2} advance={:.2}", x.rtl, x.first, x.count, x.start, x.advance);
        }
        // The ordered list, as drawn: three Latin runs and then the Arabic one,
        // each with the glyphs it owns and where it starts on the line. A change
        // that swaps two runs, or moves a boundary, fails here rather than on a
        // picture nobody looks at twice.
        //
        // Three Latin runs and not one is the part worth knowing: the runs come
        // from the bidi pass (visual_runs_dir), which splits on level boundaries
        // rather than on script, so "PDF", "2026" and the dash around them arrive
        // as three runs that all run left to right. Splitting them again by face
        // happens inside a run, at face_segments, and does not make a new run.
        // Do not "simplify" this list by merging the three: the pen positions in
        // the assertion are the pen positions the shaper produced.
        // The first three runs are Latin, and their counts are their characters:
        // one glyph per character and no substitutions. The fourth is the Arabic
        // one, and its count is the face's business, not this test's: ccmp splits
        // a letter into a base and its marks, so the run carries more glyphs than
        // it has characters. What has to hold is that nothing is dropped, which
        // the coverage check below asserts.
        let want: Vec<(bool, usize, Option<usize>, f32)> = vec![
            (false, 0, Some(4), 0.00),
            (false, 4, Some(4), 31.89),
            (false, 8, Some(3), 63.03),
            (true, 11, None, 84.81),
        ];
        assert_eq!(list.len(), want.len(), "runs drawn: {:?}", list);
        for (i, (got, w)) in list.iter().zip(want.iter()).enumerate() {
            assert_eq!(got.0, w.0, "run {i} direction: {:?}", list);
            assert_eq!(got.1, w.1, "run {i} first glyph: {:?}", list);
            match w.2 {
                Some(count) => assert_eq!(got.2, count, "run {i} glyphs: {:?}", list),
                None => assert!(
                    got.2 >= 13,
                    "run {i} has {} glyphs for 13 characters: {:?}",
                    got.2,
                    list
                ),
            }
            assert!(
                (got.3 - w.3).abs() < 0.05,
                "run {i} starts at {:.2}, not {:.2}: {:?}",
                got.3,
                w.3,
                list
            );
        }

        // the runs cover the glyphs, in order, with nothing dropped and nothing counted twice
        let mut at = 0;
        for x in &r.runs {
            assert_eq!(x.first, at, "a run does not start where the last one ended");
            at += x.count;
        }
        assert_eq!(at, r.glyphs.len(), "the runs do not cover every glyph");

        // the two representations agree: each run's advance is the sum of its
        // glyphs, and the next run starts where the last one left the pen
        let mut pen = 0.0f32;
        for x in &r.runs {
            assert!((x.start - pen).abs() < 0.01, "run start {:.2} is not where the pen was {:.2}", x.start, pen);
            // every glyph of the run is drawn inside the run: a glyph that
            // sits outside its own run is a run list that disagrees with the line
            for g in &r.glyphs[x.first..x.first + x.count] {
                assert!(
                    g.x >= x.start - 0.01 && g.x <= x.start + x.advance + 0.01,
                    "a glyph at {:.2} is outside its run {:.2}..{:.2}",
                    g.x,
                    x.start,
                    x.start + x.advance
                );
            }
            pen += x.advance;
        }
        assert!((r.advance - pen).abs() < 0.05, "line advance {:.2} is not the runs {:.2}", r.advance, pen);
    }

    /// The curve is applied by device size, and this is the check that fails if
    /// it is removed: at 12 px the raster carries more coverage than a plain
    /// fill of the same edges, and at 16 px it carries exactly the plain fill.
    #[test]
    fn a_glyph_below_the_threshold_is_lifted_and_one_above_it_is_not() {
        let mut e = engine();
        let r = e.shape_run("l", Dir::Ltr, 12.0, 1.0);
        let g = r.glyphs[0];
        let sum = |v: &[u8]| v.iter().map(|c| *c as u32).sum::<u32>();

        let small = e.raster_uncached(g.font, g.gid, 12.0, 1.0);
        let edges = e.glyph_edges(g.font, g.gid, 12.0, 1.0);
        let raw = fileconv::base::raster::fill_edges(
            &edges,
            small.w,
            small.h,
            -small.x_off * SS as f32,
            -small.y_off * SS as f32,
        );
        assert!(
            sum(&small.cov) > sum(&raw),
            "at 12 px the raster must carry more coverage than the plain fill: {} against {}",
            sum(&small.cov),
            sum(&raw)
        );

        let big = e.raster_uncached(g.font, g.gid, 16.0, 1.0);
        let edges16 = e.glyph_edges(g.font, g.gid, 16.0, 1.0);
        let raw16 = fileconv::base::raster::fill_edges(
            &edges16,
            big.w,
            big.h,
            -big.x_off * SS as f32,
            -big.y_off * SS as f32,
        );
        assert_eq!(big.cov, raw16, "at 16 px the raster must be the plain fill");

        // empty and full stay where they are, and the middle moves up
        assert_eq!(small_text_coverage(0), 0);
        assert_eq!(small_text_coverage(255), 255);
        assert!(small_text_coverage(128) > 128);
        assert_eq!(SMALL_TEXT_DEV, 14.0);
    }
}
