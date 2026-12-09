use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

const SUPER: f32 = 2.0;

const SS: u32 = 4;

pub fn visual(s: &str) -> String {
    visual_dir(s, crate::base::bidi::Dir::Auto)
}

pub fn visual_ltr(s: &str) -> String {
    visual_dir(s, crate::base::bidi::Dir::Ltr)
}

pub fn visual_dir(s: &str, dir: crate::base::bidi::Dir) -> String {
    let mut out = String::new();
    for (rtl, run) in crate::base::bidi::visual_runs_dir(s, dir) {
        if rtl {
            let mirrored: String = run
                .chars()
                .map(|c| crate::base::bidi::mirror(c).unwrap_or(c))
                .collect();
            let shaped = crate::shape::shape_run(&mirrored);
            out.push_str(&crate::shape::rev_clusters(&shaped));
        } else {
            out.push_str(&run);
        }
    }
    
    out.retain(|c| !is_bidi_control(c));
    out
}

fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{200E}' | '\u{200F}' | '\u{061C}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

#[derive(Default)]
struct Polygons {
    done: Vec<Vec<(f32, f32)>>,
    cur: Vec<(f32, f32)>,
}

impl Polygons {
    fn flush(&mut self) {
        if self.cur.len() >= 3 {
            self.done.push(std::mem::take(&mut self.cur));
        } else {
            self.cur.clear();
        }
    }
}

impl crate::base::font::OutlineSink for Polygons {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        self.cur.push((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.cur.push((x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let Some(&(x0, y0)) = self.cur.last() else { return };
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            self.cur.push((
                u * u * x0 + 2.0 * u * t * x1 + t * t * x,
                u * u * y0 + 2.0 * u * t * y1 + t * t * y,
            ));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let Some(&(x0, y0)) = self.cur.last() else { return };
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            self.cur.push((
                u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x,
                u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y,
            ));
        }
    }
    fn close(&mut self) {
        self.flush();
    }
}

pub const FONT_CFF_UNSUPPORTED: &str = "font_cff_unsupported";
pub const FONT_COLLECTION_UNSUPPORTED: &str = "font_collection_unsupported";
pub const FONT_UNREADABLE: &str = "font_unreadable";

fn refusal_key(r: crate::base::font::FontRefusal) -> &'static str {
    use crate::base::font::FontRefusal as R;
    match r {
        R::Cff => FONT_CFF_UNSUPPORTED,
        R::Collection => FONT_COLLECTION_UNSUPPORTED,
        R::Unreadable => FONT_UNREADABLE,
    }
}

/// The faces this process refused, in the order they were met. The record lives
/// beside the parse cache because a refusal is a fact about the face: the parse
/// can happen on a raster worker thread while the sentence is written by whoever
/// asked for the page, on another thread. A face that loads later clears its
/// entry, so the record cannot go on saying a script cannot be drawn after the
/// font was installed.
pub fn refused_fonts() -> Vec<(&'static str, &'static str)> {
    crate::base::font_cache::refused_faces()
}

pub(crate) struct Face {
    font: crate::font_parse::Font,
    
    layout: crate::font_layout::FontLayout,
}

impl Face {
    
    pub(crate) fn load(rel: &'static str, bytes: &'static [u8]) -> Option<Face> {
        let face = Face::parse(bytes);
        match face.is_some() {
            true => crate::base::font_cache::note_loaded(rel),
            false => crate::base::font_cache::note_refusal(
                rel,
                refusal_key(crate::base::font::refusal_of(bytes)),
            ),
        }
        face
    }

    pub(crate) fn parse(bytes: &'static [u8]) -> Option<Face> {
        let font = crate::font_parse::Font::parse(bytes).ok()?;
        let layout = crate::font_layout::FontLayout::parse(&font).ok()?;
        Some(Face { font, layout })
    }
    pub(crate) fn glyph_index(&self, c: char) -> Option<u16> {
        self.font.glyph_index(c as u32)
    }
    pub(crate) fn units_per_em(&self) -> u16 {
        self.font.units_per_em()
    }
    pub(crate) fn ascender(&self) -> i16 {
        self.font.ascender()
    }
    pub(crate) fn descender(&self) -> i16 {
        self.font.descender()
    }
    pub(crate) fn outline_glyph(
        &self,
        gid: u16,
        sink: &mut dyn crate::base::font::OutlineSink,
    ) -> Option<crate::base::font::Bbox> {
        self.font.outline(gid, sink)
    }
}

fn always_faces() -> Result<Vec<(&'static str, &'static [u8])>, String> {
    static FACES: OnceLock<Result<Vec<(&'static str, &'static [u8])>, String>> = OnceLock::new();
    FACES
        .get_or_init(|| {
            let mut out = Vec::new();
            for slot in [crate::font_source::Slot::Latin, crate::font_source::Slot::Arabic] {
                let f = crate::font_source::face(slot)?;
                let name: &'static str = String::leak(f.origin);
                let bytes: &'static [u8] = Vec::leak(f.bytes);
                out.push((name, bytes));
            }
            Ok(out)
        })
        .clone()
}

const FONTS_OPTIONAL: &[&str] = &["fonts/NotoSansCJK-Regular.otf"];

thread_local! {
    
    static FONT_DATA: RefCell<HashMap<&'static str, Option<&'static [u8]>>> = RefCell::new(HashMap::new());
}

pub fn can_draw(s: &str) -> bool {
    let Some(faces) = faces_for(s) else { return false };
    s.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| faces.iter().any(|f| f.glyph_index(c).is_some()))
}

pub(crate) fn font_bytes(rel: &'static str) -> Option<&'static [u8]> {
    FONT_DATA.with(|d| {
        d.borrow_mut()
            .entry(rel)
            .or_insert_with(|| {
                crate::util::asset(rel)
                    .and_then(|p| std::fs::read(p).ok())
                    .map(|v| &*Vec::leak(v))
            })
            .to_owned()
    })
}

fn faces_for(shown: &str) -> Option<Vec<Face>> {
    // Through `load`, not `parse`: a fallback face that fails has a name, and a
    // failure with no name is a failure nobody can report.
    let mut faces: Vec<Face> = always_faces()
        .ok()?
        .into_iter()
        .map(|(name, b)| Face::load(name, b))
        .collect::<Option<_>>()?;
    let uncovered = |faces: &[Face]| {
        shown
            .chars()
            .any(|c| !c.is_whitespace() && faces.iter().all(|f| f.glyph_index(c).is_none()))
    };
    for &rel in FONTS_OPTIONAL {
        if !uncovered(&faces) {
            break;
        }
        if let Some(f) = font_bytes(rel).and_then(|b| Face::load(rel, b)) {
            faces.push(f);
        }
    }
    Some(faces)
}

fn faces_and_bytes(
    shown: &str,
) -> Option<(Vec<&'static [u8]>, Vec<Face>)> {
    let mut blobs: Vec<&'static [u8]> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    for (name, b) in always_faces().ok()? {
        faces.push(Face::load(name, b)?);
        blobs.push(b);
    }
    let uncovered = |faces: &[Face]| {
        shown
            .chars()
            .any(|c| !c.is_whitespace() && faces.iter().all(|f| f.glyph_index(c).is_none()))
    };
    for &rel in FONTS_OPTIONAL {
        if !uncovered(&faces) {
            break;
        }
        if let Some(b) = font_bytes(rel) {
            if let Some(f) = Face::load(rel, b) {
                faces.push(f);
                blobs.push(b);
            }
        }
    }
    Some((blobs, faces))
}

pub struct Glyph {
    pub font: usize,
    pub gid: u16,
    
    pub advance: f32,
    
    pub offset: f32,
    
    pub y_off: f32,
}

pub struct GlyphRun {
    pub rtl: bool,
    pub glyphs: Vec<Glyph>,
}

/// What a shaped string came to: the runs, and every segment of it that could
/// not be drawn, with the reason.
pub struct Shaped {
    pub runs: Vec<(bool, Vec<Glyph>)>,

    /// One entry per segment that could not be drawn: the shaper's own sentence
    /// when it refused the script, or the character no face covers. Carried out
    /// rather than dropped, because a line that is missing its text is a loss
    /// the person converting the document is owed, not a detail of the layout.
    pub lost: Vec<String>,
}

pub fn shaped_runs(
    text: &str,
    size_dev: f32,
    dir: crate::base::bidi::Dir,
    faces: &[(&crate::font_parse::Font, &crate::font_layout::FontLayout)],
) -> Shaped {
    let mut runs: Vec<(bool, Vec<Glyph>)> = Vec::new();
    let mut lost: Vec<String> = Vec::new();
    for (rtl, shown) in shown_runs(text, dir) {
        let mut glyphs: Vec<Glyph> = Vec::new();
        let segments = face_segments(&shown, faces);
        
        let order: Vec<usize> = if rtl {
            (0..segments.len()).rev().collect()
        } else {
            (0..segments.len()).collect()
        };
        for si in order {
            let (face, seg) = &segments[si];
            let drawn: Vec<Glyph> = match *face {
                Some(fi) => {
                    let (f, layout) = faces[fi];
                    let scale = size_dev / f.units_per_em() as f32;
                    match shape_segment(f, Some(layout), seg, rtl) {
                        Ok(shaped) => shaped
                            .into_iter()
                            .map(|(gid, adv, xo, yo)| Glyph {
                                font: fi,
                                gid,
                                advance: adv as f32 * scale,
                                offset: xo as f32 * scale,
                                y_off: yo as f32 * scale,
                            })
                            .collect(),
                        Err(why) => {
                            // A segment the shaper refuses keeps its width as
                            // blank space, the same as a segment no face covers.
                            // Dropping it closed up the line around it, which
                            // moves everything beside it: a gap is the smaller
                            // wrong, and the reason travels with the run.
                            lost.push(why);
                            blank_glyphs(faces, fi, seg, size_dev)
                        }
                    }
                }
                None => {
                    lost.push(uncovered(seg));
                    blank_glyphs(faces, 0, seg, size_dev)
                }
            };
            glyphs.extend(drawn);
        }
        runs.push((rtl, glyphs));
    }
    Shaped { runs, lost }
}

/// Blank space with the width of a segment: one space glyph per character, from
/// the face that was assigned to the segment when there is one.
fn blank_glyphs(
    faces: &[(&crate::font_parse::Font, &crate::font_layout::FontLayout)],
    fi: usize,
    seg: &str,
    size_dev: f32,
) -> Vec<Glyph> {
    let Some(first) = faces.first() else { return Vec::new() };
    let face = faces.get(fi).unwrap_or(first);
    let Some(gid) = face.0.glyph_index(' ' as u32).or_else(|| first.0.glyph_index(' ' as u32)) else {
        return Vec::new();
    };
    seg.chars()
        .map(|_| Glyph { font: fi, gid, advance: size_dev * 0.25, offset: 0.0, y_off: 0.0 })
        .collect()
}

/// Why a segment was not drawn when no face covers it: the first character it
/// holds that no face has a glyph for, named by its code point, because that is
/// the one fact a person can act on.
fn uncovered(seg: &str) -> String {
    match seg.chars().next() {
        Some(c) => format!("no font covers the text (first character U+{:04X})", c as u32),
        None => "no font covers the text".to_string(),
    }
}

pub fn glyph_runs(
    text: &str,
    px: f32,
    dir: crate::base::bidi::Dir,
) -> Option<(Vec<GlyphRun>, Vec<&'static [u8]>, Vec<String>)> {
    let shown_runs = shown_runs(text, dir);
    if shown_runs.is_empty() {
        return None;
    }
    let all: String = shown_runs.iter().map(|(_, s)| s.as_str()).collect();
    let (blobs, faces) = faces_and_bytes(&all)?;
    let parsed: Vec<(&crate::font_parse::Font, &crate::font_layout::FontLayout)> =
        faces.iter().map(|f| (&f.font, &f.layout)).collect();
    let shaped = shaped_runs(text, px * SUPER, dir, &parsed);
    let runs: Vec<GlyphRun> = shaped
        .runs
        .into_iter()
        .map(|(rtl, glyphs)| GlyphRun { rtl, glyphs })
        .collect();
    Some((runs, blobs, shaped.lost))
}

pub fn shown_runs(text: &str, dir: crate::base::bidi::Dir) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for (rtl, run) in crate::base::bidi::visual_runs_dir(text, dir) {
        if run.is_empty() {
            continue;
        }
        // L4 belongs to the shaper: it mirrors a run as it lays it out, which
        // is the visual order the rule asks for. Mirroring the run here as
        // well mirrors it twice, so a bracket came back the way it was
        // written: (ب) reached the screen as )ب(.
        let mut shown: String = run.to_string();
        shown.retain(|c| !is_bidi_control(c));
        if shown.is_empty() {
            continue;
        }
        out.push((rtl, shown));
    }
    out
}

/// Shape one segment, and hand back the shaper's own sentence when it refuses.
pub fn shape_segment(
    font: &crate::font_parse::Font,
    layout: Option<&crate::font_layout::FontLayout>,
    seg: &str,
    rtl: bool,
) -> Result<Vec<(u16, i32, i32, i32)>, String> {
    let shaper = match layout {
        Some(l) => crate::shaper::Shaper::with_layout(font, seg, rtl, l),
        None => crate::shaper::Shaper::new(font, seg, rtl),
    };
    let shaped = shaper.shape_positioned_text(seg)?;
    Ok(shaped
        .into_iter()
        .map(|(gid, adv, xo, yo, _src)| (gid, adv, xo, yo))
        .collect())
}

pub fn face_segments(
    shown: &str,
    faces: &[(&crate::font_parse::Font, &crate::font_layout::FontLayout)],
) -> Vec<(Option<usize>, String)> {
    let arabic = shown.chars().any(crate::script::is_arabic_letter);
    let primary = if arabic {
        faces
            .iter()
            .position(|f| f.0.glyph_index('\u{0627}' as u32).is_some())
            .unwrap_or(0)
    } else {
        0
    };
    let mut out: Vec<(Option<usize>, String)> = Vec::new();
    for c in shown.chars() {
        let fi = if faces[primary].0.glyph_index(c as u32).is_some() {
            Some(primary)
        } else {
            (0..faces.len()).find(|&i| faces[i].0.glyph_index(c as u32).is_some())
        };
        match out.last_mut() {
            Some((last, s)) if *last == fi => s.push(c),
            _ => out.push((fi, c.to_string())),
        }
    }
    out
}

pub struct Rendered {
    pub image: crate::pix::Rgba8,
    
    pub size: (f32, f32),
}

pub fn render(text: &str, px: f32, rgb: [u8; 3]) -> Option<Rendered> {
    render_dir(text, px, rgb, crate::base::bidi::Dir::Auto)
}

pub fn render_dir(text: &str, px: f32, rgb: [u8; 3], dir: crate::base::bidi::Dir) -> Option<Rendered> {
    let (runs, blobs, _lost) = glyph_runs(text, px, dir)?;
    if runs.iter().all(|r| r.glyphs.is_empty()) {
        return None;
    }
    let faces: Vec<Face> = blobs.iter().map(|b| Face::parse(b)).collect::<Option<_>>()?;
    
    let scales: Vec<f32> = faces
        .iter()
        .map(|f| px * SUPER / f.units_per_em() as f32)
        .collect();
    let base_y = faces
        .iter()
        .zip(&scales)
        .map(|(f, s)| f.ascender() as f32 * s)
        .fold(0.0f32, f32::max);
    let bottom = faces
        .iter()
        .zip(&scales)
        .map(|(f, s)| -(f.descender() as f32) * s)
        .fold(0.0f32, f32::max);

    let mut cursor = 0.0f32;
    let mut edges: Vec<(f32, f32, f32, f32)> = Vec::new();
    for run in &runs {
        for g in &run.glyphs {
            let Some(face) = faces.get(g.font) else { continue };
            let scale = scales[g.font];
            let ox = cursor + g.offset;
            let oy = g.y_off;
            let mut polys = Polygons::default();
            face.outline_glyph(g.gid, &mut polys);
            polys.flush();
            for poly in &polys.done {
                let pts: Vec<(f32, f32)> = poly
                    .iter()
                    .map(|&(x, y)| (ox + x * scale, base_y - y * scale - oy))
                    .collect();
                for i in 0..pts.len() {
                    let (x0, y0) = pts[i];
                    let (x1, y1) = pts[(i + 1) % pts.len()];
                    if y0 != y1 {
                        edges.push((x0, y0, x1, y1));
                    }
                }
            }
            cursor += g.advance;
        }
    }
    if edges.is_empty() {
        return None;
    }

    let w = cursor.ceil().max(1.0) as u32 + 1;
    let h = (base_y + bottom).ceil().max(1.0) as u32 + 1;
    let mut cov = vec![0u16; (w * h) as usize];

    let mut xs: Vec<f32> = Vec::new();
    for py in 0..h {
        for sy in 0..SS {
            let y = py as f32 + (sy as f32 + 0.5) / SS as f32;
            xs.clear();
            for &(x0, y0, x1, y1) in &edges {
                if (y0 <= y && y < y1) || (y1 <= y && y < y0) {
                    xs.push(x0 + (y - y0) * (x1 - x0) / (y1 - y0));
                }
            }
            if xs.len() < 2 {
                continue;
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for span in xs.as_chunks::<2>().0 {
                let (a, b) = (span[0], span[1]);
                let first = a.floor().max(0.0) as u32;
                let last = (b.ceil() as u32).min(w);
                if first < last {
                    fill_span(&mut cov, w, py, first, last, a, b);
                }
            }
        }
    }

    let full = (SS * SS) as u16;
    let mut image = crate::pix::Rgba8::new(w, h);
    for (i, px) in image.pixels_mut().enumerate() {
        let a = (cov[i].min(full) as u32 * 255 / full as u32) as u8;
        *px = [rgb[0], rgb[1], rgb[2], a];
    }
    Some(Rendered {
        image,
        size: (w as f32 / SUPER, h as f32 / SUPER),
    })
}

fn span_scalar(cov: &mut [u16], w: u32, row: u32, first: u32, last: u32, a: f32, b: f32) {
    let base_i = (row * w) as usize;
    for p in first..last {
        let mut inside = 0u16;
        for sx in 0..SS {
            let x = p as f32 + (sx as f32 + 0.5) / SS as f32;
            if x >= a && x < b {
                inside += 1;
            }
        }
        cov[base_i + p as usize] = cov[base_i + p as usize].saturating_add(inside);
    }
}

#[inline]
fn fill_span(cov: &mut [u16], w: u32, row: u32, first: u32, last: u32, a: f32, b: f32) {
    span_scalar(cov, w, row, first, last, a, b);
}

#[cfg(test)]
mod bidi_tests {
    use super::*;

    // What a reader sees, left to right: each run the bidi step hands over,
    // mirrored the way the shaper mirrors it while laying it out, then in its
    // own order. The latin run is left to right and is not reversed.
    fn drawn(s: &str) -> String {
        let mut out = String::new();
        for (rtl, run) in shown_runs(s, crate::base::bidi::Dir::Auto) {
            if rtl {
                let mirrored: String = run
                    .chars()
                    .map(|c| crate::base::bidi::mirror(c).unwrap_or(c))
                    .collect();
                out.push_str(&crate::shape::rev_clusters(&mirrored));
            } else {
                out.push_str(&run);
            }
        }
        out
    }

    // L4 is the last step: the bracket is mirrored on the visual order, after
    // the reorder. Mirroring the run before the shaper mirrors it again, and
    // the two cancel: (ب) reached the screen as )ب(.
    #[test]
    fn a_bracket_around_arabic_keeps_its_sides_on_screen() {
        assert_eq!(drawn("أ (ب) ج"), "ج (ب) أ");
        assert_eq!(drawn("أ [ب] ج"), "ج [ب] أ");
    }

    // The run around the latin is left to right and is not reversed, so this
    // one was right before the mirror moved and has to stay right.
    #[test]
    fn a_bracket_around_latin_keeps_its_sides_on_screen() {
        assert_eq!(drawn("أ (hello) ج"), "ج (hello) أ");
        assert_eq!(drawn("أ [hello] ج"), "ج [hello] أ");
    }

    // The whole line as it reaches the screen, left to right, character by
    // character. Pango and this crate's own resolver agree on this string;
    // the plus was drawn at the number's other end.
    #[test]
    fn a_phone_number_keeps_its_plus_where_the_reader_looks_for_it() {
        assert_eq!(drawn("اتصل على +201000000000 اليوم."), ".مويلا 201000000000+ ىلع لصتا");
    }

    #[test]
    fn the_bidi_step_hands_the_shaper_the_logical_text() {
        let runs = shown_runs("أ (ب) ج", crate::base::bidi::Dir::Auto);
        assert_eq!(runs, vec![(true, "أ (ب) ج".to_string())]);
    }
}

#[cfg(test)]
mod refusal_tests {
    use super::*;

    fn latin_bytes() -> &'static [u8] {
        let bytes = std::fs::read("assets/fonts/LiberationSans-Regular.ttf")
            .expect("the Latin face is in the tree");
        Vec::leak(bytes)
    }

    // The refusal is recorded where the parse happened and read where the
    // sentence is written, and those are different threads when the raster
    // paints in bands. Twice on the worker is still one entry here.
    #[test]
    fn a_refusal_on_a_worker_thread_is_seen_by_the_caller() {
        std::thread::spawn(|| {
            assert!(Face::load("probe-face.ttf", b"not a font".as_slice()).is_none());
            assert!(Face::load("probe-face.ttf", b"not a font".as_slice()).is_none());
        })
        .join()
        .expect("the thread ran");
        let seen: Vec<_> = refused_fonts()
            .into_iter()
            .filter(|(f, _)| *f == "probe-face.ttf")
            .collect();
        assert_eq!(
            seen.len(),
            1,
            "a face refused twice on another thread is one entry here: {seen:?}"
        );
    }

    // The record does not only grow: the same face loading afterwards takes its
    // refusal with it, so a font installed mid-session stops being reported.
    #[test]
    fn a_face_that_loads_afterwards_is_no_longer_refused() {
        assert!(Face::load("probe-later.ttf", b"not a font".as_slice()).is_none());
        assert!(refused_fonts().iter().any(|(f, _)| *f == "probe-later.ttf"));
        assert!(Face::load("probe-later.ttf", latin_bytes()).is_some());
        assert!(
            !refused_fonts().iter().any(|(f, _)| *f == "probe-later.ttf"),
            "a face that loaded is still reported as refused"
        );
    }
}
