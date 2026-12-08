//! A scene drawn at 0.5 s and checked against arithmetic that shares no line
//! with the renderer.
//!
//! These cases run, and all have to pass:
//!
//! * **cube** — twelve triangles built here, flat shaded, so the arithmetic can
//!   be checked against something simple first.
//! * **model** — a real mesh through the tree's own writers and readers: it is
//!   generated from a formula, written as an OBJ file by `sigha_base::mesh`, read
//!   back from that file by the same module, and drawn through
//!   `Geometry::from_mesh`. Smooth shaded from the corner normals the file
//!   carries. The reader's report is printed, because what a format cannot carry
//!   is part of the result.
//! * **plane** — two large triangles running from a metre in front of the eye to
//!   thirty, with normals that differ by ninety degrees corner to corner. It is
//!   the case that makes perspective-correct interpolation matter: across a
//!   surface that foreshortens this hard, the depth-uncorrected answer is wrong
//!   by degrees and not by rounding.
//! * **crossing** — two slabs that pass through each other, and a plate behind
//!   both, so the background is a surface rather than the clear colour. The
//!   slabs' front faces cross along a line through the middle of the picture, so
//!   no order of drawing them is right everywhere. Every one of the six orders
//!   is drawn with the depth test off and counted, which is what says the depth
//!   buffer is doing work rather than agreeing with a convenient arrangement.
//! * **texture-nearest**, **texture-bilinear**, **texture-placed** — a board on a
//!   quad that runs from a metre in front of the eye to thirty, seen at a grazing
//!   angle. The two samplers are drawn against each other and the pixels they
//!   disagree about are counted, because two samplers that agree are not sampling
//!   anything. Then the same board is drawn with its texture coordinate carried
//!   affinely, which is what a renderer that forgot the divide produces, and the
//!   pixels that gets wrong are counted against arithmetic that shares no line
//!   with the renderer.
//! * **polygon** — faces read from a file by the tree's own reader, drawn, and
//!   held to the polygon itself: a point is on the face or it is not, and no
//!   triangle takes part in that answer. The pinned n-gon fixtures are drawn, and
//!   so is a solid whose faces are polygons, once with its faces left for the
//!   reader to fan and once with them cut up already. The reader fans an n-gon
//!   "assuming it is convex", which is a sentence in a loss report; these cases
//!   are what that assumption costs in pixels, counted against the area of ground
//!   the fan covers outside the polygon.
//!
//! The check walks a grid of pixels. For each one it casts a ray from the eye
//! through the centre of that pixel, finds the nearest triangle of the whole
//! mesh, and holds the frame to that surface point's colour and depth. Where the
//! ray meets nothing, the frame has to hold the clear colour. The normal at the
//! surface point is the barycentric blend of the triangle's corner normals,
//! turned with the mesh, which is what the renderer has to arrive at through a
//! screen-space interpolation corrected for depth.
//!
//! Then the same comparison runs against frames that are wrong on purpose — one
//! drawn 0.05 s late, one shifted two pixels, one whose expected projection is
//! transposed, and, where the mesh has corner normals, one read as flat faces —
//! and the program fails if any of them passes. A check that cannot fail is not
//! a check.
//!
//! The picture is written for a person to look at. The verdict comes from the
//! numbers.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use sigha_base::mesh::{self, Convention, Format, Mesh};
use sigha_base::scene::{Camera, DirectionalLight, Frame, Geometry, Material, Object, Scene, Spin, Vec3};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const TIME: f64 = 0.5;
const CLEAR: [u8; 3] = [18, 18, 24];
const FOVY_DEG: f64 = 45.0;
const NEAR: f64 = 0.1;
const FAR: f64 = 100.0;

type V3 = [f64; 3];
type M4 = [[f64; 4]; 4];

/// Which texel a coordinate lands on, as this program understands it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sampler {
    Nearest,
    Bilinear,
}

/// The harness's own texture.
///
/// It holds the same texels the renderer is given, and it reads them with
/// arithmetic written here rather than called from the renderer, because a
/// sampler that reads the wrong texel would otherwise agree with itself and be
/// reported as a pass. What the two share is the convention for a blend, which
/// is a rounding rule and not an answer: the taps, the weights and the wrap are
/// written twice on purpose.
#[derive(Clone)]
struct Tex {
    w: usize,
    h: usize,
    texels: Vec<[u8; 3]>,
    sampler: Sampler,
}

impl Tex {
    /// A board of `cells` by `cells` squares, four texels to a square, so every
    /// square boundary is a place where the two samplers must disagree.
    fn checkerboard(cells: usize, a: [u8; 3], b: [u8; 3], sampler: Sampler) -> Tex {
        let (w, h) = (cells * 4, cells * 4);
        let mut texels = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let odd = (x * cells / w + y * cells / h) % 2 == 1;
                texels.push(if odd { b } else { a });
            }
        }
        Tex { w, h, texels, sampler }
    }

    fn as_renderer_texture(&self) -> sigha_base::scene::Texture {
        let sampler = match self.sampler {
            Sampler::Nearest => sigha_base::scene::Sampler::Nearest,
            Sampler::Bilinear => sigha_base::scene::Sampler::Bilinear,
        };
        sigha_base::scene::Texture::new(self.w, self.h, self.texels.clone(), sampler)
            .expect("a texture this program built has the right number of texels")
    }

    fn texel(&self, x: i64, y: i64) -> [u8; 3] {
        let xi = x.rem_euclid(self.w as i64) as usize;
        let yi = y.rem_euclid(self.h as i64) as usize;
        self.texels.get(yi * self.w + xi).copied().unwrap_or([0, 0, 0])
    }

    fn wrapped(v: f64) -> f64 {
        let f = v - v.floor();
        if f.is_finite() { f } else { 0.0 }
    }

    fn nearest(&self, uv: [f64; 2]) -> [u8; 3] {
        let x = (Self::wrapped(uv[0]) * self.w as f64).floor() as i64;
        let y = (Self::wrapped(uv[1]) * self.h as f64).floor() as i64;
        self.texel(x.min(self.w as i64 - 1), y.min(self.h as i64 - 1))
    }

    fn bilinear(&self, uv: [f64; 2]) -> [u8; 3] {
        let fu = Self::wrapped(uv[0]) * self.w as f64 - 0.5;
        let fv = Self::wrapped(uv[1]) * self.h as f64 - 0.5;
        let (x0, y0) = (fu.floor(), fv.floor());
        let (tx, ty) = (fu - x0, fv - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (c00, c10) = (self.texel(x0, y0), self.texel(x0 + 1, y0));
        let (c01, c11) = (self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1));
        let mut out = [0u8; 3];
        for k in 0..3 {
            let a = c00[k] as f64 * (1.0 - tx) + c10[k] as f64 * tx;
            let b = c01[k] as f64 * (1.0 - tx) + c11[k] as f64 * tx;
            out[k] = (a * (1.0 - ty) + b * ty).round().clamp(0.0, 255.0) as u8;
        }
        out
    }

    fn sample(&self, uv: [f64; 2]) -> [u8; 3] {
        match self.sampler {
            Sampler::Nearest => self.nearest(uv),
            Sampler::Bilinear => self.bilinear(uv),
        }
    }
}

/// A texel over a shaded surface, in the same sixteenths-of-a-byte the renderer
/// uses, which is a convention shared with it and not an answer copied from it.
fn modulate(base: [u8; 3], texel: [u8; 3]) -> [u8; 3] {
    let mut out = [0u8; 3];
    for k in 0..3 {
        out[k] = ((base[k] as u32 * texel[k] as u32 + 127) / 255) as u8;
    }
    out
}

/// One thing in the scene, as data: what it is made of, and how it moves.
struct Obj {
    /// What this object is called in the report, so a number can be traced back
    /// to the thing that produced it.
    label: &'static str,
    positions: Vec<V3>,
    triangles: Vec<[u32; 3]>,
    /// One entry per triangle, three normals each, in the same order as
    /// `triangles`. Empty means every face is shaded by its own normal.
    corner_normals: Vec<[V3; 3]>,
    /// One entry per triangle, three texture coordinates each. Empty means the
    /// surface has no texture.
    corner_uvs: Vec<[[f64; 2]; 3]>,
    /// What is written on the surface, read by this program's own sampler.
    texture: Option<Tex>,
    albedo: V3,
    period: f64,
    lift: f64,
}

/// Everything both sides of the check need: the objects as data, and the numbers
/// that place the camera, the light and the clock.
struct Setup {
    label: &'static str,
    objects: Vec<Obj>,
    eye: V3,
    target: V3,
    up: V3,
    light_travel: V3,
    light_color: V3,
    intensity: f64,
    ambient: f64,
    /// One pixel in this many is checked, in both directions.
    pixel_stride: u32,
}

// ---------------------------------------------------------------------------
// The arithmetic, written here and not called from the renderer.
// ---------------------------------------------------------------------------

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V3) -> Option<V3> {
    let n = dot(a, a).sqrt();
    if n <= 1e-12 || !n.is_finite() {
        return None;
    }
    Some([a[0] / n, a[1] / n, a[2] / n])
}

fn turn_y(p: V3, a: f64) -> V3 {
    let (s, c) = a.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}

/// How far round an object has turned at `t`, in radians. Zero for a thing that
/// stands still, which is a real answer and not a missing one.
fn angle_of(o: &Obj, t: f64) -> f64 {
    if o.period > 0.0 {
        std::f64::consts::TAU * t / o.period
    } else {
        0.0
    }
}

fn place(o: &Obj, p: V3, t: f64) -> V3 {
    let angle = angle_of(o, t);
    let turned = turn_y(p, angle);
    [turned[0], turned[1] + o.lift * angle.sin(), turned[2]]
}

fn world_positions(o: &Obj, t: f64) -> Vec<V3> {
    o.positions.iter().map(|p| place(o, *p, t)).collect()
}

struct Basis {
    right: V3,
    up: V3,
    forward: V3,
}

fn basis(s: &Setup) -> Option<Basis> {
    let forward = unit(sub(s.target, s.eye))?;
    let right = unit(cross(forward, s.up))?;
    Some(Basis { right, up: cross(right, forward), forward })
}

fn perspective_matrix(aspect: f64, transposed: bool) -> M4 {
    let f = 1.0 / (FOVY_DEG.to_radians() * 0.5).tan();
    let m = [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, (FAR + NEAR) / (NEAR - FAR), (2.0 * FAR * NEAR) / (NEAR - FAR)],
        [0.0, 0.0, -1.0, 0.0],
    ];
    if !transposed {
        return m;
    }
    let mut out = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] = m[c][r];
        }
    }
    out
}

fn apply(m: &M4, v: [f64; 4]) -> [f64; 4] {
    let mut out = [0.0; 4];
    for r in 0..4 {
        out[r] = m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2] + m[r][3] * v[3];
    }
    out
}

fn project(s: &Setup, b: &Basis, m: &M4, p: V3) -> Option<(f64, f64, f64)> {
    let d = sub(p, s.eye);
    let view = [dot(d, b.right), dot(d, b.up), -dot(d, b.forward), 1.0];
    let clip = apply(m, view);
    if clip[3] <= 0.0 || !clip[3].is_finite() {
        return None;
    }
    let ndc = [clip[0] / clip[3], clip[1] / clip[3], clip[2] / clip[3]];
    Some(((ndc[0] * 0.5 + 0.5) * WIDTH as f64, (1.0 - (ndc[1] * 0.5 + 0.5)) * HEIGHT as f64, ndc[2]))
}

fn ray_through(b: &Basis, x: u32, y: u32) -> V3 {
    let px = (x as f64 + 0.5) / WIDTH as f64;
    let py = (y as f64 + 0.5) / HEIGHT as f64;
    let f = 1.0 / (FOVY_DEG.to_radians() * 0.5).tan();
    let aspect = WIDTH as f64 / HEIGHT as f64;
    let cx = (px * 2.0 - 1.0) * aspect / f;
    let cy = (1.0 - py * 2.0) / f;
    let dir = [
        b.right[0] * cx + b.up[0] * cy + b.forward[0],
        b.right[1] * cx + b.up[1] * cy + b.forward[1],
        b.right[2] * cx + b.up[2] * cy + b.forward[2],
    ];
    unit(dir).unwrap_or(b.forward)
}

fn ray_triangle(o: V3, d: V3, a: V3, b: V3, c: V3) -> Option<(f64, f64, f64)> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let pv = cross(d, e2);
    let det = dot(e1, pv);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = sub(o, a);
    let u = dot(tv, pv) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let qv = cross(tv, e1);
    let v = dot(d, qv) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = dot(e2, qv) * inv;
    if t > 1e-9 { Some((t, u, v)) } else { None }
}

/// The nearest triangle of the whole mesh along a ray: how far along it is, the
/// barycentric weights of the point it lands on, and which triangle it is.
fn nearest(world: &[V3], triangles: &[[u32; 3]], o: V3, d: V3) -> Option<(f64, f64, f64, usize)> {
    let mut best: Option<(f64, f64, f64, usize)> = None;
    for (i, tri) in triangles.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) =
            (world.get(tri[0] as usize), world.get(tri[1] as usize), world.get(tri[2] as usize))
        else {
            continue;
        };
        if let Some((t, u, v)) = ray_triangle(o, d, *a, *b, *c) {
            if best.is_none_or(|(bt, _, _, _)| t < bt) {
                best = Some((t, u, v, i));
            }
        }
    }
    best
}

/// The nearest surface of the whole scene along a ray: how far, the barycentric
/// weights of the point, and which object and triangle it belongs to.
///
/// This is the question a depth buffer answers one pixel at a time, and it is
/// asked here over every object rather than one at a time, because "nearest of
/// the union" is the only answer that does not depend on an order.
/// How far along a ray the nearest surface of each object is, nearest first.
/// A disagreement between the frame and this arithmetic is a tie in the geometry
/// when the first two are within rounding of each other, and a real difference
/// of opinion when they are not, so the report says which.
fn object_distances(s: &Setup, worlds: &[Vec<V3>], o: V3, d: V3) -> Vec<(f64, &'static str)> {
    let mut out: Vec<(f64, &'static str)> = Vec::new();
    for (oi, obj) in s.objects.iter().enumerate() {
        let Some(world) = worlds.get(oi) else {
            continue;
        };
        if let Some((t, _, _, _)) = nearest(world, &obj.triangles, o, d) {
            out.push((t, obj.label));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn nearest_object(s: &Setup, worlds: &[Vec<V3>], o: V3, d: V3) -> Option<(f64, f64, f64, usize, usize)> {
    let mut best: Option<(f64, f64, f64, usize, usize)> = None;
    for (oi, obj) in s.objects.iter().enumerate() {
        let Some(world) = worlds.get(oi) else {
            continue;
        };
        if let Some((t, u, v, ti)) = nearest(world, &obj.triangles, o, d) {
            if best.is_none_or(|(bt, _, _, _, _)| t < bt) {
                best = Some((t, u, v, oi, ti));
            }
        }
    }
    best
}

fn shade(s: &Setup, albedo: V3, normal: V3) -> [u8; 3] {
    let Some(l) = unit([-s.light_travel[0], -s.light_travel[1], -s.light_travel[2]]) else {
        return [0, 0, 0];
    };
    let facing = dot(normal, l).max(0.0);
    let k = s.ambient + (1.0 - s.ambient) * facing * s.intensity;
    let mut out = [0u8; 3];
    for i in 0..3 {
        let v = (albedo[i] * s.light_color[i] * k).clamp(0.0, 1.0) * 255.0;
        out[i] = (v + 0.5).floor() as u8;
    }
    out
}

/// The normal a surface point carries, from the three its triangle gives it.
/// What a surface point has to look like: the shade of the normal it carries,
/// with the texel its own texture coordinate lands on laid over it.
///
/// The weights are the barycentric weights of the surface point, which is what a
/// texture coordinate is linear in. That is the whole question a perspective
/// correction answers: the weights are the surface's, and the renderer has to
/// arrive at them from the screen.
fn expected(
    s: &Setup,
    obj: &Obj,
    world: &[V3],
    ti: usize,
    weights: (f64, f64, f64),
    flat: bool,
    angle: f64,
) -> Option<[u8; 3]> {
    let (wa, wb, wc) = weights;
    let tri = obj.triangles.get(ti)?;
    let normal = match (flat, obj.corner_normals.get(ti)) {
        (false, Some(cn)) => {
            blend_normals(&[turn_y(cn[0], angle), turn_y(cn[1], angle), turn_y(cn[2], angle)], wa, wb, wc)
        }
        _ => face_normal(world, tri)?,
    };
    let base = shade(s, obj.albedo, normal);
    match (obj.texture.as_ref(), obj.corner_uvs.get(ti)) {
        (Some(tex), Some(uvs)) => {
            let uv = [
                uvs[0][0] * wa + uvs[1][0] * wb + uvs[2][0] * wc,
                uvs[0][1] * wa + uvs[1][1] * wb + uvs[2][1] * wc,
            ];
            Some(modulate(base, tex.sample(uv)))
        }
        _ => Some(base),
    }
}

fn blend_normals(c: &[V3; 3], wa: f64, wb: f64, wc: f64) -> V3 {
    let n = [
        c[0][0] * wa + c[1][0] * wb + c[2][0] * wc,
        c[0][1] * wa + c[1][1] * wb + c[2][1] * wc,
        c[0][2] * wa + c[1][2] * wb + c[2][2] * wc,
    ];
    unit(n).unwrap_or([0.0, 0.0, 1.0])
}

/// Screen-space barycentric weights of a point: the ones a renderer that did not
/// correct for depth would have interpolated its attributes with.
fn screen_weights(a: (f64, f64), b: (f64, f64), c: (f64, f64), px: f64, py: f64) -> (f64, f64, f64) {
    let d = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
    if d.abs() < 1e-12 {
        return (1.0, 0.0, 0.0);
    }
    let w0 = ((b.1 - c.1) * (px - c.0) + (c.0 - b.0) * (py - c.1)) / d;
    let w1 = ((c.1 - a.1) * (px - c.0) + (a.0 - c.0) * (py - c.1)) / d;
    (w0, w1, 1.0 - w0 - w1)
}

fn face_normal(world: &[V3], tri: &[u32; 3]) -> Option<V3> {
    let (Some(a), Some(b), Some(c)) = (world.get(tri[0] as usize), world.get(tri[1] as usize), world.get(tri[2] as usize))
    else {
        return None;
    };
    unit(cross(sub(*b, *a), sub(*c, *a)))
}

// ---------------------------------------------------------------------------
// The check.
// ---------------------------------------------------------------------------

struct Mismatch {
    at: String,
    detail: String,
}

struct Sample {
    pixel: (u32, u32),
    expect_rgb: [u8; 3],
    got_rgb: [u8; 3],
    expect_z: f64,
    got_z: f64,
}

#[derive(Default)]
struct Outcome {
    samples: Vec<Sample>,
    bad: Vec<Mismatch>,
    /// Pixels the grid looked at where the model is not.
    empty: usize,
    /// Pixels where the frame was empty and the model is not.
    missing: usize,
    /// How many compared pixels an affine (depth-uncorrected) interpolation
    /// would have shaded differently from the geometry.
    affine_would_differ: usize,
    /// The largest angle, in degrees, between the two normals.
    affine_worst_deg: f64,
    /// How many of the compared pixels each object won. An object that wins
    /// none is an object the frame never showed, whatever the totals say.
    wins: Vec<usize>,
}

fn check(s: &Setup, frame: &Frame, t: f64, transposed: bool, flat: bool) -> Outcome {
    let mut out = Outcome { wins: vec![0; s.objects.len()], ..Outcome::default() };
    let Some(b) = basis(s) else {
        out.bad.push(Mismatch { at: "camera".into(), detail: "the eye, the target and up give no basis".into() });
        return out;
    };
    let m = perspective_matrix(WIDTH as f64 / HEIGHT as f64, transposed);
    let worlds: Vec<Vec<V3>> = s.objects.iter().map(|o| world_positions(o, t)).collect();
    let stride = s.pixel_stride.max(1);

    let mut y = stride / 2;
    while y < HEIGHT {
        let mut x = stride / 2;
        while x < WIDTH {
            let dir = ray_through(&b, x, y);
            let got_rgb = frame.pixel(x, y).unwrap_or(CLEAR);
            let hit = nearest_object(s, &worlds, s.eye, dir);
            match hit {
                None => {
                    out.empty += 1;
                    if got_rgb != CLEAR {
                        out.bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("{got_rgb:?} was drawn where nothing in the scene reaches"),
                        });
                    }
                }
                Some((dist, u, v, oi, ti)) => {
                    let (Some(obj), Some(world)) = (s.objects.get(oi), worlds.get(oi)) else {
                        x += stride;
                        continue;
                    };
                    let Some(tri) = obj.triangles.get(ti) else {
                        x += stride;
                        continue;
                    };
                    if let Some(slot) = out.wins.get_mut(oi) {
                        *slot += 1;
                    }
                    // The normals a file carries are turned with the object; the
                    // texture coordinates are not, since they belong to the
                    // surface and not to the world.
                    let angle = angle_of(obj, t);
                    let Some(want) = expected(s, obj, world, ti, (1.0 - u - v, u, v), flat, angle) else {
                        x += stride;
                        continue;
                    };
                    let hit_point =
                        [s.eye[0] + dir[0] * dist, s.eye[1] + dir[1] * dist, s.eye[2] + dir[2] * dist];
                    let Some((_, _, hit_z)) = project(s, &b, &m, hit_point) else {
                        out.bad.push(Mismatch { at: format!("pixel {x},{y}"), detail: "the hit does not project".into() });
                        x += stride;
                        continue;
                    };
                    if got_rgb == CLEAR {
                        out.missing += 1;
                    }
                    if let (false, Some(cn)) = (flat, obj.corner_normals.get(ti)) {
                        let (Some(sa), Some(sb), Some(sc)) = (
                            project(s, &b, &m, world[tri[0] as usize]),
                            project(s, &b, &m, world[tri[1] as usize]),
                            project(s, &b, &m, world[tri[2] as usize]),
                        ) else {
                            x += stride;
                            continue;
                        };
                        let (l0, l1, l2) =
                            screen_weights((sa.0, sa.1), (sb.0, sb.1), (sc.0, sc.1), x as f64 + 0.5, y as f64 + 0.5);
                        let affine = shade(s, obj.albedo, turn_y(blend_normals(cn, l0, l1, l2), angle));
                        if affine != want {
                            out.affine_would_differ += 1;
                            let p = blend_normals(cn, l0, l1, l2);
                            let q = blend_normals(cn, 1.0 - u - v, u, v);
                            let c = (p[0] * q[0] + p[1] * q[1] + p[2] * q[2]).clamp(-1.0, 1.0);
                            out.affine_worst_deg = out.affine_worst_deg.max(c.acos().to_degrees());
                        }
                    }
                    let got_z = frame.depth_at(x, y).unwrap_or(f64::NAN);
                    out.samples.push(Sample { pixel: (x, y), expect_rgb: want, got_rgb, expect_z: hit_z, got_z });
                    if got_rgb != want {
                        let near = object_distances(s, &worlds, s.eye, dir);
                        let gap = match (near.first(), near.get(1)) {
                            (Some(a), Some(b)) => format!(
                                "; the two nearest surfaces are {} at {:.12} and {} at {:.12}, a gap of {:e}",
                                a.1,
                                a.0,
                                b.1,
                                b.0,
                                (b.0 - a.0).abs()
                            ),
                            (Some(a), None) => format!("; only {} reaches this pixel, at {:.12}", a.1, a.0),
                            _ => String::new(),
                        };
                        out.bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("colour {got_rgb:?}, the nearest surface there is {want:?} ({}){gap}", obj.label),
                        });
                    }
                    if (got_z - hit_z).abs() > 1e-9 {
                        out.bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("depth {got_z:.12}, the ray meets the nearest surface at {hit_z:.12}"),
                        });
                    }
                }
            }
            x += stride;
        }
        y += stride;
    }

    // Where the picture is, against where the projection says it is. Every
    // vertex of every object projects to a point, the box those points make has
    // to be a box, and every drawn pixel has to lie inside it. The box itself is
    // allowed to run past the edge of the frame: an object can be bigger than
    // the picture, and the crossing case's back plate is.
    let mut lo = (f64::INFINITY, f64::INFINITY);
    let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut projected = 0;
    for world in &worlds {
        for p in world {
            if let Some((sx, sy, _)) = project(s, &b, &m, *p) {
                projected += 1;
                lo = (lo.0.min(sx), lo.1.min(sy));
                hi = (hi.0.max(sx), hi.1.max(sy));
            }
        }
    }
    if projected == 0 {
        out.bad.push(Mismatch { at: "projection".into(), detail: "no vertex of the scene projects".into() });
    }
    if !(hi.0 - lo.0 > 1.0 && hi.1 - lo.1 > 1.0) {
        out.bad.push(Mismatch {
            at: "projection".into(),
            detail: format!("the scene projects to a box {lo:?} to {hi:?}, which is not a picture of anything"),
        });
    }
    let mut outside = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let Some(px) = frame.pixel(x, y) else {
                continue;
            };
            if px == CLEAR {
                continue;
            }
            let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
            if fx < lo.0 - 1.0 || fy < lo.1 - 1.0 || fx > hi.0 + 1.0 || fy > hi.1 + 1.0 {
                outside += 1;
                if outside <= 3 {
                    out.bad.push(Mismatch {
                        at: format!("pixel {x},{y}"),
                        detail: format!("drawn at {fx:.1},{fy:.1}, outside the projected box {lo:?} to {hi:?}"),
                    });
                }
            }
        }
    }
    if outside > 3 {
        out.bad.push(Mismatch {
            at: "projection".into(),
            detail: format!("{outside} drawn pixels lie outside the projected box"),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// The three cases.
// ---------------------------------------------------------------------------

fn cube() -> (Vec<V3>, Vec<[u32; 3]>) {
    let p = vec![
        [-0.5, -0.5, -0.5],
        [0.5, -0.5, -0.5],
        [0.5, 0.5, -0.5],
        [-0.5, 0.5, -0.5],
        [-0.5, -0.5, 0.5],
        [0.5, -0.5, 0.5],
        [0.5, 0.5, 0.5],
        [-0.5, 0.5, 0.5],
    ];
    let t = vec![
        [4, 5, 6],
        [4, 6, 7],
        [1, 0, 3],
        [1, 3, 2],
        [0, 4, 7],
        [0, 7, 3],
        [5, 1, 2],
        [5, 2, 6],
        [0, 1, 5],
        [0, 5, 4],
        [3, 7, 6],
        [3, 6, 2],
    ];
    (p, t)
}

/// An axis-aligned box, from the cube's own faces: the winding has already been
/// checked once, and a second opinion about which way is out is a second way to
/// be wrong.
fn box_at(lo: V3, hi: V3) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (unit, triangles) = cube();
    let positions = unit
        .iter()
        .map(|p| {
            [
                lo[0] + (p[0] + 0.5) * (hi[0] - lo[0]),
                lo[1] + (p[1] + 0.5) * (hi[1] - lo[1]),
                lo[2] + (p[2] + 0.5) * (hi[2] - lo[2]),
            ]
        })
        .collect();
    (positions, triangles)
}

/// A flat slab sheared so that its depth rises with `along` (0 for x, 1 for y).
///
/// Shearing rather than rotating keeps the arithmetic checkable by hand: the
/// front face of the slab is the plane `z = tilt * along + half`, and two slabs
/// sheared in different directions cross along the line where those two planes
/// are equal.
fn slab(along: usize, tilt: f64) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (mut positions, triangles) = box_at([-1.05, -1.05, -0.06], [1.05, 1.05, 0.06]);
    for q in positions.iter_mut() {
        q[2] += tilt * q[along];
    }
    (positions, triangles)
}

/// Two slabs that pass through each other, and a plate behind both.
///
/// The slabs are the arrangement painter's order cannot draw. Their front faces
/// are two planes that cross along a line through the middle of the picture, so
/// on one side of that line the first slab is nearer and on the other side the
/// second is: drawing one of them first and painting the other over it is wrong
/// somewhere, whichever way round the two go. The plate is there so that the
/// background is a surface and not the clear colour, which is what makes every
/// pixel in the frame a claim about depth rather than about nothing.
///
/// The first version of this case used two bars of the same thickness crossing
/// at right angles, and the check found 1497 pixels where the frame and the
/// arithmetic disagreed with a gap of zero between the two nearest surfaces: the
/// bars' front faces were coplanar across the whole crossing, so there was no
/// nearest surface there to be right about. A tie is not a depth test.
fn crossing_setup() -> Setup {
    let (ax, at) = slab(0, 0.35);
    let (bx, bt) = slab(1, -0.35);
    Setup {
        label: "crossing",
        objects: vec![
            Obj {
                label: "slab-x",
                positions: ax,
                triangles: at,
                corner_normals: Vec::new(),
                corner_uvs: Vec::new(),
                texture: None,
                albedo: [0.85, 0.50, 0.20],
                period: 0.0,
                lift: 0.0,
            },
            Obj {
                label: "slab-y",
                positions: bx,
                triangles: bt,
                corner_normals: Vec::new(),
                corner_uvs: Vec::new(),
                texture: None,
                albedo: [0.20, 0.60, 0.65],
                period: 0.0,
                lift: 0.0,
            },
            Obj {
                label: "back-plate",
                positions: vec![[-14.0, -12.0, -4.0], [14.0, -12.0, -4.0], [14.0, 12.0, -4.0], [-14.0, 12.0, -4.0]],
                triangles: vec![[0, 1, 2], [0, 2, 3]],
                corner_normals: Vec::new(),
                corner_uvs: Vec::new(),
                texture: None,
                albedo: [0.45, 0.45, 0.50],
                period: 0.0,
                lift: 0.0,
            },
        ],
        eye: [0.9, 0.7, 3.6],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        light_travel: [0.45, -1.0, -0.55],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        ambient: 0.12,
        pixel_stride: 1,
    }
}

/// Every order a list of objects can be drawn in.
fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn go(k: usize, idx: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if k == idx.len() {
            out.push(idx.clone());
            return;
        }
        for i in k..idx.len() {
            idx.swap(k, i);
            go(k + 1, idx, out);
            idx.swap(k, i);
        }
    }
    let mut out = Vec::new();
    let mut idx: Vec<usize> = (0..n).collect();
    go(0, &mut idx, &mut out);
    out
}

/// How many compared pixels carry a colour the nearest surface would not give
/// them. Only colours: a frame drawn without a depth test has no depths to
/// compare, and asking it about depth would count every pixel and say nothing.
fn colour_mismatches(s: &Setup, frame: &Frame, t: f64) -> usize {
    let Some(b) = basis(s) else {
        return usize::MAX;
    };
    let worlds: Vec<Vec<V3>> = s.objects.iter().map(|o| world_positions(o, t)).collect();
    let mut wrong = 0;
    let mut y = 0;
    while y < HEIGHT {
        let mut x = 0;
        while x < WIDTH {
            let dir = ray_through(&b, x, y);
            let got = frame.pixel(x, y).unwrap_or(CLEAR);
            let want = match nearest_object(s, &worlds, s.eye, dir) {
                None => CLEAR,
                Some((_, u, v, oi, ti)) => {
                    let (Some(obj), Some(world)) = (s.objects.get(oi), worlds.get(oi)) else {
                        x += 1;
                        continue;
                    };
                    match expected(s, obj, world, ti, (1.0 - u - v, u, v), false, angle_of(obj, t)) {
                        Some(px) => px,
                        None => {
                            x += 1;
                            continue;
                        }
                    }
                }
            };
            if got != want {
                wrong += 1;
            }
            x += 1;
        }
        y += 1;
    }
    wrong
}

/// A board on a quad that runs from a metre in front of the eye to thirty.
///
/// The quad is the same one the perspective case uses, because it is the same
/// question in another form: a surface that foreshortens this hard is where the
/// difference between a coordinate carried correctly and one carried affinely is
/// largest, and a board is a coordinate you can count.
fn board_setup(label: &'static str, sampler: Sampler) -> Setup {
    let positions = vec![[-0.5, -0.4, -1.0], [0.5, -0.4, -1.0], [3.0, 3.0, -30.0], [-3.0, 3.0, -30.0]];
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    // u runs across the quad, v runs away from the eye with the depth, so a
    // coordinate carried affinely slides along the surface as the angle steepens.
    let corner_uvs = vec![[[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], [[0.0, 1.0], [1.0, 0.0], [0.0, 0.0]]];
    Setup {
        label,
        objects: vec![Obj {
            label: "board",
            positions,
            triangles,
            corner_normals: Vec::new(),
            corner_uvs,
            texture: Some(Tex::checkerboard(8, [235, 235, 235], [30, 40, 90], sampler)),
            albedo: [0.9, 0.9, 0.9],
            period: 0.0,
            lift: 0.0,
        }],
        eye: [0.0, 0.0, 0.0],
        target: [0.0, 0.0, -1.0],
        up: [0.0, 1.0, 0.0],
        light_travel: [0.3, -1.0, -0.5],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        ambient: 0.25,
        pixel_stride: 1,
    }
}

/// The frame a setup draws at the time every case is checked at.
fn render_of(s: &Setup) -> Frame {
    let mut frame = Frame::new(WIDTH, HEIGHT, CLEAR);
    scene_of(s).render(TIME, &mut frame);
    frame
}

/// How many pixels two frames disagree about.
fn count_differing(a: &Frame, b: &Frame) -> usize {
    let mut n = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if a.pixel(x, y) != b.pixel(x, y) {
                n += 1;
            }
        }
    }
    n
}

fn cube_setup() -> Setup {
    let (positions, triangles) = cube();
    Setup {
        label: "cube",
        objects: vec![Obj {
            label: "cube",
            positions,
            triangles,
            corner_normals: Vec::new(),
            corner_uvs: Vec::new(),
            texture: None,
            albedo: [0.85, 0.55, 0.25],
            period: 4.0,
            lift: 0.25,
        }],
        eye: [0.0, 1.6, 4.0],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        light_travel: [0.6, -1.0, -0.8],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        ambient: 0.15,
        pixel_stride: 2,
    }
}

/// Two triangles that run from a metre in front of the eye to thirty, with
/// normals ninety degrees apart at the corners: the case where interpolating
/// without correcting for depth is wrong by degrees rather than by rounding.
fn plane_setup() -> Setup {
    let positions = vec![
        [-0.5, -0.4, -1.0],
        [0.5, -0.4, -1.0],
        [3.0, 3.0, -30.0],
        [-3.0, 3.0, -30.0],
    ];
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    let a = [0.0, 0.0, 1.0];
    let b = [0.0, 1.0, 0.0];
    let corner_normals = vec![[a, a, b], [a, b, b]];
    Setup {
        label: "plane",
        objects: vec![Obj {
            label: "plane",
            positions,
            triangles,
            corner_normals,
            corner_uvs: Vec::new(),
            texture: None,
            albedo: [0.6, 0.75, 0.85],
            period: 0.0,
            lift: 0.0,
        }],
        eye: [0.0, 0.0, 0.0],
        target: [0.0, 0.0, -1.0],
        up: [0.0, 1.0, 0.0],
        light_travel: [0.35, -1.0, -0.4],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        ambient: 0.10,
        pixel_stride: 1,
    }
}

/// A torus, written out as the formula rather than loaded from anywhere.
///
/// It is the model this case draws, and the reason for a torus rather than a
/// sphere is that it is not convex: parts of it stand in front of other parts,
/// so a frame of it exercises the depth buffer and the check's nearest-hit
/// question, neither of which a convex body would ask.
fn torus(segments: usize, sides: usize, major: f64, minor: f64) -> (Vec<V3>, Vec<[u32; 3]>, Vec<[[f64; 3]; 3]>) {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    for i in 0..segments {
        let u = std::f64::consts::TAU * i as f64 / segments as f64;
        for j in 0..sides {
            let v = std::f64::consts::TAU * j as f64 / sides as f64;
            let (su, cu) = u.sin_cos();
            let (sv, cv) = v.sin_cos();
            let ring = major + minor * cv;
            positions.push([ring * cu, minor * sv, ring * su]);
            normals.push([cv * cu, sv, cv * su]);
        }
    }
    let idx = |i: usize, j: usize| ((i % segments) * sides + (j % sides)) as u32;
    let mut triangles = Vec::new();
    let mut corner = Vec::new();
    for i in 0..segments {
        for j in 0..sides {
            let (a, b, c, d) = (idx(i, j), idx(i, j + 1), idx(i + 1, j + 1), idx(i + 1, j));
            for tri in [[a, b, c], [a, c, d]] {
                triangles.push(tri);
                let mut corners = [[0.0f64; 3]; 3];
                for (k, index) in tri.iter().enumerate() {
                    if let Some(n) = normals.get(*index as usize) {
                        corners[k] = *n;
                    }
                }
                corner.push(corners);
            }
        }
    }
    (positions, triangles, corner)
}

fn model_setup(path: &str) -> Result<(Setup, String), String> {
    let (positions, triangles, corner_normals) = torus(48, 24, 0.75, 0.30);

    // The file is written by the tree's own writer and read back by the tree's
    // own reader. OBJ is the format chosen for it: the loss table has a
    // precision row for every format that stores f32 (stl.f32, ply.f32,
    // gltf.f32) and none for OBJ, and OBJ carries per-corner normals, which is
    // what a smooth-shaded pass needs.
    let mut out = Mesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        corner_normals: None,
        parts: Vec::new(),
        convention: Convention::of(Format::Obj),
    };
    out.positions = positions.clone();
    out.triangles = triangles.clone();
    out.corner_normals = Some(corner_normals.clone());
    let written = mesh::write_path(&out, Path::new(path)).map_err(|e| format!("writing {path}: {e}"))?;
    let (back, report) = mesh::read_path(Path::new(path)).map_err(|e| format!("reading {path}: {e}"))?;

    let mut note = String::new();
    let _ = writeln!(
        note,
        "\n{path} written {} bytes as OBJ and read back: {} positions, {} triangles, normals {}",
        std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        back.positions.len(),
        back.triangles.len(),
        if back.corner_normals.is_some() { "kept" } else { "none" }
    );
    let _ = writeln!(note, "writer report: {} losses, reader report: {} losses", written.losses.len(), report.losses.len());
    for l in &report.losses {
        let _ = writeln!(note, "  reader lost {:?} x{:?}", l.kind, l.count);
    }
    for n in &report.notes {
        let _ = writeln!(note, "  note [{}] {}", n.code, n.text);
    }
    if back.triangles.len() != triangles.len() {
        return Err(format!("the reader returned {} triangles, the writer was given {}", back.triangles.len(), triangles.len()));
    }
    // The round trip has to be exact: an OBJ is text, and f64 written and read
    // back through text is the same number when it is written as one.
    let mut worst: f64 = 0.0;
    for (i, p) in back.positions.iter().enumerate() {
        let Some(q) = positions.get(i) else { continue };
        for k in 0..3 {
            worst = worst.max((p[k] - q[k]).abs());
        }
    }
    let _ = writeln!(note, "round trip: worst coordinate error {worst:e}");

    let corners: Vec<[V3; 3]> = match &back.corner_normals {
        Some(c) => c.iter().map(|t| [t[0], t[1], t[2]]).collect(),
        None => Vec::new(),
    };
    if corners.len() != triangles.len() {
        return Err(format!("the reader returned {} corner-normal triangles for {} triangles", corners.len(), triangles.len()));
    }
    // The file's normals have to be the surface's normals, or a smooth frame
    // would be smooth about the wrong surface. The torus normal at a point is
    // known in closed form, so this is a comparison and not a hope.
    let mut worst_normal: f64 = 0.0;
    for (i, tri) in triangles.iter().enumerate() {
        for (k, index) in tri.iter().enumerate() {
            let Some(p) = positions.get(*index as usize) else { continue };
            let Some(given) = corners.get(i).and_then(|c| c.get(k)) else { continue };
            // P = ((R + r cos v) cos u, r sin v, (R + r cos v) sin u), so the
            // outward normal is (cos v cos u, sin v, cos v sin u), with
            // cos v = (ring - R) / r and sin v = y / r.
            let ring = (p[0] * p[0] + p[2] * p[2]).sqrt();
            if ring <= 0.0 {
                continue;
            }
            let cos_v = (ring - 0.75) / 0.30;
            let sin_v = p[1] / 0.30;
            let Some(analytic) = unit([p[0] / ring * cos_v, sin_v, p[2] / ring * cos_v]) else { continue };
            let Some(given) = unit(*given) else { continue };
            worst_normal = worst_normal.max((1.0 - dot(analytic, given)).abs());
        }
    }
    let _ = writeln!(note, "file normals against the analytic surface: worst 1-cos {worst_normal:e}");

    // Frame the model from its own bounds, so the same camera rule would work
    // for any mesh the readers hand us.
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let mut radius: f64 = 0.0;
    for p in &positions {
        radius = radius.max(dot(sub(*p, centre), sub(*p, centre)).sqrt());
    }
    let distance = radius / (FOVY_DEG.to_radians() * 0.5).sin() * 1.15;
    let dir = unit([0.55, 0.45, 1.0]).unwrap_or([0.0, 0.0, 1.0]);
    let eye = [centre[0] + dir[0] * distance, centre[1] + dir[1] * distance, centre[2] + dir[2] * distance];
    let _ = writeln!(note, "bounds centre {centre:?}, radius {radius:.4}, eye {eye:?}");

    Ok((
        Setup {
            label: "model",
            objects: vec![Obj {
                label: "model",
                positions,
                triangles,
                corner_normals: corners,
                corner_uvs: Vec::new(),
                texture: None,
                albedo: [0.85, 0.55, 0.25],
                period: 4.0,
                lift: 0.15 * radius,
            }],
            eye,
            target: centre,
            up: [0.0, 1.0, 0.0],
            light_travel: [0.6, -1.0, -0.8],
            light_color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            ambient: 0.15,
            pixel_stride: 4,
        },
        note,
    ))
}

fn scene_of(s: &Setup) -> Scene {
    Scene {
        camera: Camera {
            eye: Vec3::new(s.eye[0], s.eye[1], s.eye[2]),
            target: Vec3::new(s.target[0], s.target[1], s.target[2]),
            up: Vec3::new(s.up[0], s.up[1], s.up[2]),
            fovy_deg: FOVY_DEG,
            near: NEAR,
            far: FAR,
        },
        light: DirectionalLight {
            travel: Vec3::new(s.light_travel[0], s.light_travel[1], s.light_travel[2]),
            color: s.light_color,
            intensity: s.intensity,
        },
        objects: s
            .objects
            .iter()
            .map(|o| {
                Object::new(
                    Geometry {
                        positions: o.positions.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect(),
                        triangles: o.triangles.clone(),
                        corner_normals: o
                            .corner_normals
                            .iter()
                            .map(|t| {
                                [
                                    Vec3::new(t[0][0], t[0][1], t[0][2]),
                                    Vec3::new(t[1][0], t[1][1], t[1][2]),
                                    Vec3::new(t[2][0], t[2][1], t[2][2]),
                                ]
                            })
                            .collect(),
                        corner_uvs: o.corner_uvs.clone(),
                    },
                    Material { albedo: o.albedo, ambient: s.ambient },
                    Spin { axis: Vec3::new(0.0, 1.0, 0.0), period: o.period, lift: o.lift },
                )
                .with_texture(o.texture.as_ref().map(|t| t.as_renderer_texture()))
            })
            .collect(),
    }
}

fn shifted(src: &Frame) -> Frame {
    let mut out = Frame::new(src.width(), src.height(), src.clear_color());
    for y in 0..src.height() {
        for x in 2..src.width() {
            if let (Some(px), Some(z)) = (src.pixel(x, y), src.depth_at(x, y)) {
                out.plot(x - 2, y, z, px);
            }
        }
    }
    out
}

fn write_ppm(frame: &Frame, path: &str) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(20 + frame.rgb().len());
    out.extend_from_slice(format!("P6\n{} {}\n255\n", frame.width(), frame.height()).as_bytes());
    out.extend_from_slice(frame.rgb());
    std::fs::write(path, out)
}

fn run_case(s: &Setup, ppm: &str, report: &mut String) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();
    let scene = scene_of(s);
    let mut frame = Frame::new(WIDTH, HEIGHT, CLEAR);
    let stats = scene.render(TIME, &mut frame);
    let _ = writeln!(report, "\n== {} ================================================", s.label);
    let _ = writeln!(report, "frame {}x{} at t = {TIME:.3} s", frame.width(), frame.height());
    let _ = writeln!(
        report,
        "triangles {} drawn {} culled {} degenerate {} clipped {} pixels {} hidden {}",
        stats.triangles, stats.drawn, stats.culled, stats.degenerate, stats.clipped, stats.pixels, stats.hidden
    );
    let covered = frame.covered();
    let total = (WIDTH * HEIGHT) as usize;
    let _ = writeln!(report, "covered {covered} of {total} pixels ({:.1}%)", 100.0 * covered as f64 / total as f64);

    let mut distinct: Vec<[u8; 3]> = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if let Some(px) = frame.pixel(x, y) {
                if px != CLEAR && !distinct.contains(&px) {
                    distinct.push(px);
                }
            }
        }
    }
    let _ = writeln!(report, "shades in the frame: {}", distinct.len());

    if covered == 0 {
        failures.push(format!("{}: the frame is blank, nothing was drawn", s.label));
    }
    // A frame of one colour cannot be told from a clear colour or a flat fill, so
    // that is the count that matters. Anything above it is the case's business: a
    // two-colour board sampled nearest is two shades, and calling that a failure
    // was a rule this file invented rather than a fact about the picture.
    if distinct.len() < 2 {
        failures.push(format!("{}: the whole surface is one colour", s.label));
    }
    if stats.drawn < 2 {
        failures.push(format!("{}: only {} triangles reached the frame", s.label, stats.drawn));
    }

    let out = check(s, &frame, TIME, false, false);
    let _ = writeln!(
        report,
        "\n{} pixels compared, {} empty where the model is not, {} empty where it is, {} disagree",
        out.samples.len(),
        out.empty,
        out.missing,
        out.bad.len()
    );
    for (i, obj) in s.objects.iter().enumerate() {
        let won = out.wins.get(i).copied().unwrap_or(0);
        let _ = writeln!(report, "  object {} won {won} of the compared pixels", obj.label);
        if won == 0 {
            failures.push(format!("{}: object {} won no pixel, so the frame never showed it", s.label, obj.label));
        }
    }
    for sample in out.samples.iter().take(5) {
        let _ = writeln!(
            report,
            "  pixel ({:>3},{:>3})  rgb {:?}  frame {:?}  z {:+.12}  frame {:+.12}",
            sample.pixel.0, sample.pixel.1, sample.expect_rgb, sample.got_rgb, sample.expect_z, sample.got_z
        );
    }
    let any_corner_normals = s.objects.iter().any(|o| !o.corner_normals.is_empty());
    if any_corner_normals {
        let _ = writeln!(
            report,
            "an affine interpolation would have shaded {} of those pixels differently, by up to {:.3} degrees",
            out.affine_would_differ, out.affine_worst_deg
        );
        if out.affine_would_differ == 0 {
            failures.push(format!("{}: this case cannot tell perspective correction from affine, so it proves nothing about it", s.label));
        }
    }
    for m in out.bad.iter().take(8) {
        failures.push(format!("{}: {}: {}", s.label, m.at, m.detail));
    }

    // Controls: the same comparison, against frames that are wrong on purpose.
    let moves = s.objects.iter().any(|o| o.period > 0.0 || o.lift != 0.0);
    if moves {
        let mut late = Frame::new(WIDTH, HEIGHT, CLEAR);
        scene.render(TIME + 0.05, &mut late);
        let late_bad = check(s, &late, TIME, false, false).bad.len();
        let _ = writeln!(report, "control: a frame drawn 0.05 s late fails {late_bad} sample points");
        if late_bad == 0 {
            failures.push(format!("{}: control failed, a frame at the wrong time passed", s.label));
        }
    } else {
        let _ = writeln!(
            report,
            "control: this case holds still, so a frame at another time is this frame and the late control proves nothing here; it is the moving cases' control"
        );
    }

    let shift_bad = check(s, &shifted(&frame), TIME, false, false).bad.len();
    let _ = writeln!(report, "control: a frame shifted two pixels fails {shift_bad} sample points");
    if shift_bad == 0 {
        failures.push(format!("{}: control failed, a shifted frame passed", s.label));
    }

    let transposed_bad = check(s, &frame, TIME, true, false).bad.len();
    let _ = writeln!(report, "control: a transposed projection fails {transposed_bad} sample points");
    if transposed_bad == 0 {
        failures.push(format!("{}: control failed, a transposed projection passed", s.label));
    }

    if s.objects.len() > 1 {
        // Painter's order: the same scene, the same rasterizer, the depth test
        // turned off. Every order is tried, because an arrangement that happens
        // to be right in one order says nothing about the next, and a depth
        // buffer that agrees with painter's order has not been shown to exist.
        let mut least = usize::MAX;
        let mut least_order = Vec::new();
        let mut every_order_wrong = true;
        for order in permutations(s.objects.len()) {
            let mut permuted = scene.clone();
            permuted.objects = order.iter().filter_map(|i| scene.objects.get(*i).cloned()).collect();
            let mut painted = Frame::new(WIDTH, HEIGHT, CLEAR);
            permuted.render_paint_over(TIME, &mut painted);
            let wrong = colour_mismatches(s, &painted, TIME);
            let names: Vec<&str> = order.iter().filter_map(|i| s.objects.get(*i).map(|o| o.label)).collect();
            let _ = writeln!(
                report,
                "control: painter's order ({}), the depth test off, is wrong at {wrong} of {} pixels",
                names.join(" then "),
                WIDTH * HEIGHT
            );
            if wrong == 0 {
                every_order_wrong = false;
            }
            if wrong < least {
                least = wrong;
                least_order = order.clone();
            }
        }
        let names: Vec<&str> = least_order.iter().filter_map(|i| s.objects.get(*i).map(|o| o.label)).collect();
        let _ = writeln!(
            report,
            "the best order there is ({}) is still wrong at {least} pixels: that is the crossing, and no order of these objects gets it right",
            names.join(" then ")
        );
        if !every_order_wrong {
            failures.push(format!(
                "{}: control failed, some painter's order got every pixel right, so this arrangement cannot show the depth test doing anything",
                s.label
            ));
        }
        if out.empty > 0 {
            failures.push(format!(
                "{}: {} compared pixels are left to the clear colour, and this arrangement is meant to leave none",
                s.label, out.empty
            ));
        }
    }

    if !any_corner_normals {
        let _ = writeln!(report, "control: flat shading is this case's own shading, nothing to compare it against");
    } else {
        let flat_bad = check(s, &frame, TIME, false, true).bad.len();
        let _ = writeln!(report, "control: the same frame read as flat-shaded faces fails {flat_bad} sample points");
        if flat_bad == 0 {
            failures.push(format!("{}: control failed, a smooth frame passed as flat", s.label));
        }
    }

    let mut again = Frame::new(WIDTH, HEIGHT, CLEAR);
    scene.render(0.25, &mut again);
    scene.render(0.9, &mut again);
    scene.render(TIME, &mut again);
    let same = again.rgb() == frame.rgb();
    let _ = writeln!(report, "control: the same time drawn after two others is byte for byte identical: {same}");
    if !same {
        failures.push(format!("{}: the frame depends on what was drawn before it", s.label));
    }

    match write_ppm(&frame, ppm) {
        Ok(()) => {
            let _ = writeln!(report, "frame written to {ppm}");
        }
        Err(e) => failures.push(format!("{}: could not write {ppm}: {e}", s.label)),
    }
    failures
}

/// The two texture questions, and the counts that answer them.
///
/// The first is whether the sampler does anything: a board seen at a grazing
/// angle has to come out differently under nearest and under bilinear, and if
/// the two frames agree, one of the two is not reading the texture at all.
///
/// The second is whether the coordinate is placed: the same board drawn once
/// through the perspective divide and once without it. The affine draw is what a
/// renderer that forgot the divide produces, and the number of pixels it gets
/// wrong is what the divide is worth.
fn run_texture_cases(report: &mut String) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();

    let nearest = board_setup("texture-nearest", Sampler::Nearest);
    let bilinear = board_setup("texture-bilinear", Sampler::Bilinear);
    failures.extend(run_case(&nearest, "/tmp/scene-texture-nearest-0.500.ppm", report));
    failures.extend(run_case(&bilinear, "/tmp/scene-texture-bilinear-0.500.ppm", report));

    let a = render_of(&nearest);
    let b = render_of(&bilinear);
    let d = count_differing(&a, &b);
    let _ = writeln!(report, "\n== the two samplers, against each other ==========================");
    let _ = writeln!(
        report,
        "nearest and bilinear disagree at {d} of the {} pixels the board covers ({:.1}%)",
        a.covered(),
        100.0 * d as f64 / a.covered().max(1) as f64
    );
    if d == 0 {
        failures.push(
            "texture: nearest and bilinear drew the same frame, so neither sampler is doing anything".into(),
        );
    }

    // The same board, drawn affinely. Bilinear is used here on purpose: with it
    // every error in the coordinate shows as a different colour, so the count is
    // the number of pixels where the coordinate is visibly in the wrong place,
    // and not an underestimate that happens to land on a texel edge.
    let placed = board_setup("texture-placed", Sampler::Bilinear);
    failures.extend(run_case(&placed, "/tmp/scene-texture-placed-0.500.ppm", report));
    let correct = render_of(&placed);
    let mut affine = Frame::new(WIDTH, HEIGHT, CLEAR);
    scene_of(&placed).render_affine_uv(TIME, &mut affine);
    match write_ppm(&affine, "/tmp/scene-texture-affine-0.500.ppm") {
        Ok(()) => {
            let _ = writeln!(report, "the affine frame written to /tmp/scene-texture-affine-0.500.ppm, so the two can be looked at side by side");
        }
        Err(e) => failures.push(format!("texture: could not write the affine frame: {e}")),
    }
    let wrong = colour_mismatches(&placed, &affine, TIME);
    let differing = count_differing(&correct, &affine);
    let covered = correct.covered();
    let _ = writeln!(report, "\n== the coordinate, carried correctly and affinely =================");
    let _ = writeln!(
        report,
        "an affine coordinate is wrong at {wrong} of the {covered} pixels the board covers ({:.1}%), and differs from the correct draw at {differing}",
        100.0 * wrong as f64 / covered.max(1) as f64
    );
    let _ = writeln!(
        report,
        "that is the same form as the plane's 24940: the number of pixels a wrong answer gets wrong, counted against arithmetic that does not share a line with the renderer"
    );
    // The affine count and the frame difference are the same number, and that is a
    // fact about the correct draw rather than a coincidence to be taken on trust:
    // the correct draw agrees with the arithmetic at every sampled pixel, so "wrong
    // against the arithmetic" and "differs from the correct frame" name the same
    // pixels. If the two ever part company, the correct draw has stopped matching
    // the arithmetic somewhere and one of the two counts is no longer what it says.
    let _ = writeln!(
        report,
        "the affine count and the frame difference agree because the correct draw matches the arithmetic at all {covered} sampled pixels, which makes the two sets of pixels the same set; if they disagreed, this line would be a failure"
    );
    if wrong != differing {
        failures.push(format!(
            "texture: the affine draw is wrong against the arithmetic at {wrong} pixels but differs from the correct frame at {differing}, so the correct draw is not the arithmetic's answer everywhere"
        ));
    }
    if wrong == 0 {
        failures.push("texture: the affine draw got every pixel right, so this surface cannot show what the perspective divide is for".into());
    }
    if differing == 0 {
        failures.push("texture: the affine draw is byte for byte the correct one".into());
    }
    failures
}

// ---------------------------------------------------------------------------
// A face that is a polygon, and a picture held to it.
//
// Everything drawn so far was a shape this program chose and cut into triangles
// itself. These cases hand a shape to the tree's own reader and draw whatever
// triangles come back, then hold the frame to the polygon: a point on the face or
// off it, with no triangle anywhere in the arithmetic.
// ---------------------------------------------------------------------------

/// One planar face, as its corners in order.
///
/// A face is the truth here, not a triangle. Whether a point lies on a surface
/// does not depend on how somebody chose to cut the surface up, and the cutting is
/// the thing on trial.
struct Face {
    label: &'static str,
    corners: Vec<V3>,
}

impl Face {
    /// Newell's method, so a face with more than three corners gets the normal of
    /// its plane and not the normal of whichever three corners came first.
    fn normal(&self) -> Option<V3> {
        let mut n = [0.0f64; 3];
        let m = self.corners.len();
        for i in 0..m {
            let a = self.corners[i];
            let b = self.corners[(i + 1) % m];
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        unit(n)
    }

    /// The two axes to read the face in: the ones its normal is least aligned
    /// with, so the face never collapses to a line.
    fn axes(n: V3) -> (usize, usize) {
        let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
        if az >= ax && az >= ay {
            (0, 1)
        } else if ax >= ay {
            (1, 2)
        } else {
            (2, 0)
        }
    }

    /// The face's area, from the sum of cross products, so it needs no projection
    /// and no choice of two axes.
    fn area(&self) -> f64 {
        let mut s = [0.0f64; 3];
        let m = self.corners.len();
        for i in 0..m {
            let a = self.corners[i];
            let b = self.corners[(i + 1) % m];
            s[0] += a[1] * b[2] - a[2] * b[1];
            s[1] += a[2] * b[0] - a[0] * b[2];
            s[2] += a[0] * b[1] - a[1] * b[0];
        }
        0.5 * dot(s, s).sqrt()
    }

    /// Inside the polygon, by counting crossings in the plane's own two
    /// dimensions. No triangles take part.
    fn contains(&self, p: V3) -> bool {
        let Some(n) = self.normal() else { return false };
        let (i, j) = Face::axes(n);
        let m = self.corners.len();
        let mut inside = false;
        let mut k = m - 1;
        for c in 0..m {
            let a = self.corners[c];
            let b = self.corners[k];
            if (a[j] > p[j]) != (b[j] > p[j]) {
                let x = a[i] + (p[j] - a[j]) / (b[j] - a[j]) * (b[i] - a[i]);
                if p[i] < x {
                    inside = !inside;
                }
            }
            k = c;
        }
        inside
    }

    /// Where a ray meets the face, if it does.
    fn hit(&self, o: V3, d: V3) -> Option<f64> {
        let n = self.normal()?;
        let denom = dot(n, d);
        if denom.abs() < 1e-12 {
            return None;
        }
        let t = dot(n, sub(self.corners[0], o)) / denom;
        if t <= 1e-9 {
            return None;
        }
        let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        if self.contains(p) {
            Some(t)
        } else {
            None
        }
    }
}

fn nearest_face(faces: &[Face], o: V3, d: V3) -> Option<(f64, usize)> {
    let mut best: Option<(f64, usize)> = None;
    for (k, f) in faces.iter().enumerate() {
        if let Some(t) = f.hit(o, d) {
            if best.map_or(true, |(bt, _)| t < bt) {
                best = Some((t, k));
            }
        }
    }
    best
}

fn signed_area_2d(c: &[V3; 3], i: usize, j: usize) -> f64 {
    0.5 * ((c[1][i] - c[0][i]) * (c[2][j] - c[0][j]) - (c[2][i] - c[0][i]) * (c[1][j] - c[0][j]))
}

fn point_in_triangle_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let d1 = (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1]);
    let d2 = (p[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (p[1] - c[1]);
    let d3 = (p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1]);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// What a frame does against the faces.
#[derive(Default, Clone)]
struct PolyOutcome {
    /// Pixels a face is under.
    covered: usize,
    /// Pixels the frame fills where no face is: ground the drawing invented.
    invented: usize,
    /// Pixels the frame leaves empty where a face is.
    missing: usize,
    /// Pixels a face is under, in a colour that face does not have.
    shaded: usize,
    /// Of those, the ones carrying the colour a caller names as the suspect: the
    /// surface a drawing that covers too much ground would be painting with.
    shaded_suspect: usize,
    /// The first few disagreements, with the face under the pixel and the colour
    /// each side wanted, so a count can be traced to a place in the picture.
    samples: Vec<String>,
}

fn check_faces(s: &Setup, faces: &[Face], frame: &Frame, suspect: Option<[u8; 3]>) -> PolyOutcome {
    let Some(b) = basis(s) else { return PolyOutcome::default() };
    let albedo = s.objects.first().map(|o| o.albedo).unwrap_or([1.0, 1.0, 1.0]);
    let mut out = PolyOutcome::default();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let dir = ray_through(&b, x, y);
            let hit = nearest_face(faces, s.eye, dir);
            let got = frame.pixel(x, y);
            let filled = matches!(got, Some(px) if px != CLEAR);
            match hit {
                Some((_, k)) => {
                    out.covered += 1;
                    if !filled {
                        out.missing += 1;
                        if out.samples.len() < 6 {
                            out.samples.push(format!(
                                "({x},{y}) empty where {} is, and the face wants {:?}",
                                faces[k].label,
                                faces[k].normal().map(|n| shade(s, albedo, n))
                            ));
                        }
                        continue;
                    }
                    if let Some(n) = faces[k].normal() {
                        let want = shade(s, albedo, n);
                        if got != Some(want) {
                            out.shaded += 1;
                            if got == suspect {
                                out.shaded_suspect += 1;
                            }
                            if out.samples.len() < 6 {
                                out.samples.push(format!(
                                    "({x},{y}) under {} which wants {want:?}, and the frame holds {got:?}",
                                    faces[k].label
                                ));
                            }
                        }
                    }
                }
                None => {
                    if filled {
                        out.invented += 1;
                        if out.samples.len() < 6 {
                            out.samples.push(format!("({x},{y}) filled {got:?} where no face is", ));
                        }
                    }
                }
            }
        }
    }
    out
}

/// What the reader's triangles paint in a face's own plane, measured by sampling
/// the plane.
///
/// A sum of triangle areas is not a painted area. Two fan triangles that overlap
/// both count the ground they share, so a sum can report an excess larger than
/// anything a renderer could draw; a triangle turned away from the camera is
/// culled and paints nothing at all. Sampling the plane answers the question the
/// picture is asked, and the same grid measures the boundary of the invented
/// region, which is what turns "the counts agree" into a claim with a tolerance
/// that came from geometry rather than from hope.
struct Painted {
    /// Area the polygon encloses.
    polygon: f64,
    /// Area of the union of the triangles the camera can see.
    drawn: f64,
    /// Area drawn outside the polygon.
    invented: f64,
    /// The same ground counted in pixels, each area converted at the depth of the
    /// triangle that paints it. A notch in a solid is painted from a face further
    /// from the eye than the one facing it, and its pixels are smaller for it, so
    /// one conversion for the whole face would be wrong by exactly that ratio.
    invented_pixels: f64,
    /// Length of the boundary between the invented region and everything else.
    invented_boundary: f64,
    /// Area the polygon encloses that nothing draws.
    missing: f64,
}

fn painted_area(face: &Face, positions: &[V3], triangles: &[[u32; 3]], eye: V3, samples: u32) -> Painted {
    let empty = Painted {
        polygon: 0.0,
        drawn: 0.0,
        invented: 0.0,
        invented_pixels: 0.0,
        invented_boundary: 0.0,
        missing: 0.0,
    };
    let Some(n) = face.normal() else { return empty };
    let (i, j) = Face::axes(n);
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for c in &face.corners {
        lo[0] = lo[0].min(c[i]);
        lo[1] = lo[1].min(c[j]);
        hi[0] = hi[0].max(c[i]);
        hi[1] = hi[1].max(c[j]);
    }
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(w > 0.0 && h > 0.0) {
        return empty;
    }
    let cell = w.max(h) / samples as f64;
    let nx = (w / cell).ceil() as usize + 1;
    let ny = (h / cell).ceil() as usize + 1;
    let cell_area = cell * cell;

    // A triangle is drawn when it faces the way the polygon does. The rasterizer
    // decides facing from the sign of the screen area, and for a face pointing at
    // the camera that sign is this one.
    let poly_sign = {
        let a = [face.corners[0], face.corners[1], face.corners[2]];
        signed_area_2d(&a, i, j).signum()
    };
    // Each surviving triangle keeps the distance from the eye to its own plane, so
    // an area can be turned into pixels at the depth it is drawn at. The camera
    // looks along -z in every one of these cases, so the distance to a triangle's
    // plane is the eye's z less the triangle's.
    let mut tris: Vec<([[f64; 2]; 3], f64)> = Vec::new();
    for t in triangles {
        let (Some(a), Some(b), Some(c)) =
            (positions.get(t[0] as usize), positions.get(t[1] as usize), positions.get(t[2] as usize))
        else {
            continue;
        };
        if signed_area_2d(&[*a, *b, *c], i, j).signum() != poly_sign {
            continue;
        }
        let dist = eye[2] - (a[2] + b[2] + c[2]) / 3.0;
        tris.push(([[a[i], a[j]], [b[i], b[j]], [c[i], c[j]]], dist));
    }

    let mut poly = vec![false; nx * ny];
    let mut draw = vec![false; nx * ny];
    let (mut polygon_cells, mut drawn_cells, mut invented_cells, mut missing_cells) = (0usize, 0usize, 0usize, 0usize);
    let mut invented_pixels = 0.0f64;
    for gy in 0..ny {
        for gx in 0..nx {
            let p = [lo[0] + (gx as f64 + 0.5) * cell, lo[1] + (gy as f64 + 0.5) * cell];
            let mut q = [0.0f64; 3];
            q[i] = p[0];
            q[j] = p[1];
            let inside = face.contains(q);
            // The nearest triangle that covers this point is the one that would be
            // seen here, so its depth is the depth this ground is painted at.
            let mut nearest: Option<(f64, bool)> = None;
            for (t, dist) in &tris {
                if point_in_triangle_2d(p, t[0], t[1], t[2]) && nearest.map_or(true, |(nd, _)| *dist < nd) {
                    nearest = Some((*dist, true));
                }
            }
            let drawn = nearest.is_some();
            let at = gy * nx + gx;
            poly[at] = inside;
            draw[at] = drawn;
            if inside {
                polygon_cells += 1;
            }
            if drawn {
                drawn_cells += 1;
            }
            if let (true, Some((dist, _))) = (!inside, nearest) {
                invented_cells += 1;
                invented_pixels += cell_area / pixel_area_at(dist);
            }
            if inside && !drawn {
                missing_cells += 1;
            }
        }
    }

    let mut boundary = 0usize;
    for gy in 0..ny {
        for gx in 0..nx {
            let at = gy * nx + gx;
            if !(draw[at] && !poly[at]) {
                continue;
            }
            let edge = gx == 0
                || gy == 0
                || gx + 1 == nx
                || gy + 1 == ny
                || !(draw[at - 1] && !poly[at - 1])
                || !(draw[at + 1] && !poly[at + 1])
                || !(draw[at - nx] && !poly[at - nx])
                || !(draw[at + nx] && !poly[at + nx]);
            if edge {
                boundary += 1;
            }
        }
    }

    Painted {
        polygon: polygon_cells as f64 * cell_area,
        drawn: drawn_cells as f64 * cell_area,
        invented: invented_cells as f64 * cell_area,
        invented_pixels,
        invented_boundary: boundary as f64 * cell,
        missing: missing_cells as f64 * cell_area,
    }
}

/// The notched pentagon the pinned fixture carries, written here as constants.
/// The truth must not be read out of the file it is judging.
fn notched_pentagon() -> Vec<V3> {
    vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [1.0, 0.4, 0.0], [0.0, 1.0, 0.0]]
}

/// The convex hexagon beside it, from the same formula the fixture's generator
/// uses.
fn convex_hexagon() -> Vec<V3> {
    (0..6)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 6.0;
            [a.cos(), a.sin(), 0.0]
        })
        .collect()
}

/// An L-shaped prism: the notched pentagon as a front face and a back face, with a
/// side for every edge.
///
/// `fan` writes each face as one polygon, which is what the reader fans; `exact`
/// writes the same faces as the triangles a person would choose for them. The two
/// files hold the same solid with the same corners, so the only difference between
/// the two pictures is how the faces were cut up.
fn prism_obj(fan: bool) -> String {
    let front = notched_pentagon();
    let depth = 0.6;
    let mut s = String::new();
    let _ = writeln!(s, "# written by harness/src/bin/scene_prove.rs");
    let _ = writeln!(s, "o prism-{}", if fan { "fan" } else { "exact" });
    for p in &front {
        let _ = writeln!(s, "v {:.6} {:.6} {:.6}", p[0], p[1], 0.0);
    }
    for p in &front {
        let _ = writeln!(s, "v {:.6} {:.6} {:.6}", p[0], p[1], -depth);
    }
    let n = front.len();
    if fan {
        let face: Vec<String> = (1..=n).map(|i| i.to_string()).collect();
        let _ = writeln!(s, "f {}", face.join(" "));
        let back: Vec<String> = (1..=n).rev().map(|i| (i + n).to_string()).collect();
        let _ = writeln!(s, "f {}", back.join(" "));
        for i in 1..=n {
            let j = if i == n { 1 } else { i + 1 };
            let _ = writeln!(s, "f {} {} {} {}", i + n, j + n, j, i);
        }
    } else {
        // The cutting a person would choose for this outline: (1,2,4) (2,3,4)
        // (1,4,5). The reflex corner is 4, and every triangle avoids the notch.
        for t in [[1usize, 2, 4], [2, 3, 4], [1, 4, 5]] {
            let _ = writeln!(s, "f {} {} {}", t[0], t[1], t[2]);
        }
        for t in [[1usize, 2, 4], [2, 3, 4], [1, 4, 5]] {
            let _ = writeln!(s, "f {} {} {}", t[0] + n, t[2] + n, t[1] + n);
        }
        for i in 1..=n {
            let j = if i == n { 1 } else { i + 1 };
            let _ = writeln!(s, "f {} {} {}", i + n, j + n, i);
            let _ = writeln!(s, "f {} {} {}", j + n, j, i);
        }
    }
    s
}

/// The prism's seven faces, in the order the file lists them: the front pentagon,
/// the back pentagon, then a side for each edge.
fn prism_faces() -> Vec<Face> {
    let front = notched_pentagon();
    let depth = 0.6;
    let mut faces = Vec::new();
    faces.push(Face { label: "front", corners: front.clone() });
    let mut back: Vec<V3> = front.iter().map(|p| [p[0], p[1], -depth]).collect();
    back.reverse();
    faces.push(Face { label: "back", corners: back });
    let n = front.len();
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(Face {
            label: "side",
            corners: vec![
                [front[i][0], front[i][1], -depth],
                [front[j][0], front[j][1], -depth],
                front[j],
                front[i],
            ],
        });
    }
    faces
}

/// Read a mesh file with the tree's own reader and say what came back.
fn read_mesh(path: &Path) -> Result<(Vec<V3>, Vec<[u32; 3]>, Vec<[V3; 3]>, String), String> {
    let (m, report) = mesh::read_path(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let mut note = String::new();
    let _ = writeln!(
        note,
        "{} read by the tree's own reader: {} positions, {} triangles, {} loss kinds",
        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string()),
        m.positions.len(),
        m.triangles.len(),
        report.losses.len()
    );
    for l in &report.losses {
        let _ = writeln!(note, "  reader lost {:?} x{:?}", l.kind, l.count);
    }
    if let Some(c) = &report.normal_check {
        let _ = writeln!(note, "  corner normals checked {}, {} against their triangle's winding", c.checked, c.reversed);
    }
    let corners = match &m.corner_normals {
        Some(c) => c.iter().map(|t| [t[0], t[1], t[2]]).collect(),
        None => Vec::new(),
    };
    Ok((m.positions, m.triangles, corners, note))
}

/// A camera square on to a face, at a named distance from it.
fn facing_setup(
    label: &'static str,
    positions: Vec<V3>,
    triangles: Vec<[u32; 3]>,
    corner_normals: Vec<[V3; 3]>,
    centre: V3,
    distance: f64,
    albedo: V3,
) -> Setup {
    Setup {
        label,
        objects: vec![Obj {
            label,
            positions,
            triangles,
            corner_normals,
            corner_uvs: Vec::new(),
            texture: None,
            albedo,
            period: 0.0,
            lift: 0.0,
        }],
        eye: [centre[0], centre[1], centre[2] + distance],
        target: centre,
        up: [0.0, 1.0, 0.0],
        light_travel: [0.45, -0.35, -1.0],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        ambient: 0.25,
        pixel_stride: 1,
    }
}

/// The pixel area a face square on to the camera has, at a given distance.
fn pixel_area_at(distance: f64) -> f64 {
    let visible_height = 2.0 * distance * (FOVY_DEG.to_radians() * 0.5).tan();
    (visible_height / HEIGHT as f64).powi(2)
}

/// Sum of the reader's triangle areas, projected in the face's own plane.
fn triangle_sum_area(face: &Face, positions: &[V3], triangles: &[[u32; 3]]) -> f64 {
    let Some(n) = face.normal() else { return 0.0 };
    let (i, j) = Face::axes(n);
    let mut sum = 0.0;
    for t in triangles {
        let (Some(a), Some(b), Some(c)) =
            (positions.get(t[0] as usize), positions.get(t[1] as usize), positions.get(t[2] as usize))
        else {
            continue;
        };
        sum += signed_area_2d(&[*a, *b, *c], i, j).abs();
    }
    sum
}

fn run_polygon_cases(report: &mut String) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/mesh");

    // The two pinned n-gon fixtures, drawn. The convex one is the control that the
    // check can come out clean through the same reader and the same camera.
    for (name, corners, distance) in [
        ("ngon-convex", convex_hexagon(), 2.9),
        ("ngon-concave", notched_pentagon(), 2.6),
    ] {
        let path = fixtures.join(format!("{name}.obj"));
        let (positions, triangles, corner_normals, note) = match read_mesh(&path) {
            Ok(v) => v,
            Err(e) => {
                failures.push(format!("polygon {name}: {e}"));
                continue;
            }
        };
        let _ = writeln!(report, "\n== polygon {name} ==============================================");
        let _ = write!(report, "{note}");
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &corners {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        let face = Face { label: name, corners: corners.clone() };
        let s = facing_setup(name, positions.clone(), triangles.clone(), corner_normals, centre, distance, [0.88, 0.62, 0.30]);
        let mut frame = Frame::new(WIDTH, HEIGHT, CLEAR);
        let stats = scene_of(&s).render(TIME, &mut frame);
        let _ = writeln!(
            report,
            "  triangles {} drawn {} culled {} degenerate {}, {} pixels written",
            stats.triangles, stats.drawn, stats.culled, stats.degenerate, stats.pixels
        );
        let ppm = format!("/tmp/scene-{name}-0.500.ppm");
        if let Err(e) = write_ppm(&frame, &ppm) {
            failures.push(format!("polygon {name}: could not write {ppm}: {e}"));
        }
        let out = check_faces(&s, std::slice::from_ref(&face), &frame, None);
        let painted = painted_area(&face, &positions, &triangles, s.eye, 4000);
        let sum = triangle_sum_area(&face, &positions, &triangles);
        let pixel_area = pixel_area_at(distance);
        let predicted_invented = painted.invented_pixels;
        let counted = out.invented as f64;
        let sampling = 0.5 * (painted.invented_boundary / pixel_area.sqrt()) + 2.0;
        let gap = sum - face.area();
        if gap > 1e-4 {
            let _ = writeln!(
                report,
                "  polygon area {:.6} by its own corners; the fan's triangle areas sum to {sum:.6}, which is {gap:.6} more than the polygon",
                face.area()
            );
        } else {
            let _ = writeln!(
                report,
                "  polygon area {:.6} by its own corners; the fan's triangle areas sum to {sum:.6}, the same to {gap:e}, which is the file's six decimals and not a difference in shape",
                face.area()
            );
        }
        let over = sum - painted.drawn;
        if over > 1e-4 {
            let _ = writeln!(
                report,
                "  the area the visible triangles paint is {:.6}: the sum overstates it by {over:.6}, because a fan triangle that lies inside another counts the same ground twice",
                painted.drawn
            );
        } else {
            let _ = writeln!(
                report,
                "  the area the visible triangles paint is {:.6}, and the sum agrees with it to {over:e}",
                painted.drawn
            );
        }
        let _ = writeln!(
            report,
            "  {covered} pixels have a face under them, {inv} are filled where no face is, {missing} are empty where a face is, {shaded} carry the wrong colour",
            covered = out.covered,
            inv = out.invented,
            missing = out.missing,
            shaded = out.shaded
        );
        let _ = writeln!(
            report,
            "  the plane arithmetic predicts {predicted_invented:.1} invented pixels of {:.1} covered, from {:.6} units of ground outside the polygon and {:.6} inside, at {pixel_area:.9} units per pixel",
            painted.polygon / pixel_area,
            painted.invented,
            painted.polygon
        );
        let _ = writeln!(
            report,
            "  counted against predicted: {counted:.0} against {predicted_invented:.1}, a gap of {:.1} pixels; the invented region's boundary is {:.0} pixels long, so sampling alone can move the count by {sampling:.1}",
            (counted - predicted_invented).abs(),
            painted.invented_boundary / pixel_area.sqrt()
        );
        if out.invented > 0 {
            let _ = writeln!(
                report,
                "  invented share: one pixel in {:.1} of the surface, against the plane's one in {:.1}",
                out.covered as f64 / counted.max(1.0),
                painted.polygon / painted.invented.max(1e-12)
            );
        } else {
            let _ = writeln!(
                report,
                "  nothing was invented, and nothing could be: every triangle of this fan is inside the polygon"
            );
        }
        for line in &out.samples {
            let _ = writeln!(report, "  {line}");
        }
        if counted - predicted_invented > sampling {
            failures.push(format!(
                "polygon {name}: {counted:.0} invented pixels against a prediction of {predicted_invented:.1}, a gap larger than the {sampling:.1} pixels the boundary can explain"
            ));
        }
        if out.missing > 0 {
            failures.push(format!("polygon {name}: {} pixels are empty where the polygon is", out.missing));
        }
        if out.shaded > 0 {
            failures.push(format!("polygon {name}: {} pixels carry a colour the face does not have", out.shaded));
        }
        if name == "ngon-convex" && out.invented != 0 {
            failures.push(format!("polygon {name}: the convex face invented {} pixels, and it cannot", out.invented));
        }
        if name == "ngon-concave" && out.invented == 0 {
            failures.push("polygon ngon-concave: nothing was invented, so this case is not looking at the fan's excess at all".into());
        }
        let _ = writeln!(report, "  frame written to {ppm}");
    }

    // The same outline as a solid, twice: once with its faces written as polygons
    // for the reader to cut up, once with them cut up already.
    for (label, fan, distance) in [("prism-fan", true, 3.6), ("prism-exact", false, 3.6)] {
        let path = format!("/tmp/{label}.obj");
        if let Err(e) = std::fs::write(&path, prism_obj(fan)) {
            failures.push(format!("polygon {label}: could not write {path}: {e}"));
            continue;
        }
        let (positions, triangles, corner_normals, note) = match read_mesh(Path::new(&path)) {
            Ok(v) => v,
            Err(e) => {
                failures.push(format!("polygon {label}: {e}"));
                continue;
            }
        };
        let _ = writeln!(report, "\n== polygon {label} ==============================================");
        let _ = write!(report, "{note}");
        let front = notched_pentagon();
        let centre = [1.0, 0.5, -0.3];
        let s = facing_setup(label, positions.clone(), triangles.clone(), corner_normals, centre, distance, [0.30, 0.70, 0.55]);
        let mut frame = Frame::new(WIDTH, HEIGHT, CLEAR);
        let stats = scene_of(&s).render(TIME, &mut frame);
        let _ = writeln!(
            report,
            "  triangles {} drawn {} culled {} degenerate {}, {} pixels written",
            stats.triangles, stats.drawn, stats.culled, stats.degenerate, stats.pixels
        );
        let ppm = format!("/tmp/scene-{label}-0.500.ppm");
        if let Err(e) = write_ppm(&frame, &ppm) {
            failures.push(format!("polygon {label}: could not write {ppm}: {e}"));
        }
        let faces = prism_faces();
        // What the excess would be painted with if the fan's extra ground were what
        // is showing: the front face's own shade.
        let front_shade = faces
            .first()
            .and_then(|f| f.normal())
            .map(|n| shade(&s, s.objects[0].albedo, n));
        let out = check_faces(&s, &faces, &frame, front_shade);
        let front_face = Face { label: "front", corners: front.clone() };
        let painted = painted_area(&front_face, &positions, &triangles, s.eye, 4000);
        let pixel_area = pixel_area_at(distance);
        let predicted_invented = painted.invented_pixels;
        // The excess is not only ground where nothing is: where the fan reaches
        // across the notch it can cover the notch's own wall, and that shows as a
        // pixel whose face is right and whose colour is not. Both kinds are the
        // same excess, so both are counted against the same area.
        let counted = (out.invented + out.shaded) as f64;
        let sampling = 0.5 * (painted.invented_boundary / pixel_area.sqrt()) + 2.0;
        let _ = writeln!(
            report,
            "  {covered} pixels have a face under them, {inv} are filled where no face is, {missing} are empty where a face is, {shaded} carry the wrong colour",
            covered = out.covered,
            inv = out.invented,
            missing = out.missing,
            shaded = out.shaded
        );
        let _ = writeln!(
            report,
            "  the front face's plane predicts {predicted_invented:.1} pixels of excess from {:.6} units of ground outside it, each counted at the depth of the triangle that paints it",
            painted.invented
        );
        let _ = writeln!(
            report,
            "  counted against predicted: {counted:.0} against {predicted_invented:.1}, a gap of {:.1} pixels, with {sampling:.1} of that explainable by the boundary",
            (counted - predicted_invented).abs()
        );
        let _ = writeln!(
            report,
            "  of the {shaded} wrong-colour pixels, {suspect} carry the front face's own shade, which is what the excess would paint over the notch's inner wall with",
            shaded = out.shaded,
            suspect = out.shaded_suspect
        );
        for line in &out.samples {
            let _ = writeln!(report, "  {line}");
        }
        if counted - predicted_invented > sampling {
            failures.push(format!(
                "polygon {label}: {counted:.0} invented pixels against a prediction of {predicted_invented:.1}, a gap larger than the {sampling:.1} the boundary can explain"
            ));
        }
        if out.missing > 0 {
            failures.push(format!("polygon {label}: {} pixels are empty where a face is", out.missing));
        }
        if !fan && out.invented != 0 {
            failures.push(format!("polygon {label}: the hand-cut faces invented {} pixels, and they cannot", out.invented));
        }
        if fan && out.shaded != out.shaded_suspect {
            failures.push(format!(
                "polygon {label}: {} pixels carry a colour that is neither their face's nor the excess's, which is a second defect",
                out.shaded - out.shaded_suspect
            ));
        }
        if !fan && out.shaded != 0 {
            failures.push(format!("polygon {label}: {} pixels carry the wrong colour", out.shaded));
        }
        if fan && out.invented == 0 {
            failures.push("polygon prism-fan: nothing was invented, so this case is not looking at the fan's excess at all".into());
        }
        let _ = writeln!(report, "  frame written to {ppm}");
    }

    failures
}

fn main() -> ExitCode {
    let mut report = String::new();
    let mut failures: Vec<String> = Vec::new();

    failures.extend(run_case(&cube_setup(), "/tmp/scene-cube-0.500.ppm", &mut report));
    failures.extend(run_case(&plane_setup(), "/tmp/scene-plane-0.500.ppm", &mut report));
    failures.extend(run_case(&crossing_setup(), "/tmp/scene-crossing-0.500.ppm", &mut report));
    failures.extend(run_texture_cases(&mut report));
    failures.extend(run_polygon_cases(&mut report));

    let model_path = std::env::args().nth(1).unwrap_or_else(|| "/tmp/scene-model.obj".to_string());
    match model_setup(&model_path) {
        Ok((setup, note)) => {
            report.push_str(&note);
            failures.extend(run_case(&setup, "/tmp/scene-model-0.500.ppm", &mut report));
        }
        Err(e) => failures.push(format!("model: {e}")),
    }

    let _ = writeln!(report);
    if failures.is_empty() {
        let _ = writeln!(report, "PASS: every frame agrees with the arithmetic at every sample point");
    } else {
        let _ = writeln!(report, "FAIL:");
        for f in &failures {
            let _ = writeln!(report, "  - {f}");
        }
    }
    print!("{report}");
    if failures.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
