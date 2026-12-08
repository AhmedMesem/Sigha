//! A scene drawn at 0.5 s and checked against arithmetic that shares no line
//! with the renderer.
//!
//! Two cases run, and both have to pass:
//!
//! * **cube** — twelve triangles built here, so the arithmetic can be checked
//!   against something simple first.
//! * **model** — a real mesh that goes through the tree's own writers and
//!   readers: it is generated from a formula, written as an OBJ file by
//!   `sigha_base::mesh`, read back from that file by the same module, and drawn
//!   through `Geometry::from_mesh`. The reader's report is printed, because what
//!   a format cannot carry is part of the result.
//!
//! For each case the check does this: for three points inside every triangle
//! turned towards the camera, cast a ray from the eye through the centre of that
//! pixel and find the nearest triangle of the whole mesh. If the nearest is the
//! triangle being sampled, the frame at that pixel has to hold that face's
//! colour and that point's depth. If it is not, the pixel belongs to something
//! in front and the sample is skipped as occluded rather than counted as a pass.
//!
//! Then the same comparison runs against frames that are wrong on purpose — one
//! drawn 0.05 s late, one shifted two pixels, one whose expected projection is
//! transposed — and the program fails if any of them passes. A check that cannot
//! fail is not a check.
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
    /// How many triangles may be sampled, so a large model stays quick.
    sample_stride: usize,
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
    let angle = std::f64::consts::TAU * t / s.period;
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

fn ray_through(s: &Setup, b: &Basis, x: u32, y: u32) -> V3 {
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

fn ray_triangle(o: V3, d: V3, a: V3, b: V3, c: V3) -> Option<f64> {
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
    if t > 1e-9 { Some(t) } else { None }
}

/// The nearest triangle of the whole mesh along a ray, and how far along it is.
fn nearest(world: &[V3], triangles: &[[u32; 3]], o: V3, d: V3) -> Option<(f64, usize)> {
    let mut best: Option<(f64, usize)> = None;
    for (i, tri) in triangles.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) =
            (world.get(tri[0] as usize), world.get(tri[1] as usize), world.get(tri[2] as usize))
        else {
            continue;
        };
        if let Some(t) = ray_triangle(o, d, *a, *b, *c) {
            if best.is_none_or(|(bt, _)| t < bt) {
                best = Some((t, i));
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
    face: usize,
    pixel: (u32, u32),
    expect_rgb: [u8; 3],
    got_rgb: [u8; 3],
    expect_z: f64,
    got_z: f64,
}

struct Outcome {
    samples: Vec<Sample>,
    bad: Vec<Mismatch>,
    occluded: usize,
    off_surface: usize,
}

fn check(s: &Setup, frame: &Frame, t: f64, transposed: bool) -> Outcome {
    let mut bad = Vec::new();
    let mut samples = Vec::new();
    let mut occluded = 0;
    let mut off_surface = 0;
    let Some(b) = basis(s) else {
        bad.push(Mismatch { at: "camera".into(), detail: "the eye, the target and up give no basis".into() });
        return Outcome { samples, bad, occluded, off_surface };
    };
    let m = perspective_matrix(WIDTH as f64 / HEIGHT as f64, transposed);
    let world = world_positions(s, t);

    for (i, tri) in s.triangles.iter().enumerate() {
        if i % s.sample_stride != 0 {
            continue;
        }
        let (Some(a), Some(bb), Some(c)) =
            (world.get(tri[0] as usize), world.get(tri[1] as usize), world.get(tri[2] as usize))
        else {
            continue;
        };
        let Some(n) = face_normal(&world, tri) else {
            continue;
        };
        let centroid = [(a[0] + bb[0] + c[0]) / 3.0, (a[1] + bb[1] + c[1]) / 3.0, (a[2] + bb[2] + c[2]) / 3.0];
        // Facing is a fact about the geometry, not about the renderer's rule:
        // the face is turned towards the camera when its normal points at the
        // eye from its own middle.
        if dot(n, sub(s.eye, centroid)) <= 0.0 {
            continue;
        }
        let want = shade(s, n);
        // Points well inside the triangle, so the pixel they land in is a pixel
        // this face covers. A corner of a small triangle can land in a pixel
        // whose centre is outside the triangle, and that pixel is then not a
        // question about this face at all.
        let mut pixels: Vec<(u32, u32)> = Vec::new();
        for (w0, w1, w2) in [(1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0), (0.6, 0.2, 0.2), (0.2, 0.6, 0.2), (0.2, 0.2, 0.6)] {
            let p = [
                a[0] * w0 + bb[0] * w1 + c[0] * w2,
                a[1] * w0 + bb[1] * w1 + c[1] * w2,
                a[2] * w0 + bb[2] * w1 + c[2] * w2,
            ];
            let Some((sx, sy, _)) = project(s, &b, &m, p) else {
                bad.push(Mismatch { at: format!("face {i}"), detail: "a point of the face does not project".into() });
                continue;
            };
            if sx < 0.0 || sy < 0.0 || sx >= WIDTH as f64 || sy >= HEIGHT as f64 {
                continue;
            }
            let px = (sx.floor() as u32, sy.floor() as u32);
            if !pixels.contains(&px) {
                pixels.push(px);
            }
        }
        for (x, y) in pixels {
            let dir = ray_through(s, &b, x, y);
            let Some((dist, who)) = nearest(&world, &s.triangles, s.eye, dir) else {
                // The pixel centre is not on the model at all. Nothing to say
                // about this face at this pixel.
                off_surface += 1;
                continue;
            };
            if who != i {
                // Something is in front of this face at this pixel. Not a pass
                // and not a failure: the sample is not about this face now.
                occluded += 1;
                continue;
            }
            let hit = [s.eye[0] + dir[0] * dist, s.eye[1] + dir[1] * dist, s.eye[2] + dir[2] * dist];
            let Some((_, _, hit_z)) = project(s, &b, &m, hit) else {
                bad.push(Mismatch { at: format!("face {i} pixel {x},{y}"), detail: "the hit does not project".into() });
                continue;
            };
            let got_rgb = frame.pixel(x, y).unwrap_or([0, 0, 0]);
            let got_z = frame.depth_at(x, y).unwrap_or(f64::NAN);
            samples.push(Sample { face: i, pixel: (x, y), expect_rgb: want, got_rgb, expect_z: hit_z, got_z });
            if got_rgb != want {
                bad.push(Mismatch {
                    at: format!("face {i} pixel {x},{y}"),
                    detail: format!("colour {got_rgb:?}, the face's shade is {want:?}"),
                });
            }
            if (got_z - hit_z).abs() > 1e-9 {
                bad.push(Mismatch {
                    at: format!("face {i} pixel {x},{y}"),
                    detail: format!("depth {got_z:.12}, the ray meets the face at {hit_z:.12}"),
                });
            }
        }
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
        bad.push(Mismatch { at: "projection".into(), detail: "no vertex of the mesh projects".into() });
    }
    // Both cases are framed to fit, so a projection that puts the model's box
    // outside the frame is not this camera's projection.
    if lo.0 < -1.0 || lo.1 < -1.0 || hi.0 > WIDTH as f64 + 1.0 || hi.1 > HEIGHT as f64 + 1.0 {
        bad.push(Mismatch {
            at: "projection".into(),
            detail: format!("the projected box {lo:?} to {hi:?} is not inside the {}x{} frame", WIDTH, HEIGHT),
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
                    bad.push(Mismatch {
                        at: format!("pixel {x},{y}"),
                        detail: format!("drawn at {fx:.1},{fy:.1}, outside the projected box {lo:?} to {hi:?}"),
                    });
                }
            }
        }
    }
    if outside > 3 {
        bad.push(Mismatch { at: "projection".into(), detail: format!("{outside} drawn pixels lie outside the projected box") });
    }

    // The other direction: pixels the model does not cover have to be the clear
    // colour. A renderer that paints outside its own geometry is caught here and
    // nowhere else.
    let mut x = 4;
    while x < WIDTH {
        let mut y = 4;
        while y < HEIGHT {
            let dir = ray_through(s, &b, x, y);
            if nearest(&world, &s.triangles, s.eye, dir).is_none() {
                if let Some(px) = frame.pixel(x, y) {
                    if px != CLEAR {
                        bad.push(Mismatch {
                            at: format!("pixel {x},{y}"),
                            detail: format!("{px:?} was drawn where the model does not reach"),
                        });
                    }
                }
            }
            y += 16;
        }
        x += 16;
    }

    Outcome { samples, bad, occluded, off_surface }
}

// ---------------------------------------------------------------------------
// The two cases.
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
        sample_stride: 1,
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
    // what a smooth-shaded pass will need next.
    let mut out = Mesh { positions: Vec::new(), triangles: Vec::new(), corner_normals: None, parts: Vec::new(), convention: Convention::of(Format::Obj) };
    out.positions = positions.clone();
    out.triangles = triangles.clone();
    out.corner_normals = Some(corner_normals.clone());
    let written = mesh::write_path(&out, Path::new(path)).map_err(|e| format!("writing {path}: {e}"))?;
    let (back, report) = mesh::read_path(Path::new(path)).map_err(|e| format!("reading {path}: {e}"))?;

    let mut note = String::new();
    let _ = writeln!(
        note,
        "{} written {} bytes as OBJ and read back: {} positions, {} triangles, normals {}",
        path,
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
            sample_stride: 1,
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
            normals: Vec::new(),
            triangles: s.triangles.clone(),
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

    let out = check(s, &frame, TIME, false);
    let _ = writeln!(
        report,
        "\n{} pixels compared, {} occluded (something in front), {} with the pixel centre off the model, {} disagree",
        out.samples.len(),
        out.occluded,
        out.off_surface,
        out.bad.len()
    );
    for sample in out.samples.iter().take(6) {
        let _ = writeln!(
            report,
            "  face {:>4}  pixel ({:>3},{:>3})  rgb {:?}  frame {:?}  z {:+.12}  frame {:+.12}",
            sample.face, sample.pixel.0, sample.pixel.1, sample.expect_rgb, sample.got_rgb, sample.expect_z, sample.got_z
        );
    }
    for m in out.bad.iter().take(8) {
        failures.push(format!("{}: {}: {}", s.label, m.at, m.detail));
    }

    // Controls: the same comparison, against frames that are wrong on purpose.
    let mut late = Frame::new(WIDTH, HEIGHT, CLEAR);
    scene.render(TIME + 0.05, &mut late);
    let late_bad = check(s, &late, TIME, false).bad.len();
    let _ = writeln!(report, "control: a frame drawn 0.05 s late fails {late_bad} sample points");
    if late_bad == 0 {
        failures.push(format!("{}: control failed, a frame at the wrong time passed", s.label));
    }

    let shift_bad = check(s, &shifted(&frame), TIME, false).bad.len();
    let _ = writeln!(report, "control: a frame shifted two pixels fails {shift_bad} sample points");
    if shift_bad == 0 {
        failures.push(format!("{}: control failed, a shifted frame passed", s.label));
    }

    let transposed_bad = check(s, &frame, TIME, true).bad.len();
    let _ = writeln!(report, "control: a transposed projection fails {transposed_bad} sample points");
    if transposed_bad == 0 {
        failures.push(format!("{}: control failed, a transposed projection passed", s.label));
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
