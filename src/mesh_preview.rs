//! The preview seam: a mesh and a view in, the paint list the window would draw
//! out.
//!
//! Nothing here touches a window. The function is the contract between the mesh
//! side and the renderer, written as data so the renderer work has a caller and
//! a test, and so the two lanes never have to edit the same file.
//!
//! What it produces today is screen-space triangles, sorted far to near and
//! shaded by one fixed light, because the command list has no depth buffer and
//! no camera: painter's order is what the existing rasterizer does honestly.
//!
//! Two primitives are coming from the interface lane, which owns the command
//! list: a stroked segment, for the wireframe and the silhouette, and a view
//! transform, so the renderer does the projection instead of this module. When
//! they land, `paint` emits triangles in model space beside one transform
//! command and edges as segments; its signature does not change, and the tests
//! below pin the parts that survive that move: which triangles are drawn, which
//! are culled, and which order they arrive in.

use crate::base::mesh::{Mesh, Vec3};
use crate::wui::draw::{Cmd, MeshVert};

/// Where the camera stands and what the picture looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Rotation around the up axis, in radians.
    pub yaw: f32,
    /// Rotation around the screen's horizontal axis, in radians.
    pub pitch: f32,
    /// The rectangle the picture has to fit in.
    pub width: f32,
    pub height: f32,
    /// How much of the smaller side stays clear, as a fraction.
    pub margin: f32,
    /// The colour of a surface facing the light straight on.
    pub colour: [f32; 4],
    /// The light's direction in view space; it is normalised before use.
    pub light: [f32; 3],
    /// Whether a triangle facing away from the camera is skipped.
    pub cull: bool,
}

impl Default for View {
    fn default() -> View {
        View {
            yaw: 0.6,
            pitch: 0.35,
            width: 480.0,
            height: 360.0,
            margin: 0.08,
            colour: [0.72, 0.75, 0.80, 1.0],
            light: [0.35, 0.55, 0.75],
            cull: true,
        }
    }
}

/// What the paint list did, so a caller can say "812 of 900 triangles".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub triangles: usize,
    pub drawn: usize,
    pub back_faces: usize,
}

/// The paint list the window would draw for this mesh from this view.
pub fn paint(mesh: &Mesh, view: &View) -> Vec<Cmd> {
    paint_counted(mesh, view).0
}

/// The paint list, and what it left out.
pub fn paint_counted(mesh: &Mesh, view: &View) -> (Vec<Cmd>, Stats) {
    let mut stats = Stats { triangles: mesh.triangles.len(), ..Stats::default() };
    let mut out: Vec<Cmd> = Vec::new();
    if mesh.triangles.is_empty() || view.width <= 0.0 || view.height <= 0.0 {
        return (out, stats);
    }
    let (centre, radius) = fit(mesh);
    if !(radius > 0.0) {
        return (out, stats);
    }
    let eye = radius * 3.0;
    let near = radius * 0.05;
    let side = view.width.min(view.height) * (1.0 - 2.0 * view.margin.max(0.0).min(0.45));
    let focal = side * eye / (2.0 * radius);
    let (cx, cy) = (view.width * 0.5, view.height * 0.5);
    let light = normalize3(view.light).unwrap_or([0.0, 0.0, 1.0]);

    struct Piece {
        depth: f32,
        /// The depth at each corner, which is what the list carries and what
        /// tells the renderer which face is in front where two of them meet.
        d: [f32; 3],
        p: [(f32, f32); 3],
        shade: f32,
    }
    let mut pieces: Vec<Piece> = Vec::with_capacity(mesh.triangles.len());
    for t in &mesh.triangles {
        let a = mesh.positions.get(t[0] as usize);
        let b = mesh.positions.get(t[1] as usize);
        let c = mesh.positions.get(t[2] as usize);
        let (Some(a), Some(b), Some(c)) = (a, b, c) else {
            continue;
        };
        let n = normalize3d(cross3(sub3(*b, *a), sub3(*c, *a))).unwrap_or([0.0, 0.0, 0.0]);
        let rn = rotate(n, view);
        if view.cull && rn[2] <= 0.0 {
            stats.back_faces += 1;
            continue;
        }
        let pa = place(*a, view, centre, eye, focal, cx, cy, near);
        let pb = place(*b, view, centre, eye, focal, cx, cy, near);
        let pc = place(*c, view, centre, eye, focal, cx, cy, near);
        let (Some(pa), Some(pb), Some(pc)) = (pa, pb, pc) else {
            continue;
        };
        let lambert = rn[0] * light[0] + rn[1] * light[1] + rn[2] * light[2];
        pieces.push(Piece {
            depth: (pa.2 + pb.2 + pc.2) / 3.0,
            d: [pa.2, pb.2, pc.2],
            p: [(pa.0, pa.1), (pb.0, pb.1), (pc.0, pc.1)],
            shade: 0.25 + 0.75 * lambert.max(0.0),
        });
    }
    pieces.sort_by(|l, r| r.depth.partial_cmp(&l.depth).unwrap_or(std::cmp::Ordering::Equal));
    // The whole surface is one command. Sent one command per face, every pixel
    // a shared edge runs through is covered twice and blended twice, and the
    // surface carries a dim line along every edge it is built from; as one
    // list the renderer sweeps it in one tile and the pixel carries the surface
    // once.
    let mut verts: Vec<MeshVert> = Vec::with_capacity(pieces.len() * 3);
    let mut tris: Vec<[u32; 3]> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let s = piece.shade;
        let color = [view.colour[0] * s, view.colour[1] * s, view.colour[2] * s, view.colour[3]];
        let base = verts.len() as u32;
        for (k, q) in piece.p.iter().enumerate() {
            verts.push(MeshVert { x: q.0, y: q.1, z: piece.d[k], u: 0.0, v: 0.0, color });
        }
        tris.push([base, base + 1, base + 2]);
        stats.drawn += 1;
    }
    if !tris.is_empty() {
        out.push(Cmd::Mesh { verts, tris, texture: None });
    }
    (out, stats)
}

fn sub3(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A geometry vector, normalized: mesh positions are f64 and the normal is a
/// geometry value, because it is rotated as one before anything reaches the
/// screen.
fn normalize3d(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l > 1e-9 && l.is_finite() {
        Some([a[0] / l, a[1] / l, a[2] / l])
    } else {
        None
    }
}

fn normalize3(a: [f32; 3]) -> Option<[f32; 3]> {
    let n = normalize3d([a[0] as f64, a[1] as f64, a[2] as f64])?;
    Some([n[0] as f32, n[1] as f32, n[2] as f32])
}

/// The centre of the model and the radius of a sphere that holds it.
fn fit(mesh: &Mesh) -> (Vec3, f32) {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for t in &mesh.triangles {
        for i in 0..3 {
            if let Some(p) = mesh.positions.get(t[i] as usize) {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    if lo[0] > hi[0] {
        return ([0.0; 3], 0.0);
    }
    let centre = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5];
    let mut radius = 0.0f64;
    for t in &mesh.triangles {
        for i in 0..3 {
            if let Some(p) = mesh.positions.get(t[i] as usize) {
                let d = sub3(*p, centre);
                radius = radius.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
            }
        }
    }
    (centre, radius as f32)
}

/// Rotate a direction into view space: yaw around the up axis, then pitch.
fn rotate(p: Vec3, view: &View) -> [f32; 3] {
    let (cy, sy) = ((view.yaw as f64).cos(), (view.yaw as f64).sin());
    let (cp, sp) = ((view.pitch as f64).cos(), (view.pitch as f64).sin());
    let x1 = p[0] * cy + p[2] * sy;
    let z1 = -p[0] * sy + p[2] * cy;
    let y2 = p[1] * cp - z1 * sp;
    let z2 = p[1] * sp + z1 * cp;
    [x1 as f32, y2 as f32, z2 as f32]
}

/// A point as a screen position and its distance from the camera, or nothing
/// when it is at or behind the near plane.
#[allow(clippy::too_many_arguments)]
fn place(p: Vec3, view: &View, centre: Vec3, eye: f32, focal: f32, cx: f32, cy: f32, near: f32) -> Option<(f32, f32, f32)> {
    let v = rotate(sub3(p, centre), view);
    let depth = eye - v[2];
    if depth < near || !depth.is_finite() {
        return None;
    }
    Some((cx + focal * v[0] / depth, cy - focal * v[1] / depth, depth))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::mesh::{Convention, Format, Mesh};

    fn triangle(winding: [u32; 3], z: f64) -> Mesh {
        let mut m = Mesh::new(Convention::of(Format::Obj));
        m.positions = vec![[-1.0, -1.0, z], [1.0, -1.0, z], [0.0, 1.0, z]];
        m.triangles = vec![winding];
        m
    }

    /// The faces one command carries, each as its three corners.
    fn faces(cmd: &Cmd) -> Vec<[(f32, f32); 3]> {
        match cmd {
            Cmd::Mesh { verts, tris, .. } => tris
                .iter()
                .map(|t| {
                    [0usize, 1, 2].map(|k| {
                        let v = &verts[t[k] as usize];
                        (v.x, v.y)
                    })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_triangle_facing_the_camera_draws_one_command_inside_the_view() {
        let mesh = triangle([0, 1, 2], 0.0);
        let view = View::default();
        let (cmds, stats) = paint_counted(&mesh, &view);
        assert_eq!(stats.drawn, 1);
        assert_eq!(stats.back_faces, 0);
        assert_eq!(cmds.len(), 1);
        let f = faces(&cmds[0]);
        assert_eq!(f.len(), 1, "one face is one face of the list");
        for (x, y) in f[0] {
            assert!(x >= 0.0 && x <= view.width, "x {} is inside the view", x);
            assert!(y >= 0.0 && y <= view.height, "y {} is inside the view", y);
        }
    }

    #[test]
    fn a_triangle_facing_away_is_culled_and_counted() {
        let mesh = triangle([0, 2, 1], 0.0);
        let (cmds, stats) = paint_counted(&mesh, &View::default());
        assert_eq!(stats.back_faces, 1);
        assert_eq!(stats.drawn, 0);
        assert!(cmds.is_empty());
    }

    #[test]
    fn turning_culling_off_draws_the_back_face_too() {
        let mesh = triangle([0, 2, 1], 0.0);
        let view = View { cull: false, ..View::default() };
        let (cmds, stats) = paint_counted(&mesh, &view);
        assert_eq!(stats.drawn, 1);
        assert_eq!(cmds.len(), 1);
        assert_eq!(faces(&cmds[0]).len(), 1);
    }

    #[test]
    fn the_nearer_triangle_arrives_last() {
        let mut mesh = triangle([0, 1, 2], 0.0);
        mesh.positions = vec![
            [-1.0, -1.0, -0.5],
            [1.0, -1.0, -0.5],
            [0.0, 1.0, -0.5],
            [-1.0, -1.0, 0.5],
            [1.0, -1.0, 0.5],
            [0.0, 1.0, 0.5],
        ];
        mesh.triangles = vec![[0, 1, 2], [3, 4, 5]];
        let (cmds, stats) = paint_counted(&mesh, &View::default());
        assert_eq!(stats.drawn, 2);
        let f = faces(&cmds[0]);
        assert_eq!(f.len(), 2, "two faces are two faces of the list");
        let area = |p: [(f32, f32); 3]| {
            ((p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1)).abs()
        };
        // The one at z = 0.5 is nearer the camera, so it is drawn later and larger.
        assert!(
            area(f[1]) > area(f[0]),
            "the nearer triangle is drawn later and covers more"
        );
    }

    #[test]
    fn an_empty_mesh_draws_nothing() {
        let mesh = Mesh::new(Convention::of(Format::Obj));
        let (cmds, stats) = paint_counted(&mesh, &View::default());
        assert!(cmds.is_empty());
        assert_eq!(stats.triangles, 0);
    }
}
