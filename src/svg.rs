use crate::formats::xml::{self, El};
use std::collections::HashMap;

pub const NS: &str = "http://www.w3.org/2000/svg";

pub const PX_PER_IN: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [f32; 6]);

impl Mat {
    pub const ID: Mat = Mat([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(tx: f32, ty: f32) -> Mat {
        Mat([1.0, 0.0, 0.0, 1.0, tx, ty])
    }

    pub fn scale(sx: f32, sy: f32) -> Mat {
        Mat([sx, 0.0, 0.0, sy, 0.0, 0.0])
    }

    pub fn rotate(deg: f32) -> Mat {
        let (s, c) = (deg.to_radians().sin(), deg.to_radians().cos());
        Mat([c, s, -s, c, 0.0, 0.0])
    }

    pub fn skew(x_deg: f32, y_deg: f32) -> Mat {
        Mat([1.0, y_deg.to_radians().tan(), x_deg.to_radians().tan(), 1.0, 0.0, 0.0])
    }

    pub fn then(self, next: Mat) -> Mat {
        let a = self.0;
        let b = next.0;
        Mat([
            a[0] * b[0] + a[2] * b[1],
            a[1] * b[0] + a[3] * b[1],
            a[0] * b[2] + a[2] * b[3],
            a[1] * b[2] + a[3] * b[3],
            a[0] * b[4] + a[2] * b[5] + a[4],
            a[1] * b[4] + a[3] * b[5] + a[5],
        ])
    }

    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        let m = self.0;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    pub fn scale_factor(self) -> f32 {
        let m = self.0;
        let sx = (m[0] * m[0] + m[1] * m[1]).sqrt();
        let sy = (m[2] * m[2] + m[3] * m[3]).sqrt();
        if sx.abs() > sy.abs() {
            sx
        } else {
            sy
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub segs: Vec<Seg>,
}

impl Path {
    pub fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }

    pub fn bbox(&self) -> Option<[f32; 4]> {
        let mut b: Option<[f32; 4]> = None;
        let mut cur = (0.0f32, 0.0f32);
        let mut start = cur;
        let add = |x: f32, y: f32, b: &mut Option<[f32; 4]>| {
            let e = match *b {
                None => [x, y, x, y],
                Some(e) => [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)],
            };
            *b = Some(e);
        };
        for s in &self.segs {
            match *s {
                Seg::Move(x, y) => {
                    cur = (x, y);
                    start = cur;
                    add(x, y, &mut b);
                }
                Seg::Line(x, y) => {
                    cur = (x, y);
                    add(x, y, &mut b);
                }
                Seg::Quad(cx, cy, x, y) => {
                    for p in quad_points(cur, (cx, cy), (x, y)) {
                        add(p.0, p.1, &mut b);
                    }
                    cur = (x, y);
                }
                Seg::Cubic(c1x, c1y, c2x, c2y, x, y) => {
                    for p in cubic_points(cur, (c1x, c1y), (c2x, c2y), (x, y)) {
                        add(p.0, p.1, &mut b);
                    }
                    cur = (x, y);
                }
                Seg::Close => {
                    cur = start;
                }
            }
        }
        b
    }
}

fn quad_points(p0: (f32, f32), c: (f32, f32), p1: (f32, f32)) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(9);
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        let u = 1.0 - t;
        out.push((
            u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0,
            u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1,
        ));
    }
    out
}

fn cubic_points(p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), p1: (f32, f32)) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(12);
    for i in 1..=12 {
        let t = i as f32 / 12.0;
        let u = 1.0 - t;
        out.push((
            u * u * u * p0.0 + 3.0 * u * u * t * c1.0 + 3.0 * u * t * t * c2.0 + t * t * t * p1.0,
            u * u * u * p0.1 + 3.0 * u * u * t * c1.1 + 3.0 * u * t * t * c2.1 + t * t * t * p1.1,
        ));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub offset: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    UserSpace,
    BoundingBox,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub id: String,
    pub linear: bool,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub cx: f32,
    pub cy: f32,
    pub fx: f32,
    pub fy: f32,
    pub r: f32,
    pub stops: Vec<Stop>,
    pub spread: Spread,
    pub units: Units,
    pub ctm: Mat,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid([f32; 4]),
    Ref(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    pub cap: u8,
    pub join: u8,
    pub miter: f32,
    pub dash: Vec<f32>,
    pub dash_offset: f32,
}

/// A filter that applies to an element and everything under it. Only the
/// Gaussian blur is read, because that is the only primitive any file in the
/// set uses. `seq` tells two separate elements that share one filter definition
/// apart, so each becomes its own layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub key: String,
    pub seq: u32,
    pub sigma: f32,
    /// A colour matrix the filter applies after its blur, as the four rows of a
    /// five column matrix, the same numbers feColorMatrix takes.
    pub matrix: Option<[f32; 20]>,
    /// The filter as a graph, when it needs two inputs at once. Empty for a
    /// plain chain, which is drawn from sigma and matrix above.
    pub nodes: Vec<FxNode>,
    /// The scale the filtered element's own coordinate system carried when the
    /// filter was attached. A filter's stdDeviation is in the user units of the
    /// element the filter is on, so a sigma inherited from an ancestor has to be
    /// scaled by that ancestor's transform, not by the painted item's.
    pub scale: f32,
    pub region: [f32; 4],
}

/// A resolved clip path. Each part is a shape, the transform that carries its
/// own coordinates into `ctm`, and the rule its fill is taken with. `ctm` is
/// the transform of the element that referenced the clip, because a clip path
/// is defined in the user space of the element that uses it.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub parts: Vec<(Path, Mat, FillRule)>,
    pub ctm: Mat,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: Path,
    pub ctm: Mat,
    pub fill: Option<Paint>,
    pub fill_rule: FillRule,
    pub stroke: Option<Stroke>,
    pub opacity: f32,
    pub clip: Vec<Clip>,
    /// Every filter that applies to this item, outermost first. A filter on a
    /// group covers its children as well, so an item inside a filtered group
    /// carries the group's filter in front of its own.
    pub filters: Vec<Filter>,
}

/// An attribute this reader was given and could not use. The element that
/// carried it is not drawn from a default: a shape drawn from a value the file
/// did not supply is present and wrong, and nothing on screen tells it apart
/// from a correct one. Carries the element and the attribute, never a sentence,
/// so each language builds its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub element: String,
    pub attribute: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub view_box: Option<[f32; 4]>,
    pub view: Mat,
    pub items: Vec<Item>,
    pub gradients: Vec<Gradient>,
    /// Elements this read could not draw because an attribute it needed did not
    /// parse. Empty for a document that gave everything it asked for.
    pub dropped: Vec<Dropped>,
}

impl Default for Mat {
    fn default() -> Mat {
        Mat::ID
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Style {
    fill: Option<Paint>,
    fill_rule: FillRule,
    stroke: Option<Paint>,
    stroke_width: f32,
    cap: u8,
    join: u8,
    miter: f32,
    dash: Vec<f32>,
    dash_offset: f32,
    opacity: f32,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            fill: Some(Paint::Solid([0.0, 0.0, 0.0, 1.0])),
            fill_rule: FillRule::NonZero,
            stroke: None,
            stroke_width: 1.0,
            cap: 0,
            join: 0,
            miter: 4.0,
            dash: Vec::new(),
            dash_offset: 0.0,
            opacity: 1.0,
        }
    }
}

pub fn parse(bytes: &[u8]) -> Result<Scene, String> {
    let cleaned = without_doctype(bytes);
    let root = xml::parse(&cleaned).map_err(|e| e.to_string())?;
    if root.local() != "svg" {
        return Err(format!("the root element is <{}>, not <svg>", root.local()));
    }
    let mut scene = Scene { view: Mat::ID, ..Scene::default() };
    let mut defs: HashMap<String, El> = HashMap::new();
    collect_defs(&root, &mut defs);
    scene.gradients = gradients_of(&defs);
    let filters = filters_of(&defs, &mut scene.dropped);

    let (w_attr, h_attr) = (root.attr("width"), root.attr("height"));
    let vb = root.attr("viewBox").and_then(parse_view_box);
    let (mut w, mut h) = (0.0f32, 0.0f32);
    if let Some(v) = vb {
        w = v[2];
        h = v[3];
    }
    if let Some(s) = w_attr
        && let Some(v) = length(s, w, PX_PER_IN) {
            w = v;
        }
    if let Some(s) = h_attr
        && let Some(v) = length(s, h, PX_PER_IN) {
            h = v;
        }
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return Err("the SVG has no positive width and height".to_string());
    }
    scene.width = w;
    scene.height = h;
    scene.view_box = vb;
    scene.view = match vb {
        None => Mat::ID,
        Some(v) => viewport(v, w, h, root.attr("preserveAspectRatio")),
    };

    let style = Style::default();
    walk(&root, Mat::ID, &style, &defs, &filters, &mut scene, 0, &[], &[])?;
    Ok(scene)
}

fn without_doctype(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let Some(start) = text.find("<!DOCTYPE") else {
        return bytes.to_vec();
    };
    let bytes_from = text.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut end = None;
    for i in start..bytes_from.len() {
        let c = bytes_from.get(i).copied().unwrap_or(0);
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            b'"' | b'\'' => quote = Some(c),
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'>' if depth <= 0 => {
                end = Some(i + 1);
                break;
            }
            _ => {}
        }
    }
    match end {
        Some(e) => {
            let mut out = Vec::with_capacity(bytes.len());
            out.extend_from_slice(bytes.get(..start).unwrap_or(&[]));
            out.extend_from_slice(bytes.get(e..).unwrap_or(&[]));
            out
        }
        None => bytes.to_vec(),
    }
}

/// Where a filter primitive takes its input from.
#[derive(Clone, Debug, PartialEq)]
pub enum FxInput {
    Source,
    Background,
    Named(String),
}

/// The blend modes feBlend can ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Darken,
    Lighten,
    Overlay,
}

/// One node of a filter graph. A filter that is a plain chain of blur and
/// colour matrix is drawn from the compact fields on `Filter`; a filter that
/// needs two inputs at once, which means feBlend, is drawn from these.
///
/// The graph does not have feComposite, feFlood or feOffset. Nothing in the
/// documents we measure references them, so a filter that uses one is dropped
/// whole and its element is drawn as if it had no filter. That is silent, which
/// is why the gap is written here rather than left as an absence.
#[derive(Clone, Debug, PartialEq)]
pub enum FxNode {
    Blur { input: FxInput, sigma: f32, result: String },
    Matrix { input: FxInput, m: [f32; 20], result: String },
    Blend { input: FxInput, input2: FxInput, mode: BlendMode, result: String },
}

/// One filter definition, parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct FxDef {
    pub sigma: f32,
    pub matrix: Option<[f32; 20]>,
    pub nodes: Vec<FxNode>,
    pub region: [f32; 4],
}

/// A primitive's input, from its attribute or from the primitive before it.
fn fx_input(attr: Option<&str>, prev: &Option<String>) -> FxInput {
    match attr.map(str::trim) {
        Some("SourceGraphic") => FxInput::Source,
        Some("BackgroundImage") => FxInput::Background,
        Some(other) if !other.is_empty() => FxInput::Named(other.to_string()),
        _ => match prev {
            Some(name) => FxInput::Named(name.clone()),
            None => FxInput::Source,
        },
    }
}

fn blend_mode_of(v: Option<&str>) -> BlendMode {
    match v.unwrap_or("normal").trim() {
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "overlay" => BlendMode::Overlay,
        _ => BlendMode::Normal,
    }
}

/// Every filter definition we can draw, keyed by id. A filter holding a
/// primitive we do not read is left out entirely, so the shape is drawn as if
/// it had none.
fn filters_of(defs: &HashMap<String, El>, dropped: &mut Vec<Dropped>) -> HashMap<String, FxDef> {
    let mut out = HashMap::new();
    for (id, el) in defs {
        if el.local() != "filter" {
            continue;
        }
        let mut sigma = 0.0f32;
        let mut matrix: Option<[f32; 20]> = None;
        let mut nodes: Vec<FxNode> = Vec::new();
        let mut prev: Option<String> = None;
        let mut readable = true;
        let mut needs_graph = false;
        for (i, c) in el.elements().enumerate() {
            let result = c.attr("result").map(|s| s.trim().to_string()).unwrap_or_else(|| format!("{id}-{i}"));
            let input = fx_input(c.attr("in"), &prev);
            match c.local() {
                "feGaussianBlur" => {
                    // stdDeviation is a <number-optional-number>, and SVG 1.1
                    // section 15.17 makes a negative value an error while a value
                    // of zero disables the effect. A value this reader cannot use
                    // is therefore not a value: it is reported and the effect is
                    // disabled, which is where a missing attribute lands too. A
                    // negative radius read as a value is the worst of the three,
                    // because it is not over zero, so the filter was dropped for
                    // that reason and the document was never told; infinity is not
                    // a number a kernel can hold and reaches the blur as a radius.
                    let sd = match c.attr("stdDeviation") {
                        None => 0.0,
                        Some(t) => match numbers(t).first().copied() {
                            Some(v) if v.is_finite() && v >= 0.0 => v,
                            _ => {
                                dropped.push(Dropped { element: c.local().to_string(), attribute: "stdDeviation".to_string() });
                                0.0
                            }
                        },
                    };
                    sigma = sd;
                    nodes.push(FxNode::Blur { input, sigma: sd, result: result.clone() });
                }
                "feColorMatrix" => match color_matrix_of(c) {
                    Some(m) => {
                        matrix = Some(match matrix {
                            Some(p) => compose_matrix(m, p),
                            None => m,
                        });
                        nodes.push(FxNode::Matrix { input, m, result: result.clone() });
                    }
                    None => {
                        let attribute = if c.attr("values").is_some() { "values" } else { "type" };
                        dropped.push(Dropped { element: c.local().to_string(), attribute: attribute.to_string() });
                        readable = false;
                        break;
                    }
                },
                "feBlend" => {
                    needs_graph = true;
                    let input2 = fx_input(c.attr("in2"), &prev);
                    let mode = blend_mode_of(c.attr("mode"));
                    nodes.push(FxNode::Blend { input, input2, mode, result: result.clone() });
                }
                _ => {
                    readable = false;
                    break;
                }
            }
            prev = Some(result);
        }
        if !readable || !(sigma > 0.0 || matrix.is_some() || needs_graph) {
            continue;
        }
        let mut region_of = |name: &str, fallback: f32| -> f32 {
            match el.attr(name) {
                None => fallback,
                Some(v) => match fraction_checked(v) {
                    Some(x) => x,
                    None => {
                        dropped.push(Dropped { element: el.local().to_string(), attribute: name.to_string() });
                        fallback
                    }
                },
            }
        };
        let region = [region_of("x", -0.1), region_of("y", -0.1), region_of("width", 1.2), region_of("height", 1.2)];
        let def = FxDef { sigma, matrix, nodes: if needs_graph { nodes } else { Vec::new() }, region };
        out.insert(id.clone(), def);
    }
    out
}

/// The matrix a feColorMatrix primitive asks for, as four rows of five on
/// non-premultiplied colour, which is the form the layer applies it in.
fn color_matrix_of(el: &El) -> Option<[f32; 20]> {
    let kind = el.attr("type").unwrap_or("matrix");
    let v = el.attr("values").map(numbers).unwrap_or_default();
    match kind {
        "matrix" => {
            if v.len() < 20 {
                return None;
            }
            let mut m = [0.0f32; 20];
            m.copy_from_slice(&v[..20]);
            Some(m)
        }
        "saturate" => {
            let s = *v.first()?;
            Some([
                0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ])
        }
        "hueRotate" => {
            let deg = *v.first()?;
            let (sin, cos) = deg.to_radians().sin_cos();
            Some([
                0.213 + cos * 0.787 - sin * 0.213, 0.715 - cos * 0.715 - sin * 0.715, 0.072 - cos * 0.072 + sin * 0.928, 0.0, 0.0,
                0.213 - cos * 0.213 + sin * 0.143, 0.715 + cos * 0.285 + sin * 0.140, 0.072 - cos * 0.072 - sin * 0.283, 0.0, 0.0,
                0.213 - cos * 0.213 - sin * 0.787, 0.715 - cos * 0.715 + sin * 0.715, 0.072 + cos * 0.928 + sin * 0.072, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ])
        }
        _ => None,
    }
}

/// Two colour matrices in the order the primitives appear: `next` runs first
/// and `after` runs on its result, so the composed matrix is `after` times
/// `next`, with the fifth column carried through as the constant term.
fn compose_matrix(after: [f32; 20], next: [f32; 20]) -> [f32; 20] {
    let mut out = [0.0f32; 20];
    for r in 0..4 {
        for c in 0..5 {
            let mut sum = if c == 4 { after[r * 5 + 4] } else { 0.0 };
            for k in 0..4 {
                sum += after[r * 5 + k] * next[k * 5 + c];
            }
            out[r * 5 + c] = sum;
        }
    }
    out
}

fn collect_defs(el: &El, out: &mut HashMap<String, El>) {    if let Some(id) = el.attr("id") {
        out.insert(id.to_string(), el.clone());
    }
    for c in el.elements() {
        collect_defs(c, out);
    }
}

/// The clip-path a element asks for, from the attribute or from its style
/// declarations, since Inkscape writes the second form.
fn clip_ref(el: &El) -> Option<String> {
    if let Some(v) = el.attr("clip-path") {
        if v.trim() == "none" {
            return None;
        }
        if let Some(id) = reference(v) {
            return Some(id);
        }
    }
    for decl in el.attr("style")?.split(';') {
        let mut it = decl.splitn(2, ':');
        if let (Some(k), Some(v)) = (it.next(), it.next())
            && k.trim() == "clip-path" {
                if v.trim() == "none" {
                    return None;
                }
                return reference(v.trim());
            }
    }
    None
}

/// The filter an element asks for, from the attribute or from its style.
fn filter_ref(el: &El) -> Option<String> {
    if let Some(v) = el.attr("filter") {
        if v.trim() == "none" {
            return None;
        }
        if let Some(id) = reference(v) {
            return Some(id);
        }
    }
    for decl in el.attr("style")?.split(';') {
        let mut it = decl.splitn(2, ':');
        if let (Some(k), Some(v)) = (it.next(), it.next())
            && k.trim() == "filter" {
                if v.trim() == "none" {
                    return None;
                }
                return reference(v.trim());
            }
    }
    None
}

fn clip_of(el: &El, ctm: Mat, defs: &HashMap<String, El>, dropped: &mut Vec<Dropped>) -> Option<Clip> {
    let cp = defs.get(&clip_ref(el)?)?;
    if cp.local() != "clipPath" {
        return None;
    }
    let units = if attr_through_href(defs, cp, "clipPathUnits").as_deref() == Some("objectBoundingBox") {
        let b = element_bbox(el, defs, 0, dropped)?;
        Mat([b[2] - b[0], 0.0, 0.0, b[3] - b[1], b[0], b[1]])
    } else {
        Mat::ID
    };
    let rule = match attr_through_href(defs, cp, "clip-rule").as_deref() {
        Some("evenodd") => FillRule::EvenOdd,
        _ => FillRule::NonZero,
    };
    let mut parts: Vec<(Path, Mat, FillRule)> = Vec::new();
    clip_parts(cp, units, rule, defs, &mut parts, 0, dropped);
    if parts.is_empty() {
        return None;
    }
    Some(Clip { parts, ctm })
}

fn clip_parts(el: &El, m: Mat, inherited: FillRule, defs: &HashMap<String, El>, out: &mut Vec<(Path, Mat, FillRule)>, depth: u32, dropped: &mut Vec<Dropped>) {
    if depth > 16 {
        return;
    }
    for c in el.elements() {
        let own = match transform_of(c, dropped) {
            Some(m) => m,
            None => continue,
        };
        let mut m = m.then(own);
        let rule = match c.attr("clip-rule") {
            Some("evenodd") => FillRule::EvenOdd,
            Some("nonzero") => FillRule::NonZero,
            _ => inherited,
        };
        match c.local() {
            "g" => clip_parts(c, m, rule, defs, out, depth + 1, dropped),
            "use" => {
                let href = c.attr("href").or_else(|| c.attr_prefixed("href"));
                if let Some(id) = href.and_then(reference)
                    && let Some(target) = defs.get(&id) {
                        let x = c.attr("x").and_then(number).unwrap_or(0.0);
                        let y = c.attr("y").and_then(number).unwrap_or(0.0);
                        m = m.then(Mat::translate(x, y));
                        if let Some(p) = shape_path(target, 1.0, PX_PER_IN) {
                            out.push((p, m, rule));
                        }
                    }
            }
            _ => {
                if let Some(p) = shape_path(c, 1.0, PX_PER_IN) {
                    out.push((p, m, rule));
                }
            }
        }
    }
}

/// The bounding box of an element and its descendants, in the element's own
/// user space, which is what objectBoundingBox clip units are fractions of.
fn element_bbox(el: &El, defs: &HashMap<String, El>, depth: u32, dropped: &mut Vec<Dropped>) -> Option<[f32; 4]> {
    if depth > 64 {
        return None;
    }
    let mut acc = shape_path(el, 1.0, PX_PER_IN).and_then(|p| p.bbox());
    for c in el.elements() {
        let own = match transform_of(c, dropped) {
            Some(m) => m,
            None => continue,
        };
        let sub = subtree_bbox(c, own, defs, depth + 1, dropped);
        acc = union_box(acc, sub);
    }
    acc
}

fn subtree_bbox(el: &El, m: Mat, defs: &HashMap<String, El>, depth: u32, dropped: &mut Vec<Dropped>) -> Option<[f32; 4]> {
    if depth > 64 {
        return None;
    }
    let mut acc = shape_path(el, 1.0, PX_PER_IN).and_then(|p| p.bbox()).map(|b| box_through(b, m));
    for c in el.elements() {
        let own = match transform_of(c, dropped) {
            Some(m) => m,
            None => continue,
        };
        let sub = subtree_bbox(c, m.then(own), defs, depth + 1, dropped);
        acc = union_box(acc, sub);
    }
    acc
}

fn box_through(b: [f32; 4], m: Mat) -> [f32; 4] {
    let corners = [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])];
    let mut lo = (f32::MAX, f32::MAX);
    let mut hi = (f32::MIN, f32::MIN);
    for (x, y) in corners {
        let (x, y) = m.apply(x, y);
        lo = (lo.0.min(x), lo.1.min(y));
        hi = (hi.0.max(x), hi.1.max(y));
    }
    [lo.0, lo.1, hi.0, hi.1]
}

fn union_box(a: Option<[f32; 4]>, b: Option<[f32; 4]>) -> Option<[f32; 4]> {
    match (a, b) {
        (None, x) => x,
        (x, None) => x,
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
    }
}

fn attr_through_href(defs: &HashMap<String, El>, el: &El, name: &str) -> Option<String> {
    let mut cur = el.clone();
    for _ in 0..8 {
        if let Some(v) = cur.attr(name) {
            return Some(v.to_string());
        }
        let href = cur
            .attr("href")
            .or_else(|| cur.attr("xlink:href"))
            .map(|s| s.to_string())?;
        let id = href.trim().trim_start_matches('#');
        cur = defs.get(id)?.clone();
    }
    None
}

/// A fraction, or None when the value does not parse. The lenient reader below
/// answers with zero, which is right for a style declaration and wrong for a
/// filter region: there, zero is not "no value", it is a region that covers
/// nothing, and the shape then draws without the filter the file asked for.
fn fraction_checked(v: &str) -> Option<f32> {
    let v = v.trim();
    match v.strip_suffix('%') {
        Some(n) => n.trim().parse::<f32>().ok().map(|x| x / 100.0),
        None => v.parse::<f32>().ok(),
    }
}

fn fraction(v: &str) -> f32 {
    let v = v.trim();
    match v.strip_suffix('%') {
        Some(n) => n.trim().parse::<f32>().map(|x| x / 100.0).unwrap_or(0.0),
        None => v.parse::<f32>().unwrap_or(0.0),
    }
}

fn style_field(style: &str, name: &str) -> Option<String> {
    for part in style.split(';') {
        let (k, v) = part.split_once(':')?;
        if k.trim() == name {
            return Some(v.trim().to_string());
        }
    }
    None
}

fn stop_of(el: &El) -> Option<Stop> {
    if el.local() != "stop" {
        return None;
    }
    let style = el.attr("style").unwrap_or("");
    // A stop with no offset takes the previous stop's offset, and the first
    // one takes zero. Dropping such a stop instead made the ramp start at the
    // next stop's colour and opacity, which is what a gradient whose first
    // stop is written without an offset looked like.
    let offset = match el.attr("offset") {
        Some(v) => fraction(v),
        None => -1.0,
    };
    let raw = el
        .attr("stop-color")
        .map(|s| s.to_string())
        .or_else(|| style_field(style, "stop-color"))
        .unwrap_or_else(|| "#000000".to_string());
    let mut color = match paint_of(&raw) {
        Some(Paint::Solid(c)) => c,
        _ => [0.0, 0.0, 0.0, 1.0],
    };
    if let Some(op) = el
        .attr("stop-opacity")
        .map(|s| s.to_string())
        .or_else(|| style_field(style, "stop-opacity"))
    {
        color[3] = op.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0);
    }
    Some(Stop { offset, color })
}

fn stops_through_href(defs: &HashMap<String, El>, el: &El) -> Vec<Stop> {
    let mut cur = el.clone();
    for _ in 0..8 {
        let own: Vec<Stop> = cur.elements().filter_map(stop_of).collect();
        if !own.is_empty() {
            let mut stops = own;
            let mut last = 0.0f32;
            for stop in stops.iter_mut() {
                if stop.offset < 0.0 {
                    stop.offset = last;
                } else {
                    stop.offset = stop.offset.clamp(0.0, 1.0);
                    last = stop.offset;
                }
            }
            stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
            return stops;
        }
        let href = match cur.attr("href").or_else(|| cur.attr("xlink:href")) {
            Some(h) => h.to_string(),
            None => break,
        };
        match defs.get(href.trim().trim_start_matches('#')) {
            Some(next) => cur = next.clone(),
            None => break,
        }
    }
    Vec::new()
}

fn gradients_of(defs: &HashMap<String, El>) -> Vec<Gradient> {
    let mut out = Vec::new();
    for (id, el) in defs {
        let tag = el.local();
        let linear = match tag {
            "linearGradient" => true,
            "radialGradient" => false,
            _ => continue,
        };
        let stops = stops_through_href(defs, el);
        if stops.is_empty() {
            continue;
        }
        let units = match attr_through_href(defs, el, "gradientUnits").as_deref() {
            Some("userSpaceOnUse") => Units::UserSpace,
            _ => Units::BoundingBox,
        };
        let spread = match attr_through_href(defs, el, "spreadMethod").as_deref() {
            Some("reflect") => Spread::Reflect,
            Some("repeat") => Spread::Repeat,
            _ => Spread::Pad,
        };
        let ctm = attr_through_href(defs, el, "gradientTransform")
            .map(|s| parse_transform(&s))
            .unwrap_or(Mat::ID);
        let f = |name: &str, fallback: f32| -> f32 {
            attr_through_href(defs, el, name)
                .map(|v| fraction(&v))
                .unwrap_or(fallback)
        };
        let cx = f("cx", 0.5);
        let cy = f("cy", 0.5);
        out.push(Gradient {
            id: id.clone(),
            linear,
            x1: f("x1", 0.0),
            y1: f("y1", 0.0),
            x2: f("x2", 1.0),
            y2: f("y2", 0.0),
            cx,
            cy,
            fx: f("fx", cx),
            fy: f("fy", cy),
            r: f("r", 0.5),
            stops,
            spread,
            units,
            ctm,
        });
    }
    out
}

fn parse_view_box(s: &str) -> Option<[f32; 4]> {
    let n = numbers(s);
    if n.len() != 4 {
        return None;
    }
    let v = [n[0], n[1], n[2], n[3]];
    (v[2] > 0.0 && v[3] > 0.0).then_some(v)
}

fn viewport(vb: [f32; 4], w: f32, h: f32, par: Option<&str>) -> Mat {
    let sx = w / vb[2];
    let sy = h / vb[3];
    let (par, slice) = match par {
        Some(s) => {
            let mut it = s.split_whitespace();
            let align = it.next().unwrap_or("xMidYMid");
            let mode = it.next().unwrap_or("meet");
            (align.to_string(), mode == "slice")
        }
        None => ("xMidYMid".to_string(), false),
    };
    let (kx, ky) = if par == "none" {
        (sx, sy)
    } else if slice {
        let k = sx.max(sy);
        (k, k)
    } else {
        let k = sx.min(sy);
        (k, k)
    };
    let (ax, ay) = if par == "none" {
        (0.0, 0.0)
    } else {
        let fx = if par.starts_with("xMin") {
            0.0
        } else if par.starts_with("xMax") {
            1.0
        } else {
            0.5
        };
        let fy = if par.contains("YMin") {
            0.0
        } else if par.contains("YMax") {
            1.0
        } else {
            0.5
        };
        (fx, fy)
    };
    let tx = -vb[0] * kx + (w - vb[2] * kx) * ax;
    let ty = -vb[1] * ky + (h - vb[3] * ky) * ay;
    Mat([kx, 0.0, 0.0, ky, tx, ty])
}

/// Where an element goes, or None when its transform list is present and cannot
/// be read. The identity is not the answer to an unreadable transform: it puts
/// the element where the file did not ask for, and for a clip it clips against
/// the wrong region.
fn transform_of(el: &El, dropped: &mut Vec<Dropped>) -> Option<Mat> {
    match el.attr("transform") {
        None => Some(Mat::ID),
        Some(s) => match parse_transform_checked(s) {
            Some(m) => Some(m),
            None => {
                dropped.push(Dropped { element: el.local().to_string(), attribute: "transform".to_string() });
                None
            }
        },
    }
}

/// The attribute a shape element asks to be drawn from, when it carries one and
/// the shape came out empty. Only these tags draw from a single attribute; the
/// rest take numbers that default to zero, which is a separate report.
fn attribute_that_gave_nothing(el: &El) -> Option<&'static str> {
    match el.local() {
        "path" if el.attr("d").is_some() => Some("d"),
        "polyline" | "polygon" if el.attr("points").is_some() => Some("points"),
        _ => None,
    }
}

fn shape_path(el: &El, _w: f32, _h: f32) -> Option<Path> {
    let tag = el.local();
    let path = match tag {
        "path" => el.attr("d").map(parse_path).unwrap_or_default(),
        "rect" => {
            let x = num(el, "x", 0.0);
            let y = num(el, "y", 0.0);
            let w = num(el, "width", 0.0);
            let h = num(el, "height", 0.0);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let rx = el.attr("rx").and_then(|s| length(s, w, PX_PER_IN)).unwrap_or_else(|| el.attr("ry").and_then(|s| length(s, h, PX_PER_IN)).unwrap_or(0.0));
            let ry = el.attr("ry").and_then(|s| length(s, h, PX_PER_IN)).unwrap_or(rx);
            rect_path(x, y, w, h, rx.min(w * 0.5), ry.min(h * 0.5))
        }
        "circle" => {
            let cx = num(el, "cx", 0.0);
            let cy = num(el, "cy", 0.0);
            let r = num(el, "r", 0.0);
            if r <= 0.0 {
                return None;
            }
            ellipse_path(cx, cy, r, r)
        }
        "ellipse" => {
            let cx = num(el, "cx", 0.0);
            let cy = num(el, "cy", 0.0);
            let rx = num(el, "rx", 0.0);
            let ry = num(el, "ry", 0.0);
            if rx <= 0.0 || ry <= 0.0 {
                return None;
            }
            ellipse_path(cx, cy, rx, ry)
        }
        "line" => {
            let mut p = Path::default();
            p.segs.push(Seg::Move(num(el, "x1", 0.0), num(el, "y1", 0.0)));
            p.segs.push(Seg::Line(num(el, "x2", 0.0), num(el, "y2", 0.0)));
            p
        }
        "polyline" | "polygon" => {
            let pts = el.attr("points").map(numbers).unwrap_or_default();
            let mut p = Path::default();
            let mut i = 0;
            while i + 1 < pts.len() {
                let seg = if i == 0 { Seg::Move(pts[i], pts[i + 1]) } else { Seg::Line(pts[i], pts[i + 1]) };
                p.segs.push(seg);
                i += 2;
            }
            if tag == "polygon" && !p.segs.is_empty() {
                p.segs.push(Seg::Close);
            }
            p
        }
        _ => return None,
    };
    (!path.is_empty()).then_some(path)
}

fn walk(el: &El, ctm: Mat, parent: &Style, defs: &HashMap<String, El>, filters: &HashMap<String, FxDef>, scene: &mut Scene, depth: u32, inherited: &[Clip], inherited_filter: &[Filter]) -> Result<(), String> {
    if depth > 64 {
        return Err("the SVG nests groups more than 64 deep".to_string());
    }
    let style = style_of(el, parent);
    let own = match transform_of(el, &mut scene.dropped) {
        Some(m) => m,
        None => return Ok(()),
    };
    let ctm = ctm.then(own);
    let mut clips: Vec<Clip> = inherited.to_vec();
    if let Some(c) = clip_of(el, ctm, defs, &mut scene.dropped) {
        clips.push(c);
    }
    let mut chain: Vec<Filter> = inherited_filter.to_vec();
    if let Some(key) = filter_ref(el)
        && let Some(def) = filters.get(&key) {
            chain.push(Filter {
                key,
                seq: scene.items.len() as u32,
                sigma: def.sigma,
                matrix: def.matrix,
                nodes: def.nodes.clone(),
                scale: ctm.scale_factor(),
                region: def.region,
            });
        }
    let tag = el.local();
    match tag {
        "defs" | "symbol" | "clipPath" | "linearGradient" | "radialGradient" | "style" | "title" | "desc" | "metadata" => {
            return Ok(());
        }
        "g" | "a" | "svg" | "switch" => {
            for c in el.elements() {
                walk(c, ctm, &style, defs, filters, scene, depth + 1, &clips, &chain)?;
            }
            return Ok(());
        }
        "use" => {
            if let Some(id) = el.attr("href").or_else(|| el.attr_prefixed("href")).and_then(reference)
                && let Some(target) = defs.get(&id) {
                    let mut moved = target.clone();
                    if let Some(x) = el.attr("x").and_then(|s| length(s, scene.width, PX_PER_IN))
                        && let Some(y) = el.attr("y").and_then(|s| length(s, scene.height, PX_PER_IN)) {
                            moved.attrs.push(("transform".to_string(), format!("translate({x},{y})")));
                        }
                    walk(&moved, ctm, &style, defs, filters, scene, depth + 1, &clips, &chain)?;
                }
            return Ok(());
        }
        _ => {}
    }
    let path = match shape_path(el, scene.width, scene.height) {
        Some(p) if !p.is_empty() => p,
        _ => {
            if let Some(attribute) = attribute_that_gave_nothing(el) {
                scene.dropped.push(Dropped { element: el.local().to_string(), attribute: attribute.to_string() });
            }
            return Ok(());
        }
    };
    let stroke = style.stroke.clone().map(|paint| Stroke {
        paint,
        width: style.stroke_width,
        cap: style.cap,
        join: style.join,
        miter: style.miter,
        dash: style.dash.clone(),
        dash_offset: style.dash_offset,
    });
    scene.items.push(Item { path, ctm, fill: style.fill.clone(), fill_rule: style.fill_rule, stroke, opacity: style.opacity, clip: clips, filters: chain });
    Ok(())
}

fn style_of(el: &El, parent: &Style) -> Style {
    let mut s = parent.clone();
    let set = |name: &str, value: &str, s: &mut Style| {
        match name {
            "fill" => s.fill = paint_of(value),
            "fill-rule" => {
                if value == "evenodd" {
                    s.fill_rule = FillRule::EvenOdd;
                } else if value == "nonzero" {
                    s.fill_rule = FillRule::NonZero;
                }
            }
            "stroke" => s.stroke = paint_of(value),
            "stroke-width" => {
                if let Some(v) = length(value, 1.0, PX_PER_IN) {
                    s.stroke_width = v;
                }
            }
            "stroke-linecap" => {
                s.cap = match value {
                    "round" => 1,
                    "square" => 2,
                    _ => 0,
                }
            }
            "stroke-linejoin" => {
                s.join = match value {
                    "round" => 1,
                    "bevel" => 2,
                    _ => 0,
                }
            }
            "stroke-miterlimit" => {
                if let Some(v) = number(value) {
                    s.miter = v;
                }
            }
            "stroke-dasharray" => {
                s.dash = if value == "none" { Vec::new() } else { numbers(value) };
            }
            "stroke-dashoffset" => {
                if let Some(v) = number(value) {
                    s.dash_offset = v;
                }
            }
            "opacity" => {
                if let Some(v) = number(value) {
                    s.opacity = v.clamp(0.0, 1.0);
                }
            }
            _ => {}
        }
    };
    for (k, v) in &el.attrs {
        set(k, v, &mut s);
    }
    if let Some(style) = el.attr("style") {
        for decl in style.split(';') {
            let mut it = decl.splitn(2, ':');
            if let (Some(k), Some(v)) = (it.next(), it.next()) {
                set(k.trim(), v.trim(), &mut s);
            }
        }
    }
    s
}

fn num(el: &El, name: &str, fallback: f32) -> f32 {
    el.attr(name).and_then(|s| length(s, 1.0, PX_PER_IN)).unwrap_or(fallback)
}

fn reference(value: &str) -> Option<String> {
    let v = value.trim();
    let rest = v.strip_prefix("url(")?;
    let end = rest.find(')')?;
    let id = rest.get(..end)?.trim().trim_matches('"').trim_matches('\'');
    let id = id.strip_prefix('#').unwrap_or(id);
    (!id.is_empty()).then(|| id.to_string())
}

fn paint_of(value: &str) -> Option<Paint> {
    let v = value.trim();
    if v == "none" || v.is_empty() {
        return None;
    }
    if v == "currentColor" {
        return Some(Paint::Solid([0.0, 0.0, 0.0, 1.0]));
    }
    if let Some(id) = reference(v) {
        return Some(Paint::Ref(id));
    }
    color(v).map(Paint::Solid)
}

pub fn color(value: &str) -> Option<[f32; 4]> {
    let v = value.trim();
    if let Some(hex) = v.strip_prefix('#') {
        let digits: Vec<u8> = hex.bytes().map(|b| (b as char).to_digit(16).unwrap_or(0) as u8).collect();
        return match digits.len() {
            3 => Some([
                digits.first().copied()? as f32 / 15.0,
                digits.get(1).copied()? as f32 / 15.0,
                digits.get(2).copied()? as f32 / 15.0,
                1.0,
            ]),
            4 => Some([
                digits.first().copied()? as f32 / 15.0,
                digits.get(1).copied()? as f32 / 15.0,
                digits.get(2).copied()? as f32 / 15.0,
                digits.get(3).copied()? as f32 / 15.0,
            ]),
            6 => Some([
                (digits.first().copied()? * 16 + digits.get(1).copied()?) as f32 / 255.0,
                (digits.get(2).copied()? * 16 + digits.get(3).copied()?) as f32 / 255.0,
                (digits.get(4).copied()? * 16 + digits.get(5).copied()?) as f32 / 255.0,
                1.0,
            ]),
            8 => Some([
                (digits.first().copied()? * 16 + digits.get(1).copied()?) as f32 / 255.0,
                (digits.get(2).copied()? * 16 + digits.get(3).copied()?) as f32 / 255.0,
                (digits.get(4).copied()? * 16 + digits.get(5).copied()?) as f32 / 255.0,
                (digits.get(6).copied()? * 16 + digits.get(7).copied()?) as f32 / 255.0,
            ]),
            _ => None,
        };
    }
    if let Some(rest) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")) {
        let inner = rest.strip_suffix(')')?;
        let parts: Vec<&str> = inner.split(|c| c == ',' || c == ' ').filter(|s| !s.is_empty()).collect();
        let channel = |s: &str| -> Option<f32> {
            if let Some(p) = s.strip_suffix('%') {
                return number(p).map(|v| v / 100.0);
            }
            number(s).map(|v| v / 255.0)
        };
        let r = channel(parts.first().copied()?)?;
        let g = channel(parts.get(1).copied()?)?;
        let b = channel(parts.get(2).copied()?)?;
        let a = match parts.get(3) {
            Some(s) => number(*s)?,
            None => 1.0,
        };
        return Some([r, g, b, a]);
    }
    named(v)
}

fn named(v: &str) -> Option<[f32; 4]> {
    let key = v.to_ascii_lowercase();
    let rgb = match key.as_str() {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "cyan" | "aqua" => 0x00ffff,
        "magenta" | "fuchsia" => 0xff00ff,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "lime" => 0x00ff00,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "purple" => 0x800080,
        "orange" => 0xffa500,
        "pink" => 0xffc0cb,
        "brown" => 0xa52a2a,
        "gold" => 0xffd700,
        "indigo" => 0x4b0082,
        "violet" => 0xee82ee,
        "steelblue" => 0x4682b4,
        "skyblue" => 0x87ceeb,
        "darkblue" => 0x00008b,
        "darkgreen" => 0x006400,
        "darkred" => 0x8b0000,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "lightblue" => 0xadd8e6,
        "lightgreen" => 0x90ee90,
        "transparent" => return Some([0.0, 0.0, 0.0, 0.0]),
        _ => return None,
    };
    let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
    let b = (rgb & 0xff) as f32 / 255.0;
    Some([r, g, b, 1.0])
}

pub fn number(s: &str) -> Option<f32> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f32>().ok()
}

/// Scan one SVG number starting at `*i`. A number has at most one decimal
/// point, so "3.355.082" is two numbers, 3.355 and 0.082, and "l.5.5" is two
/// numbers as well. Reading the second point as part of the first used to make
/// the whole token unparsable, which dropped it and shifted every argument
/// after it, so the rest of the path was drawn from wrong numbers.
fn scan_number(bytes: &[u8], i: &mut usize) -> Option<f32> {
    let len = bytes.len();
    let mut j = *i;
    if j < len {
        let c = bytes.get(j).copied().unwrap_or(0) as char;
        if c == '-' || c == '+' {
            j += 1;
        }
    }
    let mut digits = false;
    let mut dot = false;
    let mut exp = false;
    let mut exp_sign = false;
    while j < len {
        let d = bytes.get(j).copied().unwrap_or(0) as char;
        if d.is_ascii_digit() {
            digits = true;
            j += 1;
            continue;
        }
        if d == '.' && !dot && !exp {
            dot = true;
            j += 1;
            continue;
        }
        if (d == 'e' || d == 'E') && !exp && digits {
            exp = true;
            j += 1;
            continue;
        }
        if (d == '-' || d == '+') && exp && !exp_sign {
            exp_sign = true;
            j += 1;
            continue;
        }
        break;
    }
    if !digits {
        return None;
    }
    let text = std::str::from_utf8(bytes.get(*i..j)?).ok()?;
    let v = number(text)?;
    *i = j;
    Some(v)
}

pub fn numbers(s: &str) -> Vec<f32> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes.get(i).copied().unwrap_or(0) as char;
        if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' {
            match scan_number(bytes, &mut i) {
                Some(v) => out.push(v),
                None => i += 1,
            }
        } else {
            i += 1;
        }
    }
    out
}

pub fn length(s: &str, axis: f32, font: f32) -> Option<f32> {
    let t = s.trim();
    let (value, unit) = split_unit(t);
    let v = number(value)?;
    let factor = match unit {
        "" | "px" => 1.0,
        "pt" => PX_PER_IN / 72.0,
        "pc" => PX_PER_IN / 6.0,
        "mm" => PX_PER_IN / 25.4,
        "cm" => PX_PER_IN / 2.54,
        "in" => PX_PER_IN,
        "em" => font,
        "ex" => font * 0.5,
        "%" => axis / 100.0,
        _ => return None,
    };
    Some(v * factor)
}

fn split_unit(s: &str) -> (&str, &str) {
    let mut split = s.len();
    for (i, c) in s.char_indices() {
        if !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E') {
            split = i;
            break;
        }
    }
    s.split_at(split)
}

pub fn parse_transform(s: &str) -> Mat {
    parse_transform_checked(s).unwrap_or(Mat::ID)
}

/// The matrix a transform list asks for, or None when a function in it does not
/// carry the arguments it needs. A list that cannot be read is not the same as
/// no transform at all: drawing the element at the identity puts it where the
/// file did not ask for, and nothing on screen says so.
fn parse_transform_checked(s: &str) -> Option<Mat> {
    let mut m = Mat::ID;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes.get(i).copied().unwrap_or(0) as char;
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && bytes.get(i).copied().unwrap_or(0).is_ascii_alphabetic() {
                i += 1;
            }
            let name = s.get(start..i).unwrap_or("");
            let mut depth = 0;
            let mut j = i;
            while j < bytes.len() {
                match bytes.get(j).copied().unwrap_or(0) as char {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            let args = s.get(i + 1..j).map(numbers).unwrap_or_default();
            let wanted = match name {
                "matrix" => 6,
                "translate" | "scale" | "rotate" | "skewX" | "skewY" => 1,
                _ => 0,
            };
            if args.len() < wanted {
                return None;
            }
            let a = |k: usize| args.get(k).copied().unwrap_or(0.0);
            m = m.then(match name {
                "translate" => Mat::translate(a(0), if args.len() > 1 { a(1) } else { 0.0 }),
                "scale" => Mat::scale(a(0), if args.len() > 1 { a(1) } else { a(0) }),
                "rotate" => {
                    if args.len() > 2 {
                        Mat::translate(a(1), a(2)).then(Mat::rotate(a(0))).then(Mat::translate(-a(1), -a(2)))
                    } else {
                        Mat::rotate(a(0))
                    }
                }
                "skewX" => Mat::skew(a(0), 0.0),
                "skewY" => Mat::skew(0.0, a(0)),
                "matrix" => Mat([a(0), a(1), a(2), a(3), a(4), a(5)]),
                _ => Mat::ID,
            });
            i = j + 1;
        } else {
            i += 1;
        }
    }
    Some(m)
}

pub fn parse_path(d: &str) -> Path {
    let bytes = d.as_bytes();
    let mut p = Path::default();
    let mut i = 0;
    let mut cur = (0.0f32, 0.0f32);
    let mut start = cur;
    let mut last_cubic: Option<(f32, f32)> = None;
    let mut last_quad: Option<(f32, f32)> = None;
    let mut cmd = ' ';
    while i < bytes.len() {
        while i < bytes.len() {
            let c = bytes.get(i).copied().unwrap_or(0) as char;
            if c.is_whitespace() || c == ',' {
                i += 1;
            } else {
                break;
            }
        }
        if i >= bytes.len() {
            break;
        }
        let c = bytes.get(i).copied().unwrap_or(0) as char;
        if c.is_ascii_alphabetic() {
            cmd = c;
            i += 1;
        } else if cmd == ' ' {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let take = |n: usize, i: &mut usize| -> Vec<f32> {
            let mut out = Vec::with_capacity(n);
            while out.len() < n {
                while *i < bytes.len() {
                    let c = bytes.get(*i).copied().unwrap_or(0) as char;
                    if c.is_whitespace() || c == ',' {
                        *i += 1;
                    } else {
                        break;
                    }
                }
                if *i >= bytes.len() {
                    return out;
                }
                match scan_number(bytes, i) {
                    Some(v) => out.push(v),
                    None => return out,
                }
            }
            out
        };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let a = take(2, &mut i);
                if a.len() < 2 {
                    break;
                }
                let (mut x, mut y) = (a[0], a[1]);
                if rel {
                    x += cur.0;
                    y += cur.1;
                }
                p.segs.push(Seg::Move(x, y));
                cur = (x, y);
                start = cur;
                last_cubic = None;
                last_quad = None;
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let a = take(2, &mut i);
                if a.len() < 2 {
                    break;
                }
                let (mut x, mut y) = (a[0], a[1]);
                if rel {
                    x += cur.0;
                    y += cur.1;
                }
                p.segs.push(Seg::Line(x, y));
                cur = (x, y);
                last_cubic = None;
                last_quad = None;
            }
            'H' => {
                let a = take(1, &mut i);
                let Some(v) = a.first().copied() else { break };
                let x = if rel { cur.0 + v } else { v };
                p.segs.push(Seg::Line(x, cur.1));
                cur = (x, cur.1);
                last_cubic = None;
                last_quad = None;
            }
            'V' => {
                let a = take(1, &mut i);
                let Some(v) = a.first().copied() else { break };
                let y = if rel { cur.1 + v } else { v };
                p.segs.push(Seg::Line(cur.0, y));
                cur = (cur.0, y);
                last_cubic = None;
                last_quad = None;
            }
            'C' => {
                let a = take(6, &mut i);
                if a.len() < 6 {
                    break;
                }
                let (dx, dy) = if rel { cur } else { (0.0, 0.0) };
                let c1 = (a[0] + dx, a[1] + dy);
                let c2 = (a[2] + dx, a[3] + dy);
                let end = (a[4] + dx, a[5] + dy);
                p.segs.push(Seg::Cubic(c1.0, c1.1, c2.0, c2.1, end.0, end.1));
                cur = end;
                last_cubic = Some(c2);
                last_quad = None;
            }
            'S' => {
                let a = take(4, &mut i);
                if a.len() < 4 {
                    break;
                }
                let (dx, dy) = if rel { cur } else { (0.0, 0.0) };
                let c1 = match last_cubic {
                    Some(c) => (2.0 * cur.0 - c.0, 2.0 * cur.1 - c.1),
                    None => cur,
                };
                let c2 = (a[0] + dx, a[1] + dy);
                let end = (a[2] + dx, a[3] + dy);
                p.segs.push(Seg::Cubic(c1.0, c1.1, c2.0, c2.1, end.0, end.1));
                cur = end;
                last_cubic = Some(c2);
                last_quad = None;
            }
            'Q' => {
                let a = take(4, &mut i);
                if a.len() < 4 {
                    break;
                }
                let (dx, dy) = if rel { cur } else { (0.0, 0.0) };
                let c = (a[0] + dx, a[1] + dy);
                let end = (a[2] + dx, a[3] + dy);
                p.segs.push(Seg::Quad(c.0, c.1, end.0, end.1));
                cur = end;
                last_quad = Some(c);
                last_cubic = None;
            }
            'T' => {
                let a = take(2, &mut i);
                if a.len() < 2 {
                    break;
                }
                let (dx, dy) = if rel { cur } else { (0.0, 0.0) };
                let c = match last_quad {
                    Some(q) => (2.0 * cur.0 - q.0, 2.0 * cur.1 - q.1),
                    None => cur,
                };
                let end = (a[0] + dx, a[1] + dy);
                p.segs.push(Seg::Quad(c.0, c.1, end.0, end.1));
                cur = end;
                last_quad = Some(c);
                last_cubic = None;
            }
            'A' => {
                let a = take(7, &mut i);
                if a.len() < 7 {
                    break;
                }
                let (dx, dy) = if rel { cur } else { (0.0, 0.0) };
                let end = (a[5] + dx, a[6] + dy);
                arc_to(cur, a[0].abs(), a[1].abs(), a[2], a[3] != 0.0, a[4] != 0.0, end, &mut p);
                cur = end;
                last_cubic = None;
                last_quad = None;
            }
            'Z' => {
                p.segs.push(Seg::Close);
                cur = start;
                last_cubic = None;
                last_quad = None;
                cmd = ' ';
            }
            _ => break,
        }
    }
    p
}

fn arc_to(from: (f32, f32), rx: f32, ry: f32, rotation_deg: f32, large: bool, sweep: bool, to: (f32, f32), out: &mut Path) {
    if rx <= 0.0 || ry <= 0.0 || (from.0 == to.0 && from.1 == to.1) {
        out.segs.push(Seg::Line(to.0, to.1));
        return;
    }
    let phi = rotation_deg.to_radians();
    let (sin, cos) = (phi.sin(), phi.cos());
    let dx2 = (from.0 - to.0) / 2.0;
    let dy2 = (from.1 - to.1) / 2.0;
    let x1 = cos * dx2 + sin * dy2;
    let y1 = -sin * dx2 + cos * dy2;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    let (mut rx, mut ry) = (rx, ry);
    if lambda > 1.0 {
        let k = lambda.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
    if large == sweep {
        coef = -coef;
    }
    let cxp = coef * rx * y1 / ry;
    let cyp = -coef * ry * x1 / rx;
    let cx = cos * cxp - sin * cyp + (from.0 + to.0) / 2.0;
    let cy = sin * cxp + cos * cyp + (from.1 + to.1) / 2.0;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        if len == 0.0 {
            return 0.0;
        }
        let mut a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let u = ((x1 - cxp) / rx, (y1 - cyp) / ry);
    let v = ((-x1 - cxp) / rx, (-y1 - cyp) / ry);
    let theta1 = angle(1.0, 0.0, u.0, u.1);
    let mut delta = angle(u.0, u.1, v.0, v.1);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let steps = ((delta.abs() / (std::f32::consts::FRAC_PI_2)).ceil() as usize).max(1);
    let step = delta / steps as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    for s in 0..steps {
        let a0 = theta1 + step * s as f32;
        let a1 = a0 + step;
        let (s0, c0) = (a0.sin(), a0.cos());
        let (s1, c1) = (a1.sin(), a1.cos());
        let p0 = (cx + rx * c0 * cos - ry * s0 * sin, cy + rx * c0 * sin + ry * s0 * cos);
        let p1 = (cx + rx * c1 * cos - ry * s1 * sin, cy + rx * c1 * sin + ry * s1 * cos);
        let d0 = (-rx * s0 * cos - ry * c0 * sin, -rx * s0 * sin + ry * c0 * cos);
        let d1 = (-rx * s1 * cos - ry * c1 * sin, -rx * s1 * sin + ry * c1 * cos);
        out.segs.push(Seg::Cubic(
            p0.0 + k * d0.0,
            p0.1 + k * d0.1,
            p1.0 - k * d1.0,
            p1.1 - k * d1.1,
            p1.0,
            p1.1,
        ));
    }
}

fn rect_path(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Path {
    let mut p = Path::default();
    if rx <= 0.0 || ry <= 0.0 {
        p.segs.push(Seg::Move(x, y));
        p.segs.push(Seg::Line(x + w, y));
        p.segs.push(Seg::Line(x + w, y + h));
        p.segs.push(Seg::Line(x, y + h));
        p.segs.push(Seg::Close);
        return p;
    }
    let k = 0.5522847;
    p.segs.push(Seg::Move(x + rx, y));
    p.segs.push(Seg::Line(x + w - rx, y));
    p.segs.push(Seg::Cubic(x + w - rx + k * rx, y, x + w, y + ry - k * ry, x + w, y + ry));
    p.segs.push(Seg::Line(x + w, y + h - ry));
    p.segs.push(Seg::Cubic(x + w, y + h - ry + k * ry, x + w - rx + k * rx, y + h, x + w - rx, y + h));
    p.segs.push(Seg::Line(x + rx, y + h));
    p.segs.push(Seg::Cubic(x + rx - k * rx, y + h, x, y + h - ry + k * ry, x, y + h - ry));
    p.segs.push(Seg::Line(x, y + ry));
    p.segs.push(Seg::Cubic(x, y + ry - k * ry, x + rx - k * rx, y, x + rx, y));
    p.segs.push(Seg::Close);
    p
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
    let k = 0.5522847;
    let mut p = Path::default();
    p.segs.push(Seg::Move(cx + rx, cy));
    p.segs.push(Seg::Cubic(cx + rx, cy + k * ry, cx + k * rx, cy + ry, cx, cy + ry));
    p.segs.push(Seg::Cubic(cx - k * rx, cy + ry, cx - rx, cy + k * ry, cx - rx, cy));
    p.segs.push(Seg::Cubic(cx - rx, cy - k * ry, cx - k * rx, cy - ry, cx, cy - ry));
    p.segs.push(Seg::Cubic(cx + k * rx, cy - ry, cx + rx, cy - k * ry, cx + rx, cy));
    p.segs.push(Seg::Close);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(s: &str) -> Scene {
        match parse(s.as_bytes()) {
            Ok(v) => v,
            Err(e) => {
                assert!(false, "parse failed: {e}");
                Scene::default()
            }
        }
    }

    #[test]
    fn width_and_height_are_converted_from_their_own_units() {
        let s = scene("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100mm\" height=\"1in\"/>");
        assert!((s.width - 100.0 * PX_PER_IN / 25.4).abs() < 0.01);
        assert!((s.height - 96.0).abs() < 0.01);
    }

    #[test]
    fn a_view_box_maps_onto_the_declared_size() {
        let s = scene("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"100\" viewBox=\"0 0 100 50\"/>");
        let m = s.view.0;
        assert!((m[0] - 2.0).abs() < 1e-6);
        assert!((m[3] - 2.0).abs() < 1e-6);
        assert!(m[4].abs() < 1e-6);
        assert!(m[5].abs() < 1e-6);
        let s = scene("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"100\" viewBox=\"0 0 100 100\"/>");
        let m = s.view.0;
        assert!((m[0] - 1.0).abs() < 1e-6);
        assert!((m[4] - 50.0).abs() < 1e-6);
    }

    #[test]
    fn path_data_is_read_with_implicit_commands_and_relatives() {
        let p = parse_path("M10 10 H 90 V 90 H 10 Z");
        assert_eq!(p.segs.len(), 5);
        assert_eq!(p.segs.first(), Some(&Seg::Move(10.0, 10.0)));
        assert_eq!(p.segs.get(1), Some(&Seg::Line(90.0, 10.0)));
        assert_eq!(p.segs.get(2), Some(&Seg::Line(90.0, 90.0)));
        assert_eq!(p.segs.last(), Some(&Seg::Close));

        let p = parse_path("m10 10 l5 0");
        assert_eq!(p.segs.first(), Some(&Seg::Move(10.0, 10.0)));
        assert_eq!(p.segs.get(1), Some(&Seg::Line(15.0, 10.0)));
    }

    /// The four attributes an empty default used to swallow: a path's d, a
    /// polygon's points, a transform's arguments and a colour matrix's values.
    /// Each one is reported with the element it came from, and the element it
    /// belonged to is not drawn: a shape drawn from a value the file did not
    /// supply is present and wrong, and nothing on screen tells it apart from a
    /// correct one.
    #[test]
    fn an_attribute_that_does_not_parse_is_reported_and_its_shape_is_not_drawn() {
        let doc = concat!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\">",
            "<defs><filter id=\"f\"><feColorMatrix type=\"matrix\" values=\"1 0 0\"/></filter></defs>",
            "<path d=\"nonsense\" fill=\"#000000\"/>",
            "<polygon points=\"\" fill=\"#000000\"/>",
            "<rect x=\"0\" y=\"0\" width=\"4\" height=\"4\" transform=\"scale()\" fill=\"#000000\"/>",
            "<rect x=\"1\" y=\"1\" width=\"2\" height=\"2\" filter=\"url(#f)\" fill=\"#000000\"/>",
            "</svg>"
        );
        let scene = parse(doc.as_bytes()).expect("the document parses");
        let got: Vec<(&str, &str)> = scene.dropped.iter().map(|d| (d.element.as_str(), d.attribute.as_str())).collect();
        assert_eq!(
            got,
            vec![("feColorMatrix", "values"), ("path", "d"), ("polygon", "points"), ("rect", "transform")],
            "every unusable attribute is named with its element, got {got:?}"
        );
        // The three shapes are gone. The fourth rect is still drawn, because a
        // filter that could not be read is not the shape's attribute: it draws
        // unfiltered, which is a picture the file did not ask for either, and it
        // is reported above so the reader is told.
        assert_eq!(scene.items.len(), 1, "three of the four shapes are not drawn, got {:?}", scene.items.len());
    }

    /// A document that gives every attribute it is asked for reports nothing,
    /// so the report cannot pass by reporting everything.
    #[test]
    fn a_document_that_parses_reports_nothing() {
        let doc = concat!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\">",
            "<path d=\"M0 0 L4 4\" fill=\"#000000\"/>",
            "<polygon points=\"0,0 4,0 4,4\" fill=\"#000000\"/>",
            "<rect x=\"0\" y=\"0\" width=\"4\" height=\"4\" transform=\"translate(1,2) scale(2)\" fill=\"#000000\"/>",
            "</svg>"
        );
        let scene = parse(doc.as_bytes()).expect("the document parses");
        assert!(scene.dropped.is_empty(), "nothing is reported, got {:?}", scene.dropped);
        assert_eq!(scene.items.len(), 3, "all three shapes are drawn");
    }

    #[test]
    fn a_transform_list_becomes_one_matrix() {
        let m = parse_transform("translate(10,20) scale(2)");
        assert_eq!(m, Mat([2.0, 0.0, 0.0, 2.0, 10.0, 20.0]));
        let m = parse_transform("matrix(1 0 0 1 5 6)");
        assert_eq!(m, Mat([1.0, 0.0, 0.0, 1.0, 5.0, 6.0]));
        let m = parse_transform("rotate(90)");
        assert!((m.0[0]).abs() < 1e-6);
        assert!((m.0[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn colours_are_read_in_the_three_ways_that_matter() {
        assert_eq!(color("#f00"), Some([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(color("#00ff00"), Some([0.0, 1.0, 0.0, 1.0]));
        let c = color("rgb(0, 128, 255)").unwrap_or([0.0; 4]);
        assert!((c[1] - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(color("red"), Some([1.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_style_declaration_beats_a_presentation_attribute() {
        let s = scene("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><path d=\"M0 0 L1 1\" fill=\"red\" style=\"fill:#00ff00\"/></svg>");
        let item = s.items.first();
        assert_eq!(item.and_then(|i| i.fill.clone()), Some(Paint::Solid([0.0, 1.0, 0.0, 1.0])));
    }

    #[test]
    fn the_same_bytes_parse_to_the_same_scene() {
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><g transform=\"translate(1,2)\"><circle cx=\"3\" cy=\"4\" r=\"2\" fill=\"#123456\"/></g></svg>";
        assert_eq!(scene(doc), scene(doc));
    }

    #[test]
    fn a_doctype_before_the_root_is_dropped_and_the_file_still_parses() {
        let doc = "<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><rect width=\"4\" height=\"4\"/></svg>";
        let s = scene(doc);
        assert_eq!(s.items.len(), 1);
        let with_subset = "<!DOCTYPE svg [ <!ENTITY note \"x\"> ]><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>";
        let s = scene(with_subset);
        assert!((s.width - 10.0).abs() < 1e-6);
    }

    #[test]
    fn a_circle_becomes_four_cubics_and_closes() {
        let s = scene("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"2\"/></svg>");
        let segs = s.items.first().map(|i| i.path.segs.len()).unwrap_or(0);
        assert_eq!(segs, 6);
    }

    #[test]
    fn a_blend_filter_resolves_to_a_graph_with_named_inputs() {
        // What feBlend needs and the single-blur model could not express: two
        // inputs, named, in document order, with the second one still the raw
        // source rather than the first node's result.
        let src = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><defs><filter id=\"f\"><feGaussianBlur in=\"SourceGraphic\" stdDeviation=\"2\" result=\"b\"/><feColorMatrix in=\"b\" type=\"saturate\" values=\"0\" result=\"c\"/><feBlend in=\"c\" in2=\"SourceGraphic\" mode=\"multiply\"/></filter></defs></svg>";
        let root = xml::parse(src).expect("the fixture parses");
        let mut defs = HashMap::new();
        collect_defs(&root, &mut defs);
        let g = filters_of(&defs, &mut Vec::new());
        let f = g.get("f").expect("the filter is a graph");
        assert_eq!(f.nodes.len(), 3, "three primitives, three nodes, got {:?}", f.nodes);
        match &f.nodes[0] {
            FxNode::Blur { input, sigma, result } => {
                assert_eq!(*input, FxInput::Source, "the blur reads the source");
                assert_eq!(*sigma, 2.0, "stdDeviation is the sigma");
                assert_eq!(result, "b", "its result is named");
            }
            other => assert!(false, "the first node is the blur, got {other:?}"),
        }
        match &f.nodes[1] {
            FxNode::Matrix { input, result, .. } => {
                assert_eq!(*input, FxInput::Named("b".to_string()), "the matrix reads the blur");
                assert_eq!(result, "c", "its result is named");
            }
            other => assert!(false, "the second node is the matrix, got {other:?}"),
        }
        match &f.nodes[2] {
            FxNode::Blend { input, input2, mode, .. } => {
                assert_eq!(*input, FxInput::Named("c".to_string()), "in reads the matrix");
                assert_eq!(*input2, FxInput::Source, "in2 is the raw source, not the chain's end");
                assert_eq!(*mode, BlendMode::Multiply, "the mode is read from the attribute");
            }
            other => assert!(false, "the third node is the blend, got {other:?}"),
        }
    }
}
