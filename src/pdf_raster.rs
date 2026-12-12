use crate::pdf_text::{build_decoder, try_tokenize, Decoder, Tok};
use crate::util::Res;
use sigha_raster::raster::{fill_edges_bbox_rule, fill_edges_rule, fill_rect_rule, poly_edges, Rule};
use crate::pdf_access::{self as acc, Oid};
use sigha_formats::pdf::{Obj, Page as RawPage, Pdf};
use sigha_limits::{render_rgb_bytes, rgb_fits_render_budget, MAX_RENDER_BYTES};
use std::collections::HashMap;

pub mod gsplit {
    use std::sync::atomic::{AtomicU64, Ordering};

    macro_rules! counters {
        ($($n:ident),* $(,)?) => {
            $(pub static $n: AtomicU64 = AtomicU64::new(0);)*
            pub fn get(c: &AtomicU64) -> u64 { c.load(Ordering::Relaxed) }
        };
    }
    counters!(GLYPHS, DECODE_NS, LOOKUP_NS, OUTLINE_NS, EDGES_NS, COVER_NS, BLEND_NS, SHAPE_NS);

    #[inline]
    pub fn add(c: &AtomicU64, t: std::time::Instant) {
        c.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

mod rprof {
    use std::cell::RefCell;
    use std::time::Instant;

    pub const PARSE: usize = 0;
    pub const TOKENIZE: usize = 1;
    pub const TEXT: usize = 2;
    pub const IMAGE: usize = 3;
    pub const CLIP: usize = 4;
    pub const FILL: usize = 5;
    pub const NAMES: [&str; 6] = ["raster.parse", "raster.tokenize", "raster.text", "raster.image", "raster.clip", "raster.fill"];

    thread_local! {
        static NS: RefCell<[u64; 6]> = const { RefCell::new([0u64; 6]) };
    }

    pub fn on() -> bool {
        std::env::var_os("SIGHA_PDF_RASTER_PROF").is_some() || crate::stageclock::on()
    }

    pub fn add(slot: usize, ns: u64) {
        NS.with(|c| c.borrow_mut()[slot] += ns);
    }

    pub fn reset() {
        NS.with(|c| *c.borrow_mut() = [0u64; 6]);
    }

    /// The six slots as microseconds, for the stage clock.
    pub fn slots_us() -> [u64; 6] {
        NS.with(|c| {
            let b = c.borrow();
            let mut out = [0u64; 6];
            for (i, v) in b.iter().enumerate() {
                out[i] = v / 1000;
            }
            out
        })
    }

    pub fn dump(label: &str) {
        NS.with(|c| {
            let b = c.borrow();
            let mut s = String::new();
            for (i, n) in NAMES.iter().enumerate() {
                s.push_str(&format!("{n} {:.0} ms | ", b[i] as f64 / 1e6));
            }
            eprintln!("raster {label}: {s}");
        });
    }

    pub struct G(usize, Option<Instant>);

    impl Drop for G {
        fn drop(&mut self) {
            if let Some(t) = self.1 {
                add(self.0, t.elapsed().as_nanos() as u64);
            }
        }
    }

    pub fn guard(slot: usize) -> G {
        G(slot, if on() { Some(Instant::now()) } else { None })
    }
}

pub struct Raster {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

#[derive(Default, Debug)]
pub struct Stats {
    pub fills: usize,
    pub strokes: usize,
    pub clips: usize,
    pub glyphs: usize,

    /// Glyphs drawn from the face the document embeds for the font.
    pub glyphs_embedded: usize,

    /// Glyphs drawn from a face picked on this machine instead of the
    /// document's, because the document carries no face this renderer can read.
    /// A page drawn this way is a page drawn in someone else's typeface.
    pub glyphs_system: usize,
    
    /// Text runs that could not be drawn, with the reason: the shaper refused
    /// the script, or no font on this machine covers the text. A page that is
    /// missing its text is not a clean page, so this is carried to the report.
    pub text_refusals: Vec<(String, usize)>,

    pub annotation_streams: usize,
    
    pub annotation_streams_refused: usize,
    
    pub annotation_refs_refused: usize,
    pub ignored_ops: Vec<(String, usize)>,
    
    pub colour_refused: Vec<(String, usize)>,
    
    pub iccbased_alternate: usize,
    
    pub iccbased_components: usize,
    /// Times a font dictionary was read to see whether it is Type 3.
    pub type3_loads: usize,

    /// Glyphs of a Type 3 font that were not drawn, with the operator that
    /// stopped them. A Type 3 glyph is a content stream of its own, so a glyph
    /// this renderer cannot run is a piece of the page that is missing.
    pub type3_glyph_refusals: Vec<(String, usize)>,
    
    pub image_refusals: Vec<(String, usize)>,
    
    pub images: usize,
    
    pub image_decodes: usize,
    
    pub shadings: usize,
    
    pub shading_refusals: Vec<(String, usize)>,
    
    pub clip_pixels: usize,
    
    pub defaulted_media_box: bool,

    /// Content streams the page named that could not be decoded. The reader
    /// counts them while it assembles the page's contents; a page that lost one
    /// is missing part of its drawing, and saying so is the render path's job
    /// because the text path's warning is not on this route.
    pub streams_lost: usize,
}

pub fn op_can_change_pixels(op: &str) -> bool {
    !matches!(op, "MP" | "DP" | "BMC" | "BDC" | "EMC" | "BX" | "EX" | "i" | "ri")
}

impl Stats {
    
    pub fn first_risk(&self) -> Option<(&str, usize)> {
        self.ignored_ops
            .iter()
            .find(|(op, _)| op_can_change_pixels(op))
            .map(|(op, n)| (op.as_str(), *n))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[derive(Default)]
enum ColourSpace {
    #[default]
    Gray,
    Rgb,
    Cmyk,
    Other(String),
}


impl ColourSpace {
    
    fn named(name: &str) -> ColourSpace {
        match name {
            "DeviceGray" | "G" => ColourSpace::Gray,
            "DeviceRGB" | "RGB" => ColourSpace::Rgb,
            "DeviceCMYK" | "CMYK" => ColourSpace::Cmyk,
            other => ColourSpace::Other(other.to_string()),
        }
    }

    fn name(&self) -> &str {
        match self {
            ColourSpace::Gray => "DeviceGray",
            ColourSpace::Rgb => "DeviceRGB",
            ColourSpace::Cmyk => "DeviceCMYK",
            ColourSpace::Other(n) => n,
        }
    }

    fn colour(&self, ops: &[f32]) -> Option<[f32; 3]> {
        let n = |i: usize| ops.get(i).copied().unwrap_or(0.0);
        match (self, ops.len()) {
            (ColourSpace::Gray, 1) => Some([n(0), n(0), n(0)]),
            (ColourSpace::Rgb, 3) => Some([n(0), n(1), n(2)]),
            (ColourSpace::Cmyk, 4) => {
                let k = n(3);
                Some([(1.0 - n(0)) * (1.0 - k), (1.0 - n(1)) * (1.0 - k), (1.0 - n(2)) * (1.0 - k)])
            }
            _ => { sigha_base::law!(catchall); None },
        }
    }
}

#[derive(Clone)]
struct GState {
    ctm: [f32; 6],
    fill: [f32; 3],
    stroke: [f32; 3],
    fill_cs: ColourSpace,
    stroke_cs: ColourSpace,
    lw: f32,
    cap: u8,
    join: u8,
    miter: f32,
    dash: Option<(std::rc::Rc<Vec<f32>>, f32)>,
}

impl Default for GState {
    fn default() -> Self {
        GState {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: [0.0, 0.0, 0.0],
            stroke: [0.0, 0.0, 0.0],
            fill_cs: ColourSpace::default(),
            stroke_cs: ColourSpace::default(),
            lw: 1.0,
            cap: 0,
            join: 0,
            miter: 10.0,
            dash: None,
        }
    }
}

fn xform(x: f32, y: f32, m: [f32; 6]) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn mul(m: [f32; 6], n: [f32; 6]) -> [f32; 6] {
    
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

pub const DEFAULT_MEDIABOX: [f32; 4] = [0.0, 0.0, 612.0, 792.0];

fn media_box(doc: &Pdf, page: &RawPage) -> Option<[f32; 4]> {
    let mut cur = Some(page.dict.clone());
    for _ in 0..32 {
        let d = cur?;
        if let Some(Obj::Array(a)) = d.get("MediaBox") {
            let v: Vec<f32> = a.iter().filter_map(acc::num).collect();
            if v.len() == 4 {
                return Some([v[0], v[1], v[2], v[3]]);
            }
        }
        cur = match d.get("Parent") {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => { sigha_base::law!(catchall); None },
        };
    }
    None
}

fn page_rotate(doc: &Pdf, page: &RawPage) -> i64 {
    let mut cur = Some(page.dict.clone());
    for _ in 0..32 {
        let Some(d) = cur else { break };
        if let Some(Obj::Int(r)) = d.get("Rotate") {
            return r.rem_euclid(360) / 90 * 90;
        }
        cur = match d.get("Parent") {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => { sigha_base::law!(catchall); None },
        };
    }
    0
}

fn numbers(stack: &[Tok], n: usize) -> Option<Vec<f32>> {
    if stack.len() < n {
        return None;
    }
    let tail = &stack[stack.len() - n..];
    let mut out = Vec::with_capacity(n);
    for t in tail {
        match t {
            Tok::Num(v) => out.push(*v),
            _ => return None,
        }
    }
    Some(out)
}

fn flatten_cubic(out: &mut Vec<(f32, f32)>, p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), p1: (f32, f32)) {
    const N: usize = 16;
    let mut prev = p0;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let mt = 1.0 - t;
        let x = mt * mt * mt * p0.0 + 3.0 * mt * mt * t * c1.0 + 3.0 * mt * t * t * c2.0 + t * t * t * p1.0;
        let y = mt * mt * mt * p0.1 + 3.0 * mt * mt * t * c1.1 + 3.0 * mt * t * t * c2.1 + t * t * t * p1.1;
        out.push((x, y));
        prev = (x, y);
    }
    let _ = prev;
}

fn stroke_subpaths(
    subpaths: &[Vec<(f32, f32)>],
    closed: bool,
    w: f32,
    cap: u8,
    join: u8,
    miter: f32,
    dash: Option<&(Vec<f32>, f32)>,
    out: &mut Vec<Vec<(f32, f32)>>,
) {
    let hw = (w * 0.5).max(0.05);
    let mut runs: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    match dash {
        Some((arr, phase)) if !arr.is_empty() && arr.iter().any(|&v| v > 0.0) => {
            for sp in subpaths {
                if sp.len() < 2 {
                    continue;
                }
                let mut on = true;
                let mut idx = 0usize;
                let mut left = arr[0];
                let mut ph = *phase;
                while ph > 0.0 {
                    if ph >= left {
                        ph -= left;
                        on = !on;
                        idx = (idx + 1) % arr.len();
                        left = arr[idx];
                    } else {
                        left -= ph;
                        ph = 0.0;
                    }
                }
                let mut cur: Vec<(f32, f32)> = vec![sp[0]];
                for win in sp.windows(2) {
                    let (mut a, b) = (win[0], win[1]);
                    let mut guard = 0;
                    loop {
                        guard += 1;
                        if guard > 10000 {
                            break;
                        }
                        let d = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                        if d <= left {
                            if on {
                                cur.push(b);
                            }
                            left -= d;
                            break;
                        }
                        let t = if d > 0.0 { left / d } else { 0.0 };
                        let m = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                        if on {
                            cur.push(m);
                            if cur.len() > 1 {
                                runs.push((std::mem::take(&mut cur), false));
                            }
                        }
                        on = !on;
                        idx = (idx + 1) % arr.len();
                        left = arr[idx].max(1e-4);
                        a = m;
                        if on {
                            cur = vec![a];
                        }
                    }
                }
                if on && cur.len() > 1 {
                    runs.push((cur, false));
                }
            }
        }
        _ => {
            for sp in subpaths {
                if sp.len() > 1 {
                    runs.push((sp.clone(), closed));
                }
            }
        }
    }

    for (pts, is_closed) in runs {
        let n = pts.len();
        let segs = if is_closed { n } else { n - 1 };
        
        let mut small = vec![false; n];
        for i in 0..n {
            let has_prev = is_closed || i > 0;
            let has_next = is_closed || i + 1 < n;
            if !has_prev || !has_next {
                continue;
            }
            let p = pts[(i + n - 1) % n];
            let v = pts[i];
            let q = pts[(i + 1) % n];
            let d1 = (v.0 - p.0, v.1 - p.1);
            let d2 = (q.0 - v.0, q.1 - v.1);
            let l1 = (d1.0 * d1.0 + d1.1 * d1.1).sqrt();
            let l2 = (d2.0 * d2.0 + d2.1 * d2.1).sqrt();
            if l1 < 1e-6 || l2 < 1e-6 {
                continue;
            }
            let cosang = ((d1.0 * d2.0 + d1.1 * d2.1) / (l1 * l2)).clamp(-1.0, 1.0);
            small[i] = cosang.acos() < 0.16;
        }
        for i in 0..segs {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-6 {
                continue;
            }
            let (ux, uy) = (dx / len, dy / len);
            let (nx, ny) = (-uy * hw, ux * hw);
            let ea = if small[i] { hw * 0.5 } else { 0.0 };
            let eb = if small[(i + 1) % n] { hw * 0.5 } else { 0.0 };
            let (a0, b0) = ((a.0 - ux * ea, a.1 - uy * ea), (b.0 + ux * eb, b.1 + uy * eb));
            out.push(vec![
                (a0.0 + nx, a0.1 + ny),
                (b0.0 + nx, b0.1 + ny),
                (b0.0 - nx, b0.1 - ny),
                (a0.0 - nx, a0.1 - ny),
            ]);
        }
        
        let jn = if is_closed { n } else { n.saturating_sub(2) };
        for i in 0..jn {
            let v = pts[i % n];
            let next = pts[(i + 1) % n];
            let prev = pts[(i + n - 1) % n];
            let l1 = ((v.0 - prev.0).powi(2) + (v.1 - prev.1).powi(2)).sqrt();
            let l2 = ((next.0 - v.0).powi(2) + (next.1 - v.1).powi(2)).sqrt();
            if l1 < 1e-6 || l2 < 1e-6 {
                continue;
            }
            
            let n1 = ((v.1 - prev.1) / l1, -(v.0 - prev.0) / l1);
            let n2 = ((next.1 - v.1) / l2, -(next.0 - v.0) / l2);
            let dot = (n1.0 * n2.0 + n1.1 * n2.1).clamp(-1.0, 1.0);
            let turn = dot.acos(); 
            if turn < 1e-4 {
                continue;
            }
            if join == 1 {
                
                let a0 = n1.1.atan2(n1.0);
                let mut a1 = n2.1.atan2(n2.0);
                while a1 - a0 > std::f32::consts::PI {
                    a1 -= 2.0 * std::f32::consts::PI;
                }
                while a0 - a1 > std::f32::consts::PI {
                    a1 += 2.0 * std::f32::consts::PI;
                }
                let mut fan = vec![v];
                let steps = 8;
                for k in 0..=steps {
                    let t = a0 + (a1 - a0) * (k as f32 / steps as f32);
                    fan.push((v.0 + t.cos() * hw, v.1 + t.sin() * hw));
                }
                out.push(fan);
            } else {
                
                let bx = n1.0 + n2.0;
                let by = n1.1 + n2.1;
                let bl = (bx * bx + by * by).sqrt();
                let mut mitred = false;
                if bl > 1e-6 && join == 0 {
                    let (ux, uy) = (bx / bl, by / bl);
                    let cos_half = (ux * n1.0 + uy * n1.1).clamp(1e-3, 1.0);
                    let m = 1.0 / cos_half;
                    if m <= miter {
                        let mp = (v.0 + ux * hw * m, v.1 + uy * hw * m);
                        out.push(vec![
                            v,
                            (v.0 + n1.0 * hw, v.1 + n1.1 * hw),
                            mp,
                            (v.0 + n2.0 * hw, v.1 + n2.1 * hw),
                        ]);
                        mitred = true;
                    }
                }
                if !mitred {
                    out.push(vec![
                        v,
                        (v.0 + n1.0 * hw, v.1 + n1.1 * hw),
                        (v.0 + n2.0 * hw, v.1 + n2.1 * hw),
                    ]);
                }
            }
        }
        
        if !is_closed && cap != 0 && n >= 2 {
            for (idx, other) in [(0usize, 1usize), (n - 1, n - 2)] {
                let p = pts[idx];
                let q = pts[other];
                let (dx, dy) = (p.0 - q.0, p.1 - q.1);
                let l = (dx * dx + dy * dy).sqrt();
                if l < 1e-6 {
                    continue;
                }
                let (ux, uy) = (dx / l, dy / l); 
                let (nx, ny) = (-uy * hw, ux * hw);
                if cap == 1 {
                    let a0 = uy.atan2(ux) - std::f32::consts::FRAC_PI_2;
                    let mut fan = vec![p];
                    for k in 0..=8 {
                        let t = a0 + std::f32::consts::PI * (k as f32 / 8.0);
                        fan.push((p.0 + t.cos() * hw, p.1 + t.sin() * hw));
                    }
                    out.push(fan);
                } else {
                    let e = (p.0 + ux * hw, p.1 + uy * hw);
                    out.push(vec![
                        (p.0 + nx, p.1 + ny),
                        (e.0 + nx, e.1 + ny),
                        (e.0 - nx, e.1 - ny),
                        (p.0 - nx, p.1 - ny),
                    ]);
                }
            }
        }
    }
}

struct FaceSet {
    faces: Vec<(bool, bool, std::sync::Arc<crate::text::font::Font>)>,
}

impl FaceSet {
    fn load() -> FaceSet {
        let mut faces = Vec::new();
        for (slot, bold, arabic) in [
            (crate::font_source::Slot::Latin, false, false),
            (crate::font_source::Slot::Latin, true, false),
            (crate::font_source::Slot::Arabic, false, true),
            (crate::font_source::Slot::Arabic, true, true),
        ] {
            if let Ok(f) = crate::font_source::face_styled(slot, bold)
                && let Ok(parsed) = crate::text::font_cache::parsed(&f.bytes) {
                    faces.push((bold, arabic, parsed));
                }
        }
        if faces.is_empty() {
            
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                eprintln!(
                    "sigha: no {} or {} face, from the tree or from this machine, so text in \
                     rendered PDF pages is drawn as nothing. Put a .ttf in assets/fonts beside the \
                     binary, or set FILECONV_ASSETS to a folder holding fonts/, or install a font \
                     that covers the script (a Naskh or Noto Arabic face, and a general sans).",
                    crate::font_source::Slot::Arabic.label(),
                    crate::font_source::Slot::Latin.label()
                );
            });
        }
        FaceSet { faces }
    }

    fn pick(&self, c: char, bold: bool) -> Option<&crate::text::font::Font> {
        let arabic = ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{FB50}'..='\u{FEFF}').contains(&c);
        self.faces
            .iter()
            .find(|(b, a, f)| *b == bold && *a == arabic && f.glyph_index(c as u32).is_some())
            .or_else(|| self.faces.iter().find(|(_, _, f)| f.glyph_index(c as u32).is_some()))
            .map(|(_, _, f)| &**f)
    }
}

struct OutlineSink {
    m: [f32; 6],
    upem: f32,
    subpaths: Vec<Vec<(f32, f32)>>,
}

impl OutlineSink {
    fn xf(&self, x: f32, y: f32) -> (f32, f32) {
        let (x, y) = (x / self.upem, y / self.upem);
        xform(x, y, self.m)
    }
    fn push(&mut self, p: (f32, f32)) {
        match self.subpaths.last_mut() {
            Some(s) => s.push(p),
            None => self.subpaths.push(vec![p]),
        }
    }
    fn quad(&mut self, c: (f32, f32), to: (f32, f32), depth: u32) {
        let from = *self.subpaths.last().and_then(|s| s.last()).unwrap_or(&to);
        let chord = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
        let ctrl = ((c.0 - from.0).powi(2) + (c.1 - from.1).powi(2)).sqrt()
            + ((to.0 - c.0).powi(2) + (to.1 - c.1).powi(2)).sqrt();
        if depth >= 10 || ctrl - chord < 0.33 {
            self.push(to);
            return;
        }
        let m01 = ((from.0 + c.0) / 2.0, (from.1 + c.1) / 2.0);
        let m12 = ((c.0 + to.0) / 2.0, (c.1 + to.1) / 2.0);
        let mid = ((m01.0 + m12.0) / 2.0, (m01.1 + m12.1) / 2.0);
        self.quad(m01, mid, depth + 1);
        self.quad(m12, to, depth + 1);
    }
    fn cubic(&mut self, c1: (f32, f32), c2: (f32, f32), to: (f32, f32), depth: u32) {
        let from = *self.subpaths.last().and_then(|s| s.last()).unwrap_or(&to);
        let chord = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
        let ctrl = ((c1.0 - from.0).powi(2) + (c1.1 - from.1).powi(2)).sqrt()
            + ((c2.0 - c1.0).powi(2) + (c2.1 - c1.1).powi(2)).sqrt()
            + ((to.0 - c2.0).powi(2) + (to.1 - c2.1).powi(2)).sqrt();
        if depth >= 10 || ctrl - chord < 0.33 {
            self.push(to);
            return;
        }
        let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let p01 = mid(from, c1);
        let p12 = mid(c1, c2);
        let p23 = mid(c2, to);
        let p012 = mid(p01, p12);
        let p123 = mid(p12, p23);
        let p = mid(p012, p123);
        self.cubic(p01, p012, p, depth + 1);
        self.cubic(p123, p23, to, depth + 1);
    }
}

impl crate::text::font::OutlineSink for OutlineSink {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.xf(x, y);
        self.subpaths.push(vec![p]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.xf(x, y);
        self.push(p);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (c, p) = (self.xf(cx, cy), self.xf(x, y));
        self.quad(c, p, 0);
    }
    fn curve_to(&mut self, cx1: f32, cy1: f32, cx2: f32, cy2: f32, x: f32, y: f32) {
        let (c1, c2, p) = (self.xf(cx1, cy1), self.xf(cx2, cy2), self.xf(x, y));
        self.cubic(c1, c2, p, 0);
    }
    fn close(&mut self) {
        if let Some(s) = self.subpaths.last_mut()
            && let (Some(&first), Some(&last)) = (s.first(), s.last())
                && first != last {
                    s.push(first);
                }
    }
}

#[derive(Clone)]
struct TextState {
    font: Option<Oid>,
    size: f32,
    tc: f32,
    tw: f32,
    tz: f32,
    tl: f32,
    ts: f32,
}

impl Default for TextState {
    fn default() -> Self {
        TextState { font: None, size: 0.0, tc: 0.0, tw: 0.0, tz: 1.0, tl: 0.0, ts: 0.0 }
    }
}

#[derive(Default, Clone)]
struct Resources {
    fonts: HashMap<String, Oid>,
    xobjects: HashMap<String, Oid>,
    shadings: HashMap<String, Oid>,
    
    colours: HashMap<String, Obj>,
}

fn page_resources(doc: &Pdf, page: &RawPage) -> Resources {
    Resources {
        fonts: page_fonts(doc, page),
        xobjects: page_xobjects(doc, page),
        shadings: page_shadings(doc, page),
        colours: page_colours(doc, page),
    }
}

fn resources_from(doc: &Pdf, res: Option<&Obj>) -> Resources {
    Resources {
        fonts: resources_fonts(doc, res),
        xobjects: resources_xobjects(doc, res),
        shadings: resources_named(doc, res, "Shading"),
        colours: resources_colours(doc, res),
    }
}

fn resources_named(doc: &Pdf, res: Option<&Obj>, key: &str) -> HashMap<String, Oid> {
    let mut out = HashMap::new();
    let Some(rd) = res.and_then(|o| acc::deref_dict(doc, o)) else { return out };
    if let Some(md) = rd.get(key).and_then(|o| acc::deref_dict(doc, o)) {
        for (name, val) in md.entries() {
            if let Some(r) = acc::oid(val) {
                out.insert(name.to_string(), r);
            }
        }
    }
    out
}

fn page_shadings(doc: &Pdf, page: &RawPage) -> HashMap<String, Oid> {
    let mut cur = Some(page.dict.clone());
    for _ in 0..32 {
        let Some(d) = cur else { break };
        let out = resources_named(doc, d.get("Resources"), "Shading");
        if !out.is_empty() {
            return out;
        }
        cur = match d.get("Parent") {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => { sigha_base::law!(catchall); None },
        };
    }
    HashMap::new()
}

fn page_colours(doc: &Pdf, page: &RawPage) -> HashMap<String, Obj> {
    let mut cur = Some(page.dict.clone());
    for _ in 0..32 {
        let Some(d) = cur else { break };
        let out = resources_colours(doc, d.get("Resources"));
        if !out.is_empty() {
            return out;
        }
        cur = match d.get("Parent") {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => { sigha_base::law!(catchall); None },
        };
    }
    HashMap::new()
}

fn resources_colours(doc: &Pdf, res: Option<&Obj>) -> HashMap<String, Obj> {
    let mut out = HashMap::new();
    let Some(rd) = res.and_then(|o| acc::deref_dict(doc, o)) else { return out };
    if let Some(md) = rd.get("ColorSpace").and_then(|o| acc::deref_dict(doc, o)) {
        for (name, val) in md.entries() {
            out.insert(name.to_string(), val.clone());
        }
    }
    out
}

fn space_for(doc: &Pdf, name: &str, res: Option<&Resources>, stats: &mut Stats) -> ColourSpace {
    let cs = ColourSpace::named(name);
    let ColourSpace::Other(res_name) = &cs else { return cs };
    let Some(v) = res.and_then(|r| r.colours.get(res_name)) else { return cs };
    let v = acc::deref(doc, v);
    if let Some(n) = acc::name_str(&v) {
        return ColourSpace::named(n);
    }
    let Obj::Array(items) = &v else { return cs };
    if items.len() < 2 || acc::name_str(&items[0]) != Some("ICCBased") {
        return cs;
    }
    let stream = match &items[1] {
        Obj::Ref(n, g) => acc::stream_at(doc, (*n, *g)),
        Obj::Stream(st) => Some(st.clone()),
        _ => { sigha_base::law!(catchall); None },
    };
    let Some(st) = stream else { return cs };
    if let Some(alt) = st.dict.get("Alternate").and_then(|o| acc::name_str(o)) {
        let alt = ColourSpace::named(alt);
        if !matches!(alt, ColourSpace::Other(_)) {
            stats.iccbased_alternate += 1;
            return alt;
        }
    }
    match st.dict.get("N").and_then(acc::num) {
        Some(n) if n == 1.0 => {
            stats.iccbased_components += 1;
            ColourSpace::Gray
        }
        Some(n) if n == 3.0 => {
            stats.iccbased_components += 1;
            ColourSpace::Rgb
        }
        Some(n) if n == 4.0 => {
            stats.iccbased_components += 1;
            ColourSpace::Cmyk
        }
        _ => cs,
    }
}

fn page_xobjects(doc: &Pdf, page: &RawPage) -> HashMap<String, Oid> {
    let mut out = HashMap::new();
    let mut cur = Some(page.dict.clone());
    for _ in 0..32 {
        let Some(d) = cur else { break };
        let res = d.get("Resources").and_then(|o| acc::deref_dict(doc, o));
        if let Some(rd) = res {
            let xo = rd.get("XObject").and_then(|o| acc::deref_dict(doc, o));
            if let Some(xd) = xo {
                for (name, val) in xd.entries() {
                    if let Some(r) = acc::oid(val) {
                        out.insert(name.to_string(), r);
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
        cur = match d.get("Parent") {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => { sigha_base::law!(catchall); None },
        };
    }
    out
}

pub fn image_refusal_reason(filter: &str) -> Option<&'static str> {
    match filter {
        "JPXDecode" | "JPX" => Some(
            "JPXDecode: this PDF carries a JPEG 2000 image, and this tree has no JPX decoder, so the image is not drawn",
        ),
        _ => None,
    }
}

fn rgb8_plane(pix: crate::pix::Pix) -> (u32, u32, Vec<u8>) {
    let rgb = match pix {
        crate::pix::Pix::Rgb8(rgb) => rgb,
        other => other.to_rgb8(),
    };
    let (w, h) = (rgb.width(), rgb.height());
    (w, h, rgb.into_raw())
}

fn image_pixels(doc: &Pdf, oid: Oid) -> Result<(u32, u32, Vec<u8>, Option<Vec<u8>>), String> {
    let stream = acc::stream_at(doc, oid)
        .ok_or_else(|| "the picture's stream does not resolve in this document".to_string())?;
    let w = stream
        .dict
        .int("Width")
        .ok_or_else(|| "the picture has no /Width".to_string())? as u32;
    let h = stream
        .dict
        .int("Height")
        .ok_or_else(|| "the picture has no /Height".to_string())? as u32;
    
    if w == 0 || h == 0 {
        return Err(format!("the picture declares {w}x{h}, which is not a size a picture can have"));
    }
    if !rgb_fits_render_budget(w, h) {
        return Err(format!(
            "the picture is {w}x{h}, and its {} bytes of RGB are past the {MAX_RENDER_BYTES} bytes a page may draw",
            w as u64 * h as u64 * 3
        ));
    }
    
    if matches!(stream.dict.get("ImageMask"), Some(Obj::Bool(true))) {
        return Err("it is an /ImageMask, a stencil painted in the fill colour, not a picture".to_string());
    }
    
    let (pix, key) = crate::pdf_read::decode_image_with_key(doc, &stream)?;
    let (w, h, rgb) = rgb8_plane(pix);
    Ok((w, h, rgb, key))
}

fn image_alpha(doc: &Pdf, oid: Oid) -> Option<(u32, u32, Vec<u8>)> {
    let stream = acc::stream_at(doc, oid)?;
    let sm = match stream.dict.get("SMask") {
        Some(Obj::Ref(n, g)) => (*n, *g),
        _ => return None,
    };
    let (w, h, rgb, _) = image_pixels(doc, sm).ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h, rgb.chunks(3).map(|c| c[0]).collect()))
}

struct Decoded {
    w: u32,
    h: u32,
    
    px: Vec<u8>,
    is_mask: bool,
    alpha: Option<(u32, u32, Vec<u8>)>,
}

type ImageCache = std::collections::HashMap<Oid, Option<std::rc::Rc<Decoded>>>;

fn decode_image(doc: &Pdf, oid: Oid) -> Result<Decoded, String> {
    let (w, h, px, key, is_mask) = match image_pixels(doc, oid) {
        Ok((w, h, p, key)) => (w, h, p, key, false),
        Err(why) => match image_mask(doc, oid) {
            Some((w, h, p)) => (w, h, p, None, true),
            
            None => return Err(why),
        },
    };
    
    let key_alpha = key.map(|a| (w, h, a));
    let alpha = image_alpha(doc, oid).or(key_alpha);
    Ok(Decoded { w, h, px, is_mask, alpha })
}

const MIN_ROWS_PER_BAND: u32 = 8;

fn bands_for(y0: u32, y1: u32, threads: usize) -> Vec<(u32, u32)> {
    let rows = y1.saturating_sub(y0);
    if rows == 0 {
        return Vec::new();
    }
    let fits = (rows / MIN_ROWS_PER_BAND) as usize;
    let n = threads.max(1).min(fits.max(1)).min(rows as usize);
    if n <= 1 {
        return vec![(y0, y1)];
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = y0 + (rows as usize * i / n) as u32;
        let b = y0 + (rows as usize * (i + 1) / n) as u32;
        if b > a {
            out.push((a, b));
        }
    }
    out
}

fn in_row_bands<T, F>(r: &mut Raster, y0: u32, y1: u32, threads: usize, f: F) -> Vec<T>
where
    F: Fn(u32, u32, &mut [u8]) -> T + Sync,
    T: Send,
{
    let y1 = y1.min(r.h);
    let y0 = y0.min(y1);
    let bands = bands_for(y0, y1, threads);
    let stride = r.w as usize * 3;
    let mut rest: &mut [u8] = &mut r.rgb[(y0 as usize * stride)..(y1 as usize * stride)];
    let mut parts: Vec<(u32, u32, &mut [u8])> = Vec::with_capacity(bands.len());
    for (ya, yb) in bands {
        let (head, tail) = rest.split_at_mut((yb - ya) as usize * stride);
        parts.push((ya, yb, head));
        rest = tail;
    }
    if parts.len() == 1 {
        let (ya, yb, band) = parts.pop().expect("one band");
        return vec![f(ya, yb, band)];
    }
    let fref = &f;
    std::thread::scope(|scope| {
        let handles: Vec<_> = parts
            .into_iter()
            .map(|(ya, yb, band)| scope.spawn(move || fref(ya, yb, band)))
            .collect();
        handles.into_iter().map(|h| h.join().expect("a raster band panicked")).collect()
    })
}

fn paint_image(
    doc: &Pdf,
    oid: Oid,
    cache: &mut ImageCache,
    ctm: [f32; 6],
    colour: [f32; 3],
    clip: Option<&ClipMask>,
    r: &mut Raster,
    stats: &mut Stats,
    threads: usize,
) -> bool {
    let _g = rprof::guard(rprof::IMAGE);
    let decoded = if let Some(decoded) = cache.get(&oid) {
        decoded.clone()
    } else {
        let decoded = match decode_image(doc, oid) {
            Ok(d) => Some(std::rc::Rc::new(d)),
            Err(why) => {
                
                bump_reason(&mut stats.image_refusals, &why);
                None
            }
        };
        cache.insert(oid, decoded.clone());
        stats.image_decodes += 1;
        decoded
    };
    let decoded = match decoded {
        Some(decoded) => decoded,
        None => return false,
    };
    let (iw, ih, is_mask) = (decoded.w, decoded.h, decoded.is_mask);
    let px: &[u8] = &decoded.px;
    let m = ctm;
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-6 {
        return false;
    }
    let corners = [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        .map(|(u, v)| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]));
    let xs = corners.map(|c| c.0);
    let ys = corners.map(|c| c.1);
    let minx = xs.iter().cloned().fold(f32::INFINITY, f32::min);
    let maxx = xs.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let miny = ys.iter().cloned().fold(f32::INFINITY, f32::min);
    let maxy = ys.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let x0 = minx.floor().max(0.0) as u32;
    let y0 = miny.floor().max(0.0) as u32;
    let x1 = (maxx.ceil().min(r.w as f32)).max(0.0) as u32;
    let y1 = (maxy.ceil().min(r.h as f32)).max(0.0) as u32;
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let alpha = decoded.alpha.clone();
    let inv = 1.0 / det;
    let w = r.w;
    let painted: usize = in_row_bands(r, y0, y1, threads, |ya, yb, band| {
        let mut painted = 0usize;
        for y in ya..yb {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - m[4];
                let dy = y as f32 + 0.5 - m[5];
                let u = (dx * m[3] - dy * m[2]) * inv;
                let v = (dy * m[0] - dx * m[1]) * inv;
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                if let Some(m) = clip
                    && m.sample(x, y) == 0 {
                        continue;
                    }
                let sx = ((u * iw as f32) as u32).min(iw - 1);
                let sy = (((1.0 - v) * ih as f32) as u32).min(ih - 1);
                let dst = ((y - ya) as usize * w as usize + x as usize) * 3;
                if is_mask {
                    
                    if px[(sy * iw + sx) as usize] != 0 {
                        continue;
                    }
                    band[dst] = (colour[0] * 255.0).round().clamp(0.0, 255.0) as u8;
                    band[dst + 1] = (colour[1] * 255.0).round().clamp(0.0, 255.0) as u8;
                    band[dst + 2] = (colour[2] * 255.0).round().clamp(0.0, 255.0) as u8;
                } else {
                    let s = ((sy * iw + sx) * 3) as usize;
                    
                    let a = match &alpha {
                        Some((aw, ah, ap)) => {
                            
                            let bx = minx.floor();
                            let by = miny.floor();
                            let bw = (maxx.ceil() - bx).max(1.0) as u32;
                            let bh = (maxy.ceil() - by).max(1.0) as u32;
                            let mx = (x as f32 - bx).max(0.0) as u32;
                            let my = (y as f32 - by).max(0.0) as u32;
                            sigha_raster::raster::mask_area_coverage(ap, *aw, *ah, bw, bh, mx, my) as u32
                        }
                        None => 255,
                    };
                    if a == 255 {
                        band[dst..dst + 3].copy_from_slice(&px[s..s + 3]);
                    } else if a > 0 {
                        let inv = 255 - a;
                        for c in 0..3 {
                            band[dst + c] =
                                ((px[s + c] as u32 * a + band[dst + c] as u32 * inv + 127) / 255) as u8;
                        }
                    }
                }
                painted += 1;
            }
        }
        painted
    })
    .into_iter()
    .sum();
    if painted == 0 {
        return false;
    }
    stats.images += 1;
    true
}

fn paint_shading(
    doc: &Pdf,
    oid: Oid,
    ctm: [f32; 6],
    clip: Option<&ClipMask>,
    r: &mut Raster,
    stats: &mut Stats,
    threads: usize,
) -> bool {
    
    let Some(dict) = acc::dict_at(doc, oid) else { return false };
    let d = &dict;
    let one = |o: Option<&Obj>| match o {
        Some(Obj::Int(v)) => Some(*v as f32),
        Some(Obj::Real(v)) => Some(*v as f32),
        _ => { sigha_base::law!(catchall); None },
    };
    let many = |o: Option<&Obj>| match o {
        Some(Obj::Array(a)) => Some(
            a.iter()
                .filter_map(|v| match v {
                    Obj::Int(i) => Some(*i as f32),
                    Obj::Real(f) => Some(*f as f32),
                    _ => { sigha_base::law!(catchall); None },
                })
                .collect::<Vec<f32>>(),
        ),
        _ => { sigha_base::law!(catchall); None },
    };
    if one(d.get("ShadingType")) != Some(2.0) {
        return false;
    }
    let Some(coords) = many(d.get("Coords")) else { return false };
    if coords.len() < 4 {
        return false;
    }
    let space = match d.get("ColorSpace") {
        Some(Obj::Name(n)) => ColourSpace::named(n),
        _ => ColourSpace::Other("none".to_string()),
    };
    
    let Some(f) = d.get("Function").and_then(|o| acc::deref_dict(doc, o)) else { return false };
    if one(f.get("FunctionType")) != Some(2.0) {
        return false;
    }
    let (Some(c0), Some(c1)) = (many(f.get("C0")), many(f.get("C1"))) else { return false };
    let (Some(a), Some(b)) = (space.colour(&c0), space.colour(&c1)) else {
        bump_reason(&mut stats.shading_refusals, space.name());
        return false;
    };
    let exp = one(f.get("N")).unwrap_or(1.0);
    let det = ctm[0] * ctm[3] - ctm[1] * ctm[2];
    if det.abs() < 1e-9 {
        return false;
    }
    let inv = 1.0 / det;
    let (x0, y0, x1, y1) = (coords[0], coords[1], coords[2], coords[3]);
    let (ax, ay) = (x1 - x0, y1 - y0);
    let len2 = ax * ax + ay * ay;
    if len2 < 1e-9 {
        return false;
    }
    let (bx0, by0, bx1, by1) = match clip {
        Some(c) => (c.x0, c.y0, c.x1.min(r.w), c.y1.min(r.h)),
        None => (0, 0, r.w, r.h),
    };
    let w = r.w;
    let painted: usize = in_row_bands(r, by0, by1, threads, |ya, yb, band| {
        let mut painted = 0usize;
        for y in ya..yb {
            for x in bx0..bx1 {
                let cov = match clip {
                    Some(c) => c.sample(x, y),
                    None => 255,
                };
                if cov == 0 {
                    continue;
                }
                let dx = x as f32 + 0.5 - ctm[4];
                let dy = y as f32 + 0.5 - ctm[5];
                let ux = (dx * ctm[3] - dy * ctm[2]) * inv;
                let uy = (dy * ctm[0] - dx * ctm[1]) * inv;
                let t = (((ux - x0) * ax + (uy - y0) * ay) / len2).clamp(0.0, 1.0);
                let tt = if exp == 1.0 { t } else { t.powf(exp) };
                let dst = ((y - ya) as usize * w as usize + x as usize) * 3;
                for c in 0..3 {
                    let v = (a[c] + (b[c] - a[c]) * tt).clamp(0.0, 1.0);
                    let src = (v * 255.0).round() as u32;
                    band[dst + c] = if cov == 255 {
                        src as u8
                    } else {
                        ((src * cov as u32 + band[dst + c] as u32 * (255 - cov as u32) + 127) / 255) as u8
                    };
                }
                painted += 1;
            }
        }
        painted
    })
    .into_iter()
    .sum();
    if painted == 0 {
        return false;
    }
    stats.shadings += 1;
    true
}

fn image_mask(doc: &Pdf, oid: Oid) -> Option<(u32, u32, Vec<u8>)> {
    let stream = acc::stream_at(doc, oid)?;
    if !matches!(stream.dict.get("ImageMask"), Some(Obj::Bool(true))) {
        return None;
    }
    let pix = crate::pdf_read::decode_image(doc, &stream)?;
    let l8 = pix.to_luma8();
    let (w, h) = l8.dimensions();
    let mut out = Vec::with_capacity((w * h) as usize);
    for row in l8.rows() {
        out.extend_from_slice(row);
    }
    Some((w, h, out))
}

fn page_fonts(doc: &Pdf, page: &RawPage) -> HashMap<String, Oid> {
    let mut out = HashMap::new();
    let mut cur = Some(page.dict.clone());
    for _ in 0..32 {
        let Some(d) = cur else { break };
        let res = d.get("Resources").and_then(|o| acc::deref_dict(doc, o));
        if let Some(rd) = res {
            let fonts = rd.get("Font").and_then(|o| acc::deref_dict(doc, o));
            if let Some(fd) = fonts {
                for (name, val) in fd.entries() {
                    if let Some(r) = acc::oid(val) {
                        out.insert(name.to_string(), r);
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
        cur = match d.get("Parent") {
            Some(Obj::Ref(n, g)) => acc::dict_at(doc, (*n, *g)),
            _ => { sigha_base::law!(catchall); None },
        };
    }
    out
}

fn resources_fonts(doc: &Pdf, res: Option<&Obj>) -> HashMap<String, Oid> {
    let mut out = HashMap::new();
    let Some(rd) = res.and_then(|o| acc::deref_dict(doc, o)) else { return out };
    if let Some(fd) = rd.get("Font").and_then(|o| acc::deref_dict(doc, o)) {
        for (name, val) in fd.entries() {
            if let Some(r) = acc::oid(val) {
                out.insert(name.to_string(), r);
            }
        }
    }
    out
}

fn resources_xobjects(doc: &Pdf, res: Option<&Obj>) -> HashMap<String, Oid> {
    let mut out = HashMap::new();
    let Some(rd) = res.and_then(|o| acc::deref_dict(doc, o)) else { return out };
    if let Some(xd) = rd.get("XObject").and_then(|o| acc::deref_dict(doc, o)) {
        for (name, val) in xd.entries() {
            if let Some(r) = acc::oid(val) {
                out.insert(name.to_string(), r);
            }
        }
    }
    out
}

fn is_bold(doc: &Pdf, id: Oid) -> bool {
    let Some(d) = acc::dict_at(doc, id) else { return false };
    let name = d.name("BaseFont").unwrap_or_default();
    name.contains("Bold") || name.contains("bold")
}

#[derive(Default)]
struct TextCaches {
    decoders: HashMap<Oid, Decoder>,
    
    cid_fonts: HashMap<Oid, Option<CidFont>>,
    programs: HashMap<Oid, Option<std::sync::Arc<crate::text::font::Font>>>,
    
    simple_cff: HashMap<Oid, Option<crate::pdf_text::SimpleCff>>,
    /// A Type 3 font read once, keyed by its dictionary; `None` for a font that is not Type 3.
    type3: HashMap<Oid, Option<std::rc::Rc<Type3>>>,
    pre_shaped_seen: std::collections::HashSet<Oid>,
    embedded_trace: std::collections::HashSet<Oid>,
}

enum Own<'a> {
    /// A glyph from the face the document embeds for a simple font.
    Doc(&'a crate::text::font::Font, u16),
    /// A glyph from the embedded CFF program of a simple font.
    Cff(&'a crate::pdf_text::SimpleCff, usize),
    /// A glyph from the embedded program of a Type0 font.
    Cid(&'a CidFont, u32),
    /// A glyph from a face picked on this machine, not the document's.
    Sfnt(&'a crate::text::font::Font, u16),
}

/// How a run of text is placed and painted: the text state it is drawn in, the
/// text matrix (which moves with the text), the current transformation matrix
/// (which does not), and the fill colour. `tm` and `ctm` are the same type and
/// were adjacent parameters, which is the pair this could have swapped.
struct Placed<'a> {
    ts: &'a TextState,
    tm: &'a mut [f32; 6],
    ctm: [f32; 6],
    colour: [f32; 3],
}

/// Where text is drawn: the raster being filled, the clip it is held to, and the
/// counters the draw adds to.
struct Target<'a> {
    r: &'a mut Raster,
    clip: Option<&'a ClipMask>,
    stats: &'a mut Stats,
}

/// The document a string is read from: the PDF, its bytes, and the resources in
/// scope where the operator was run.
struct Page<'a, 'd> {
    doc: &'a Pdf<'d>,
    bytes: &'a [u8],
    res: &'a Resources,
}

/// The faces a string is shaped with and the caches they are loaded into.
struct Faces<'a> {
    set: &'a FaceSet,
    caches: &'a mut TextCaches,
}

fn show_text(
    page: Page<'_, '_>,
    faces: Faces<'_>,
    placed: Placed<'_>,
    bold: bool,
    target: Target<'_>,
    type3_traced: &mut std::collections::HashSet<(Oid, String)>,
    threads: usize,
) {
    let Page { doc, bytes, res } = page;
    let Faces { set: faces, caches } = faces;
    let Placed { ts, tm, ctm, colour } = placed;
    let Target { r, clip, stats } = target;
    let _g = rprof::guard(rprof::TEXT);
    let Some(font_id) = ts.font else { return };
    if ts.size == 0.0 {
        return;
    }
    // A font dictionary is read once for the page, not once per string shown.
    let t3 = caches
        .type3
        .entry(font_id)
        .or_insert_with(|| {
            stats.type3_loads += 1;
            load_type3(doc, font_id).map(std::rc::Rc::new)
        })
        .clone();
    if let Some(t3) = t3 {
        show_type3(
            Page { doc, bytes, res },
            &t3,
            Placed { ts, tm, ctm, colour },
            Target { r, clip, stats },
            type3_traced,
            font_id,
            threads,
        );
        return;
    }
    
    if bytes.len() == 2 && !caches.pre_shaped_seen.contains(&font_id) {
        let cid = ((bytes[0] as u16) << 8) | bytes[1] as u16;
        
        let loaded = caches
            .cid_fonts
            .entry(font_id)
            .or_insert_with(|| load_cid_font(doc, font_id));
        if let Some(font) = loaded.as_ref() {
            let m = mul(mul([ts.size * ts.tz, 0.0, 0.0, ts.size, 0.0, ts.ts], *tm), ctm);
            let mut sink = OutlineSink { m, upem: 1000.0, subpaths: Vec::new() };
            
            let handled = match (&font.program, &font.face, &font.cff) {
                (CidProgram::TrueType(_), Some(face), _) => {
                    
                    let gid = if face.is_cff() && face.cff_is_cid_keyed() {
                        face.gid_for_cid(u32::from(cid))
                    } else {
                        Some(cid)
                    };
                    match gid {
                        Some(g) => {
                            sink.upem = face.units_per_em() as f32;
                            face.outline(g, &mut sink);
                            true
                        }
                        None => false,
                    }
                }
                (CidProgram::Cff(b), _, Some(cff)) => match cff.gid_for_cid(u32::from(cid)) {
                    Some(gid) => {
                        sink.upem = cff.units_per_em();
                        cff.outline(gid, b, &mut sink);
                        true
                    }
                    
                    None => false,
                },
                _ => false,
            };
            
            if !sink.subpaths.is_empty() {
                paint(r, &sink.subpaths, solid(colour), clip, threads, Rule::NonZero);
                stats.glyphs += 1;
                stats.glyphs_embedded += 1;
            }
            
            if handled && caches.embedded_trace.insert(font_id) {
                eprintln!(
                    "sigha: pdf: font {} drawn from its embedded program by CID (pre-shaped text, one glyph per text object)",
                    font_id.0
                );
            }
            if handled {
                
                let w = {
                    let dec = caches.decoders.entry(font_id).or_insert_with(|| build_decoder(doc, font_id));
                    dec.glyphs(bytes).first().map_or(0.0, |(_, w)| *w)
                };
                let tx = (w / 1000.0 * ts.size + ts.tc) * ts.tz;
                tm[4] += tx * tm[0];
                tm[5] += tx * tm[1];
                return;
            }
        }
        caches.pre_shaped_seen.insert(font_id);
    }
    
    let t_decode = std::time::Instant::now();
    let (codes, cid_text) = {
        let dec = caches.decoders.entry(font_id).or_insert_with(|| build_decoder(doc, font_id));
        dec.drawn(bytes)
    };
    gsplit::add(&gsplit::DECODE_NS, t_decode);
    let shaping_text: String = match cid_text {
        Some(t) => t,
        None => codes.iter().filter_map(|(_, c, _)| *c).collect(),
    };
    
    let own = match caches.programs.entry(font_id) {
        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::hash_map::Entry::Vacant(e) => {
            e.insert(crate::pdf_text::embedded_simple_face(doc, font_id))
        }
    };
    let own_face = own.as_ref();
    
    let own_cff = match caches.simple_cff.entry(font_id) {
        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::hash_map::Entry::Vacant(e) => {
            e.insert(crate::pdf_text::embedded_simple_cff(doc, font_id))
        }
    };
    let own_cff = own_cff.as_ref();
    // A Type0 font keeps its program on its descendant font, where the simple
    // face lookup above does not look. Loading it here means the glyphs below
    // are drawn from the face the document carries; when it has none, the
    // system face further down is the fallback, and the glyph counts say so.
    let cid_font = caches
        .cid_fonts
        .entry(font_id)
        .or_insert_with(|| load_cid_font(doc, font_id))
        .as_ref();
    let cid_covers = cid_font.is_some_and(|f| {
        codes.iter().all(|(code, c, _)| *c == Some(' ') || cid_gid(f, *code).is_some())
    });

    let own_covers = own_face.is_some_and(|f| {
        let by_code = f.cmap_is_byte_indexed();
        codes.iter().all(|(code, c, _)| {
            if *c == Some(' ') {
                return true;
            }
            if by_code {
                f.glyph_index_by_code(*code).is_some()
            } else {
                c.and_then(|c| f.glyph_index(c as u32)).is_some()
            }
        })
    }) || own_cff.is_some_and(|cff| {
        codes.iter().all(|(code, c, _)| {
            *c == Some(' ')
                || cff.code_to_gid.get(*code as usize).is_some_and(|g| g.is_some())
        })
    });
    
    if !own_covers && !cid_covers && !shaping_text.is_empty() && shaping_text.chars().any(|c| c as u32 > 0x7f) {
        let mut doc_tx = 0.0f32;
        for (_, c, w) in &codes {
            doc_tx += w / 1000.0 * ts.size + ts.tc + if *c == Some(' ') { ts.tw } else { 0.0 };
        }
        doc_tx *= ts.tz;
        if show_shaped(
            &shaping_text,
            doc_tx,
            faces,
            Placed { ts, tm: &mut *tm, ctm, colour },
            Target { r: &mut *r, clip, stats: &mut *stats },
            threads,
        ) {
            return;
        }
    }
    let glyphs = codes;
    
    if std::env::var("SIGHA_TEXT_TRACE").is_ok() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static ONCE: AtomicBool = AtomicBool::new(false);
        if !ONCE.swap(true, Ordering::Relaxed) {
            eprintln!(
                "trace: font {} size {} tz {} tm {:?} glyphs {}",
                font_id.0, ts.size, ts.tz, tm, glyphs.len()
            );
            for (code, s, w) in glyphs.iter().take(20) {
                eprintln!(
                    "trace:   code {} {:?} advance-units {} -> {:.3} pt",
                    code, s, w, w / 1000.0 * ts.size
                );
            }
        }
    }
    if own_face.is_some() && caches.embedded_trace.insert(font_id) {
        eprintln!(
            "sigha: pdf: font {} drawn from its embedded TrueType program (simple font, glyph by glyph)",
            font_id.0
        );
    }
    if own_face.is_none() && own_cff.is_some() && caches.embedded_trace.insert(font_id) {
        eprintln!(
            "sigha: pdf: font {} drawn from its embedded CFF program (simple font, glyph by glyph)",
            font_id.0
        );
    }
    for (code, ch, w) in glyphs {
        let space = ch == Some(' ');
        
        let t_lookup = std::time::Instant::now();
        let by_code = own_face.is_some_and(|f| f.cmap_is_byte_indexed());
        let printable = ch.is_some_and(|c| c != ' ' && c != '\u{00a0}');
        let chosen: Option<Own<'_>> = own_face
            .and_then(|f| {
                let g = if by_code { f.glyph_index_by_code(code) } else { ch.and_then(|c| f.glyph_index(c as u32)) };
                g.map(|g| Own::Doc(f, g))
            })
            .or_else(|| {
                own_cff.and_then(|cff| {
                    cff.code_to_gid
                        .get(code as usize)
                        .copied()
                        .flatten()
                        .map(|g| Own::Cff(cff, usize::from(g)))
                })
            })
            .or_else(|| cid_font.and_then(|f| cid_gid(f, code).map(|g| Own::Cid(f, g))))
            .or_else(|| {
                ch.filter(|c| *c != ' ' && *c != '\u{00a0}')
                    .and_then(|c| faces.pick(c, bold).and_then(|f| f.glyph_index(c as u32).map(|g| Own::Sfnt(f, g))))
            });
        gsplit::add(&gsplit::LOOKUP_NS, t_lookup);
        if let Some(own) = chosen
            
            && (printable || by_code || matches!(own, Own::Cff(..) | Own::Cid(..))) {
                {
                    let m = mul(
                        mul([ts.size * ts.tz, 0.0, 0.0, ts.size, 0.0, ts.ts], *tm),
                        ctm,
                    );
                    let mut sink = OutlineSink { m, upem: 1000.0, subpaths: Vec::new() };
                    let t_outline = std::time::Instant::now();
                    match own {
                        Own::Doc(face, gid) | Own::Sfnt(face, gid) => {
                            sink.upem = face.units_per_em() as f32;
                            face.outline(gid, &mut sink);
                        }
                        Own::Cff(cff, gid) => {
                            sink.upem = cff.program.units_per_em();
                            cff.program.outline(gid, &cff.data, &mut sink);
                        }
                        Own::Cid(font, gid) => match (&font.program, &font.face, &font.cff) {
                            (CidProgram::TrueType(_), Some(face), _) => {
                                sink.upem = face.units_per_em() as f32;
                                face.outline(gid as u16, &mut sink);
                            }
                            (CidProgram::Cff(b), _, Some(cff)) => {
                                sink.upem = cff.units_per_em();
                                cff.outline(gid as usize, b, &mut sink);
                            }
                            _ => {}
                        },
                    }
                    gsplit::add(&gsplit::OUTLINE_NS, t_outline);
                    if !sink.subpaths.is_empty() {
                        paint(r, &sink.subpaths, solid(colour), clip, threads, Rule::NonZero);
                        stats.glyphs += 1;
                        if matches!(own, Own::Sfnt(..)) {
                            stats.glyphs_system += 1;
                        } else {
                            stats.glyphs_embedded += 1;
                        }
                        gsplit::GLYPHS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        let tx = (w / 1000.0 * ts.size + ts.tc + if space { ts.tw } else { 0.0 }) * ts.tz;
        tm[4] += tx * tm[0];
        tm[5] += tx * tm[1];
    }
}

fn show_shaped(
    text: &str,
    doc_tx: f32,
    faces: &FaceSet,
    placed: Placed<'_>,
    target: Target<'_>,
    threads: usize,
) -> bool {
    let Placed { ts, tm, ctm, colour } = placed;
    let Target { r, clip, stats } = target;
    let dev = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt();
    let px = ts.size * ts.tz * dev;
    if px <= 0.0 {
        return false;
    }
    let t_shape = std::time::Instant::now();
    let Some((runs, blobs, lost)) = crate::text_tex::glyph_runs(text, px, crate::text::bidi::Dir::Auto) else {
        return false;
    };
    for why in &lost {
        bump_reason(&mut stats.text_refusals, why);
    }
    gsplit::add(&gsplit::SHAPE_NS, t_shape);
    let base = mul(mul([ts.size * ts.tz, 0.0, 0.0, ts.size, 0.0, ts.ts], *tm), ctm);
    
    let shaped_total: f32 = runs.iter().flat_map(|r| r.glyphs.iter()).map(|g| g.advance).sum();
    let doc_dev = doc_tx * dev;
    let k = if shaped_total > 0.0 { doc_dev / shaped_total } else { 1.0 };
    let mut drawn = 0usize;
    let mut cache: Vec<Option<crate::text::font::Font>> = Vec::new();
    for run in &runs {
        let mut pen = 0.0f32;
        for g in &run.glyphs {
            let bytes = match blobs.get(g.font) {
                Some(b) => *b,
                None => continue,
            };
            if cache.len() <= g.font { cache.resize_with(g.font + 1, || None); }
            if cache[g.font].is_none() { cache[g.font] = crate::text::font::Font::parse(bytes).ok(); }
            let Some(face) = cache[g.font].as_ref() else { continue };
            let mut m = base;
            m[4] += pen + g.offset;
            m[5] -= g.y_off;
            let mut sink = OutlineSink { m, upem: face.units_per_em() as f32, subpaths: Vec::new() };
            face.outline(g.gid, &mut sink);
            if !sink.subpaths.is_empty() {
                paint(r, &sink.subpaths, solid(colour), clip, threads, Rule::NonZero);
                drawn += 1;
            }
            pen += g.advance * k;
        }
    }
    stats.glyphs += drawn;
    // Shaped runs are drawn from the faces this machine has, never from the
    // document's, so they count as the fallback they are.
    stats.glyphs_system += drawn;
    
    tm[4] += doc_tx * tm[0];
    tm[5] += doc_tx * tm[1];
    let _ = faces;
    drawn > 0
}

fn tj_shift(n: f32, ts: &TextState, tm: &mut [f32; 6]) {
    let tx = -n / 1000.0 * ts.size * ts.tz;
    tm[4] += tx * tm[0];
    tm[5] += tx * tm[1];
}

enum CidProgram {
    
    TrueType(Vec<u8>),
    
    Cff(Vec<u8>),
}

fn embedded_cid_program(doc: &Pdf, font_id: Oid) -> Option<CidProgram> {
    let d = acc::dict_at(doc, font_id)?;
    if d.name("Subtype")? != "Type0" {
        return None;
    }
    let arr = d.array("DescendantFonts")?;
    let cid_id = acc::oid(arr.first()?)?;
    let cid = acc::dict_at(doc, cid_id)?;
    
    if let Some(Obj::Ref(..)) = cid.get("CIDToGIDMap") {
        return None;
    }
    let fd = match cid.get("FontDescriptor")? {
        Obj::Ref(n, g) => acc::dict_at(doc, (*n, *g))?,
        Obj::Dict(x) => x.clone(),
        _ => return None,
    };
    if let Some(o) = fd.get("FontFile3") {
        let ff = acc::oid(o)?;
        let st = acc::stream_at(doc, ff)?;
        
        let subtype = st.dict.name("Subtype").map(str::to_owned).unwrap_or_default();
        return match subtype.as_str() {
            "CIDFontType0C" => Some(CidProgram::Cff(acc::data_or_raw(doc, &st))),
            
            "OpenType" => Some(CidProgram::TrueType(acc::data_or_raw(doc, &st))),
            other => {
                eprintln!(
                    "sigha: pdf: {} is a CFF CID font (FontFile3 /{}), not drawn by CID",
                    font_id.0, other
                );
                None
            }
        };
    }
    let ff = acc::oid(fd.get("FontFile2")?)?;
    let st = acc::stream_at(doc, ff)?;
    Some(CidProgram::TrueType(acc::data_or_raw(doc, &st)))
}

struct CidFont {
    program: CidProgram,
    
    face: Option<crate::text::font::Font>,
    
    cff: Option<crate::text::cff::Program>,
}

fn load_cid_font(doc: &Pdf, font_id: Oid) -> Option<CidFont> {
    let program = embedded_cid_program(doc, font_id)?;
    let (face, cff) = match &program {
        CidProgram::TrueType(b) => (crate::text::font::Font::parse(b).ok(), None),
        CidProgram::Cff(b) => (None, crate::text::cff::Program::parse(b)),
    };
    Some(CidFont { program, face, cff })
}

/// The glyph a CID selects in the program the document embeds.
fn cid_gid(font: &CidFont, cid: u32) -> Option<u32> {
    match (&font.program, &font.face, &font.cff) {
        (CidProgram::TrueType(_), Some(face), _) => {
            if face.is_cff() && face.cff_is_cid_keyed() {
                face.gid_for_cid(cid).map(u32::from)
            } else {
                Some(cid)
            }
        }
        (CidProgram::Cff(_), _, Some(cff)) => cff.gid_for_cid(cid).map(|g| g as u32),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn resolved(doc: &Pdf, o: &Obj) -> Obj {
    acc::deref(doc, o)
}

fn num_of(o: &Obj) -> Option<f32> {
    acc::num(o)
}

struct Type3 {
    matrix: [f32; 6],
    first: i64,
    widths: Vec<f32>,
    procs: std::collections::HashMap<String, Oid>,
    enc: std::collections::HashMap<i64, String>,
    /// The font dictionary's own `/Resources`, when it has one.
    resources: Option<Resources>,
}

fn load_type3(doc: &Pdf, font_id: Oid) -> Option<Type3> {
    let d = acc::dict_at(doc, font_id)?;
    if d.name("Subtype")? != "Type3" {
        return None;
    }
    let mut matrix = [0.001f32, 0.0, 0.0, 0.001, 0.0, 0.0];
    if let Some(Obj::Array(a)) = d.get("FontMatrix").map(|o| resolved(doc, o)) {
        for (i, v) in a.iter().take(6).enumerate() {
            if let Some(n) = num_of(v) {
                matrix[i] = n;
            }
        }
    }
    let first = d.get("FirstChar").and_then(|o| num_of(&resolved(doc, o))).unwrap_or(0.0) as i64;
    let widths = match d.get("Widths").map(|o| resolved(doc, o)) {
        Some(Obj::Array(a)) => a.iter().filter_map(num_of).collect::<Vec<f32>>(),
        _ => Vec::new(),
    };
    let mut procs = std::collections::HashMap::new();
    if let Some(Obj::Dict(cpd)) = d.get("CharProcs").map(|o| resolved(doc, o)) {
        for (k, v) in cpd.entries() {
            if let Some(r) = acc::oid(v) {
                procs.insert(k.to_string(), r);
            }
        }
    }
    let mut enc = std::collections::HashMap::new();
    if let Some(Obj::Dict(ed)) = d.get("Encoding").map(|o| resolved(doc, o))
        && let Some(Obj::Array(arr)) = ed.get("Differences").map(|o| resolved(doc, o)) {
            let mut code = 0i64;
            for t in &arr {
                let t = resolved(doc, t);
                if let Some(n) = num_of(&t) {
                    code = n as i64;
                } else if let Obj::Name(nm) = &t {
                    enc.insert(code, nm.clone());
                    code += 1;
                }
            }
        }
    let resources = d.get("Resources").map(|o| resources_from(doc, Some(o)));
    Some(Type3 { matrix, first, widths, procs, enc, resources })
}

const TYPE3_OPS: &[&str] = &[
    "m", "l", "c", "v", "y", "h", "re", "f", "F", "f*", "B", "B*", "b", "b*", "S", "s", "n",
    "w", "d0", "d1", "rg", "RG", "g", "G", "k", "K", "q", "Q", "cs", "CS", "sc", "scn", "SC",
    "SCN", "W", "W*", "J", "j", "M", "i", "ri",
];

fn run_type3_glyph(
    doc: &Pdf,
    proc_id: Oid,
    m: [f32; 6],
    colour: [f32; 3],
    r: &mut Raster,
    clip: Option<&ClipMask>,
    stats: &mut Stats,
    threads: usize,
    inherited: &Resources,
) -> Result<Option<f32>, String> {
    let st = match acc::stream_at(doc, proc_id) {
        Some(s) => s,
        None => return Err("missing CharProcs stream".to_string()),
    };
    // A procedure that carries its own resources uses them; otherwise it uses
    // the font's, and failing that the stream that showed the text.
    let own = st.dict.get("Resources").map(|o| resources_from(doc, Some(o)));
    let scope = own.as_ref().unwrap_or(inherited);
    let data = acc::data_or_raw(doc, &st);
    
    let toks = try_tokenize(&data).map_err(|e| e.to_string())?;
    
    for t in &toks {
        if let Tok::Op(op) = t
            && matches!(op.as_str(), "Do" | "BI" | "ID" | "EI" | "sh") {
                return Err(op.clone());
            }
    }
    for t in &toks {
        if let Tok::Op(op) = t
            && !TYPE3_OPS.contains(&op.as_str()) {
                return Err(op.clone());
            }
    }
    
    let px_per_unit = (m[0] * m[0] + m[1] * m[1]).sqrt();
    let mut subpaths: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    
    let mut all_closed = true;
    let mut start = (0.0f32, 0.0f32);
    let mut pen = (0.0f32, 0.0f32);
    let mut fill = colour;
    let mut stroke = colour;
    
    let mut fill_cs = ColourSpace::default();
    let mut stroke_cs = ColourSpace::default();
    let mut last_name: Option<String> = None;
    let mut lw = 1.0f32;
    let mut nums: Vec<f32> = Vec::new();
    let mut gs = GState::default();
    let mut painted = false;
    
    let mut local: Option<std::rc::Rc<ClipMask>> = None;
    let mut pending_clip: Option<Rule> = None;
    
    let mut declared: Option<f32> = None;
    // d1 declares the glyph uncoloured: the text state paints it, and the
    // colour operators in its description are not applied.
    let mut uncoloured = false;
    
    let mut saved: Vec<(
        GState,
        [f32; 3],
        [f32; 3],
        ColourSpace,
        ColourSpace,
        f32,
        Option<std::rc::Rc<ClipMask>>,
        Option<Rule>,
    )> = Vec::new();
    let flush = |cur: &mut Vec<(f32, f32)>, subpaths: &mut Vec<Vec<(f32, f32)>>| {
        if cur.len() > 1 {
            subpaths.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for t in &toks {
        match t {
            Tok::Num(v) => nums.push(*v),
            Tok::Name(n) => last_name = Some(n.clone()),
            Tok::Op(op) => {
                let n = |i: usize| nums.get(i).copied().unwrap_or(0.0);
                
                if pending_clip.is_some()
                    && matches!(
                        op.as_str(),
                        "f" | "F" | "f*" | "S" | "s" | "B" | "B*" | "b" | "b*" | "n"
                    )
                {
                    if local.is_none() {
                        
                        local = clip.map(|m| std::rc::Rc::new(m.clone()));
                    }
                    set_clip(
                        &mut local,
                        &subpaths,
                        r.w,
                        r.h,
                        stats,
                        pending_clip.unwrap_or(Rule::NonZero),
                    );
                    pending_clip = None;
                }
                match op.as_str() {
                    "m" => {
                        if cur.len() > 1 && (cur.first() != cur.last()) {
                            all_closed = false;
                        }
                        flush(&mut cur, &mut subpaths);
                        pen = xform(n(0), n(1), m);
                        start = pen;
                        cur.push(pen);
                    }
                    "l" => {
                        pen = xform(n(0), n(1), m);
                        cur.push(pen);
                    }
                    "c" => {
                        let p0 = pen;
                        let c1 = xform(n(0), n(1), m);
                        let c2 = xform(n(2), n(3), m);
                        let p1 = xform(n(4), n(5), m);
                        flatten_cubic(&mut cur, p0, c1, c2, p1);
                        pen = p1;
                    }
                    "v" => {
                        let p0 = pen;
                        let c2 = xform(n(0), n(1), m);
                        let p1 = xform(n(2), n(3), m);
                        flatten_cubic(&mut cur, p0, p0, c2, p1);
                        pen = p1;
                    }
                    "y" => {
                        let p0 = pen;
                        let c1 = xform(n(0), n(1), m);
                        let p1 = xform(n(2), n(3), m);
                        flatten_cubic(&mut cur, p0, c1, p1, p1);
                        pen = p1;
                    }
                    "h" => {
                        if !cur.is_empty() {
                            cur.push(start);
                            pen = start;
                            all_closed = true;
                        }
                    }
                    "re" => {
                        flush(&mut cur, &mut subpaths);
                        let (x, y, w, h) = (n(0), n(1), n(2), n(3));
                        let p = [
                            xform(x, y, m),
                            xform(x + w, y, m),
                            xform(x + w, y + h, m),
                            xform(x, y + h, m),
                        ];
                        subpaths.push(vec![p[0], p[1], p[2], p[3], p[0]]);
                        pen = xform(x, y, m);
                        start = pen;
                    }
                    "f" | "F" | "f*" => {
                        flush(&mut cur, &mut subpaths);
                        paint(
                            r,
                            &subpaths,
                            solid(fill),
                            local.as_deref().or(clip),
                            threads,
                            rule_of(op.as_str()),
                        );
                        subpaths.clear();
                        painted = true;
                    }
                    "S" | "s" => {
                        if op == "s" && !cur.is_empty() {
                            cur.push(start);
                        }
                        flush(&mut cur, &mut subpaths);
                        gs.lw = lw;
                        gs.stroke = stroke;
                        let closed = all_closed && cur.is_empty();
                        stroke_paint(r, &subpaths, closed, &gs, px_per_unit, local.as_deref().or(clip), threads);
                        subpaths.clear();
                        painted = true;
                    }
                    "B" | "B*" | "b" | "b*" => {
                        if op.starts_with('b') && !cur.is_empty() {
                            cur.push(start);
                        }
                        flush(&mut cur, &mut subpaths);
                        paint(
                            r,
                            &subpaths,
                            solid(fill),
                            local.as_deref().or(clip),
                            threads,
                            rule_of(op.as_str()),
                        );
                        gs.lw = lw;
                        gs.stroke = stroke;
                        let closed = all_closed && cur.is_empty();
                        stroke_paint(r, &subpaths, closed, &gs, px_per_unit, local.as_deref().or(clip), threads);
                        subpaths.clear();
                        painted = true;
                    }
                    "n" => {
                        subpaths.clear();
                        cur.clear();
                    }
                    "w" => lw = n(0),
                    "rg" | "g" | "k" | "RG" | "G" | "K" | "cs" | "CS" | "sc" | "scn" | "SC" | "SCN"
                        if uncoloured => {}
                    "rg" | "g" | "k" => {
                        let v = colour_of(op, &nums);
                        fill = v;
                    }
                    "RG" | "G" | "K" => {
                        let v = colour_of(op, &nums);
                        stroke = v;
                    }
                    
                    "cs" | "CS" => {
                        if let Some(name) = last_name.clone() {
                            
                            let cs = space_for(doc, &name, Some(scope), stats);
                            if let ColourSpace::Other(other) = &cs {
                                bump(stats, op);
                                bump_reason(&mut stats.colour_refused, &format!("{op} {other}"));
                            }
                            if op == "cs" {
                                fill_cs = cs;
                            } else {
                                stroke_cs = cs;
                            }
                        }
                    }
                    "sc" | "scn" | "SC" | "SCN" => {
                        let stroke_side = op.starts_with('S');
                        let (got, space) = {
                            let cs = if stroke_side { &stroke_cs } else { &fill_cs };
                            (cs.colour(&nums), cs.name().to_string())
                        };
                        match got {
                            Some(c) => {
                                if stroke_side {
                                    stroke = c;
                                } else {
                                    fill = c;
                                }
                            }
                            None => {
                                bump(stats, op);
                                bump_reason(&mut stats.colour_refused, &format!("{op} {space}"));
                            }
                        }
                    }
                    
                    "W" | "W*" => {
                        pending_clip = Some(rule_of(op.as_str()));
                        stats.clips += 1;
                    }
                    "J" => gs.cap = n(0) as u8,
                    "j" => gs.join = n(0) as u8,
                    "M" => gs.miter = n(0),
                    "q" => {
                        saved.push((
                            gs.clone(),
                            fill,
                            stroke,
                            fill_cs.clone(),
                            stroke_cs.clone(),
                            lw,
                            local.clone(),
                            pending_clip,
                        ));
                    }
                    "Q" => {
                        if let Some((g, f, s, fcs, scs, w0, c, pending)) = saved.pop() {
                            gs = g;
                            fill = f;
                            stroke = s;
                            fill_cs = fcs;
                            stroke_cs = scs;
                            lw = w0;
                            local = c;
                            pending_clip = pending;
                        }
                    }
                    
                    "d0" | "d1" => {
                        declared = nums.first().copied();
                        uncoloured = op == "d1";
                    }
                    
                    _ => bump(stats, op),
                }
                nums.clear();
            }
            _ => {}
        }
    }
    if painted {
        stats.glyphs += 1;
    }
    Ok(declared)
}

fn colour_of(op: &str, nums: &[f32]) -> [f32; 3] {
    let n = |i: usize| nums.get(i).copied().unwrap_or(0.0);
    match op {
        "rg" | "RG" => [n(0), n(1), n(2)],
        "g" | "G" => [n(0), n(0), n(0)],
        "k" | "K" => {
            let (c, m, y, k) = (n(0), n(1), n(2), n(3));
            [
                (1.0 - c) * (1.0 - k),
                (1.0 - m) * (1.0 - k),
                (1.0 - y) * (1.0 - k),
            ]
        }
        _ => [0.0, 0.0, 0.0],
    }
}

fn show_type3(
    page: Page<'_, '_>,
    t3: &Type3,
    placed: Placed<'_>,
    target: Target<'_>,
    traced: &mut std::collections::HashSet<(Oid, String)>,
    font_id: Oid,
    threads: usize,
) {
    let Page { doc, bytes, res } = page;
    let Placed { ts, tm, ctm, colour } = placed;
    let Target { r, clip, stats } = target;
    let scale = [ts.size * ts.tz, 0.0, 0.0, ts.size, 0.0, ts.ts];
    for &b in bytes {
        let code = b as i64;
        let name = t3.enc.get(&code).cloned().unwrap_or_default();
        let m = mul(mul(mul(t3.matrix, scale), *tm), ctm);
        let mut declared = None;
        if let Some(pid) = t3.procs.get(&name) {
            match run_type3_glyph(doc, *pid, m, colour, r, clip, stats, threads, t3.resources.as_ref().unwrap_or(res)) {
                Ok(w) => declared = w,
                Err(op) => {
                    // Counted, not printed: a line on stderr is invisible to
                    // anyone using the window, and a glyph that is not drawn is
                    // a piece of the page that is missing.
                    if traced.insert((font_id, name.clone())) {
                        bump_reason(
                            &mut stats.type3_glyph_refusals,
                            &format!("glyph /{name} uses the {op} operator"),
                        );
                    }
                }
            }
        }
        
        let w = t3
            .widths
            .get((code - t3.first).max(0) as usize)
            .copied()
            .or(declared)
            .unwrap_or(0.0);
        let tx = (w * t3.matrix[0] * ts.size + ts.tc) * ts.tz;
        tm[4] += tx * tm[0];
        tm[5] += tx * tm[1];
    }
}

/// One document, opened once, drawn a page at a time.
///
/// Opening used to happen inside the call that drew a page: the file was read,
/// the catalogue parsed and the faces loaded, all of it again for the next
/// page. Converting a document of n pages read the file n + 1 times and parsed
/// it n + 1 times, and on a scanned document of a few hundred pages the parse
/// is the larger half of that work.
///
/// The bytes belong to the caller. A document borrows the buffer it was opened
/// over and cannot own it without borrowing from itself, so whoever opens a Doc
/// keeps the buffer alive for as long as the Doc lives.
pub struct Doc<'a> {
    
    path: String,
    
    pdf: Pdf<'a>,
    
    pages: Vec<RawPage>,
    
    faces: FaceSet,
}

impl<'a> Doc<'a> {
    
    /// Read `bytes` as a document named `path`. `path` is only used to say
    /// which file an error is about.
    pub fn open(path: &str, bytes: &'a [u8]) -> Res<Doc<'a>> {
        let (pdf, pages) = {
            let _g = rprof::guard(rprof::PARSE);
            let pdf = Pdf::open(bytes).map_err(|e| acc::open_error(path, e))?;
            let pages = pdf.pages().map_err(|e| format!("{}: {}", path, e))?;
            (pdf, pages)
        };
        if let Some(why) = acc::unreachable_pages(&pdf, &pages) {
            return Err(format!("{}: {}", path, why));
        }
        Ok(Doc { path: path.to_string(), pdf, pages, faces: FaceSet::load() })
    }

    /// The path this document was opened from, for a message about it.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// How many pages the document holds, without opening it again.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Draw page `page`, numbered from one as the file numbers them.
    pub fn render(&self, page: usize, dpi: u32, threads: Option<usize>) -> Res<(Raster, Stats)> {
        render_with(&self.path, &self.pdf, &self.pages, &self.faces, page, dpi, threads)
    }
}

fn render_with<'a, 'd>(
    path: &str,
    doc: &'d Pdf<'a>,
    pages: &'d [RawPage],
    faces: &'d FaceSet,
    page: usize,
    dpi: u32,
    threads: Option<usize>,
) -> Res<(Raster, Stats)> {
    let threads = threads.unwrap_or_else(crate::util::raster_threads).max(1);
    let raw = page
        .checked_sub(1)
        .and_then(|i| pages.get(i))
        .ok_or_else(|| format!("{}: no page {}", path, page))?;
    
    let (mb, defaulted_media_box) = match media_box(doc, raw) {
        Some(mb) => (mb, false),
        None => (DEFAULT_MEDIABOX, true),
    };
    let scale = dpi as f32 / 72.0;
    
    let (box_w, box_h) = (mb[2] - mb[0], mb[3] - mb[1]);
    let rot = page_rotate(doc, raw);
    let (pw_pt, ph_pt) = if rot == 90 || rot == 270 { (box_h, box_w) } else { (box_w, box_h) };
    
    let pw = (pw_pt * scale).ceil().max(1.0) as u32;
    let ph = (ph_pt * scale).ceil().max(1.0) as u32;
    let content = raw.contents.clone();

    if let Some(bytes) = render_rgb_bytes(pw, ph) {
        sigha_guardmax::note(sigha_guardmax::RASTER_RENDER_BYTES, bytes);
    }
    let needed = render_rgb_bytes(pw, ph)
        .filter(|n| *n <= MAX_RENDER_BYTES)
        .ok_or_else(|| {
            format!("{}: page {} is {}x{} px at {} dpi, too large to render", path, page, pw, ph, dpi)
        })?;
    let r = Raster { w: pw, h: ph, rgb: vec![255u8; needed as usize] };
    let mut stats = Stats::default();
    stats.defaulted_media_box = defaulted_media_box;
    stats.streams_lost = raw.lost_streams;

    let base = {
        let to_origin = [1.0, 0.0, 0.0, 1.0, -mb[0], -mb[1]];
        let turn = match rot {
            90 => [0.0, -1.0, 1.0, 0.0, 0.0, box_w],
            180 => [-1.0, 0.0, 0.0, -1.0, box_w, box_h],
            270 => [0.0, 1.0, -1.0, 0.0, box_h, 0.0],
            _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        };
        let flip = [scale, 0.0, 0.0, -scale, 0.0, ph_pt * scale];
        mul(mul(to_origin, turn), flip)
    };

    let mut it = Interp {
        doc,
        r,
        threads,
        stats,
        gs: GState { ctm: base, ..Default::default() },
        gstack: Vec::new(),
        cstack: Vec::new(),
        images: std::collections::HashMap::new(),
        clip: None,
        subpaths: Vec::new(),
        cur: None,
        ops: Vec::new(),
        pending_clip: None,
        faces,
        caches: TextCaches::default(),
        type3_traced: std::collections::HashSet::new(),
        ts: TextState::default(),
        bold: false,
        tm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        tlm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        sc: (base[0] * base[0] + base[1] * base[1]).sqrt(),
        depth: 0,
        seen: std::collections::HashSet::new(),
    };
    let res = page_resources(it.doc, raw);
    it.run(&content, &res, base)?;
    it.draw_annotations(raw, base);
    if crate::stageclock::on() {
        let us = rprof::slots_us();
        for (i, name) in rprof::NAMES.iter().enumerate() {
            crate::stageclock::note(name, us[i]);
        }
    }
    if rprof::on() {
        rprof::dump(path);
    }
    rprof::reset();
    Ok((it.r, it.stats))
}

struct Interp<'a, 'd> {
    doc: &'d Pdf<'a>,
    r: Raster,
    
    threads: usize,
    stats: Stats,
    gs: GState,
    gstack: Vec<GState>,
    cstack: Vec<Option<std::rc::Rc<ClipMask>>>,
    images: ImageCache,
    clip: Option<std::rc::Rc<ClipMask>>,
    subpaths: Vec<Vec<(f32, f32)>>,
    cur: Option<(f32, f32)>,
    ops: Vec<Tok>,
    pending_clip: Option<Rule>,
    faces: &'d FaceSet,
    caches: TextCaches,
    type3_traced: std::collections::HashSet<(Oid, String)>,
    ts: TextState,
    bold: bool,
    tm: [f32; 6],
    tlm: [f32; 6],
    
    sc: f32,
    
    depth: u32,
    
    seen: std::collections::HashSet<Oid>,
}

impl<'a, 'd> Interp<'a, 'd> {
    
    fn run(&mut self, content: &[u8], res: &Resources, ctm: [f32; 6]) -> Res<()> {
        self.gs.ctm = ctm;
        self.sc = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt();
        let toks = {
            let _g = rprof::guard(rprof::TOKENIZE);
            try_tokenize(content).map_err(|e| e.to_string())?
        };
    for t in toks {
        match t {
            Tok::Op(op) => {
                match op.as_str() {
                    "BT" => {
                        self.tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                        self.tlm = self.tm;
                    }
                    "ET" => {}
                    "Tf" => {
                        let mut name: Option<String> = None;
                        let mut size: Option<f32> = None;
                        for t in self.ops.iter() {
                            match t {
                                Tok::Name(n) => name = Some(n.clone()),
                                Tok::Num(v) => size = Some(*v),
                                _ => {}
                            }
                        }
                        if let (Some(n), Some(sz)) = (name, size) {
                            self.ts.size = sz;
                            self.ts.font = res.fonts.get(&n).copied();
                            self.bold = self.ts.font.map(|f| is_bold(self.doc, f)).unwrap_or(false);
                        }
                    }
                    "TL" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.ts.tl = v[0];
                        }
                    }
                    "Tc" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.ts.tc = v[0];
                        }
                    }
                    "Tw" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.ts.tw = v[0];
                        }
                    }
                    "Tz" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.ts.tz = v[0] / 100.0;
                        }
                    }
                    "Ts" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.ts.ts = v[0];
                        }
                    }
                    "Tr" => {}
                    "Td" | "TD" => {
                        if let Some(v) = numbers(&self.ops, 2) {
                            self.tlm = mul([1.0, 0.0, 0.0, 1.0, v[0], v[1]], self.tlm);
                            self.tm = self.tlm;
                            if op == "TD" {
                                self.ts.tl = -v[1];
                            }
                        }
                    }
                    "Tm" => {
                        if let Some(v) = numbers(&self.ops, 6) {
                            self.tlm = [v[0], v[1], v[2], v[3], v[4], v[5]];
                            self.tm = self.tlm;
                        }
                    }
                    "T*" => {
                        self.tlm = mul([1.0, 0.0, 0.0, 1.0, 0.0, -self.ts.tl], self.tlm);
                        self.tm = self.tlm;
                    }
                    "Tj" => {
                        if let Some(Tok::Str(b)) = self.ops.iter().rev().find(|t| matches!(t, Tok::Str(_))) {
                            show_text(
                                Page { doc: self.doc, bytes: b, res },
                                Faces { set: self.faces, caches: &mut self.caches },
                                Placed { ts: &self.ts, tm: &mut self.tm, ctm: self.gs.ctm, colour: self.gs.fill },
                                self.bold,
                                Target { r: &mut self.r, clip: self.clip.as_deref(), stats: &mut self.stats },
                                &mut self.type3_traced,
                                self.threads,
                            );
                        }
                    }
                    "'" => {
                        self.tlm = mul([1.0, 0.0, 0.0, 1.0, 0.0, -self.ts.tl], self.tlm);
                        self.tm = self.tlm;
                        if let Some(Tok::Str(b)) = self.ops.iter().rev().find(|t| matches!(t, Tok::Str(_))) {
                            show_text(
                                Page { doc: self.doc, bytes: b, res },
                                Faces { set: self.faces, caches: &mut self.caches },
                                Placed { ts: &self.ts, tm: &mut self.tm, ctm: self.gs.ctm, colour: self.gs.fill },
                                self.bold,
                                Target { r: &mut self.r, clip: self.clip.as_deref(), stats: &mut self.stats },
                                &mut self.type3_traced,
                                self.threads,
                            );
                        }
                    }
                    "\"" => {
                        let strs: Vec<&Vec<u8>> = self.ops
                            .iter()
                            .filter_map(|t| if let Tok::Str(b) = t { Some(b) } else { None })
                            .collect();
                        let nums: Vec<f32> = self.ops
                            .iter()
                            .filter_map(|t| if let Tok::Num(v) = t { Some(*v) } else { None })
                            .collect();
                        if nums.len() >= 2 {
                            self.ts.tw = nums[0];
                            self.ts.tc = nums[1];
                        }
                        self.tlm = mul([1.0, 0.0, 0.0, 1.0, 0.0, -self.ts.tl], self.tlm);
                        self.tm = self.tlm;
                        if let Some(b) = strs.last() {
                            show_text(
                                Page { doc: self.doc, bytes: b, res },
                                Faces { set: self.faces, caches: &mut self.caches },
                                Placed { ts: &self.ts, tm: &mut self.tm, ctm: self.gs.ctm, colour: self.gs.fill },
                                self.bold,
                                Target { r: &mut self.r, clip: self.clip.as_deref(), stats: &mut self.stats },
                                &mut self.type3_traced,
                                self.threads,
                            );
                        }
                    }
                    "TJ" => {
                        if let Some(arr) = self.ops.iter().rev().find_map(|t| if let Tok::Arr(a) = t { Some(a) } else { None }) {
                            for item in arr.clone() {
                                match item {
                                    Tok::Str(b) => show_text(
                                        Page { doc: self.doc, bytes: &b, res },
                                        Faces { set: self.faces, caches: &mut self.caches },
                                        Placed { ts: &self.ts, tm: &mut self.tm, ctm: self.gs.ctm, colour: self.gs.fill },
                                        self.bold,
                                        Target { r: &mut self.r, clip: self.clip.as_deref(), stats: &mut self.stats },
                                        &mut self.type3_traced,
                                        self.threads,
                                    ),
                                    Tok::Num(v) => tj_shift(v, &self.ts, &mut self.tm),
                                    _ => {}
                                }
                            }
                        }
                    }
                    "q" => {
                        self.gstack.push(self.gs.clone());
                        self.cstack.push(self.clip.clone());
                    }
                    "Q" => {
                        if let Some(g) = self.gstack.pop() {
                            self.gs = g;
                        }
                        if let Some(c) = self.cstack.pop() {
                            self.clip = c;
                        }
                    }
                    "cm" => {
                        if let Some(v) = numbers(&self.ops, 6) {
                            self.gs.ctm = mul([v[0], v[1], v[2], v[3], v[4], v[5]], self.gs.ctm);
                        }
                    }
                    "g" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.gs.fill = [v[0], v[0], v[0]];
                        }
                    }
                    "rg" => {
                        if let Some(v) = numbers(&self.ops, 3) {
                            self.gs.fill = [v[0], v[1], v[2]];
                        }
                    }
                    "k" => {
                        if let Some(v) = numbers(&self.ops, 4) {
                            let k = v[3];
                            self.gs.fill = [
                                (1.0 - v[0]) * (1.0 - k),
                                (1.0 - v[1]) * (1.0 - k),
                                (1.0 - v[2]) * (1.0 - k),
                            ];
                        }
                    }
                    "G" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.gs.stroke = [v[0], v[0], v[0]];
                        }
                    }
                    "RG" => {
                        if let Some(v) = numbers(&self.ops, 3) {
                            self.gs.stroke = [v[0], v[1], v[2]];
                        }
                    }
                    "K" => {
                        if let Some(v) = numbers(&self.ops, 4) {
                            let k = v[3];
                            self.gs.stroke = [
                                (1.0 - v[0]) * (1.0 - k),
                                (1.0 - v[1]) * (1.0 - k),
                                (1.0 - v[2]) * (1.0 - k),
                            ];
                        }
                    }
                    
                    "cs" | "CS" => {
                        let name = self.ops.iter().rev().find_map(|t| match t {
                            Tok::Name(n) => Some(n.clone()),
                            _ => { sigha_base::law!(catchall); None },
                        });
                        if let Some(name) = name {
                            let cs = space_for(self.doc, &name, Some(res), &mut self.stats);
                            if let ColourSpace::Other(other) = &cs {
                                bump(&mut self.stats, &op);
                                bump_reason(&mut self.stats.colour_refused, &format!("{op} {other}"));
                            }
                            if op == "cs" {
                                self.gs.fill_cs = cs;
                            } else {
                                self.gs.stroke_cs = cs;
                            }
                        }
                    }
                    "sc" | "scn" | "SC" | "SCN" => {
                        let nums: Vec<f32> = self
                            .ops
                            .iter()
                            .filter_map(|t| match t {
                                Tok::Num(v) => Some(*v),
                                _ => { sigha_base::law!(catchall); None },
                            })
                            .collect();
                        let stroke_side = op.starts_with('S');
                        let (got, space) = {
                            let cs = if stroke_side { &self.gs.stroke_cs } else { &self.gs.fill_cs };
                            (cs.colour(&nums), cs.name().to_string())
                        };
                        match got {
                            Some(c) => {
                                if stroke_side {
                                    self.gs.stroke = c;
                                } else {
                                    self.gs.fill = c;
                                }
                            }
                            None => {
                                bump(&mut self.stats, &op);
                                bump_reason(&mut self.stats.colour_refused, &format!("{op} {space}"));
                            }
                        }
                    }
                    "w" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.gs.lw = v[0];
                        }
                    }
                    "J" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.gs.cap = v[0] as u8;
                        }
                    }
                    "j" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.gs.join = v[0] as u8;
                        }
                    }
                    "M" => {
                        if let Some(v) = numbers(&self.ops, 1) {
                            self.gs.miter = v[0];
                        }
                    }
                    "d" => {
                        let mut arr: Vec<f32> = Vec::new();
                        let mut phase = 0.0f32;
                        for t in self.ops.iter() {
                            match t {
                                Tok::Arr(a) => {
                                    for o in a {
                                        if let Tok::Num(v) = o {
                                            arr.push(*v);
                                        }
                                    }
                                }
                                Tok::Num(v)
                                    if phase == 0.0 => {
                                        phase = *v;
                                    }
                                _ => {}
                            }
                        }
                        self.gs.dash = if arr.is_empty() || arr.iter().all(|&v| v <= 0.0) {
                            None
                        } else {
                            Some((std::rc::Rc::new(arr), phase))
                        };
                    }
                    "re" => {
                        if let Some(v) = numbers(&self.ops, 4) {
                            let (x, y, w, h) = (v[0], v[1], v[2], v[3]);
                            let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
                                .map(|(px, py)| xform(px, py, self.gs.ctm))
                                .to_vec();
                            self.subpaths.push(pts);
                            self.cur = None;
                        }
                    }
                    "m" => {
                        if let Some(v) = numbers(&self.ops, 2) {
                            let p = xform(v[0], v[1], self.gs.ctm);
                            self.subpaths.push(vec![p]);
                            self.cur = Some(p);
                        }
                    }
                    "l" => {
                        if let Some(v) = numbers(&self.ops, 2) {
                            let p = xform(v[0], v[1], self.gs.ctm);
                            match self.subpaths.last_mut() {
                                Some(s) => s.push(p),
                                None => self.subpaths.push(vec![p]),
                            }
                            self.cur = Some(p);
                        }
                    }
                    "c" | "v" | "y" => {
                        let n = if op == "c" { 6 } else { 4 };
                        if let Some(v) = numbers(&self.ops, n) {
                            let p0 = self.cur.unwrap_or_else(|| xform(v[0], v[1], self.gs.ctm));
                            let (c1, c2, p1) = match op.as_str() {
                                "c" => (
                                    xform(v[0], v[1], self.gs.ctm),
                                    xform(v[2], v[3], self.gs.ctm),
                                    xform(v[4], v[5], self.gs.ctm),
                                ),
                                "v" => (p0, xform(v[0], v[1], self.gs.ctm), xform(v[2], v[3], self.gs.ctm)),
                                // "y" carries one control point, and it is the end point: c2 and p1
                                // are the same point on purpose, not a call pasted twice.
                                _ => (
                                    xform(v[0], v[1], self.gs.ctm),
                                    xform(v[2], v[3], self.gs.ctm),
                                    xform(v[2], v[3], self.gs.ctm),
                                ),
                            };
                            if let Some(s) = self.subpaths.last_mut() {
                                flatten_cubic(s, p0, c1, c2, p1);
                            }
                            self.cur = Some(p1);
                        }
                    }
                    "h" => {
                        close_last(&mut self.subpaths);
                    }
                    "W" | "W*" => {
                        self.pending_clip = Some(rule_of(op.as_str()));
                        self.stats.clips += 1;
                    }
                    "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" => {
                        let closing = op.starts_with('b');
                        if closing {
                            close_all(&mut self.subpaths);
                        }
                        let do_fill = op.starts_with('f') || op.starts_with('B');
                        let do_stroke = op.starts_with('S') || op.starts_with('s') || op.starts_with('B') || closing;
                        if let Some(rule) = self.pending_clip {
                            set_clip(
                                &mut self.clip,
                                &self.subpaths,
                                self.r.w,
                                self.r.h,
                                &mut self.stats,
                                rule,
                            );
                            self.pending_clip = None;
                        } else {
                            if do_fill {
                                paint(
                                    &mut self.r,
                                    &self.subpaths,
                                    solid(self.gs.fill),
                                    self.clip.as_deref(),
                                    self.threads,
                                    rule_of(op.as_str()),
                                );
                                self.stats.fills += 1;
                            }
                            if do_stroke {
                                stroke_paint(&mut self.r, &self.subpaths, closing, &self.gs, self.sc, self.clip.as_deref(), self.threads);
                                self.stats.strokes += 1;
                            }
                        }
                        self.subpaths.clear();
                        self.cur = None;
                    }
                    "S" | "s" => {
                        let closing = op == "s";
                        if closing {
                            close_all(&mut self.subpaths);
                        }
                        if let Some(rule) = self.pending_clip {
                            set_clip(
                                &mut self.clip,
                                &self.subpaths,
                                self.r.w,
                                self.r.h,
                                &mut self.stats,
                                rule,
                            );
                            self.pending_clip = None;
                        } else {
                            stroke_paint(&mut self.r, &self.subpaths, closing, &self.gs, self.sc, self.clip.as_deref(), self.threads);
                            self.stats.strokes += 1;
                        }
                        self.subpaths.clear();
                        self.cur = None;
                    }
                    "n" => {
                        if let Some(rule) = self.pending_clip {
                            set_clip(
                                &mut self.clip,
                                &self.subpaths,
                                self.r.w,
                                self.r.h,
                                &mut self.stats,
                                rule,
                            );
                            self.pending_clip = None;
                        }
                        self.subpaths.clear();
                        self.cur = None;
                    }
                    "sh" => {
                        let mut name: Option<String> = None;
                        for t in self.ops.iter() {
                            if let Tok::Name(n) = t {
                                name = Some(n.clone());
                            }
                        }
                        let target = name.as_deref().and_then(|n| res.shadings.get(n).copied());
                        let painted = match target {
                            Some(oid) => paint_shading(
                                self.doc,
                                oid,
                                self.gs.ctm,
                                self.clip.as_deref(),
                                &mut self.r,
                                &mut self.stats,
                                self.threads,
                            ),
                            None => false,
                        };
                        if !painted {
                            bump(&mut self.stats, &op);
                        }
                    }
                    "Do" => {
                        let mut name: Option<String> = None;
                        for t in self.ops.iter() {
                            if let Tok::Name(n) = t {
                                name = Some(n.clone());
                            }
                        }
                        let target = name.as_deref().and_then(|n| res.xobjects.get(n).copied());
                        let painted = match target {
                            
                            Some(oid) if is_form(self.doc, oid) => self.draw_form(oid),
                            Some(oid) => paint_image(self.doc, oid, &mut self.images, self.gs.ctm, self.gs.fill, self.clip.as_deref(), &mut self.r, &mut self.stats, self.threads),
                            None => false,
                        };
                        if !painted {
                            bump(&mut self.stats, &op);
                            
                            if let Some(oid) = target
                                && let Some(why) = refusal_of(self.doc, oid) {
                                    bump_reason(&mut self.stats.image_refusals, why);
                                }
                        }
                    }
                    _ => bump(&mut self.stats, &op),
                }
                self.ops.clear();
            }
            other => self.ops.push(other),
        }
    }
        Ok(())
    }

    fn draw_form(&mut self, oid: Oid) -> bool {
        sigha_guardmax::note(sigha_guardmax::PDF_FORM_DEPTH, self.depth as u64);
        if self.depth as usize >= sigha_formats::pdf_text::MAX_FORM_DEPTH || self.seen.contains(&oid) {
            return false;
        }
        let Some(stream) = acc::stream_at(self.doc, oid) else { return false };
        let d = stream.dict.clone();
        let matrix = matrix_of(&d);
        let res = d.get("Resources");
        
        let ctm = mul(matrix, self.gs.ctm);
        let saved_gs = self.gs.clone();
        let saved_clip = self.clip.clone();
        
        if let Some(Obj::Array(a)) = d.get("BBox") {
            let v: Vec<f32> = a.iter().filter_map(num_of).collect();
            if v.len() == 4 {
                let (x0, y0) = (v[0].min(v[2]), v[1].min(v[3]));
                let (x1, y1) = (v[0].max(v[2]), v[1].max(v[3]));
                let pts: Vec<(f32, f32)> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
                    .iter()
                    .map(|&(x, y)| xform(x, y, ctm))
                    .collect();
                
                let mut scratch = Stats::default();
                set_clip(&mut self.clip, &[pts], self.r.w, self.r.h, &mut scratch, Rule::NonZero);
            }
        }
        self.depth += 1;
        self.seen.insert(oid);
        let ok = self.run_stream(&stream, res, ctm).is_ok();
        self.seen.remove(&oid);
        self.depth -= 1;
        self.gs = saved_gs;
        self.clip = saved_clip;
        ok
    }

    fn run_stream(&mut self, stream: &sigha_formats::pdf::Stream, res: Option<&Obj>, ctm: [f32; 6]) -> Res<()> {
        let bytes = self.doc.decode_stream(stream).map_err(|e| e.to_string())?;
        let res = resources_from(self.doc, res);
        self.run(&bytes, &res, ctm)
    }

    fn clip_to_box(&mut self, d: &sigha_formats::pdf::Dict, key: &str, ctm: [f32; 6]) {
        let Some(b) = rect_of(d, key) else { return };
        let pts: Vec<(f32, f32)> = [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])]
            .iter()
            .map(|&(x, y)| xform(x, y, ctm))
            .collect();
        
        let mut scratch = Stats::default();
        set_clip(&mut self.clip, &[pts], self.r.w, self.r.h, &mut scratch, Rule::NonZero);
    }

    fn draw_annotations(&mut self, page: &RawPage, base: [f32; 6]) {
        let Some(annots) = page.dict.get("Annots") else { return };
        let Obj::Array(list) = acc::deref(self.doc, annots) else { return };
        for a in list.iter() {
            let Some(d) = acc::deref_dict(self.doc, a) else { continue };
            let flags = d.int("F").unwrap_or(0);
            if flags & 2 != 0 || flags & 32 != 0 {
                continue;
            }
            let Some(rect) = rect_of_deref(self.doc, &d, "Rect") else {
                self.stats.annotation_refs_refused += 1;
                continue;
            };
            if rect[2] <= rect[0] || rect[3] <= rect[1] {
                continue;
            }
            let Some(ap) = d.get("AP").and_then(|o| acc::deref_dict(self.doc, o)) else { continue };
            let Some(n) = ap.get("N") else { continue };
            
            let oid = match n {
                Obj::Ref(..) => match acc::deref(self.doc, n) {
                    Obj::Dict(nd) => match d.name("AS") {
                        Some(state) => nd.get(state).and_then(acc::oid),
                        None => None,
                    },
                    _ => acc::oid(n),
                },
                Obj::Dict(nd) => match d.name("AS") {
                    Some(state) => nd.get(state).and_then(acc::oid),
                    None => None,
                },
                other => acc::oid(other),
            };
            let Some(oid) = oid else {
                self.stats.annotation_refs_refused += 1;
                continue;
            };
            let Some(stream) = acc::stream_at(self.doc, oid) else { continue };
            let sd = stream.dict.clone();
            let Some(bbox) = rect_of_deref(self.doc, &sd, "BBox") else {
                self.stats.annotation_refs_refused += 1;
                continue;
            };
            let matrix = matrix_of(&sd);
            
            let mut upright: Option<(f32, f32, f32, f32)> = None;
            let ctm = if flags & 16 != 0 {
                let (tx0, ty0, tx1, ty1) = matrixed_box(bbox, matrix);
                let (bw, bh) = (tx1 - tx0, ty1 - ty0);
                if !(bw > 0.0 && bh > 0.0) {
                    continue;
                }
                let s_dev = (base[0] * base[0] + base[1] * base[1]).sqrt();
                let (dx, dy) = xform(rect[0], rect[3], base);
                let (w, h) = ((rect[2] - rect[0]) * s_dev, (rect[3] - rect[1]) * s_dev);
                
                let (sx, sy) = (w / bw, -h / bh);
                upright = Some((dx, dy, w, h));
                mul(matrix, [sx, 0.0, 0.0, sy, dx - tx0 * sx, dy - ty1 * sy])
            } else {
                let Some(a_to_rect) = bbox_to_rect(bbox, matrix, rect) else { continue };
                
                mul(mul(matrix, a_to_rect), base)
            };
            let res = sd.get("Resources").or_else(|| page.dict.get("Resources"));
            let saved_gs = self.gs.clone();
            let saved_clip = self.clip.clone();
            let saved_ts = self.ts.clone();
            let (saved_tm, saved_tlm, saved_bold) = (self.tm, self.tlm, self.bold);
            self.gs.ctm = ctm;
            self.sc = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt();
            match upright {
                
                Some((dx, dy, w, h)) => {
                    let mut scratch = Stats::default();
                    let pts = vec![(dx, dy), (dx + w, dy), (dx + w, dy + h), (dx, dy + h)];
                    set_clip(&mut self.clip, &[pts], self.r.w, self.r.h, &mut scratch, Rule::NonZero);
                }
                None => self.clip_to_box(&d, "Rect", base),
            }
            match self.run_stream(&stream, res, ctm) {
                Ok(()) => self.stats.annotation_streams += 1,
                
                Err(_) => self.stats.annotation_streams_refused += 1,
            }
            self.gs = saved_gs;
            self.clip = saved_clip;
            self.ts = saved_ts;
            self.tm = saved_tm;
            self.tlm = saved_tlm;
            self.bold = saved_bold;
        }
    }
}

fn close_last(subpaths: &mut [Vec<(f32, f32)>]) {
    if let Some(s) = subpaths.last_mut()
        && let (Some(&first), Some(&last)) = (s.first(), s.last())
            && first != last {
                s.push(first);
            }
}

fn close_all(subpaths: &mut [Vec<(f32, f32)>]) {
    for s in subpaths.iter_mut() {
        if let (Some(&first), Some(&last)) = (s.first(), s.last())
            && first != last {
                s.push(first);
            }
    }
}

fn stroke_paint(
    r: &mut Raster,
    subpaths: &[Vec<(f32, f32)>],
    closed: bool,
    gs: &GState,
    sc: f32,
    clip: Option<&ClipMask>,
    threads: usize,
) {
    let mut outline: Vec<Vec<(f32, f32)>> = Vec::new();
    
    let w = if gs.lw <= 0.0 { 0.4 } else { gs.lw * sc };
    let d = gs.dash.as_ref().map(|(a, p)| {
        (a.iter().map(|v| v * sc).collect::<Vec<f32>>(), p * sc)
    });
    stroke_subpaths(
        subpaths,
        closed,
        w,
        gs.cap,
        gs.join,
        gs.miter,
        d.as_ref(),
        &mut outline,
    );
    paint(r, &outline, solid(gs.stroke), clip, threads, Rule::NonZero);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipMask {
    
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    
    data: Vec<u8>,
}

impl ClipMask {
    
    fn row(&self, y: u32) -> &[u8] {
        let width = (self.x1 - self.x0) as usize;
        let start = ((y - self.y0) as usize) * width;
        &self.data[start..start + width]
    }

    pub fn sample(&self, x: u32, y: u32) -> u8 {
        if x < self.x0 || x >= self.x1 || y < self.y0 || y >= self.y1 {
            return 0;
        }
        self.row(y)[(x - self.x0) as usize]
    }

    pub fn area(&self) -> usize {
        ((self.x1 - self.x0) as usize) * ((self.y1 - self.y0) as usize)
    }

    fn nothing(x0: u32, y0: u32) -> ClipMask {
        ClipMask { x0, y0, x1: x0, y1: y0, data: Vec::new() }
    }
}

fn rule_of(op: &str) -> Rule {
    match op {
        "f*" | "B*" | "b*" | "W*" => Rule::EvenOdd,
        _ => Rule::NonZero,
    }
}

fn paint(
    r: &mut Raster,
    subpaths: &[Vec<(f32, f32)>],
    colour: impl Fn(u32, u32) -> [u8; 3] + Sync,
    clip: Option<&ClipMask>,
    threads: usize,
    rule: Rule,
) {
    let _g = rprof::guard(rprof::FILL);
    if subpaths.is_empty() {
        return;
    }
    let refs: Vec<&[(f32, f32)]> = subpaths.iter().map(|s| s.as_slice()).collect();
    let t_edges = std::time::Instant::now();
    let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
    gsplit::add(&gsplit::EDGES_NS, t_edges);
    let t_cover = std::time::Instant::now();
    let cov = fill_edges_bbox_rule(&edges, r.w, r.h, 0.0, 0.0, rule);
    gsplit::add(&gsplit::COVER_NS, t_cover);
    let t_blend = std::time::Instant::now();
    let w = r.w;
    let _ = in_row_bands(r, cov.y, cov.y + cov.h, threads, |ya, yb, band| {
        for y in ya..yb {
            
            let row = (y - cov.y) as usize;
            
            let mask = match clip {
                None => None,
                Some(m) => {
                    if y < m.y0 || y >= m.y1 {
                        continue;
                    }
                    Some((m.x0, m.x1, m.row(y)))
                }
            };
            for col in 0..cov.w {
                let c = cov.data[row * cov.w as usize + col as usize];
                if c == 0 {
                    continue;
                }
                let x = cov.x + col;
                let i = ((y - ya) as usize * w as usize + x as usize) * 3;
                let mut a = c as u32;
                if let Some((mx0, mx1, mrow)) = mask {
                    if x < mx0 || x >= mx1 {
                        continue;
                    }
                    
                    a = (a * mrow[(x - mx0) as usize] as u32 + 127) / 255;
                    if a == 0 {
                        continue;
                    }
                }
                let inv = 255 - a;
                
                let [cr, cg, cb] = colour(x, y);
                band[i] = ((cr as u32 * a + band[i] as u32 * inv + 127) / 255) as u8;
                band[i + 1] = ((cg as u32 * a + band[i + 1] as u32 * inv + 127) / 255) as u8;
                band[i + 2] = ((cb as u32 * a + band[i + 2] as u32 * inv + 127) / 255) as u8;
            }
        }
    });
    gsplit::add(&gsplit::BLEND_NS, t_blend);
}

fn solid(colour: [f32; 3]) -> impl Fn(u32, u32) -> [u8; 3] {
    let b = [
        (colour[0] * 255.0).round().clamp(0.0, 255.0) as u8,
        (colour[1] * 255.0).round().clamp(0.0, 255.0) as u8,
        (colour[2] * 255.0).round().clamp(0.0, 255.0) as u8,
    ];
    move |_, _| b
}

fn axis_rect(subpaths: &[Vec<(f32, f32)>]) -> Option<(f32, f32, f32, f32)> {
    if subpaths.len() != 1 {
        return None;
    }
    let sp = &subpaths[0];
    if sp.len() != 4 && sp.len() != 5 {
        return None;
    }
    let (mut minx, mut miny) = (f32::INFINITY, f32::INFINITY);
    let (mut maxx, mut maxy) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &(x, y) in sp.iter() {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        minx = minx.min(x);
        miny = miny.min(y);
        maxx = maxx.max(x);
        maxy = maxy.max(y);
    }
    if maxx <= minx || maxy <= miny {
        return None;
    }
    
    for i in 0..4 {
        let (ax, ay) = sp[i];
        let (bx, by) = sp[(i + 1) % 4];
        let dx = (ax - bx).abs() < 1e-3;
        let dy = (ay - by).abs() < 1e-3;
        if dx == dy {
            return None;
        }
    }
    
    for &(x, y) in sp.iter() {
        let on_x = (x - minx).abs() < 1e-3 || (x - maxx).abs() < 1e-3;
        let on_y = (y - miny).abs() < 1e-3 || (y - maxy).abs() < 1e-3;
        if !(on_x && on_y) {
            return None;
        }
    }
    
    Some((minx, miny, maxx, maxy))
}

fn set_clip(
    clip: &mut Option<std::rc::Rc<ClipMask>>,
    subpaths: &[Vec<(f32, f32)>],
    w: u32,
    h: u32,
    stats: &mut Stats,
    rule: Rule,
) {
    let _g = rprof::guard(rprof::CLIP);
    if subpaths.is_empty() {
        return;
    }
    
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for sp in subpaths {
        for &(x, y) in sp {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return;
    }
    let bx0 = x0.floor().max(0.0).min(w as f32) as u32;
    let by0 = y0.floor().max(0.0).min(h as f32) as u32;
    let bx1 = x1.ceil().max(0.0).min(w as f32) as u32;
    let by1 = y1.ceil().max(0.0).min(h as f32) as u32;
    
    let (rx0, ry0, rx1, ry1) = match clip.as_deref() {
        Some(m) => (bx0.max(m.x0), by0.max(m.y0), bx1.min(m.x1), by1.min(m.y1)),
        None => (bx0, by0, bx1, by1),
    };
    let (bw, bh) = (rx1.saturating_sub(rx0), ry1.saturating_sub(ry0));
    stats.clip_pixels += (bw as usize) * (bh as usize);
    if bw == 0 || bh == 0 {
        *clip = Some(std::rc::Rc::new(ClipMask::nothing(rx0, ry0)));
        return;
    }
    let mut data = if let Some((qx0, qy0, qx1, qy1)) = axis_rect(subpaths) {
        // One rectangle: its coverage is its two edges multiplied, not swept.
        // The rectangle is a rectangle whether or not its edges fall on a
        // pixel, so the fractional ones take this path too - a page whose clip
        // is 0.0076 of a pixel wide of the grid is still a page-sized clip, and
        // sweeping it cost 415 ms of a 472 ms page.
        if rprof::on() {
            eprintln!("clip rect {qx0},{qy0} -> {qx1},{qy1} on {w}x{h}");
        }
        fill_rect_rule(
            qx0 - rx0 as f32,
            qy0 - ry0 as f32,
            qx1 - rx0 as f32,
            qy1 - ry0 as f32,
            bw,
            bh,
        )
    } else {
        let refs: Vec<&[(f32, f32)]> = subpaths.iter().map(|s| s.as_slice()).collect();
        
        let edges = poly_edges(&refs, 1.0, -(rx0 as f32), -(ry0 as f32));
        fill_edges_rule(&edges, bw, bh, 0.0, 0.0, rule)
    };
    if let Some(m) = clip.as_deref() {
        
        for y in ry0..ry1 {
            let row = ((y - ry0) * bw) as usize;
            let mrow = m.row(y);
            for x in rx0..rx1 {
                let i = row + (x - rx0) as usize;
                let old = mrow[(x - m.x0) as usize];
                if old < data[i] {
                    data[i] = old;
                }
            }
        }
    }
    *clip = Some(std::rc::Rc::new(ClipMask { x0: rx0, y0: ry0, x1: rx1, y1: ry1, data }));
}

#[derive(Default, Debug, Clone, Copy)]
pub struct MismatchSplit {
    
    pub interior: u64,
    
    pub edge: u64,
    
    pub missing: u64,
    
    pub extra: u64,
    
    pub colour: u64,
    pub bbox: (u32, u32, u32, u32),
    
    pub size: Option<(u32, u32, u32, u32)>,
    
    pub worst: (u8, u32, u32, [u8; 3], [u8; 3]),
}

pub fn mismatch_split(ours: &Raster, reference: &[u8], ref_w: u32, ref_h: u32) -> MismatchSplit {
    
    if ours.w != ref_w || ours.h != ref_h {
        return MismatchSplit { size: Some((ours.w, ours.h, ref_w, ref_h)), ..Default::default() };
    }
    let mut out = MismatchSplit { bbox: (u32::MAX, u32::MAX, 0, 0), ..Default::default() };
    let (w, h) = (ours.w.min(ref_w), ours.h.min(ref_h));
    let rp = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * ref_w + x) * 3) as usize;
        [reference[i], reference[i + 1], reference[i + 2]]
    };
    let mut worst = (0u8, 0u32, 0u32, [0u8; 3], [0u8; 3]);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * ours.w + x) * 3) as usize;
            let ours_px = [ours.rgb[i], ours.rgb[i + 1], ours.rgb[i + 2]];
            let theirs = rp(x, y);
            let mut d = 0u8;
            for c in 0..3 {
                d = d.max((ours_px[c] as i32 - theirs[c] as i32).unsigned_abs() as u8);
            }
            if d <= 32 {
                continue;
            }
            let flat = x > 0 && y > 0 && x + 1 < w && y + 1 < h && (-1i32..=1).all(|dy| {
                (-1i32..=1).all(|dx| {
                    let p = rp((x as i32 + dx) as u32, (y as i32 + dy) as u32);
                    p.iter().zip(theirs.iter()).all(|(a, b)| (*a as i32 - *b as i32).abs() <= 2)
                })
            });
            if !flat {
                out.edge += 1;
                continue;
            }
            out.interior += 1;
            let white = |p: [u8; 3]| p == [255, 255, 255];
            if white(ours_px) && !white(theirs) {
                out.missing += 1;
            } else if white(theirs) && !white(ours_px) {
                out.extra += 1;
            } else {
                out.colour += 1;
            }
            out.bbox = (out.bbox.0.min(x), out.bbox.1.min(y), out.bbox.2.max(x), out.bbox.3.max(y));
            if d > worst.0 {
                worst = (d, x, y, ours_px, theirs);
            }
        }
    }
    out.worst = worst;
    out
}

pub fn write_png(r: &Raster, out: &str) -> Res<()> {
    let pix = crate::pix::Rgb8::from_raw(r.w, r.h, r.rgb.clone()).ok_or("bad raster size")?;
    crate::png_write::save(&crate::pix::Pix::Rgb8(pix), out)
}

fn is_form(doc: &Pdf, oid: Oid) -> bool {
    acc::stream_at(doc, oid).map(|s| s.dict.name("Subtype") == Some("Form")).unwrap_or(false)
}

fn rect_of_deref(doc: &Pdf, d: &sigha_formats::pdf::Dict, key: &str) -> Option<[f32; 4]> {
    let arr = d.get(key)?;
    let Obj::Array(a) = acc::deref(doc, arr) else { return None };
    let v: Vec<f32> = a.iter().filter_map(|o| acc::num(&acc::deref(doc, o))).collect();
    if v.len() != 4 {
        return None;
    }
    Some([v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

fn rect_of(d: &sigha_formats::pdf::Dict, key: &str) -> Option<[f32; 4]> {
    let Some(Obj::Array(a)) = d.get(key) else { return None };
    let v: Vec<f32> = a.iter().filter_map(num_of).collect();
    if v.len() != 4 {
        return None;
    }
    Some([v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

fn matrix_of(d: &sigha_formats::pdf::Dict) -> [f32; 6] {
    let Some(Obj::Array(a)) = d.get("Matrix") else { return [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    let v: Vec<f32> = a.iter().filter_map(num_of).collect();
    if v.len() == 6 {
        [v[0], v[1], v[2], v[3], v[4], v[5]]
    } else {
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    }
}

fn matrixed_box(bbox: [f32; 4], matrix: [f32; 6]) -> (f32, f32, f32, f32) {
    let mut tx0 = f32::INFINITY;
    let mut ty0 = f32::INFINITY;
    let mut tx1 = f32::NEG_INFINITY;
    let mut ty1 = f32::NEG_INFINITY;
    for (x, y) in [(bbox[0], bbox[1]), (bbox[2], bbox[1]), (bbox[2], bbox[3]), (bbox[0], bbox[3])] {
        let (px, py) = xform(x, y, matrix);
        tx0 = tx0.min(px);
        ty0 = ty0.min(py);
        tx1 = tx1.max(px);
        ty1 = ty1.max(py);
    }
    (tx0, ty0, tx1, ty1)
}

fn bbox_to_rect(bbox: [f32; 4], matrix: [f32; 6], rect: [f32; 4]) -> Option<[f32; 6]> {
    
    let (tx0, ty0, tx1, ty1) = matrixed_box(bbox, matrix);
    let (tw, th) = (tx1 - tx0, ty1 - ty0);
    if !(tw > 0.0 && th > 0.0) {
        return None;
    }
    let sx = (rect[2] - rect[0]) / tw;
    let sy = (rect[3] - rect[1]) / th;
    Some([sx, 0.0, 0.0, sy, rect[0] - tx0 * sx, rect[1] - ty0 * sy])
}

fn refusal_of(doc: &Pdf, oid: Oid) -> Option<&'static str> {
    let stream = acc::stream_at(doc, oid)?;
    let d = &stream.dict;
    let last = match d.get("Filter") {
        Some(Obj::Name(n)) => n.clone(),
        Some(Obj::Array(a)) => a.iter().filter_map(acc::name_str).map(String::from).next_back().unwrap_or_default(),
        _ => String::new(),
    };
    image_refusal_reason(&last)
}

fn bump_reason(v: &mut Vec<(String, usize)>, why: &str) {
    if let Some(e) = v.iter_mut().find(|(o, _)| o == why) {
        e.1 += 1;
    } else {
        v.push((why.to_string(), 1));
    }
}

fn bump(stats: &mut Stats, op: &str) {
    if let Some(e) = stats.ignored_ops.iter_mut().find(|(o, _)| o == op) {
        e.1 += 1;
    } else {
        stats.ignored_ops.push((op.to_string(), 1));
    }
}

#[cfg(test)]
mod face_cache_tests {
    use super::*;

    // The window opens one document after another, and every open asks the PDF
    // path for the same four faces. Before the process-level cache each open
    // parsed them again; this pins the answer: the second open is served the
    // first one's parse, face for face, rather than an equal-looking copy.
    #[test]
    fn a_second_open_is_served_the_first_opens_faces() {
        let p0 = crate::text::font_cache::parses();
        let first = FaceSet::load();
        let p1 = crate::text::font_cache::parses();
        let second = FaceSet::load();
        let p2 = crate::text::font_cache::parses();
        assert!(!first.faces.is_empty(), "this machine has no face to open");
        assert_eq!(second.faces.len(), first.faces.len(), "the same faces come back");
        // The message says which of the two ways sharing can fail, because they look
        // identical from here and they are fixed in different places: the second load
        // either missed the cache - its key differed, so the bytes it was given
        // differed - or it hit the cache and was handed a different `Arc` than the
        // first load got, which means the entry was replaced underneath it.
        let second_parsed = p2 > p1;
        let how = if second_parsed {
            "the second load missed the cache, so the two opens were given different bytes for one slot"
        } else {
            "the second load hit the cache and was handed a different Arc, so the entry was replaced"
        };
        for (a, b) in first.faces.iter().zip(second.faces.iter()) {
            assert_eq!(a.0, b.0);
            assert_eq!(a.1, b.1);
            assert!(
                std::sync::Arc::ptr_eq(&a.2, &b.2),
                "the second open parsed the face again instead of sharing it: parses {p0} -> {p1} -> {p2}; {how}"
            );
        }
    }

    // The measurement, not the assertion: run it alone with --nocapture and it
    // prints what the cache saved over a number of opens.
    #[test]
    fn the_cache_saves_the_parses_of_every_open_after_the_first() {
        const OPENS: usize = 200;
        crate::text::font_cache::reset_counters();
        let mut faces = 0;
        for _ in 0..OPENS {
            faces = FaceSet::load().faces.len();
        }
        if faces == 0 {
            return;
        }
        println!(
            "face cache: {OPENS} opens, {faces} faces each, {} parses, {} lookups",
            crate::text::font_cache::parses(),
            crate::text::font_cache::lookups()
        );
    }
}
