//! What one command carrying a triangle list reports, against the same faces
//! sent as one command each.
//!
//! The numbers here are measured, at a row and a column named in each test. No
//! cause is claimed beyond what the tree does: a list is swept in one tile, so
//! a pixel two faces of it share is covered once, and the face that carries it
//! is the one nearest the eye. These hold that, so that a change to either
//! engine shows up here rather than as a difference nobody looked at.

use fileconv::base::mesh::{Convention, Format, Mesh};
use fileconv::draw_expand::{expand, ExpandParams};
use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::mesh_preview::{self, View};
use fileconv::wui::draw::{Cmd, MeshVert};
use fileconv::wui::tree::TextSink;

const CLEAR: [f64; 4] = [1.0, 1.0, 1.0, 1.0];
const INK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

fn render(w: u32, h: u32, cmds: &[Cmd]) -> Vec<u8> {
    let mut b = CpuBackend::headless(w, h);
    b.render_offscreen(cmds, 1.0, CLEAR).expect("cpu render")
}

/// How much of the pixel at `(x, y)` the ink reaches, read from the red
/// channel of a black shape on a white page.
fn cov(px: &[u8], w: u32, x: u32, y: u32) -> f64 {
    1.0 - px[((y * w + x) as usize) * 4] as f64 / 255.0
}

fn rgb(px: &[u8], w: u32, x: u32, y: u32) -> (u8, u8, u8) {
    let i = ((y * w + x) as usize) * 4;
    (px[i], px[i + 1], px[i + 2])
}

fn vert(x: f32, y: f32, color: [f32; 4]) -> MeshVert {
    MeshVert { x, y, z: 0.0, u: 0.0, v: 0.0, color }
}

/// A quad as one command, and the same quad as two triangles that share its
/// diagonal.
fn quad(x0: f32, y0: f32, x1: f32, y1: f32) -> (Cmd, [Cmd; 2]) {
    let p = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let mesh = Cmd::Mesh {
        verts: p.iter().map(|q| vert(q.0, q.1, INK)).collect(),
        tris: vec![[0, 1, 2], [0, 2, 3]],
        texture: None,
    };
    let two = [
        Cmd::Tri { p: [p[0], p[1], p[2]], color: INK },
        Cmd::Tri { p: [p[0], p[2], p[3]], color: INK },
    ];
    (mesh, two)
}

/// The pixel the diagonal of `quad(8.4, 8.0, 48.4, 56.0)` runs through in row
/// ten, where the two faces meet at half each: the diagonal's centre in that
/// row is x = 10.07, so pixel 10 holds 0.43 of one face and 0.57 of the other.
const SHARED: (u32, u32) = (10, 10);

#[test]
fn a_shared_edge_inside_one_command_is_covered_once() {
    let (mesh, two) = quad(8.4, 8.0, 48.4, 56.0);
    let one = render(64, 64, &[mesh]);
    let split = render(64, 64, &two);
    let (x, y) = SHARED;
    assert!(
        (cov(&one, 64, x, y) - 1.0).abs() < 1e-9,
        "one command covers the pixel on the shared edge: {}",
        cov(&one, 64, x, y)
    );
    // The two commands composite instead of summing: 1 - (1 - 0.57)(1 - 0.43).
    let s = cov(&split, 64, x, y);
    assert!((s - 0.749).abs() < 0.01, "two commands leave {s} of the pixel");
}

#[test]
fn a_crease_keeps_the_two_paints_apart() {
    // Two faces share the diagonal and the corners on it are written twice,
    // once with each face's paint: a crease. The pixel on the edge is covered
    // once, by the face in front, and it is that face's paint rather than a
    // mixture of the two. A crease is meant to be a line.
    let p = [(8.4, 8.0), (48.4, 8.0), (48.4, 56.0), (8.4, 56.0)];
    let verts = vec![
        vert(p[0].0, p[0].1, RED),
        vert(p[1].0, p[1].1, RED),
        vert(p[2].0, p[2].1, RED),
        vert(p[0].0, p[0].1, BLUE),
        vert(p[2].0, p[2].1, BLUE),
        vert(p[3].0, p[3].1, BLUE),
    ];
    let paint = [Cmd::Mesh { verts: verts.clone(), tris: vec![[0, 1, 2], [3, 4, 5]], texture: None }];
    let black = [Cmd::Mesh {
        verts: verts.iter().map(|v| MeshVert { color: INK, ..*v }).collect(),
        tris: vec![[0, 1, 2], [3, 4, 5]],
        texture: None,
    }];
    let px = render(64, 64, &paint);
    let ink = render(64, 64, &black);
    let (x, y) = (28, 32);
    assert!(
        (cov(&ink, 64, x, y) - 1.0).abs() < 1e-9,
        "the pixel on the crease is covered once: {}",
        cov(&ink, 64, x, y)
    );
    assert_eq!(
        rgb(&px, 64, x, y),
        (255, 0, 0),
        "the pixel on the crease holds the front face's paint, not a mixture"
    );
    // One pixel either side of the edge each face keeps its own paint.
    assert_eq!(rgb(&px, 64, 26, y), (0, 0, 255), "below the edge is the lower face");
    assert_eq!(rgb(&px, 64, 30, y), (255, 0, 0), "above the edge is the upper face");
}

#[test]
fn a_list_is_one_span_and_one_draw() {
    let (mesh, two) = quad(8.4, 8.0, 48.4, 56.0);
    let p = ExpandParams { scale: 1.0, white_tex: 7, white_uv: [0.0, 0.0, 1.0, 1.0] };
    let one = expand(&[mesh], &p);
    assert_eq!(one.spans.len(), 1, "one command is one span");
    assert_eq!(one.batches.len(), 1, "one command is one draw");
    assert_eq!(one.vertex_count(), 6, "two faces of three corners");
    let split = expand(&two, &p);
    assert_eq!(split.spans.len(), 2, "two commands are two spans");
}

/// A sphere of `rings` by `segs` quads, radius one, centred on the origin.
fn sphere(rings: usize, segs: usize) -> Mesh {
    let mut m = Mesh::new(Convention::of(Format::Obj));
    for i in 0..=rings {
        let phi = i as f64 / rings as f64 * std::f64::consts::PI;
        for j in 0..=segs {
            let th = j as f64 / segs as f64 * std::f64::consts::TAU;
            m.positions.push([
                phi.sin() * th.cos(),
                phi.cos(),
                phi.sin() * th.sin(),
            ]);
        }
    }
    for i in 0..rings {
        for j in 0..segs {
            let a = (i * (segs + 1) + j) as u32;
            let b = a + segs as u32 + 1;
            m.triangles.push([a, b, a + 1]);
            m.triangles.push([a + 1, b, b + 1]);
        }
    }
    m
}

/// The faces one command carries, each as its own command.
fn as_tris(cmd: &Cmd) -> Vec<Cmd> {
    match cmd {
        Cmd::Mesh { verts, tris, .. } => tris
            .iter()
            .map(|t| {
                let p = [0usize, 1, 2].map(|k| {
                    let v = &verts[t[k] as usize];
                    (v.x, v.y)
                });
                Cmd::Tri { p, color: verts[t[0] as usize].color }
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[test]
fn a_surface_drawn_as_one_command_has_no_seam() {
    let mesh = sphere(12, 24);
    let view = View { colour: [0.0, 0.0, 0.0, 1.0], ..View::default() };
    let (cmds, stats) = mesh_preview::paint_counted(&mesh, &view);
    assert_eq!(cmds.len(), 1, "one command carries the whole surface");
    assert!(stats.drawn > 100, "the sphere is drawn, {} faces", stats.drawn);
    let (w, h) = (view.width as u32, view.height as u32);
    let one = render(w, h, &cmds);
    let many = render(w, h, &as_tris(&cmds[0]));

    // Inside means three pixels clear of the edge of the drawn shape, which is
    // read off the mesh render itself rather than from a circle around it: the
    // silhouette is a polygon and its corners sit inside the circle.
    let covered = |px: &[u8], x: u32, y: u32| cov(px, w, x, y) > 0.001;
    let interior = |x: u32, y: u32| {
        (0..5).all(|dy| {
            (0..5).all(|dx| {
                let (nx, ny) = (x as i32 + dx - 2, y as i32 + dy - 2);
                nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h
                    && covered(&one, nx as u32, ny as u32)
            })
        })
    };
    let (mut short_one, mut short_many, mut differ, mut inside) = (0, 0, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if !interior(x, y) {
                continue;
            }
            inside += 1;
            let (a, b) = (cov(&one, w, x, y), cov(&many, w, x, y));
            if a < 0.999 {
                short_one += 1;
            }
            if b < 0.999 {
                short_many += 1;
            }
            if (a - b).abs() > 0.002 {
                differ += 1;
            }
        }
    }
    assert!(inside > 1000, "the sphere has an interior: {inside} pixels");
    assert!(
        short_many > 0,
        "the same faces as separate commands are dimmer inside the silhouette: {short_many} of {inside} pixels"
    );
    assert_eq!(
        short_one, 0,
        "one command leaves no pixel short inside the silhouette ({short_one} of {inside} short, {differ} differ)"
    );
}

#[test]
fn a_list_reads_the_texture_its_corners_point_at() {
    // The texture coordinate is per corner, so a list carries a picture the
    // same way it carries a colour: one command, one span, and the sampler
    // reads each pixel's own part of the surface. The surface is black on its
    // left half and white on its right, and the boundary between them is a
    // texel edge and not a coverage loss.
    let mut b = CpuBackend::headless(64, 64);
    let mut src = vec![0u8; 2 * 1 * 4];
    for x in 0..2 {
        let v = if x == 0 { 0u8 } else { 255 };
        let i = x * 4;
        src[i] = v;
        src[i + 1] = v;
        src[i + 2] = v;
        src[i + 3] = 255;
    }
    let tex = b.upload_surface(3, 2, 1, &src).expect("surface");
    let white = [1.0f32, 1.0, 1.0, 1.0];
    let quad = |u0: f32, u1: f32| {
        let p = [(8.0, 8.0), (56.0, 8.0), (56.0, 56.0), (8.0, 56.0)];
        let uv = [(u0, 0.0), (u1, 0.0), (u1, 1.0), (u0, 1.0)];
        Cmd::Mesh {
            verts: p
                .iter()
                .zip(uv)
                .map(|(q, t)| MeshVert { x: q.0, y: q.1, z: 0.0, u: t.0, v: t.1, color: white })
                .collect(),
            tris: vec![[0, 1, 2], [0, 2, 3]],
            texture: Some(tex),
        }
    };
    let px = b.render_offscreen(&[quad(0.0, 1.0)], 1.0, CLEAR).expect("render");
    // The sampler is not nearest-texel, so a texel comes back within a few
    // steps of its value rather than at it.
    let dark = rgb(&px, 64, 20, 32);
    let light = rgb(&px, 64, 44, 32);
    assert!(dark.0 < 20, "the left half reads the left texel: {dark:?}");
    assert!(light.0 > 235, "the right half reads the right texel: {light:?}");
    // The boundary between the two texels is a change of colour across the
    // surface, and the pixel on it is between the two texel values.
    let edge = rgb(&px, 64, 32, 32);
    assert!(
        edge.0 > 20 && edge.0 < 235,
        "the pixel on the texel edge is between the two texels: {edge:?}"
    );
    // A list that points every corner at the left texel reads it across the
    // whole surface, which says the coordinates are read and not ignored.
    let left = b.render_offscreen(&[quad(0.0, 0.2)], 1.0, CLEAR).expect("render");
    let all_left = rgb(&left, 64, 44, 32);
    assert!(all_left.0 < 20, "the whole surface reads the left texel: {all_left:?}");
}

#[test]
fn a_corner_carries_its_depth_in_the_vertex_the_device_is_given() {
    // The depth is an attribute of the vertex and not an array beside it: a
    // device reads the vertex buffer and nothing else, so a depth the host
    // keeps to itself is a depth no depth test can use.
    let p = ExpandParams { scale: 1.0, white_tex: 7, white_uv: [0.0, 0.0, 1.0, 1.0] };
    let verts = vec![
        MeshVert { x: 8.0, y: 8.0, z: 1.5, u: 0.0, v: 0.0, color: INK },
        MeshVert { x: 40.0, y: 8.0, z: 2.5, u: 0.0, v: 0.0, color: INK },
        MeshVert { x: 40.0, y: 40.0, z: 3.5, u: 0.0, v: 0.0, color: INK },
    ];
    let list = expand(&[Cmd::Mesh { verts, tris: vec![[0, 1, 2]], texture: None }], &p);
    assert_eq!(list.depth(0), 1.5, "the first corner keeps its depth");
    assert_eq!(list.depth(1), 2.5, "the second corner keeps its depth");
    assert_eq!(list.depth(2), 3.5, "the third corner keeps its depth");
    // A shape with no depth of its own is at zero everywhere, which is what
    // makes its faces tie and the first to arrive carry the pixel.
    let flat = expand(&[Cmd::Tri { p: [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)], color: INK }], &p);
    assert_eq!(flat.depth(0), 0.0);
    assert_eq!(flat.depth(2), 0.0);
}
