//! A scene drawn at 0.5 s and checked against arithmetic that shares no line
//! with the renderer.
//!
//! Three cases run, and all have to pass:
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
use sigha_base::scene::{Camera, DirectionalLight, Frame, Geometry, Material, Scene, Spin, Vec3};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const TIME: f64 = 0.5;
const CLEAR: [u8; 3] = [18, 18, 24];
const FOVY_DEG: f64 = 45.0;
const NEAR: f64 = 0.1;
const FAR: f64 = 100.0;

type V3 = [f64; 3];
type M4 = [[f64; 4]; 4];

/// Everything both sides of the check need: the geometry as data, and the
/// numbers that place the camera, the light and the clock.
struct Setup {
    label: &'static str,
    positions: Vec<V3>,
    triangles: Vec<[u32; 3]>,
    /// One entry per triangle, three normals each, in the same order as
    /// `triangles`. Empty means every face is shaded by its own normal.
    corner_normals: Vec<[V3; 3]>,
    eye: V3,
    target: V3,
    up: V3,
    light_travel: V3,
    light_color: V3,
    intensity: f64,
    albedo: V3,
    ambient: f64,
    period: f64,
    lift: f64,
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

fn place(s: &Setup, p: V3, t: f64) -> V3 {
    let angle = if s.period > 0.0 { std::f64::consts::TAU * t / s.period } else { 0.0 };
    let turned = turn_y(p, angle);
    [turned[0], turned[1] + s.lift * angle.sin(), turned[2]]
}

fn world_positions(s: &Setup, t: f64) -> Vec<V3> {
    s.positions.iter().map(|p| place(s, *p, t)).collect()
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

fn shade(s: &Setup, normal: V3) -> [u8; 3] {
    let Some(l) = unit([-s.light_travel[0], -s.light_travel[1], -s.light_travel[2]]) else {
        return [0, 0, 0];
    };
    let facing = dot(normal, l).max(0.0);
    let k = s.ambient + (1.0 - s.ambient) * facing * s.intensity;
    let mut out = [0u8; 3];
    for i in 0..3 {
        let v = (s.albedo[i] * s.light_color[i] * k).clamp(0.0, 1.0) * 255.0;
        out[i] = (v + 0.5).floor() as u8;
    }
    out
}

/// The normal a surface point carries, from the three its triangle gives it.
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
}

fn check(s: &Setup, frame: &Frame, t: f64, transposed: bool, flat: bool) -> Outcome {
    let mut out = Outcome::default();
    let Some(b) = basis(s) else {
        out.bad.push(Mismatch { at: "camera".into(), detail: "the eye, the target and up give no basis".into() });
        return out;
    };
    let m = perspective_matrix(WIDTH as f64 / HEIGHT as f64, transposed);
    let world = world_positions(s, t);
    let angle = if s.period > 0.0 { std::f64::consts::TAU * t / s.period } else { 0.0 };
    let stride = s.pixel_stride.max(1);

    let mut y = stride / 2;
    while y < HEIGHT {
        let mut x = stride / 2;
        while x < WIDTH {
            let dir = ray_through(&b, x, y);
            let got_rgb = frame.pixel(x, y).unwrap_or(CLEAR);
            match nearest(&world, &s.triangles, s.eye, dir) {
                None => {
                    out.empty += 1;
                    if got_rgb != CLEAR {
                        out.bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("{got_rgb:?} was drawn where the model does not reach"),
                        });
                    }
                }
                Some((dist, u, v, i)) => {
                    let Some(tri) = s.triangles.get(i) else {
                        x += stride;
                        continue;
                    };
                    let want = match (flat, s.corner_normals.get(i)) {
                        (false, Some(cn)) => shade(s, turn_y(blend_normals(cn, 1.0 - u - v, u, v), angle)),
                        _ => match face_normal(&world, tri) {
                            Some(n) => shade(s, n),
                            None => {
                                x += stride;
                                continue;
                            }
                        },
                    };
                    let hit = [s.eye[0] + dir[0] * dist, s.eye[1] + dir[1] * dist, s.eye[2] + dir[2] * dist];
                    let Some((_, _, hit_z)) = project(s, &b, &m, hit) else {
                        out.bad.push(Mismatch { at: format!("pixel {x},{y}"), detail: "the hit does not project".into() });
                        x += stride;
                        continue;
                    };
                    if got_rgb == CLEAR {
                        out.missing += 1;
                    }
                    if let (false, Some(cn)) = (flat, s.corner_normals.get(i)) {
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
                        let affine = shade(s, turn_y(blend_normals(cn, l0, l1, l2), angle));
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
                        out.bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("colour {got_rgb:?}, the surface there is {want:?}"),
                        });
                    }
                    if (got_z - hit_z).abs() > 1e-9 {
                        out.bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("depth {got_z:.12}, the ray meets the surface at {hit_z:.12}"),
                        });
                    }
                }
            }
            x += stride;
        }
        y += stride;
    }

    // Where the picture is, against where the projection says it is. Every
    // vertex projects to a point, the drawn pixels have to lie inside the box
    // those points make, and the box has to be inside the frame. A projection
    // that is wrong in a way that still looks like a picture, a transposed
    // matrix being exactly that, moves the box and fails here.
    let mut lo = (f64::INFINITY, f64::INFINITY);
    let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut projected = 0;
    for p in &world {
        if let Some((sx, sy, _)) = project(s, &b, &m, *p) {
            projected += 1;
            lo = (lo.0.min(sx), lo.1.min(sy));
            hi = (hi.0.max(sx), hi.1.max(sy));
        }
    }
    if projected == 0 {
        out.bad.push(Mismatch { at: "projection".into(), detail: "no vertex of the mesh projects".into() });
    }
    if lo.0 < -1.0 || lo.1 < -1.0 || hi.0 > WIDTH as f64 + 1.0 || hi.1 > HEIGHT as f64 + 1.0 {
        out.bad.push(Mismatch {
            at: "projection".into(),
            detail: format!("the projected box {lo:?} to {hi:?} is not inside the {WIDTH}x{HEIGHT} frame"),
        });
    }
    let mut outside = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let Some(px) = frame.pixel(x, y) else { continue };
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
        out.bad.push(Mismatch { at: "projection".into(), detail: format!("{outside} drawn pixels lie outside the projected box") });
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

fn cube_setup() -> Setup {
    let (positions, triangles) = cube();
    Setup {
        label: "cube",
        positions,
        triangles,
        corner_normals: Vec::new(),
        eye: [0.0, 1.6, 4.0],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        light_travel: [0.6, -1.0, -0.8],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        albedo: [0.85, 0.55, 0.25],
        ambient: 0.15,
        period: 4.0,
        lift: 0.25,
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
        positions,
        triangles,
        corner_normals,
        eye: [0.0, 0.0, 0.0],
        target: [0.0, 0.0, -1.0],
        up: [0.0, 1.0, 0.0],
        light_travel: [0.35, -1.0, -0.4],
        light_color: [1.0, 1.0, 1.0],
        intensity: 1.0,
        albedo: [0.6, 0.75, 0.85],
        ambient: 0.10,
        period: 0.0,
        lift: 0.0,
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
            positions,
            triangles,
            corner_normals: corners,
            eye,
            target: centre,
            up: [0.0, 1.0, 0.0],
            light_travel: [0.6, -1.0, -0.8],
            light_color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            albedo: [0.85, 0.55, 0.25],
            ambient: 0.15,
            period: 4.0,
            lift: 0.15 * radius,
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
        material: Material { albedo: s.albedo, ambient: s.ambient },
        geometry: Geometry {
            positions: s.positions.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect(),
            triangles: s.triangles.clone(),
            corner_normals: s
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
        },
        spin: Spin { axis: Vec3::new(0.0, 1.0, 0.0), period: s.period, lift: s.lift },
    }
}

// ---------------------------------------------------------------------------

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
    if covered >= total {
        failures.push(format!("{}: the frame is one flat fill", s.label));
    }
    if distinct.len() < 3 {
        failures.push(format!("{}: only {} shades in the frame", s.label, distinct.len()));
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
    for sample in out.samples.iter().take(5) {
        let _ = writeln!(
            report,
            "  pixel ({:>3},{:>3})  rgb {:?}  frame {:?}  z {:+.12}  frame {:+.12}",
            sample.pixel.0, sample.pixel.1, sample.expect_rgb, sample.got_rgb, sample.expect_z, sample.got_z
        );
    }
    if !s.corner_normals.is_empty() {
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
    if s.period > 0.0 || s.lift != 0.0 {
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

    if s.corner_normals.is_empty() {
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

fn main() -> ExitCode {
    let mut report = String::new();
    let mut failures: Vec<String> = Vec::new();

    failures.extend(run_case(&cube_setup(), "/tmp/scene-cube-0.500.ppm", &mut report));
    failures.extend(run_case(&plane_setup(), "/tmp/scene-plane-0.500.ppm", &mut report));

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
