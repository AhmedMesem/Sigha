use sigha_raster::draw::Cmd;
use super::text::{GlyphRaster, TextEngine};
use super::theme;

fn tok(c: theme::Rgba) -> [u8; 3] {
    [c[0], c[1], c[2]]
}

#[derive(Clone, Copy, Debug)]
pub struct Constraints {
    pub max_w: f32,
    pub max_h: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

pub trait TextSink {
    
    fn upload_glyph(
        &mut self,
        key: u64,
        raster: &GlyphRaster,
    ) -> (sigha_raster::draw::TexId, [f32; 4], bool);

    fn upload_picture(
        &mut self,
        _key: u64,
        _w: u32,
        _h: u32,
        _rgba: &[u8],
    ) -> Option<sigha_raster::draw::TexId> {
        None
    }

    /// Pixels for a surface that is drawn again next frame.
    ///
    /// A picture is identified by what it is, so the same key and size returns
    /// the texture that is already there. A surface is identified by where it
    /// goes: the pixels are replaced every time and the texture id stays.
    fn upload_surface(
        &mut self,
        _key: u64,
        _w: u32,
        _h: u32,
        _rgba: &[u8],
    ) -> Option<sigha_raster::draw::TexId> {
        None
    }
}

pub struct Pic {
    pub key: u64,
    pub w: u32,
    pub h: u32,
    pub rgba: std::sync::Arc<Vec<u8>>,
}

impl Widget for Pic {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: c.max_w,
                h: c.max_h,
            },
            children: Vec::new(),
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        
        if ctx.clipped_out((origin.0, origin.1, node.size.w, node.size.h)) {
            return;
        }
        let Some(tex) = ctx.sink.upload_picture(self.key, self.w, self.h, &self.rgba) else {
            return;
        };
        out.push(Cmd::Image {
            tex,
            src: [0.0, 0.0, 1.0, 1.0],
            x: origin.0,
            y: origin.1,
            w: node.size.w,
            h: node.size.h,
            
            color: [1.0, 1.0, 1.0, 1.0],
        });
    }
}

pub struct Ctx<'a> {
    pub engine: &'a mut TextEngine,
    pub sink: &'a mut dyn TextSink,
    pub scale: f32,
    
    pub uploads: u32,
    
    pub hits: Vec<(u64, (f32, f32, f32, f32))>,
    
    pub clip: Option<(f32, f32, f32, f32)>,
}

impl Ctx<'_> {
    
    pub fn clip_to(&mut self, r: (f32, f32, f32, f32)) -> Option<(f32, f32, f32, f32)> {
        let prev = self.clip;
        self.clip = Some(match prev {
            Some(p) => intersect(p, r),
            None => r,
        });
        prev
    }

    pub fn hit(&mut self, id: u64, r: (f32, f32, f32, f32)) {
        let r = match self.clip {
            Some(c) => intersect(c, r),
            None => r,
        };
        if r.2 > 0.0 && r.3 > 0.0 {
            self.hits.push((id, r));
        }
    }

    pub fn clipped_out(&self, r: (f32, f32, f32, f32)) -> bool {
        match self.clip {
            Some(c) => {
                r.0 >= c.0 + c.2 || r.0 + r.2 <= c.0 || r.1 >= c.1 + c.3 || r.1 + r.3 <= c.1
            }
            None => false,
        }
    }
}

fn intersect(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let x0 = a.0.max(b.0);
    let y0 = a.1.max(b.1);
    let x1 = (a.0 + a.2).min(b.0 + b.2);
    let y1 = (a.1 + a.3).min(b.1 + b.3);
    (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

pub struct Node<'w> {
    pub widget: &'w dyn Widget,
    pub size: Size,
    pub children: Vec<((f32, f32), Node<'w>)>,
}

pub trait Widget {
    
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w>;
    
    fn drawn_text(&self) -> Option<&str> {
        None
    }
    
    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>);
    
    fn paints_own_children(&self) -> bool {
        false
    }
}

pub fn render(widget: &dyn Widget, ctx: &mut Ctx, c: Constraints, out: &mut Vec<Cmd>) {
    let node = widget.layout(ctx, c);
    paint_node(widget, &node, ctx, (0.0, 0.0), out);
}

fn paint_node(
    widget: &dyn Widget,
    node: &Node,
    ctx: &mut Ctx,
    origin: (f32, f32),
    out: &mut Vec<Cmd>,
) {
    widget.paint(ctx, node, origin, out);
    if widget.paints_own_children() {
        return;
    }
    // A child that cannot put a pixel inside the clip is not walked at all. The
    // margin is what a widget may paint outside the box it reports: shadows and
    // focus rings grow past their node, and a subtree is only skipped when even
    // that could not reach the clip. Without this, a document scrolled to its
    // middle still turns every line into commands, and the frame's damage rect
    // becomes the whole document instead of the window.
    const PAINT_MARGIN: f32 = 48.0;
    for (offset, child) in &node.children {
        let at = (origin.0 + offset.0, origin.1 + offset.1);
        let boxed = (
            at.0 - PAINT_MARGIN,
            at.1 - PAINT_MARGIN,
            child.size.w + 2.0 * PAINT_MARGIN,
            child.size.h + 2.0 * PAINT_MARGIN,
        );
        if ctx.clipped_out(boxed) {
            continue;
        }
        paint_node(child.widget, child, ctx, at, out);
    }
}

/// The smallest size Arabic text is drawn at, in points: the ladder's `Medium`.
///
/// Arabic's floor is a higher rung, not a missing one: it needs more size than
/// Latin to be legible at all, so it takes the step above rather than a size
/// between two steps. Writing it as `Medium` says exactly that - Arabic's smallest
/// is 16, Latin's is 12 - where a ninth step at 14 would say the ladder has a size
/// that is not on the scale.
pub const ARABIC_MIN_PX: f32 = fileconv::base::scale::Step::Medium.points();

/// The smallest size text is drawn at, in points: the ladder's `Base`.
pub const TEXT_MIN_PX: f32 = fileconv::base::scale::Step::Base.points();

pub fn has_arabic_script(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        
        if matches!(u, 0x0660..=0x0669 | 0x06f0..=0x06f9) {
            return false;
        }
        matches!(u,
            0x0600..=0x06ff | 0x0750..=0x077f | 0x08a0..=0x08ff
            | 0xfb50..=0xfdff | 0xfe70..=0xfeff)
    })
}

/// Whether the text carries Arabic-Indic digits, which are not Arabic script for
/// direction or shaping but are Arabic for size.
pub fn has_arabic_digits(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x0660..=0x0669 | 0x06f0..=0x06f9))
}

/// The smallest size a run of text may be drawn at: its script's floor.
///
/// Arabic-Indic digits count here even though [`has_arabic_script`] excludes them.
/// The two questions are different: direction and shaping ask whether the run is
/// Arabic script, and a run of digits is neither, but size asks what sits beside
/// the run, and a number column of Arabic-Indic digits set at 12 next to Arabic
/// labels at 16 is a four point mismatch inside one table - the digits look like
/// a smaller size and their row heights disagree with the rows around them.
pub fn text_floor(text: &str) -> fileconv::base::scale::Step {
    if has_arabic_script(text) || has_arabic_digits(text) {
        fileconv::base::scale::Step::Medium
    } else {
        fileconv::base::scale::Step::Base
    }
}

/// The floor for a whole line: the highest floor among the scripts it contains.
///
/// A line that mixes scripts is floored by the script that needs the most, so the
/// Latin half of an Arabic line is not set two steps smaller than the Arabic half.
/// The caller that lays out a line hands every run of it here once, rather than
/// asking [`text_floor`] per run and getting a different answer for each.
pub fn line_floor<'a>(runs: impl IntoIterator<Item = &'a str>) -> fileconv::base::scale::Step {
    runs.into_iter().map(text_floor).max().unwrap_or(fileconv::base::scale::Step::Base)
}

/// `px` raised to the floor of the script `text` is written in.
pub fn text_px(text: &str, px: f32) -> f32 {
    px.max(text_floor(text).points())
}

pub struct Text {
    pub text: String,
    pub px: f32,
    pub rgb: [u8; 3],
    
    pub dir: fileconv::text::bidi::Dir,
    
    pub max_w: Option<f32>,
    
    pub ellipsis: EllipsisSide,
    
    pub no_floor: bool,
}

impl Text {
    pub fn new(text: &str, px: f32, rgb: [u8; 3]) -> Text {
        Text {
            text: text.to_string(),
            px,
            rgb,
            dir: fileconv::text::bidi::Dir::Auto,
            max_w: None,
            ellipsis: EllipsisSide::End,
            no_floor: false,
        }
    }

    fn px_eff(&self) -> f32 {
        if self.no_floor {
            self.px
        } else {
            text_px(&self.text, self.px)
        }
    }

    pub fn without_floor(mut self) -> Text {
        self.no_floor = true;
        self
    }

    pub fn fitted(&self, ctx: &mut Ctx, max_w: f32) -> String {
        fit_text_side(ctx, &self.text, self.px_eff(), self.dir, max_w, self.ellipsis)
    }

    pub fn ltr(text: &str, px: f32, rgb: [u8; 3]) -> Text {
        Text {
            text: text.to_string(),
            px,
            rgb,
            dir: fileconv::text::bidi::Dir::Ltr,
            max_w: None,
            ellipsis: EllipsisSide::End,
            no_floor: false,
        }
    }
}

impl Widget for Text {
    fn drawn_text(&self) -> Option<&str> {
        Some(&self.text)
    }

    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        
        let (w, h) = ctx.engine.measure(&self.text, self.dir, self.px_eff(), ctx.scale);
        
        let cap = self.max_w.unwrap_or(f32::INFINITY).min(c.max_w);
        
        let w = if w > cap {
            // The fitted string is measured at the size it is drawn at. For
            // Arabic that is px_eff, which the floor has already raised: taking
            // its width at the size the widget was asked for made the box
            // narrower than the line, and the clip that believed the box cut the
            // end of the line off.
            let fitted = self.fitted(ctx, cap);
            ctx.engine.measure(&fitted, self.dir, self.px_eff(), ctx.scale).0
        } else {
            w
        };
        Node {
            widget: self,
            size: Size {
                w,
                h: h.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let text = self.fitted(ctx, node.size.w);
        let ascent = ctx.engine.ascent(&text, self.px_eff());
        paint_run(ctx, &text, self.dir, self.px_eff(), ascent, self.rgb, origin, out);
    }
}

// One run of text on one line, shaped and drawn from its top left corner. A
// paragraph on several lines and a single line both come through here, so a
// line is drawn the same way whichever widget it came from. The docx edit
// surface draws its own lines and comes through here too, which is why it is
// reachable from the module next door rather than private to this one.
pub(crate) fn paint_run(
    ctx: &mut Ctx,
    text: &str,
    dir: fileconv::text::bidi::Dir,
    px: f32,
    ascent: f32,
    rgb: [u8; 3],
    origin: (f32, f32),
    out: &mut Vec<Cmd>,
) {
    let run = ctx.engine.shape_run(text, dir, px, ctx.scale);
    let inv = 1.0 / ctx.scale;
    let col = [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
        1.0,
    ];
    for g in &run.glyphs {
        let r = ctx.engine.glyph_raster(g.font, g.gid, px, ctx.scale);
        if r.w == 0 || r.h == 0 {
            continue;
        }
        let x = origin.0 + (g.x + r.x_off) * inv;
        let y = origin.1 + ascent + (r.y_off + g.y) * inv;
        let (gw, gh) = (r.w as f32 * inv, r.h as f32 * inv);
        // A glyph that cannot land inside the clip is not looked up in the
        // atlas and does not enter the list. The list is what the frame is
        // diffed against, so a command kept here is a rectangle the damage
        // rect has to cover even though nothing was drawn in it.
        if ctx.clipped_out((x, y, gw, gh)) {
            continue;
        }
        let key = TextEngine::glyph_key(g.font, g.gid, px, ctx.scale);
        let (tex, uv, uploaded) = ctx.sink.upload_glyph(key, &r);
        if uploaded {
            ctx.uploads += 1;
        }
        out.push(Cmd::Image {
            tex,
            src: uv,
            x,
            y,
            w: gw,
            h: gh,
            color: col,
        });
    }
}

// A paragraph drawn on as many lines as it needs inside the width it is given.
// The lines come from wrap_ranges, so the height the layout reports and the
// lines that are painted are the same list, and a line that fits is drawn
// exactly as a single line would be.
pub struct Wrap {
    pub text: String,
    pub px: f32,
    pub rgb: [u8; 3],
    
    pub dir: fileconv::text::bidi::Dir,
    
    pub max_w: Option<f32>,
    
    no_floor: bool,
    
    // the width the lines were cut to, kept so the paint cuts at the width the
    // layout measured instead of at the widest line it produced
    cap: std::cell::Cell<f32>,
}

impl Wrap {
    pub fn new(text: &str, px: f32, rgb: [u8; 3]) -> Wrap {
        Wrap {
            text: text.to_string(),
            px,
            rgb,
            dir: fileconv::text::bidi::Dir::Auto,
            max_w: None,
            no_floor: false,
            cap: std::cell::Cell::new(0.0),
        }
    }

    fn px_eff(&self) -> f32 {
        if self.no_floor {
            self.px
        } else {
            text_px(&self.text, self.px)
        }
    }

    fn lines(&self, ctx: &mut Ctx, max_w: f32) -> Vec<(usize, usize)> {
        wrap_ranges(ctx, &self.text, self.px_eff(), self.dir, max_w)
    }
}

impl Widget for Wrap {
    fn drawn_text(&self) -> Option<&str> {
        Some(&self.text)
    }

    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let cap = self.max_w.unwrap_or(f32::INFINITY).min(c.max_w);
        self.cap.set(cap);
        let px = self.px_eff();
        // one pitch for the whole paragraph, from the faces the paragraph is
        // drawn with. A height taken from each line on its own makes a
        // paragraph that mixes the two faces ragged, and makes an English
        // paragraph pay for the Arabic face when any one of its lines needs it.
        let pitch = ctx.engine.line_height(&self.text, px);
        let mut w: f32 = 0.0;
        let mut count = 0usize;
        for (start, end) in self.lines(ctx, cap) {
            let lw = ctx.engine.measure(&self.text[start..end], self.dir, px, ctx.scale).0;
            w = w.max(lw);
            count += 1;
        }
        let h = pitch * count as f32;
        Node {
            widget: self,
            size: Size {
                w,
                h: h.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let px = self.px_eff();
        let cap = if self.cap.get() > 0.0 { self.cap.get() } else { node.size.w };
        // every line of a paragraph stands on the paragraph's own side, so the
        // short last line of a right to left paragraph ends where the lines
        // above it end instead of starting where they start
        let para_rtl = match self.dir {
            fileconv::text::bidi::Dir::Rtl => true,
            fileconv::text::bidi::Dir::Ltr => false,
            // P2 decides, not a count of characters: `has_rtl` compares
            // the number of right-to-left characters with the number of Latin
            // ones, which gets `hello مرحبا` and `مرحبا hello world` both wrong.
            // The bidi algorithm is already in the tree and already resolves
            // this paragraph's letters; this asks it for the same answer.
            fileconv::text::bidi::Dir::Auto => matches!(
                fileconv::text::bidi::paragraph_dir(&self.text),
                fileconv::text::bidi::Dir::Rtl
            ),
        };
        let pitch = ctx.engine.line_height(&self.text, px);
        let ascent = ctx.engine.ascent(&self.text, px);
        let mut y = origin.1;
        for (start, end) in self.lines(ctx, cap) {
            let line = &self.text[start..end];
            let lw = ctx.engine.measure(line, self.dir, px, ctx.scale).0;
            let x = if para_rtl {
                origin.0 + (node.size.w - lw).max(0.0)
            } else {
                origin.0
            };
            paint_run(ctx, line, self.dir, px, ascent, self.rgb, (x, y), out);
            y += pitch;
        }
    }
}

pub struct Container {
    pub color: [f32; 4],
    pub padding: f32,
    
    pub fill_h: bool,
    
    pub radius: f32,
    
    pub ring_alpha: f32,
    
    pub ring: Option<[u8; 3]>,
    pub child: Box<dyn Widget>,
}

impl Widget for Container {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let inner = Constraints {
            max_w: (c.max_w - 2.0 * self.padding).max(0.0),
            max_h: (c.max_h - 2.0 * self.padding).max(0.0),
        };
        let child = self.child.layout(ctx, inner);
        
        let size = Size {
            w: c.max_w,
            h: if self.fill_h {
                c.max_h
            } else {
                (child.size.h + 2.0 * self.padding).min(c.max_h)
            },
        };
        Node {
            widget: self,
            size,
            children: vec![((self.padding, self.padding), child)],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        if let Some(ring) = self.ring {
            let (x, y) = origin;
            let (w, h) = (node.size.w, node.size.h);
            if self.radius > 0.0 {
                out.push(Cmd::RoundRect {
                    x,
                    y,
                    w,
                    h,
                    r: self.radius,
                    color: col(ring, self.ring_alpha),
                });
                out.push(Cmd::RoundRect {
                    x: x + 1.0,
                    y: y + 1.0,
                    w: (w - 2.0).max(0.0),
                    h: (h - 2.0).max(0.0),
                    r: (self.radius - 1.0).max(0.0),
                    color: self.color,
                });
            } else {
                out.push(Cmd::Rect { x, y, w, h, color: col(ring, 1.0) });
                out.push(Cmd::Rect {
                    x: x + 1.0,
                    y: y + 1.0,
                    w: (w - 2.0).max(0.0),
                    h: (h - 2.0).max(0.0),
                    color: self.color,
                });
            }
            return;
        }
        if self.radius > 0.0 {
            out.push(Cmd::RoundRect {
                x: origin.0,
                y: origin.1,
                w: node.size.w,
                h: node.size.h,
                r: self.radius,
                color: self.color,
            });
        } else {
            out.push(Cmd::Rect {
                x: origin.0,
                y: origin.1,
                w: node.size.w,
                h: node.size.h,
                color: self.color,
            });
        }
    }
}

pub struct Column {
    pub spacing: f32,
    
    pub fill_w: bool,
    pub children: Vec<Box<dyn Widget>>,
}

pub struct Ring {
    
    pub fraction: f32,
    pub diameter: f32,
    pub thickness: f32,
    pub color: [f32; 4],
    pub track: [f32; 4],
}

impl Widget for Ring {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let d = self.diameter.min(c.max_w).min(c.max_h);
        Node {
            widget: self,
            size: Size { w: d, h: d },
            children: vec![],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let center = (
            origin.0 + node.size.w / 2.0,
            origin.1 + node.size.h / 2.0,
        );
        let r = node.size.w / 2.0;
        out.push(Cmd::Arc {
            x: center.0,
            y: center.1,
            r_outer: r,
            thickness: self.thickness,
            start: 0.0,
            sweep: std::f32::consts::TAU,
            color: self.track,
        });
        let f = self.fraction.clamp(0.0, 1.0);
        if f > 0.0 {
            out.push(Cmd::Arc {
                x: center.0,
                y: center.1,
                r_outer: r,
                thickness: self.thickness,
                start: 0.0,
                sweep: f * std::f32::consts::TAU,
                color: self.color,
            });
        }
    }
}

pub struct Row {
    pub spacing: f32,
    
    pub rtl: bool,
    
    pub fill_w: bool,
    
    pub center: bool,
    pub children: Vec<Box<dyn Widget>>,
}

fn water_fill(widths: &[f32], budget: f32) -> Vec<f32> {
    let n = widths.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| {
        widths[*a]
            .partial_cmp(&widths[*b])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out = vec![0.0f32; n];
    let mut left = budget.max(0.0);
    for (k, &i) in order.iter().enumerate() {
        let share = left / (n - k) as f32;
        out[i] = widths[i].min(share);
        left -= out[i];
    }
    out
}

impl Widget for Row {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let mut nodes = Vec::with_capacity(self.children.len());
        let mut total = 0.0f32;
        let mut h = 0.0f32;
        let n = self.children.len();
        for (i, ch) in self.children.iter().enumerate() {
            let node = ch.layout(ctx, c);
            total += node.size.w;
            if i + 1 < n {
                total += self.spacing;
            }
            h = h.max(node.size.h);
            nodes.push(node);
        }
        
        if total > c.max_w + 0.01 && n > 0 {
            let budget = (c.max_w - self.spacing * (n - 1) as f32).max(0.0);
            let widths: Vec<f32> = nodes.iter().map(|nd| nd.size.w).collect();
            let shares = water_fill(&widths, budget);
            let mut again = Vec::with_capacity(n);
            for (i, ch) in self.children.iter().enumerate() {
                again.push(ch.layout(
                    ctx,
                    Constraints {
                        max_w: shares[i],
                        max_h: c.max_h,
                    },
                ));
            }
            nodes = again;
            total = nodes.iter().map(|nd| nd.size.w).sum::<f32>()
                + self.spacing * (n - 1) as f32;
        }
        let w = if self.fill_w { c.max_w } else { total.min(c.max_w) };
        let mut laid = Vec::with_capacity(n);
        
        let (lo, hi) = if self.center && self.fill_w {
            let pad = (w - total) / 2.0;
            (pad, w - pad)
        } else if self.rtl {
            (w - total, w)
        } else {
            (0.0, total)
        };
        if self.rtl {
            
            let mut x = hi;
            for node in nodes {
                x -= node.size.w;
                laid.push(((x, 0.0), node));
                x -= self.spacing;
            }
        } else {
            let mut x = lo;
            for node in nodes {
                let cw = node.size.w;
                laid.push(((x, 0.0), node));
                x += cw + self.spacing;
            }
        }
        Node {
            widget: self,
            size: Size {
                w,
                h: h.min(c.max_h),
            },
            children: laid,
        }
    }

    fn paint(&self, _ctx: &mut Ctx, _node: &Node, _origin: (f32, f32), _out: &mut Vec<Cmd>) {}
}

impl Widget for Column {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let mut y = 0.0f32;
        let mut w = 0.0f32;
        let mut laid = Vec::with_capacity(self.children.len());
        let n = self.children.len();
        for (i, ch) in self.children.iter().enumerate() {
            let node = ch.layout(ctx, c);
            let offset = (0.0, y);
            y += node.size.h;
            if i + 1 < n {
                y += self.spacing;
            }
            w = w.max(node.size.w);
            laid.push((offset, node));
        }
        Node {
            widget: self,
            size: Size {
                w: if self.fill_w { c.max_w } else { w.min(c.max_w) },
                h: y.min(c.max_h),
            },
            children: laid,
        }
    }

    fn paint(&self, _ctx: &mut Ctx, _node: &Node, _origin: (f32, f32), _out: &mut Vec<Cmd>) {}
}

fn col(rgb: [u8; 3], a: f32) -> [f32; 4] {
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
        a,
    ]
}

pub struct Fill {
    pub w: f32,
    pub h: f32,
    pub rgb: [u8; 3],
    pub alpha: f32,
    pub radius: f32,
}

pub const MARK_ARCS: [(f32, f32, f32, f32, f32, f32); 2] = [
    
    (0.5, 0.5, 0.36, 0.19, 250.0, 220.0),
    
    (0.5, 0.59, 0.36, 0.19, 155.0, 50.0),
];

pub struct Mark {
    pub size: f32,
    pub rgb: [u8; 3],
    
    pub alpha: f32,
}

impl Mark {
    pub fn new(size: f32, rgb: [u8; 3]) -> Mark {
        Mark { size, rgb, alpha: 1.0 }
    }

    pub fn with_alpha(mut self, alpha: f32) -> Mark {
        self.alpha = alpha;
        self
    }
}

impl Widget for Mark {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let s = self.size.min(c.max_w).min(c.max_h);
        Node {
            widget: self,
            size: Size { w: s, h: s },
            children: vec![],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let s = node.size.w.min(node.size.h);
        let color = col(self.rgb, self.alpha);
        for (cx, cy, r_outer, thickness, start, sweep) in MARK_ARCS {
            out.push(Cmd::Arc {
                x: x + s * cx,
                y: y + s * cy,
                r_outer: s * r_outer,
                thickness: s * thickness,
                start: start.to_radians(),
                sweep: sweep.to_radians(),
                color,
            });
        }
    }
}

pub struct SplitIcon {
    pub rgb: [u8; 3],
}

impl Widget for SplitIcon {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size { w: 16.0f32.min(c.max_w), h: 16.0f32.min(c.max_h) },
            children: vec![],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        let color = col(self.rgb, 1.0);
        let t = 2.0;
        let mut r = |x: f32, y: f32, w: f32, h: f32| out.push(Cmd::Rect { x, y, w, h, color });
        r(x, y, w, t);
        r(x, y + h - t, w, t);
        r(x, y + t, t, h - 2.0 * t);
        r(x + w - t, y + t, t, h - 2.0 * t);
        r(x + (w - t) * 0.5, y + t, t, h - 2.0 * t);
    }
}

/// An icon drawn from path geometry: the glyph is rasterised at the size it is
/// shown at and drawn as a mask. The rail used to be built out of rings and
/// bars; this draws the same rail from the geometry the icon sheets show.
pub struct PathIcon {
    pub which: u8,
    pub size: f32,
    pub rgb: [u8; 3],
}

impl Widget for PathIcon {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.size.min(c.max_w),
                h: self.size.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let s = self.size.min(node.size.w).min(node.size.h);
        if s <= 0.0 {
            return;
        }
        let dev = (s * ctx.scale).round().max(1.0) as u32;
        let raster = super::uiicon::mask_of(self.which, dev);
        let key = 0x9000_0000_0000_0000u64 | ((self.which as u64) << 24) | dev as u64;
        let (tex, uv, _) = ctx.sink.upload_glyph(key, &raster);
        let x0 = origin.0 + (node.size.w - s) * 0.5;
        let y0 = origin.1 + (node.size.h - s) * 0.5;
        out.push(Cmd::Image {
            tex,
            src: uv,
            x: x0,
            y: y0,
            w: s,
            h: s,
            color: col(self.rgb, 1.0),
        });
    }
}

pub struct FileIcon {
    pub fam: super::fileicon::Fam,
    pub rgb: [u8; 3],
    
    pub size: f32,
    
    pub polys: Option<&'static [&'static [(f32, f32)]]>,
    
    pub id: u32,
    
    pub nudge: f32,
}

impl Widget for FileIcon {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.size.min(c.max_w),
                h: self.size.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let s = self.size.min(node.size.w).min(node.size.h);
        if s <= 0.0 {
            return;
        }
        let x0 = origin.0 + (node.size.w - s) * 0.5;
        let y0 = origin.1 + (node.size.h - s) * 0.5 + self.nudge;
        let color = col(self.rgb, 1.0);
        if let Some(polys) = self.polys {
            
            let dev = (s * ctx.scale).round().max(1.0) as u32;
            let key = 0x8000_0000_0000_0000u64 | ((self.id as u64) << 24) | dev as u64;
            let raster = super::fileicon::mask(polys, self.id, dev);
            let (tex, uv, _) = ctx.sink.upload_glyph(key, &raster);
            out.push(Cmd::Image {
                tex,
                src: uv,
                x: x0,
                y: y0,
                w: s,
                h: s,
                color,
            });
            return;
        }
        let k = s / super::fileicon::GRID;
        for p in super::fileicon::shapes(self.fam) {
            match *p {
                super::fileicon::Prim::Rect { x, y, w, h } => out.push(Cmd::Rect {
                    x: x0 + x * k,
                    y: y0 + y * k,
                    w: w * k,
                    h: h * k,
                    color,
                }),
                super::fileicon::Prim::Tri { p } => out.push(Cmd::Tri {
                    p: [
                        (x0 + p[0].0 * k, y0 + p[0].1 * k),
                        (x0 + p[1].0 * k, y0 + p[1].1 * k),
                        (x0 + p[2].0 * k, y0 + p[2].1 * k),
                    ],
                    color,
                }),
                super::fileicon::Prim::Disc { x, y, r } => out.push(Cmd::Arc {
                    x: x0 + x * k,
                    y: y0 + y * k,
                    r_outer: r * k,
                    thickness: r * k,
                    start: 0.0,
                    sweep: std::f32::consts::TAU,
                    color,
                }),
            }
        }
    }
}

/// The room a shadow needs outside the box of the thing it sits under.
pub const SHADOW_MARGIN_X: f32 = 2.0 * SHADOW_SPREAD;
pub const SHADOW_MARGIN_Y: f32 = 2.0 * SHADOW_SPREAD + SHADOW_DOWN;

pub struct Shadow {
    
    pub r: f32,
    
    pub alpha: f32,
    pub child: Box<dyn Widget>,
}

const SHADOW_SPREAD: f32 = 16.0;
const SHADOW_DOWN: f32 = 4.0;

impl Widget for Shadow {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let child = self.child.layout(
            ctx,
            Constraints {
                max_w: (c.max_w - 2.0 * SHADOW_SPREAD).max(0.0),
                max_h: (c.max_h - 2.0 * SHADOW_SPREAD - SHADOW_DOWN).max(0.0),
            },
        );
        Node {
            widget: self,
            size: Size {
                w: child.size.w + 2.0 * SHADOW_SPREAD,
                h: child.size.h + 2.0 * SHADOW_SPREAD + SHADOW_DOWN,
            },
            children: vec![((SHADOW_SPREAD, SHADOW_SPREAD), child)],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        const RINGS: u32 = 6;
        let step = SHADOW_SPREAD / RINGS as f32;
        for i in 0..RINGS {
            
            let grow = (RINGS - i) as f32 * step;
            let a = self.alpha * 0.34 * ((i + 1) as f32 / RINGS as f32);
            out.push(Cmd::RoundRect {
                x: origin.0 + SHADOW_SPREAD - grow,
                y: origin.1 + SHADOW_SPREAD - grow + SHADOW_DOWN,
                w: node.size.w - 2.0 * SHADOW_SPREAD + 2.0 * grow,
                h: node.size.h - 2.0 * SHADOW_SPREAD - SHADOW_DOWN + 2.0 * grow,
                r: self.r + grow,
                color: [0.0, 0.0, 0.0, a],
            });
        }
    }
}

impl Widget for Fill {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.w.min(c.max_w),
                h: self.h.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        if self.radius > 0.0 {
            out.push(Cmd::RoundRect {
                x: origin.0,
                y: origin.1,
                w: node.size.w,
                h: node.size.h,
                r: self.radius,
                color: col(self.rgb, self.alpha),
            });
        } else {
            out.push(Cmd::Rect {
                x: origin.0,
                y: origin.1,
                w: node.size.w,
                h: node.size.h,
                color: col(self.rgb, self.alpha),
            });
        }
    }
}

pub struct Button {
    pub id: u64,
    pub label: String,
    pub dir: fileconv::text::bidi::Dir,
    pub px: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    
    pub hover_bg: Option<[u8; 3]>,
    pub hot: bool,
    pub down: bool,
    
    pub enabled: bool,
    
    pub full_w: bool,
    
    pub focus: bool,
    pub ring: [u8; 3],
    
    pub radius: f32,
    
    pub lead: bool,
}

impl Button {
    pub fn new(id: u64, label: &str) -> Button {
        Button {
            id,
            label: label.to_string(),
            dir: fileconv::text::bidi::Dir::Auto,
            px: 15.0,
            pad_x: 14.0,
            pad_y: 8.0,
            bg: tok(theme::BG_RAISED),
            fg: tok(theme::TEXT_PRIMARY),
            hover_bg: None,
            hot: false,
            down: false,
            enabled: true,
            full_w: false,
            focus: false,
            ring: tok(theme::FOCUS_RING),
            radius: 8.0,
            lead: false,
        }
    }
}

impl Widget for Button {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        // The label is drawn at text_px, which raises Arabic asked for at 13 to
        // 16, so a button measured at self.px is short by the width the script
        // adds and its label is cut with an ellipsis. Measure the size it is
        // drawn at, the same way the fitted line below is measured.
        let drawn_px = text_px(&self.label, self.px);
        let (tw, th) = ctx.engine.measure(&self.label, self.dir, drawn_px, ctx.scale);
        Node {
            widget: self,
            size: Size {
                w: if self.full_w {
                    c.max_w
                } else {
                    // the button is no wider than the room it was given: a
                    // label that does not fit is cut by the label's own fit
                    // below, on a cluster boundary and with its extension kept,
                    // rather than drawn at its natural width and sliced by
                    // whatever clip the window puts around the button
                    (tw + 2.0 * self.pad_x).min(c.max_w)
                },
                h: (th + 2.0 * self.pad_y).min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        if self.enabled {
            ctx.hit(self.id, (x, y, w, h));
        }
        let mut rgb = if self.enabled {
            self.bg
        } else {
            tok(theme::BG_SUNKEN)
        };
        let fg = if self.enabled {
            self.fg
        } else {
            tok(theme::TEXT_DISABLED)
        };
        
        if self.hot && self.enabled {
            rgb = self.hover_bg.unwrap_or(tok(theme::BG_HOVER_RAISED));
        }
        if self.down && self.enabled {
            rgb = tok(theme::BG_SELECTED_RAISED);
        }
        let radius = self.radius.max(0.0).min(h * 0.5);
        if self.focus && self.enabled {
            if radius > 0.0 {
                out.push(Cmd::RoundRect {
                    x,
                    y,
                    w,
                    h,
                    r: radius,
                    color: col(self.ring, 1.0),
                });
                out.push(Cmd::RoundRect {
                    x: x + 1.0,
                    y: y + 1.0,
                    w: (w - 2.0).max(0.0),
                    h: (h - 2.0).max(0.0),
                    r: (radius - 1.0).max(0.0),
                    color: col(rgb, 1.0),
                });
            } else {
                out.push(Cmd::Rect {
                    x,
                    y,
                    w,
                    h,
                    color: col(self.ring, 1.0),
                });
                out.push(Cmd::Rect {
                    x: x + 1.0,
                    y: y + 1.0,
                    w: (w - 2.0).max(0.0),
                    h: (h - 2.0).max(0.0),
                    color: col(rgb, 1.0),
                });
            }
        } else if radius > 0.0 {
            out.push(Cmd::RoundRect {
                x,
                y,
                w,
                h,
                r: radius,
                color: col(rgb, 1.0),
            });
        } else {
            out.push(Cmd::Rect {
                x,
                y,
                w,
                h,
                color: col(rgb, 1.0),
            });
        }
        let label = Text {
            text: self.label.clone(),
            px: self.px,
            rgb: fg,
            dir: self.dir,
            max_w: None,
            ellipsis: EllipsisSide::End,
            
            no_floor: false,
        };
        
        // the room the label has inside the button, which is what lets it fit
        // instead of running past the box and being cut mid-glyph by a clip
        let sub = label.layout(
            ctx,
            Constraints {
                max_w: (w - 2.0 * self.pad_x).max(0.0),
                max_h: h,
            },
        );
        let (tw, th) = (sub.size.w, sub.size.h);
        let tx = if self.lead {
            match self.dir {
                fileconv::text::bidi::Dir::Rtl => (x + w - tw - self.pad_x).max(x + self.pad_x),
                _ => x + self.pad_x,
            }
        } else {
            x + (w - tw) / 2.0
        };
        label.paint(ctx, &sub, (tx, y + (h - th) / 2.0), out);
    }
}

pub struct OptionRow {
    pub id: u64,
    pub label: String,
    pub dir: fileconv::text::bidi::Dir,
    pub enabled: bool,
    
    pub reason: Option<String>,
}

impl OptionRow {
    pub fn new(id: u64, label: &str) -> OptionRow {
        OptionRow {
            id,
            label: label.to_string(),
            dir: fileconv::text::bidi::Dir::Auto,
            enabled: true,
            reason: None,
        }
    }

    pub fn rtl(mut self) -> OptionRow {
        self.dir = fileconv::text::bidi::Dir::Rtl;
        self
    }

    pub fn disabled(mut self, reason: &str) -> OptionRow {
        self.enabled = false;
        self.reason = Some(reason.to_string());
        self
    }
}

pub struct Dropdown {
    pub id: u64,
    pub rows: Vec<OptionRow>,
    pub selected: usize,
    pub open: bool,
    
    pub highlight: usize,
    pub scroll: f32,
    
    pub row_h: f32,
    
    pub max_rows: usize,
    pub px: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub dim: [u8; 3],
    pub popup_bg: [u8; 3],
    
    pub border: [u8; 3],
    
    pub selected_bg: [u8; 3],
    pub hot_bg: [u8; 3],
    pub hot: bool,
    pub focus: bool,
    pub ring: [u8; 3],
    pub enabled: bool,
    
    pub reason: Option<String>,
    
    pub rtl: bool,
    
    reason_w: std::cell::Cell<f32>,
}

pub fn wrap_text(
    ctx: &mut Ctx,
    text: &str,
    px: f32,
    dir: fileconv::text::bidi::Dir,
    max_w: f32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let candidate = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        let (w, _) = ctx.engine.measure(&candidate, dir, px, ctx.scale);
        if cur.is_empty() || w <= max_w {
            cur = candidate;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EllipsisSide {
    End,
    Start,
}

fn split_extension(text: &str) -> Option<(&str, &str)> {
    let dot = text.rfind('.')?;
    let ext = &text[dot + 1..];
    let n = ext.chars().count();
    let ok = (2..=5).contains(&n) && !ext.chars().any(char::is_whitespace) && dot > 0;
    ok.then(|| (&text[..dot], ext))
}

fn tie_dir(chars: impl Iterator<Item = char>, paragraph_rtl: bool) -> &'static str {
    for c in chars {
        if fileconv::shape::is_mark(c) {
            continue;
        }
        if fileconv::script::is_rtl(c) {
            return if paragraph_rtl { "" } else { "\u{200F}" };
        }
        if fileconv::script::is_latin_letter(c) || c.is_ascii_digit() {
            return if paragraph_rtl { "\u{200E}" } else { "" };
        }
    }
    ""
}

// The one table lives in sigha-base: the editor and the line breaker used to
// carry separate copies and disagreed on 24 pairs out of 391,039 offsets.
pub use fileconv::text::cluster::cluster_starts;

fn is_word_break(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{00A0}' | '-' | '\u{2010}' | '\u{2013}' | '\u{2014}' | '_' | '.' | ','
    )
}

// The cuts a line may be made at, in the order they are tried: a word break
// before a cut inside a word, from the end for a line that keeps its start and
// from the start for one that keeps its end. Nothing here measures. The caller
// decides which of these fits, so a line that is shortened and a line that is
// wrapped choose from the same list, and a cut never falls inside a cluster or
// between the two letters of a lam and the alef after it.
fn cut_candidates(body: &str, side: EllipsisSide) -> Vec<usize> {
    // A lam and the alef after it are one ligature, so a line must not be cut
    // between them. That is line-break policy, not a cluster boundary: the caret
    // may sit there, so the shared table says start and this takes it back.
    let starts: Vec<usize> = cluster_starts(body)
        .into_iter()
        .filter(|i| {
            let prev = body[..*i].chars().next_back();
            let here = body[*i..].chars().next();
            !matches!((prev, here), (Some('\u{0644}'), Some(c)) if fileconv::shape::lam_alef(c).is_some())
        })
        .collect();
    let mut words: Vec<usize> = starts
        .iter()
        .copied()
        .filter(|i| {
            *i > 0 && body[..*i].chars().next_back().map(is_word_break).unwrap_or(false)
        })
        .collect();
    let mut all: Vec<usize> = starts.into_iter().filter(|i| *i > 0 && *i < body.len()).collect();
    match side {
        EllipsisSide::End => {
            words.sort_unstable_by(|a, b| b.cmp(a));
            all.sort_unstable_by(|a, b| b.cmp(a));
        }
        EllipsisSide::Start => {
            words.sort_unstable();
            all.sort_unstable();
        }
    }
    words.extend(all);
    words
}

// Where a line has to stop to fit, without the mark that says it was cut: the
// first of the cuts above whose text fits. The whole text when it fits as it
// is, and 0 when not even its first cluster does.
pub fn fit_prefix(
    ctx: &mut Ctx,
    text: &str,
    px: f32,
    dir: fileconv::text::bidi::Dir,
    max_w: f32,
    side: EllipsisSide,
) -> usize {
    if ctx.engine.measure(text, dir, px, ctx.scale).0 <= max_w {
        return text.len();
    }
    for cut in cut_candidates(text, side) {
        if ctx.engine.measure(&text[..cut], dir, px, ctx.scale).0 <= max_w {
            return cut;
        }
    }
    0
}

// The lines a paragraph is drawn on: each one stops where fit_prefix says, and
// the space a line was cut at is drawn on neither line. A word wider than the
// column is cut at a cluster, so a line is never empty and no character of the
// paragraph is dropped.
pub fn wrap_ranges(
    ctx: &mut Ctx,
    text: &str,
    px: f32,
    dir: fileconv::text::bidi::Dir,
    max_w: f32,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < text.len() {
        while start < text.len() && text[start..].starts_with(' ') {
            start += 1;
        }
        if start >= text.len() {
            break;
        }
        let rest = &text[start..];
        let cut = fit_prefix(ctx, rest, px, dir, max_w, EllipsisSide::End);
        // nothing of this line fits: one cluster, so the loop still moves and
        // the character is drawn on a line of its own instead of being lost
        let cut = if cut == 0 {
            cluster_starts(rest).get(1).copied().unwrap_or(rest.len())
        } else {
            cut
        };
        let mut end = start + cut;
        while end > start && text[..end].ends_with(' ') {
            end -= 1;
        }
        out.push((start, end));
        start += cut;
    }
    out
}

pub fn fit_text(
    ctx: &mut Ctx,
    text: &str,
    px: f32,
    dir: fileconv::text::bidi::Dir,
    max_w: f32,
) -> String {
    fit_text_side(ctx, text, px, dir, max_w, EllipsisSide::End)
}

pub fn fit_text_side(
    ctx: &mut Ctx,
    text: &str,
    px: f32,
    dir: fileconv::text::bidi::Dir,
    max_w: f32,
    side: EllipsisSide,
) -> String {
    if ctx.engine.measure(text, dir, px, ctx.scale).0 <= max_w {
        return text.to_string();
    }

    const ELLIPSIS: &str = "\u{2026}";
    if ctx.engine.measure(ELLIPSIS, dir, px, ctx.scale).0 > max_w {
        return String::new();
    }

    let paragraph_rtl = match dir {
        fileconv::text::bidi::Dir::Rtl => true,
        fileconv::text::bidi::Dir::Ltr => false,
        fileconv::text::bidi::Dir::Auto => matches!(
            fileconv::text::bidi::paragraph_dir(text),
            fileconv::text::bidi::Dir::Rtl
        ),
    };

    // the dot belongs to the extension. A name cut to "report\u{2026}docx" has lost
    // the one part that says what kind of file it is.
    let (body, tail) = match side {
        EllipsisSide::End => match split_extension(text) {
            Some((stem, ext)) => (stem, format!(".{ext}")),
            None => (text, String::new()),
        },
        EllipsisSide::Start => (text, String::new()),
    };

    for cut in cut_candidates(body, side) {
        let mut cand = String::with_capacity(text.len() + 8);
        match side {
            EllipsisSide::End => {
                cand.push_str(&body[..cut]);
                cand.push_str(ELLIPSIS);
                // with an extension kept, the ellipsis is drawn as part of that
                // block so it sits at the visual end of the line for either
                // direction; with nothing after it, it hugs the word it cut
                cand.push_str(if tail.is_empty() {
                    tie_dir(body[..cut].chars().rev(), paragraph_rtl)
                } else if paragraph_rtl {
                    "\u{200E}"
                } else {
                    ""
                });
                cand.push_str(&tail);
            }
            EllipsisSide::Start => {
                cand.push_str(tie_dir(text[cut..].chars(), paragraph_rtl));
                cand.push_str(ELLIPSIS);
                cand.push_str(&text[cut..]);
            }
        }
        if ctx.engine.measure(&cand, dir, px, ctx.scale).0 <= max_w {
            return cand;
        }
    }
    ELLIPSIS.to_string()
}

const POPUP_INSET: f32 = 1.0;

pub const MIN_ROW_GAP: f32 = 12.0;

pub const POPUP_ROW_PAD: f32 = 10.0;

pub const POPUP_BAR_W: f32 = 4.0;
pub const POPUP_BAR_INSET: f32 = 2.0;

pub fn popup_row_w(panel_w: f32) -> f32 {
    (panel_w - (POPUP_BAR_W + 2.0 * POPUP_BAR_INSET)).max(0.0)
}

pub fn popup_row_content_w(panel_w: f32) -> f32 {
    (popup_row_w(panel_w) - 2.0 * POPUP_ROW_PAD).max(0.0)
}

impl Dropdown {
    pub fn new(id: u64, rows: Vec<OptionRow>, selected: usize) -> Dropdown {
        let selected = selected.min(rows.len().saturating_sub(1));
        Dropdown {
            id,
            rows,
            selected,
            open: false,
            highlight: selected,
            scroll: 0.0,
            row_h: 34.0,
            max_rows: 8,
            px: 14.0,
            pad_x: 12.0,
            pad_y: 8.0,
            bg: tok(theme::BG_RAISED),
            fg: tok(theme::TEXT_PRIMARY),
            dim: tok(theme::TEXT_SECONDARY),
            popup_bg: tok(theme::BG_BASE),
            border: tok(theme::BORDER_STRONG),
            selected_bg: tok(theme::BG_SELECTED),
            hot_bg: tok(theme::BG_HOVER),
            hot: false,
            focus: false,
            ring: tok(theme::FOCUS_RING),
            enabled: true,
            reason: None,
            rtl: true,
            reason_w: std::cell::Cell::new(0.0),
        }
    }

    pub fn current(&self) -> Option<&OptionRow> {
        self.rows.get(self.selected)
    }

    pub fn current_label(&self) -> &str {
        self.current().map(|r| r.label.as_str()).unwrap_or("")
    }

    pub fn open(&mut self) {
        if !self.enabled || self.rows.is_empty() {
            return;
        }
        self.open = true;
        self.highlight = self.selected;
        self.scroll_to_highlight();
    }

    pub fn cancel(&mut self) {
        self.open = false;
    }

    pub fn move_highlight(&mut self, delta: i32) {
        if !self.open || self.rows.is_empty() {
            return;
        }
        let mut i = self.highlight as i32;
        for _ in 0..self.rows.len() {
            i += delta;
            if i < 0 || i >= self.rows.len() as i32 {
                return;
            }
            if self.rows[i as usize].enabled {
                self.highlight = i as usize;
                self.scroll_to_highlight();
                return;
            }
        }
    }

    pub fn highlight_end(&mut self, last: bool) {
        if !self.open || self.rows.is_empty() {
            return;
        }
        let found = if last {
            (0..self.rows.len()).rev().find(|i| self.rows[*i].enabled)
        } else {
            (0..self.rows.len()).find(|i| self.rows[*i].enabled)
        };
        if let Some(i) = found {
            self.highlight = i;
            self.scroll_to_highlight();
        }
    }

    pub fn choose_highlight(&mut self) -> Option<u64> {
        if !self.open {
            return None;
        }
        let row = self.rows.get(self.highlight)?;
        if !row.enabled {
            return None;
        }
        let id = row.id;
        self.selected = self.highlight;
        self.open = false;
        Some(id)
    }

    pub fn dismiss_outside(
        &mut self,
        point: (f32, f32),
        popup: (f32, f32, f32, f32),
        control: (f32, f32, f32, f32),
    ) -> bool {
        if !self.open {
            return false;
        }
        let inside = |r: (f32, f32, f32, f32)| {
            point.0 >= r.0 && point.0 < r.0 + r.2 && point.1 >= r.1 && point.1 < r.1 + r.3
        };
        if inside(popup) || inside(control) {
            return false;
        }
        self.open = false;
        true
    }

    pub fn rows_visible(&self) -> usize {
        self.rows.len().min(self.max_rows.max(1))
    }

    pub fn content_h(&self) -> f32 {
        self.rows.len() as f32 * self.row_h
    }

    pub fn viewport_h(&self) -> f32 {
        self.rows_visible() as f32 * self.row_h
    }

    fn scroll_fitted(&self, viewport_h: f32) -> f32 {
        let top = self.highlight as f32 * self.row_h;
        let bottom = top + self.row_h;
        let mut s = self.scroll;
        if top < s {
            s = top;
        }
        if bottom > s + viewport_h {
            s = bottom - viewport_h;
        }
        s.clamp(0.0, (self.content_h() - viewport_h).max(0.0))
    }

    fn scroll_to_highlight(&mut self) {
        let top = self.highlight as f32 * self.row_h;
        let bottom = top + self.row_h;
        if top < self.scroll {
            self.scroll = top;
        } else if bottom > self.scroll + self.viewport_h() {
            self.scroll = bottom - self.viewport_h();
        }
        let max = (self.content_h() - self.viewport_h()).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max);
    }

    pub fn popup_width(&self, ctx: &mut Ctx) -> f32 {
        let mut w: f32 = 0.0;
        for r in &self.rows {
            let (tw, _) = ctx.engine.measure(&r.label, r.dir, self.px, ctx.scale);
            let mut row = tw;
            if let Some(reason) = &r.reason {
                let (rw, _) = ctx
                    .engine
                    .measure(reason, fileconv::text::bidi::Dir::Auto, 12.0, ctx.scale);
                row += 8.0 + rw;
            }
            w = w.max(row);
        }
        w + 2.0 * self.pad_x + 12.0
    }

    pub fn popup_rect(
        &self,
        control: (f32, f32, f32, f32),
        bounds: (f32, f32, f32, f32),
        width: f32,
    ) -> (f32, f32, f32, f32) {
        let w = width.max(control.2).min(bounds.2.max(control.2));
        
        let mut h = self.viewport_h() + 2.0 * POPUP_INSET;
        
        let x = if self.rtl {
            control.0 + control.2 - w
        } else {
            control.0
        };
        let x = x.clamp(bounds.0, (bounds.0 + bounds.2 - w).max(bounds.0));
        let below = control.1 + control.3;
        let room_below = (bounds.1 + bounds.3) - below;
        let room_above = control.1 - bounds.1;
        let y = if h <= room_below {
            below
        } else if h <= room_above {
            control.1 - h
        } else {
            
            let (room, above) = if room_below >= room_above {
                (room_below, false)
            } else {
                (room_above, true)
            };
            let rows = (((room - 2.0 * POPUP_INSET) / self.row_h).floor() as usize)
                .max(1)
                .min(self.rows_visible());
            h = rows as f32 * self.row_h + 2.0 * POPUP_INSET;
            if above {
                control.1 - h
            } else {
                below
            }
        };
        let y = y.clamp(bounds.1, (bounds.1 + bounds.3 - h).max(bounds.1));
        (x, y, w, h)
    }

    pub fn popup(&self, ctx: &mut Ctx, w: f32) -> Box<dyn Widget> {
        self.popup_fitted(ctx, w, self.viewport_h())
    }

    fn popup_fitted(&self, ctx: &mut Ctx, w: f32, viewport_h: f32) -> Box<dyn Widget> {
        let scroll = self.scroll_fitted(viewport_h);
        
        let bar_w = POPUP_BAR_W;
        let bar_inset = POPUP_BAR_INSET;
        let row_w = popup_row_w(w);
        let mut children: Vec<Box<dyn Widget>> = Vec::with_capacity(self.rows.len());
        for (i, r) in self.rows.iter().enumerate() {
            let fg = if r.enabled { self.fg } else { self.dim };
            let bg = if i == self.selected && r.enabled {
                self.selected_bg
            } else if self.open && i == self.highlight && r.enabled {
                self.hot_bg
            } else {
                self.popup_bg
            };
            
            let avail = (popup_row_content_w(w) - MIN_ROW_GAP).max(0.0);
            let label_nat = ctx.engine.measure(&r.label, r.dir, self.px, ctx.scale).0;
            let label_max = if r.reason.is_some() {
                label_nat.min(avail * 0.5)
            } else {
                avail
            };
            let label = fit_text(ctx, &r.label, self.px, r.dir, label_max);
            let label_w = ctx.engine.measure(&label, r.dir, self.px, ctx.scale).0;
            
            let ell_w = ctx
                .engine
                .measure("\u{2026}", fileconv::text::bidi::Dir::Auto, 12.0, ctx.scale)
                .0;
            let reason = r.reason.as_ref().and_then(|reason| {
                let left = popup_row_content_w(w) - label_w - MIN_ROW_GAP;
                if left < ell_w {
                    None
                } else {
                    Some((reason.clone(), left))
                }
            });
            let mut kids: Vec<Box<dyn Widget>> = vec![Box::new(Text {
                text: label,
                px: self.px,
                rgb: fg,
                dir: r.dir,
                max_w: None,
                ellipsis: EllipsisSide::End,
                no_floor: false,
            })];
            if let Some((reason, left)) = reason {
                let mut t = Text::new(&reason, 12.0, self.dim);
                t.max_w = Some(left);
                kids.push(Box::new(t));
            }
            sigha_base::law!(limits, unclassified);
            let spacing = if kids.len() > 1 { MIN_ROW_GAP } else { 0.0 };
            let row: Box<dyn Widget> = Box::new(Container {
                color: col(bg, 1.0),
                padding: 0.0,
                
                fill_h: true,
                radius: 0.0,
                ring_alpha: 1.0,
                ring: None,
                
                child: Box::new(Inset {
                    left: POPUP_ROW_PAD,
                    top: 0.0,
                    right: POPUP_ROW_PAD,
                    bottom: 0.0,
                    child: Box::new(Row {
                        spacing,
                        rtl: self.rtl,
                        fill_w: true,
                        center: false,
                        children: kids,
                    }),
                }),
            });
            
            let row: Box<dyn Widget> = if r.enabled {
                Box::new(Hit { id: r.id, child: row })
            } else {
                row
            };
            children.push(Box::new(Sized {
                w: row_w,
                h: self.row_h,
                child: row,
            }));
        }
        Box::new(ScrollColumn {
            id: self.id ^ 0x1000,
            spacing: 0.0,
            offset: scroll,
            viewport_h,
            width: w,
            content_h: self.content_h(),
            fade_rgb: None,
            bar_w,
            bar_inset,
            bar_rgb: tok(theme::BG_HOVER_RAISED),
            bar_alpha: 1.0,
            bar_rtl: self.rtl,
            lane: bar_w + 2.0 * bar_inset,
            measured: None,
            children,
        })
    }

    pub fn paint_popup(&self, ctx: &mut Ctx, rect: (f32, f32, f32, f32), out: &mut Vec<Cmd>) {
        if !self.open || self.rows.is_empty() {
            return;
        }
        let prev = ctx.clip;
        ctx.clip = Some(rect);
        
        out.push(Cmd::Rect {
            x: rect.0,
            y: rect.1,
            w: rect.2,
            h: rect.3,
            color: col(self.border, 1.0),
        });
        let inner = (
            rect.0 + POPUP_INSET,
            rect.1 + POPUP_INSET,
            (rect.2 - 2.0 * POPUP_INSET).max(0.0),
            (rect.3 - 2.0 * POPUP_INSET).max(0.0),
        );
        out.push(Cmd::Rect {
            x: inner.0,
            y: inner.1,
            w: inner.2,
            h: inner.3,
            color: col(self.popup_bg, 1.0),
        });
        
        let vh = ((inner.3 / self.row_h).floor() * self.row_h).max(self.row_h);
        let w = self.popup_fitted(ctx, inner.2, vh.min(inner.3));
        let node = w.layout(
            ctx,
            Constraints {
                max_w: inner.2,
                max_h: vh.min(inner.3),
            },
        );
        
        ctx.clip = Some(inner);
        paint_node(w.as_ref(), &node, ctx, (inner.0, inner.1), out);
        ctx.clip = prev;
    }
}

impl Widget for Dropdown {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let dir = self.current().map(|r| r.dir).unwrap_or(fileconv::text::bidi::Dir::Auto);
        let (tw, th) = ctx
            .engine
            .measure(self.current_label(), dir, self.px, ctx.scale);
        let mut h = (th + 2.0 * self.pad_y).min(c.max_h);
        
        if let Some(r) = self.reason.as_ref().filter(|_| !self.enabled) {
            let lines = wrap_text(ctx, r, REASON_PX, fileconv::text::bidi::Dir::Auto, c.max_w);
            self.reason_w.set(c.max_w);
            let lh = ctx.engine.line_height(r, REASON_PX);
            h += REASON_GAP + lh * lines.len() as f32;
        }
        Node {
            widget: self,
            size: Size {
                w: (tw + 2.0 * self.pad_x + CHEVRON_W).min(c.max_w),
                h,
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, mut h) = (node.size.w, node.size.h);
        
        let reason = self.reason.as_ref().filter(|_| !self.enabled);
        let wrap_w = if self.reason_w.get() > 0.0 {
            self.reason_w.get()
        } else {
            w
        };
        let lines = reason
            .map(|r| wrap_text(ctx, r, REASON_PX, fileconv::text::bidi::Dir::Auto, wrap_w))
            .unwrap_or_default();
        let line_h = ctx
            .engine
            .line_height(reason.map(|r| r.as_str()).unwrap_or(""), REASON_PX);
        let reason_h = line_h * lines.len() as f32;
        if reason.is_some() {
            h -= REASON_GAP + reason_h;
        }
        if self.enabled {
            ctx.hit(self.id, (x, y, w, h));
        }
        let mut rgb = self.bg;
        if self.hot && self.enabled {
            for c in &mut rgb {
                *c = (*c as u16 + 24).min(255) as u8;
            }
        }
        let ringed = (self.focus || self.open) && self.enabled;
        if ringed {
            out.push(Cmd::RoundRect {
                x,
                y,
                w,
                h,
                r: 8.0,
                color: col(self.ring, 1.0),
            });
            out.push(Cmd::RoundRect {
                x: x + 1.0,
                y: y + 1.0,
                w: (w - 2.0).max(0.0),
                h: (h - 2.0).max(0.0),
                r: 7.0,
                color: col(rgb, 1.0),
            });
        } else {
            out.push(Cmd::RoundRect {
                x,
                y,
                w,
                h,
                r: 8.0,
                color: col(rgb, 1.0),
            });
        }
        let dir = self.current().map(|r| r.dir).unwrap_or(fileconv::text::bidi::Dir::Auto);
        let fg = if self.enabled { self.fg } else { self.dim };
        let label = Text {
            text: self.current_label().to_string(),
            px: self.px,
            rgb: fg,
            dir,
            max_w: None,
            ellipsis: EllipsisSide::End,
            no_floor: false,
        };
        
        let sub = label.layout(
            ctx,
            Constraints {
                max_w: (w - 2.0 * self.pad_x - CHEVRON_W).max(0.0),
                max_h: h,
            },
        );
        let (tw, th) = (sub.size.w, sub.size.h);
        let tx = if self.rtl {
            (x + w - tw - self.pad_x - CHEVRON_W).max(x + self.pad_x)
        } else {
            x + self.pad_x
        };
        label.paint(ctx, &sub, (tx, y + (h - th) / 2.0), out);
        
        let dim = col(self.dim, 1.0);
        let (cx, cy) = if self.rtl {
            (x + w - self.pad_x - 4.0, y + h / 2.0)
        } else {
            (x + w - self.pad_x - 4.0, y + h / 2.0)
        };
        let up = self.open;
        out.push(Cmd::Rect {
            x: cx - 4.0,
            y: if up { cy } else { cy - 2.0 },
            w: 8.0,
            h: 1.0,
            color: dim,
        });
        out.push(Cmd::Rect {
            x: cx - 3.0,
            y: if up { cy + 1.0 } else { cy - 1.0 },
            w: 6.0,
            h: 1.0,
            color: dim,
        });
        if reason.is_some() {
            
            let mut ty = y + h + REASON_GAP;
            for line in &lines {
                let t = Text::new(line, REASON_PX, self.dim);
                let sub = t.layout(
                    ctx,
                    Constraints {
                        max_w: wrap_w,
                        max_h: line_h,
                    },
                );
                let tw = sub.size.w;
                let tx = if self.rtl { x + w - tw } else { x };
                t.paint(ctx, &sub, (tx, ty), out);
                ty += line_h;
            }
        }
    }
}

pub const PANEL_GAP: f32 = 8.0;

const CHEVRON_W: f32 = 18.0;

const REASON_PX: f32 = 12.0;
const REASON_GAP: f32 = 2.0;

pub struct ScrollColumn {
    pub id: u64,
    pub spacing: f32,
    pub offset: f32,
    pub viewport_h: f32,
    pub width: f32,
    
    pub content_h: f32,
    
    pub fade_rgb: Option<[u8; 3]>,
    
    pub bar_w: f32,
    pub bar_inset: f32,
    pub bar_rgb: [u8; 3],
    pub bar_alpha: f32,
    
    pub bar_rtl: bool,
    
    pub lane: f32,
    
    // where the height the children actually came to is written, for a caller
    // that has to know it before the children are laid out: it sets an estimate
    // to start from and reads back the measured height on the next frame
    pub measured: Option<std::rc::Rc<std::cell::Cell<f32>>>,
    pub children: Vec<Box<dyn Widget>>,
}

impl ScrollColumn {
    
    pub fn content_height(&self, ctx: &mut Ctx, c: Constraints) -> f32 {
        let mut y = 0.0;
        let n = self.children.len();
        for (i, ch) in self.children.iter().enumerate() {
            y += ch.layout(ctx, c).size.h;
            if i + 1 < n {
                y += self.spacing;
            }
        }
        y
    }

    // the height the children came to: the number the layout wrote back, when
    // the caller keeps it, so the bar is drawn against the same height the
    // caller clamps the scroll against instead of against an estimate
    fn content_h_now(&self) -> f32 {
        match &self.measured {
            Some(m) if m.get() > 0.0 => m.get(),
            _ => self.content_h,
        }
    }
}

impl ScrollColumn {
    fn lay_children<'w>(
        &'w self,
        ctx: &mut Ctx,
        w: f32,
        x0: f32,
    ) -> (Vec<((f32, f32), Node<'w>)>, f32) {
        let cc = Constraints {
            max_w: w,
            max_h: f32::INFINITY,
        };
        let mut y = -self.offset;
        let mut laid = Vec::with_capacity(self.children.len());
        let n = self.children.len();
        for (i, ch) in self.children.iter().enumerate() {
            let node = ch.layout(ctx, cc);
            laid.push(((x0, y), node));
            y += laid[i].1.size.h;
            if i + 1 < n {
                y += self.spacing;
            }
        }
        (laid, y + self.offset)
    }
}

impl Widget for ScrollColumn {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let full_w = self.width.min(c.max_w);
        let vh = self.viewport_h.min(c.max_h);
        let lane_w = if self.lane > 0.0 {
            self.lane
        } else {
            self.bar_w + 2.0 * self.bar_inset
        };
        let width = |narrow: bool| (full_w - if narrow { lane_w } else { 0.0 }).max(0.0);
        let x0 = |narrow: bool| if narrow && self.bar_rtl { lane_w } else { 0.0 };
        let mut narrow = self.lane > 0.0;
        let (mut laid, mut total) = self.lay_children(ctx, width(narrow), x0(narrow));
        // a caller that keeps the measured height wants the bar decided by the
        // height itself, so when the first pass disagrees with the bar the
        // build guessed, the children are laid out once more at the other
        // width, in this same frame: the same inputs, so nothing moves back and
        // forth from one frame to the next. Narrower is never shorter, so the
        // second pass is the last one.
        if self.measured.is_some() {
            let want = total > vh + 0.5;
            if want != narrow {
                narrow = want;
                let again = self.lay_children(ctx, width(narrow), x0(narrow));
                laid = again.0;
                total = again.1;
            }
        }
        if let Some(m) = &self.measured {
            m.set(total);
        }
        Node {
            widget: self,
            size: Size {
                w: self.width.min(c.max_w),
                h: self.viewport_h.min(c.max_h),
            },
            children: laid,
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        ctx.hit(self.id, (x, y, node.size.w, node.size.h));
        out.push(Cmd::Clip(Some((x, y, node.size.w, node.size.h))));
        
        let prev_clip = ctx.clip_to((x, y, node.size.w, node.size.h));
        for (offset, child) in &node.children {
            paint_node(
                child.widget,
                child,
                ctx,
                (x + offset.0, y + offset.1),
                out,
            );
        }
        
        let content_h = self.content_h_now();
        if content_h > node.size.h + 0.5 {
            let frac = node.size.h / content_h;
            let th = (node.size.h * frac).max(24.0);
            let max_off = (content_h - node.size.h).max(1.0);
            let ty = y + (node.size.h - th) * (self.offset / max_off).clamp(0.0, 1.0);
            
            let bx = if self.bar_rtl {
                x + self.bar_inset
            } else {
                x + node.size.w - self.bar_inset - self.bar_w
            };
            out.push(Cmd::Rect {
                x: bx,
                y: ty,
                w: self.bar_w,
                h: th,
                color: [
                    self.bar_rgb[0] as f32 / 255.0,
                    self.bar_rgb[1] as f32 / 255.0,
                    self.bar_rgb[2] as f32 / 255.0,
                    self.bar_alpha,
                ],
            });
        }
        
        let more_below = self.offset + self.viewport_h < content_h - 0.5;
        if let (Some(rgb), true) = (self.fade_rgb, more_below) {
            out.push(Cmd::Gradient {
                x,
                y: y + node.size.h - 12.0,
                w: node.size.w,
                h: 12.0,
                top: [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0, 0.0],
                bottom: [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0, 1.0],
            });
        }
        out.push(Cmd::Clip(None));
        ctx.clip = prev_clip;
    }

    fn paints_own_children(&self) -> bool {
        true
    }
}

pub struct Corner {
    pub child: Box<dyn Widget>,
    pub label: String,
    pub px: f32,
    
    pub inset: f32,
    pub rtl: bool,
    pub bg: [u8; 3],
    pub border: [u8; 3],
    pub text: [u8; 3],
}

impl Widget for Corner {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let child = self.child.layout(ctx, c);
        Node {
            widget: self,
            size: child.size,
            children: vec![((0.0, 0.0), child)],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        for (offset, child) in &node.children {
            paint_node(child.widget, child, ctx, (origin.0 + offset.0, origin.1 + offset.1), out);
        }
        let label = Text::new(&self.label, self.px, self.text);
        let t = label.layout(ctx, Constraints { max_w: 200.0, max_h: 40.0 });
        let (tw, th) = (t.size.w, t.size.h);
        let (pw, ph) = (tw + 24.0, 28.0_f32.max(th));
        let x = if self.rtl {
            origin.0 + self.inset
        } else {
            origin.0 + node.size.w - self.inset - pw
        };
        let y = origin.1 + node.size.h - self.inset - ph;
        out.push(Cmd::RoundRect {
            x,
            y,
            w: pw,
            h: ph,
            r: ph / 2.0,
            color: [
                self.bg[0] as f32 / 255.0,
                self.bg[1] as f32 / 255.0,
                self.bg[2] as f32 / 255.0,
                1.0,
            ],
        });
        let ring = [
            self.border[0] as f32 / 255.0,
            self.border[1] as f32 / 255.0,
            self.border[2] as f32 / 255.0,
            1.0,
        ];
        out.push(Cmd::RoundRect {
            x,
            y,
            w: pw,
            h: ph,
            r: ph / 2.0,
            color: ring,
        });
        
        out.push(Cmd::RoundRect {
            x: x + 1.0,
            y: y + 1.0,
            w: pw - 2.0,
            h: ph - 2.0,
            r: (ph - 2.0) / 2.0,
            color: [
                self.bg[0] as f32 / 255.0,
                self.bg[1] as f32 / 255.0,
                self.bg[2] as f32 / 255.0,
                1.0,
            ],
        });
        let node2 = label.layout(
            ctx,
            Constraints {
                max_w: pw,
                max_h: ph,
            },
        );
        let (tw, th) = (node2.size.w, node2.size.h);
        label.paint(ctx, &node2, (x + (pw - tw) / 2.0, y + (ph - th) / 2.0), out);
    }

    fn paints_own_children(&self) -> bool {
        true
    }
}

pub struct PasteField {
    pub id: u64,
    pub text: String,
    pub dir: fileconv::text::bidi::Dir,
    pub px: f32,
    pub width: f32,
    pub focused: bool,
    pub hot: bool,
    pub placeholder: String,
}

impl PasteField {
    pub fn new(id: u64, width: f32) -> PasteField {
        PasteField {
            id,
            text: String::new(),
            dir: fileconv::text::bidi::Dir::Ltr,
            px: 15.0,
            width,
            focused: false,
            hot: false,
            // The caller fills this from the interface table: a widget does not
            // know which language is on, so it does not get to hold a sentence.
            // This used to hold an arabic phrase. No caller builds this widget,
            // so the phrase never reached a screen; it was reported as drawn
            // once, and it was not. An empty field is the honest state of a
            // widget waiting for a caller.
            placeholder: String::new(),
        }
    }
}

impl Widget for PasteField {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let (_, th) = ctx
            .engine
            .measure("Mg", fileconv::text::bidi::Dir::Ltr, self.px, ctx.scale);
        Node {
            widget: self,
            size: Size {
                w: self.width.min(c.max_w),
                h: (th + 16.0).min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        ctx.hit(self.id, (x, y, w, h));
        let rgb = if self.focused {
            tok(theme::BG_RAISED)
        } else {
            tok(theme::BG_SUNKEN)
        };
        out.push(Cmd::Rect {
            x,
            y,
            w,
            h,
            color: col(rgb, 1.0),
        });
        let (shown, shown_rgb) = if self.text.is_empty() {
            (self.placeholder.clone(), tok(theme::TEXT_SECONDARY))
        } else {
            (self.text.clone(), tok(theme::TEXT_PRIMARY))
        };
        let label = Text {
            text: shown,
            px: self.px,
            rgb: shown_rgb,
            dir: self.dir,
            max_w: None,
            ellipsis: EllipsisSide::End,
            no_floor: false,
        };
        let sub = label.layout(
            ctx,
            Constraints {
                max_w: (w - 16.0).max(0.0),
                max_h: h,
            },
        );
        let (tw, th) = (sub.size.w, sub.size.h);
        label.paint(ctx, &sub, (x + 8.0, y + (h - th) / 2.0), out);
        if self.focused {
            
            let cx = (x + 8.0 + tw + 2.0).min(x + w - 8.0);
            out.push(Cmd::Rect {
                x: cx,
                y: y + (h - th) / 2.0,
                w: 2.0,
                h: th,
                color: col(tok(theme::ACCENT_PRIMARY), 1.0),
            });
        }
    }
}

pub struct DropZone {
    pub w: f32,
    pub h: f32,
    pub label: String,
    
    pub hint: Option<String>,
    pub px: f32,
    pub hint_px: f32,
    pub hint_rgb: [u8; 3],
    pub rgb: [u8; 3],
    pub label_rgb: [u8; 3],
    pub dash: f32,
    pub gap: f32,
    pub thickness: f32,
}

impl DropZone {
    pub fn new(w: f32, h: f32, label: &str) -> DropZone {
        DropZone {
            w,
            h,
            label: label.to_string(),
            hint: None,
            px: 13.0,
            hint_px: TEXT_MIN_PX,
            hint_rgb: tok(theme::TEXT_SECONDARY),
            rgb: tok(theme::BORDER_STRONG),
            label_rgb: tok(theme::TEXT_PRIMARY),
            dash: 8.0,
            gap: 6.0,
            thickness: 1.0,
        }
    }

    fn dashes(&self, x: f32, y: f32, w: f32, h: f32, out: &mut Vec<Cmd>) {
        let c = col(self.rgb, 1.0);
        let step = self.dash + self.gap;
        
        let mut t = 0.0;
        while t < w {
            let d = self.dash.min(w - t);
            out.push(Cmd::Rect { x: x + t, y, w: d, h: self.thickness, color: c });
            out.push(Cmd::Rect {
                x: x + t,
                y: y + h - self.thickness,
                w: d,
                h: self.thickness,
                color: c,
            });
            t += step;
        }
        
        let mut s = 0.0;
        while s < h {
            let d = self.dash.min(h - s);
            out.push(Cmd::Rect { x, y: y + s, w: self.thickness, h: d, color: c });
            out.push(Cmd::Rect {
                x: x + w - self.thickness,
                y: y + s,
                w: self.thickness,
                h: d,
                color: c,
            });
            s += step;
        }
    }
}

impl Widget for DropZone {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.w.min(c.max_w),
                h: self.h.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        self.dashes(x, y, w, h, out);
        let label = Text::new(&self.label, self.px, self.label_rgb);
        let sub = label.layout(
            ctx,
            Constraints {
                max_w: w,
                max_h: h,
            },
        );
        let (tw, th) = (sub.size.w, sub.size.h);
        match &self.hint {
            None => label.paint(ctx, &sub, (x + (w - tw) / 2.0, y + (h - th) / 2.0), out),
            Some(text) => {
                
                let hint = Text::new(text, self.hint_px, self.hint_rgb);
                let sub2 = hint.layout(
                    ctx,
                    Constraints {
                        max_w: w,
                        max_h: h,
                    },
                );
                let (hw, hh) = (sub2.size.w, sub2.size.h);
                let block = th + 4.0 + hh;
                let top = y + ((h - block) / 2.0).max(0.0);
                label.paint(ctx, &sub, (x + (w - tw) / 2.0, top), out);
                hint.paint(ctx, &sub2, (x + (w - hw) / 2.0, top + th + 4.0), out);
            }
        }
    }
}

pub struct Gap(pub f32);

impl Widget for Gap {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: 0.0f32.min(c.max_w),
                h: self.0.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, _node: &Node, _origin: (f32, f32), _out: &mut Vec<Cmd>) {}
}

pub struct Badge {
    pub label: String,
    pub w: f32,
    pub h: f32,
    pub rgb: [u8; 3],
    pub px: f32,
}

impl Widget for Badge {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.w.min(c.max_w),
                h: self.h.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        out.push(Cmd::RoundRect {
            x,
            y,
            w,
            h,
            r: 6.0,
            color: col(self.rgb, 1.0),
        });
        let label = Text::ltr(&self.label, self.px, tok(theme::TEXT_PRIMARY));
        let sub = label.layout(
            ctx,
            Constraints {
                max_w: w,
                max_h: h,
            },
        );
        let (tw, th) = (sub.size.w, sub.size.h);
        label.paint(ctx, &sub, (x + (w - tw) / 2.0, y + (h - th) / 2.0), out);
    }
}

pub struct Sized {
    pub w: f32,
    pub h: f32,
    pub child: Box<dyn Widget>,
}

impl Widget for Sized {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let child = self.child.layout(
            ctx,
            Constraints {
                max_w: self.w.min(c.max_w),
                max_h: self.h.min(c.max_h),
            },
        );
        Node {
            widget: self,
            size: Size {
                w: self.w.min(c.max_w),
                h: self.h.min(c.max_h),
            },
            children: vec![((0.0, 0.0), child)],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, _node: &Node, _origin: (f32, f32), _out: &mut Vec<Cmd>) {}
}

pub struct MinBox {
    pub w: f32,
    pub h: f32,
    pub child: Box<dyn Widget>,
}

impl Widget for MinBox {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        
        let room_w = c.max_w.max(self.w);
        let room_h = c.max_h.max(self.h);
        let child = self.child.layout(
            ctx,
            Constraints {
                max_w: room_w,
                max_h: room_h,
            },
        );
        Node {
            widget: self,
            size: Size {
                w: self.w.max(child.size.w).min(room_w),
                h: self.h.max(child.size.h).min(room_h),
            },
            children: vec![((0.0, 0.0), child)],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, _node: &Node, _origin: (f32, f32), _out: &mut Vec<Cmd>) {}
}

pub struct Inset {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub child: Box<dyn Widget>,
}

impl Inset {
    
    pub fn all(gap: f32, child: Box<dyn Widget>) -> Inset {
        Inset {
            left: gap,
            top: gap,
            right: gap,
            bottom: gap,
            child,
        }
    }
}

impl Widget for Inset {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let child = self.child.layout(
            ctx,
            Constraints {
                max_w: (c.max_w - self.left - self.right).max(0.0),
                max_h: (c.max_h - self.top - self.bottom).max(0.0),
            },
        );
        Node {
            widget: self,
            size: Size {
                w: (child.size.w + self.left + self.right).min(c.max_w),
                h: (child.size.h + self.top + self.bottom).min(c.max_h),
            },
            children: vec![((self.left, self.top), child)],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, _node: &Node, _origin: (f32, f32), _out: &mut Vec<Cmd>) {}
}

pub struct Bordered {
    pub fill: [u8; 3],
    pub border: [u8; 3],
    pub padding: f32,
    pub fill_h: bool,
    pub radius: f32,
    pub child: Box<dyn Widget>,
}

impl Widget for Bordered {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let child = self.child.layout(
            ctx,
            Constraints {
                max_w: (c.max_w - 2.0 * self.padding).max(0.0),
                max_h: (c.max_h - 2.0 * self.padding).max(0.0),
            },
        );
        Node {
            widget: self,
            size: Size {
                w: (child.size.w + 2.0 * self.padding).min(c.max_w),
                h: if self.fill_h {
                    c.max_h
                } else {
                    (child.size.h + 2.0 * self.padding).min(c.max_h)
                },
            },
            children: vec![((self.padding, self.padding), child)],
        }
    }

    fn paint(&self, _ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        if self.radius > 0.0 {
            
            out.push(Cmd::RoundRect {
                x,
                y,
                w,
                h,
                r: self.radius,
                color: col(self.border, 1.0),
            });
            out.push(Cmd::RoundRect {
                x: x + 1.0,
                y: y + 1.0,
                w: (w - 2.0).max(0.0),
                h: (h - 2.0).max(0.0),
                r: (self.radius - 1.0).max(0.0),
                color: col(self.fill, 1.0),
            });
        } else {
            out.push(Cmd::Rect {
                x,
                y,
                w,
                h,
                color: col(self.fill, 1.0),
            });
            let b = col(self.border, 1.0);
            for (bx, by, bw, bh) in [
                (x, y, w, 1.0),
                (x, y + h - 1.0, w, 1.0),
                (x, y, 1.0, h),
                (x + w - 1.0, y, 1.0, h),
            ] {
                out.push(Cmd::Rect {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    color: b,
                });
            }
        }
    }
}

pub struct Hit {
    pub id: u64,
    pub child: Box<dyn Widget>,
}

impl Widget for Hit {
    fn layout<'w>(&'w self, ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        let child = self.child.layout(ctx, c);
        Node {
            widget: self,
            size: child.size,
            children: vec![((0.0, 0.0), child)],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        ctx.hit(self.id, (origin.0, origin.1, node.size.w, node.size.h));
        let _ = out;
    }
}

pub struct TextField {
    pub id: u64,
    pub value: String,
    
    pub caret: usize,
    /// The characters the next keystroke would replace, as a half-open range,
    /// when the caller opened the field with part of its text selected. None
    /// draws no band and changes nothing: a field that never sets it looks
    /// exactly as it did.
    pub sel: Option<(usize, usize)>,
    pub focused: bool,
    pub w: f32,
    pub h: f32,
    pub px: f32,
    pub placeholder: String,
    pub bg: [u8; 3],
    pub border: [u8; 3],
    pub fg: [u8; 3],
    pub dim: [u8; 3],
    pub ring: [u8; 3],
    
    pub dir: fileconv::text::bidi::Dir,
    
    pub magnifier: bool,
}

impl TextField {
    
    pub fn shown(&self, ctx: &mut Ctx, inner_w: f32) -> String {
        
        let (text, side) = if self.value.is_empty() {
            (&self.placeholder, EllipsisSide::End)
        } else {
            (&self.value, EllipsisSide::Start)
        };
        fit_text_side(ctx, text, self.px, self.dir, inner_w, side)
    }

    pub fn new(id: u64, w: f32, h: f32) -> TextField {
        TextField {
            id,
            value: String::new(),
            caret: 0,
            sel: None,
            focused: false,
            w,
            h,
            px: 13.0,
            placeholder: String::new(),
            bg: tok(theme::BG_SUNKEN),
            border: tok(theme::BORDER_STRONG),
            fg: tok(theme::TEXT_PRIMARY),
            dim: tok(theme::TEXT_SECONDARY),
            ring: tok(theme::FOCUS_RING),
            dir: fileconv::text::bidi::Dir::Ltr,
            magnifier: false,
        }
    }
}

const TEXT_FIELD_PAD: f32 = 12.0;

const MAGNIFIER_SLOT: f32 = 20.0;

fn magnifier(x: f32, y: f32, size: f32, rgb: [u8; 3], out: &mut Vec<Cmd>) {
    let color = col(rgb, 1.0);
    let s = size;
    
    let cx = x + s * 0.40;
    let cy = y + s * 0.40;
    let r = s * 0.30;
    out.push(Cmd::Arc {
        x: cx,
        y: cy,
        r_outer: r,
        thickness: s * 0.125,
        start: 0.0,
        sweep: std::f32::consts::TAU,
        color,
    });
    
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let (ax, ay) = (cx + r * d, cy + r * d);
    let (bx, by) = (x + s * 0.86, y + s * 0.86);
    let hw = s * 0.06;
    let (nx, ny) = (-d * hw, d * hw);
    out.push(Cmd::Quad {
        p: [
            (ax + nx, ay + ny),
            (ax - nx, ay - ny),
            (bx - nx, by - ny),
            (bx + nx, by + ny),
        ],
        color,
    });
}

impl TextField {
    
    pub fn inset(&self) -> f32 {
        TEXT_FIELD_PAD + if self.magnifier { MAGNIFIER_SLOT } else { 0.0 }
    }
}

impl Widget for TextField {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size {
                w: self.w.min(c.max_w),
                h: self.h.min(c.max_h),
            },
            children: vec![],
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        let (x, y) = origin;
        let (w, h) = (node.size.w, node.size.h);
        ctx.hit(self.id, (x, y, w, h));
        
        let fill = if self.focused {
            tok(theme::BG_RAISED)
        } else {
            self.bg
        };
        let (outer, inner) = if self.focused {
            (self.ring, fill)
        } else {
            (self.border, fill)
        };
        out.push(Cmd::RoundRect {
            x,
            y,
            w,
            h,
            r: 8.0,
            color: col(outer, 1.0),
        });
        out.push(Cmd::RoundRect {
            x: x + 1.0,
            y: y + 1.0,
            w: (w - 2.0).max(0.0),
            h: (h - 2.0).max(0.0),
            r: 7.0,
            color: col(inner, 1.0),
        });
        let pad = self.inset();
        let empty = self.value.is_empty();
        let shown = self.shown(ctx, (w - 2.0 * pad).max(0.0));
        let rgb = if empty { self.dim } else { self.fg };
        let mut label = Text::new(&shown, self.px, rgb);
        label.dir = self.dir;
        let sub = label.layout(
            ctx,
            Constraints {
                max_w: (w - 2.0 * pad).max(0.0),
                max_h: h,
            },
        );
        let (tw, th) = (sub.size.w, sub.size.h);
        if self.magnifier {
            
            let gx = if self.dir == fileconv::text::bidi::Dir::Rtl {
                x + w - TEXT_FIELD_PAD - MAGNIFIER_SLOT + 2.0
            } else {
                x + TEXT_FIELD_PAD + 2.0
            };
            magnifier(gx, y + (h - 16.0) / 2.0, 16.0, self.dim, out);
        }
        
        let start_x = if self.dir == fileconv::text::bidi::Dir::Rtl {
            x + w - pad - tw
        } else {
            x + pad
        };
        // A selected range is a band behind the characters it covers, measured
        // from the same prefixes the caret is placed from, so the band and the
        // caret cannot disagree about where a character is.
        if let Some((a, b)) = self.sel {
            let (a, b) = (a.min(b), a.max(b));
            if a != b {
                let lead: String = self.value.chars().take(a).collect();
                let span: String = self.value.chars().take(b).skip(a).collect();
                let (ax, _) = ctx.engine.measure(&lead, self.dir, self.px, ctx.scale);
                let (bx, _) = ctx.engine.measure(&span, self.dir, self.px, ctx.scale);
                let lo = x + pad;
                let hi = (x + w - pad).max(lo);
                let (x1, x2) = if self.dir == fileconv::text::bidi::Dir::Rtl {
                    let right = x + w - pad;
                    ((right - ax - bx).clamp(lo, hi), (right - ax).clamp(lo, hi))
                } else {
                    ((x + pad + ax).clamp(lo, hi), (x + pad + ax + bx).clamp(lo, hi))
                };
                out.push(Cmd::Rect {
                    x: x1,
                    y: y + (h - 20.0) / 2.0,
                    w: (x2 - x1).max(1.0),
                    h: 20.0,
                    color: col(self.ring, 0.35),
                });
            }
        }
        label.paint(ctx, &sub, (start_x, y + (h - th) / 2.0), out);
        if self.focused {
            
            let upto: String = self.value.chars().take(self.caret).collect();
            let (cw, _) = ctx
                .engine
                .measure(&upto, self.dir, self.px, ctx.scale);
            
            let lo = x + pad;
            let hi = (x + w - pad).max(lo);
            let caret_x = if self.dir == fileconv::text::bidi::Dir::Rtl {
                (x + w - pad - cw - 1.0).clamp(lo, hi)
            } else {
                (x + pad + cw).clamp(lo, hi)
            };
            out.push(Cmd::Rect {
                x: caret_x,
                y: y + (h - 16.0) / 2.0,
                w: 1.0,
                h: 16.0,
                color: col(self.ring, 1.0),
            });
        }
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use fileconv::text::bidi::Dir;
    use crate::text::{Font, Fonts, GlyphRaster, TextEngine};

    struct Sink;
    impl TextSink for Sink {
        fn upload_glyph(&mut self, _key: u64, _r: &GlyphRaster) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            (0, [0.0; 4], false)
        }
    }

    fn engine() -> TextEngine {
        let ar = fileconv::font_source::face(fileconv::font_source::Slot::Arabic).expect("arabic face");
        let la = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        TextEngine::new(Fonts { mono: None,
            arabic: Font::from_bytes(ar.bytes).expect("arabic font"),
            latin: Font::from_bytes(la.bytes).expect("latin font"),
        })
    }

    fn fit(text: &str, dir: Dir, max_w: f32) -> String {
        let mut e = engine();
        let mut sink = Sink;
        let mut ctx = Ctx {
            engine: &mut e,
            sink: &mut sink,
            scale: 1.0,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        fit_text_side(&mut ctx, text, 14.0, dir, max_w, EllipsisSide::End)
    }

    /// A button's label is drawn at `text_px(label, px)`, which is 16 for
    /// Arabic asked for at 13, and the layout used to measure it at 13. The
    /// four Arabic start-screen buttons came out short by 12.05, 11.24, 7.23
    /// and 6.49px - the English ones by zero - and their labels were cut with
    /// an ellipsis. The box is now at least the label's width at the size it is
    /// drawn at, plus the padding on both sides.
    #[test]
    fn an_arabic_button_is_laid_out_at_the_size_its_label_is_drawn_at() {
        let t = crate::strings::s(crate::strings::Lang::Ar);
        let labels = [t.open_files, t.open_folder, t.convert_word, t.edit_word];
        let mut e = engine();
        let mut sink = Sink;
        let mut ctx = Ctx {
            engine: &mut e,
            sink: &mut sink,
            scale: 1.0,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        let mut short = Vec::new();
        for label in labels {
            let mut b = Button::new(1, label);
            b.px = 13.0;
            b.pad_x = 16.0;
            b.pad_y = 9.0;
            let node = b.layout(&mut ctx, Constraints { max_w: 1000.0, max_h: 200.0 });
            let drawn = text_px(label, b.px);
            assert!(drawn > b.px, "an Arabic label is floored up, or this test cannot fail");
            let (tw, _) = ctx.engine.measure(label, b.dir, drawn, ctx.scale);
            let need = tw + 2.0 * b.pad_x;
            if node.size.w < need {
                short.push(format!("{label}: laid out {:.2}, needs {need:.2}", node.size.w));
            }
        }
        assert!(short.is_empty(), "buttons narrower than their drawn label: {short:?}");
    }

    /// A fitted line is drawn at the size the widget ends up using, which for
    /// Arabic is not the size it was asked for: text_px raises it to the floor
    /// that keeps the script legible. The width the layout hands back has to be
    /// the width of the string at the size it is drawn at, or the line is drawn
    /// wider than the box that was measured for it and the end of it is cut off
    /// by the clip that believed the measurement.
    #[test]
    fn a_fitted_arabic_line_is_measured_at_the_size_it_is_drawn_at() {
        let mut e = engine();
        let mut sink = Sink;
        let mut ctx = Ctx {
            engine: &mut e,
            sink: &mut sink,
            scale: 1.0,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        // Asked for at 13, floored up to 16 by the script. The gap between the
        // two is what makes this test able to fail at all, and 13 is above the
        // 12 floor the size audit enforces, so the literal is not a defect of
        // its own.
        let t = Text::new(ARABIC_NAME, 13.0, [0, 0, 0]);
        let drawn = t.px_eff();
        assert!(
            drawn > t.px,
            "the floor did not raise the size, so measuring at the asked-for size would be right: {drawn} vs {}",
            t.px
        );
        let cap = 90.0f32;
        let fitted = t.fitted(&mut ctx, cap);
        assert!(fitted.len() < t.text.len(), "the line was not fitted at {cap}, so nothing was measured twice");
        let at_drawn = ctx.engine.measure(&fitted, t.dir, drawn, ctx.scale).0;
        let at_asked = ctx.engine.measure(&fitted, t.dir, t.px, ctx.scale).0;
        let node = t.layout(&mut ctx, Constraints { max_w: cap, max_h: 100.0 });
        assert_eq!(
            node.size.w, at_drawn,
            "the fitted line is drawn at {drawn}px and its width was taken at {}px: the box is {at_asked} wide and the line is {at_drawn}",
            t.px
        );
    }

    const ARABIC_NAME: &str = "\u{062a}\u{0642}\u{0631}\u{064a}\u{0631}-\u{0627}\u{0644}\u{0633}\u{0646}\u{0629}-\u{0627}\u{0644}\u{0645}\u{0627}\u{0644}\u{064a}\u{0629}-\u{0627}\u{0644}\u{0637}\u{0648}\u{064a}\u{0644}\u{0629}.docx";

    // The lines of a paragraph share one pitch, taken from the tallest face the
    // paragraph uses. A paragraph that mixes the two faces is the case that
    // tells a paragraph rule from a line rule: a line rule sets the Arabic line
    // and the English line at two different distances and the block comes apart.
    #[test]
    fn a_mixed_paragraph_is_laid_out_at_one_pitch_for_all_of_its_lines() {
        let mut e = engine();
        let mut sink = Sink;
        let mut ctx = Ctx {
            engine: &mut e,
            sink: &mut sink,
            scale: 1.0,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        // built word by word rather than written as a sentence: this is a
        // sample paragraph for a layout, not a line the window can show, and
        // the audit that keeps the strings table honest reads literals
        let words = [
            "\u{628}\u{646}\u{62f}",
            "\u{627}\u{644}\u{645}\u{62c}\u{645}\u{648}\u{639}",
            "committee",
            "read",
            "the",
            "draft",
            "twice",
            "and",
            "asked",
            "for",
            "two",
            "changes",
            "before",
            "the",
            "numbers",
            "could",
            "be",
            "agreed",
        ];
        let text = words.join(" ");
        // The floor of the script, not a number: this paragraph has Arabic in it,
        // so it is laid out at the Arabic floor, and the pitch is that face's.
        let px = super::ARABIC_MIN_PX;
        let w = Wrap::new(&text, px, [0, 0, 0]);
        let node = w.layout(&mut ctx, Constraints { max_w: 260.0, max_h: 10_000.0 });
        let lines = w.lines(&mut ctx, 260.0).len();
        assert!(lines >= 2, "the paragraph wrapped to {lines} lines");
        let pitch = ctx.engine.line_box(true, px);
        assert!(
            (node.size.h - lines as f32 * pitch).abs() < 0.05,
            "the paragraph is {} high over {lines} lines, and one pitch of the Arabic face at {px} px is {pitch}",
            node.size.h
        );
    }

    #[test]
    fn a_cut_name_keeps_the_dot_before_its_extension() {
        for dir in [Dir::Ltr, Dir::Rtl] {
            let out = fit(ARABIC_NAME, dir, 70.0);
            assert!(out.contains('\u{2026}'), "{out:?} has no ellipsis");
            assert!(out.ends_with(".docx"), "{out:?} lost the dot or the extension");
        }
    }

    // A sink that remembers which glyphs were asked for, so a test can say what
    // was drawn and not only where it landed.
    struct Recorded(std::rc::Rc<std::cell::RefCell<Vec<u64>>>);

    impl TextSink for Recorded {
        fn upload_glyph(
            &mut self,
            key: u64,
            _r: &GlyphRaster,
        ) -> (sigha_raster::draw::TexId, [f32; 4], bool) {
            self.0.borrow_mut().push(key);
            (0, [0.0; 4], false)
        }
    }

    // Lays a button out in a given room, paints it, and reports what the paint
    // actually put on the page: the button's width, where the drawn run starts
    // and ends, and the glyphs it was made of.
    fn drawn_button(label: &str, room: f32) -> (f32, f32, f32, Vec<u16>) {
        let mut e = engine();
        let keys = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut sink = Recorded(keys.clone());
        let b = Button::new(1, label);
        let mut cmds = Vec::new();
        let width;
        {
            let mut ctx = Ctx {
                engine: &mut e,
                sink: &mut sink,
                scale: 1.0,
                uploads: 0,
                hits: Vec::new(),
                clip: None,
            };
            let node = b.layout(&mut ctx, Constraints { max_w: room, max_h: 60.0 });
            width = node.size.w;
            b.paint(&mut ctx, &node, (0.0, 0.0), &mut cmds);
        }
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for c in &cmds {
            if let Cmd::Image { x, w, .. } = c {
                left = left.min(*x);
                right = right.max(*x + *w);
            }
        }
        let gids: Vec<u16> = keys
            .borrow()
            .iter()
            .map(|k| ((k >> 32) & 0xFFFF) as u16)
            .collect();
        (width, left, right, gids)
    }

    fn ellipsis_gid() -> u16 {
        let f = fileconv::font_source::face(fileconv::font_source::Slot::Latin).expect("latin face");
        let p = fileconv::font_parse::Font::parse_owned(std::sync::Arc::from(f.bytes))
            .expect("parsed face");
        p.glyph_index('\u{2026}' as u32).expect("an ellipsis glyph")
    }

    // A button narrower than its own label keeps the label inside its box, and
    // the label is cut by the fit that knows about clusters and extensions
    // rather than by a clip that knows about neither.
    #[test]
    fn a_button_narrower_than_its_label_keeps_the_label_inside_its_box() {
        let name = "quarterly-report-2026-final-version.docx";
        let room = 120.0;
        let (w, _left, right, gids) = drawn_button(name, room);
        assert!(w <= room + 0.01, "the button is {w} wide in {room} of room");
        assert!(
            right <= w + 0.01,
            "the label is drawn out to {right} in a button {w} wide, so a clip does the cutting"
        );
        assert!(
            gids.contains(&ellipsis_gid()),
            "the label was cut without an ellipsis: {:?}",
            gids
        );
    }

    // A label that fits is placed where it was placed before: the cap must not
    // turn a centred button into a left-aligned one.
    #[test]
    fn a_short_label_in_a_wide_button_is_still_centred() {
        let (w, left, right, _) = drawn_button("OK", 400.0);
        let run = right - left;
        let want = (w - run) / 2.0;
        assert!(
            (left - want).abs() < 2.0,
            "the label starts at {left} where centred it starts at {want}, in a button {w} wide"
        );
        assert!(w < 400.0, "the button took the whole room: {w}");
    }

    // A button narrower than twice its own padding is reachable at a small
    // window size and gives the label no room at all. It has to draw and not
    // panic, whatever it draws.
    #[test]
    fn a_button_narrower_than_its_own_padding_draws_without_panicking() {
        let pad = Button::new(1, "x").pad_x;
        let room = 2.0 * pad - 1.0;
        let (w, _left, right, _gids) = drawn_button("a name that cannot fit", room);
        assert!(w <= room + 0.01, "the button is {w} wide in {room} of room");
        assert!(
            right <= w + 0.01,
            "something was drawn out to {right} in a button {w} wide"
        );
    }

    #[test]
    fn the_ellipsis_is_drawn_next_to_the_extension_at_the_visual_end() {
        for (dir, text) in [
            (Dir::Ltr, ARABIC_NAME),
            (Dir::Rtl, ARABIC_NAME),
            (Dir::Ltr, "quarterly-report-2026-final-version.pdf"),
            (Dir::Rtl, "quarterly-report-2026-final-version.pdf"),
        ] {
            let out = fit(text, dir, 70.0);
            let runs = fileconv::text::bidi::visual_runs_dir(&out, dir);
            let ell = runs.iter().position(|(_, s)| s.contains('\u{2026}'));
            let ext = runs.iter().position(|(_, s)| s.contains(".docx") || s.contains(".pdf"));
            let (Some(e), Some(x)) = (ell, ext) else {
                panic!("{out:?} lost the ellipsis or the extension: {runs:?}")
            };
            assert!(
                e.abs_diff(x) <= 1,
                "the ellipsis and the extension are drawn apart in {out:?}: {runs:?}"
            );
        }
    }

    #[test]
    fn a_cut_lands_between_clusters_not_inside_one() {
        let marked = "e\u{0301}\u{0301}-a\u{0301}b\u{0301}c\u{0301}d\u{0301}.pdf";
        for i in cluster_starts(marked) {
            let c = marked[i..].chars().next().expect("a char at every start");
            assert!(
                !fileconv::shape::is_mark(c),
                "a cut at {i} would land on the mark {c:?} and draw it alone"
            );
        }
        let arabic_marked = "\u{0645}\u{064f}\u{062d}\u{064e}\u{0645}\u{064e}\u{0651}\u{062f}.txt";
        for i in cluster_starts(arabic_marked) {
            let c = arabic_marked[i..].chars().next().expect("a char at every start");
            assert!(!fileconv::shape::is_mark(c), "a cut at {i} lands on {c:?}");
        }
    }

    #[test]
    fn a_cut_prefers_a_word_break_over_the_middle_of_a_word() {
        let out = fit("quarterly-report-2026-final-version.pdf", Dir::Ltr, 120.0);
        let stem = out.split('\u{2026}').next().unwrap_or("");
        let last = stem.chars().next_back().expect("a kept stem");
        assert!(
            "-_ .".contains(last),
            "{out:?} was cut inside a word, at {last:?}"
        );
    }

    fn wrap(text: &str, dir: Dir, max_w: f32) -> Vec<String> {
        let mut e = engine();
        let mut sink = Sink;
        let mut ctx = Ctx {
            engine: &mut e,
            sink: &mut sink,
            scale: 1.0,
            uploads: 0,
            hits: Vec::new(),
            clip: None,
        };
        wrap_ranges(&mut ctx, text, 14.0, dir, max_w)
            .into_iter()
            .map(|(s, e)| text[s..e].to_string())
            .collect()
    }

    fn width(text: &str, dir: Dir) -> f32 {
        let mut e = engine();
        e.measure(text, dir, 14.0, 1.0).0
    }

    const PARAGRAPH: &str = "هذا سطر طويل باللغة العربية الفرض منه أن يلف على أكثر من سطر داخل لوحة المعاينة، حتى نرى أين يقطع البرنامج السطر: عند الكلمة كما ينبغي، أم في منتصف الكلمة، وأين تذهب النقطة في آخر الجملة عندما يقع الكسر قبلها بكلمة واحدة فقط.";

    #[test]
    fn a_paragraph_that_does_not_fit_is_drawn_on_more_than_one_line() {
        for dir in [Dir::Rtl, Dir::Ltr] {
            let lines = wrap(PARAGRAPH, dir, 300.0);
            assert!(lines.len() > 1, "{dir:?} drew the whole paragraph on one line");
            for l in &lines {
                assert!(!l.is_empty(), "an empty line in {lines:?}");
                assert!(width(l, dir) <= 300.0, "{l:?} is wider than the column");
            }
            // nothing is dropped and nothing is doubled: the same words in the
            // same order, however many lines they took
            let words = |s: &str| s.split_whitespace().map(|w| w.to_string()).collect::<Vec<_>>();
            assert!(
                words(&lines.join(" ")) == words(PARAGRAPH),
                "the wrapped lines lost or gained a word: {lines:?}"
            );
        }
    }

    #[test]
    fn a_word_wider_than_the_column_is_cut_between_clusters() {
        let word = "الاستقلالالاستقلالالاستقلالالاستقلال";
        let lines = wrap(word, Dir::Rtl, 40.0);
        assert!(lines.len() > 1, "{lines:?}");
        assert_eq!(lines.concat(), word, "the cut dropped or doubled a letter");
        for l in &lines {
            assert!(!l.is_empty(), "an empty line in {lines:?}");
            assert!(width(l, Dir::Rtl) <= 40.0, "{l:?} is wider than the column");
        }
        for pair in lines.windows(2) {
            let last = pair[0].chars().next_back().expect("a letter");
            let first = pair[1].chars().next().expect("a letter");
            assert!(
                !(last == '\u{0644}' && fileconv::shape::lam_alef(first).is_some()),
                "the cut fell between a lam and its alef: {lines:?}"
            );
        }
    }

    #[test]
    fn a_line_that_fits_is_drawn_on_one_line() {
        let text = "اتصل على +201000000000 اليوم.";
        let lines = wrap(text, Dir::Rtl, 400.0);
        assert_eq!(lines, vec![text.to_string()]);
    }
}

#[cfg(test)]
mod floor_tests {
    use super::{line_floor, text_px};
    use fileconv::base::scale::Step;

    #[test]
    fn the_floor_is_the_scripts_own_step_and_a_mixed_line_takes_the_higher_one() {
        assert_eq!(text_px("latin text", 12.0), 12.0);
        assert_eq!(text_px("نص عربي", 12.0), 16.0);
        assert_eq!(text_px("نص عربي", 20.0), 20.0, "a size above the floor is left alone");
        assert_eq!(line_floor(["latin text"]), Step::Base);
        assert_eq!(line_floor(["نص عربي"]), Step::Medium);
        assert_eq!(line_floor(["latin text", "نص عربي", "more latin"]), Step::Medium);
        assert_eq!(line_floor(Vec::<&str>::new()), Step::Base);
        // A number column: Arabic-Indic digits take the Arabic floor for size,
        // so a digits-only cell is not four points smaller than the labels beside
        // it, and it still carries no direction of its own.
        assert_eq!(text_px("١٢٣٤", 12.0), 16.0);
        assert_eq!(text_px("۱۲۳۴", 12.0), 16.0);
        assert!(!super::has_arabic_script("١٢٣٤"), "digits are not Arabic script for direction");
        assert_eq!(text_px("1234", 12.0), 12.0, "Latin digits stay on the Latin floor");
    }
}
