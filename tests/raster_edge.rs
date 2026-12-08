//! Shapes that start outside the frame.
//!
//! A shape is not clipped before it is priced: the band's box is clamped to the
//! surface, and every pixel the walker reports is turned into an index into the
//! framebuffer. A slanted span is widened by one pixel on each side, so the
//! leftmost span of a shape that crosses the left edge asks for a pixel at
//! column -1. Nothing checked that, and the index arithmetic overflowed on it:
//! the program stopped instead of drawing the part of the shape that is on the
//! page.
//!
//! What is asserted here is what the frame holds: a shape that covers the frame
//! and more paints every pixel, and a shape that starts outside paints the part
//! inside and nothing else, measured against the coverage path over the same
//! corners clipped to the surface.

use fileconv::base::raster as cov;
use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::wui::draw::Cmd;

const CLEAR: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const W: u32 = 32;
const H: u32 = 32;

fn draw(q: [(f32, f32); 4]) -> Vec<u8> {
    let mut b = CpuBackend::headless(W, H);
    b.render_offscreen(&[Cmd::Quad { p: q, color: WHITE }], 1.0, CLEAR)
        .expect("cpu render")
}

fn mass(px: &[u8]) -> f32 {
    (0..(W * H) as usize)
        .map(|i| px[i * 4] as f32 / 255.0)
        .sum()
}

fn mask_mass(q: [(f32, f32); 4]) -> f32 {
    let pts: Vec<(f32, f32)> = q.to_vec();
    let edges = cov::poly_edges(&[&pts[..]], 1.0, 0.0, 0.0);
    cov::fill_edges(&edges, W, H, 0.0, 0.0)
        .iter()
        .map(|v| *v as f32 / 255.0)
        .sum()
}

fn stroke(p0: (f32, f32), p1: (f32, f32), w: f32) -> [(f32, f32); 4] {
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (nx, ny) = (-dy / len * w * 0.5, dx / len * w * 0.5);
    [
        (p0.0 + nx, p0.1 + ny),
        (p1.0 + nx, p1.1 + ny),
        (p1.0 - nx, p1.1 - ny),
        (p0.0 - nx, p0.1 - ny),
    ]
}

#[test]
fn a_shape_larger_than_the_frame_paints_every_pixel() {
    let q = [(-8.0, -8.0), (40.0, -8.0), (40.0, 40.0), (-8.0, 40.0)];
    let px = draw(q);
    let dim = px
        .chunks(4)
        .filter(|p| p[0] != 255 || p[3] != 255)
        .count();
    assert_eq!(dim, 0, "{dim} pixels of {} are not fully painted", W * H);
}

#[test]
fn a_stroke_that_starts_outside_the_frame_paints_the_part_inside() {
    let q = stroke((-6.5, -6.5), (18.3, 18.3), 1.5);
    let got = mass(&draw(q));
    let want = mask_mass(q);
    assert!(
        (got - want).abs() < want * 0.1,
        "render {got:.2}, coverage path {want:.2}"
    );
}

#[test]
fn a_shape_half_a_pixel_outside_every_edge_does_not_stop_the_program() {
    // The corner of each quad sits half a pixel outside the surface, which is
    // where the widened span asked for column -1 and the index arithmetic
    // overflowed.
    for q in [
        [(-0.5, -0.5), (10.0, -0.5), (10.0, 10.0), (-0.5, 10.0)],
        [(21.5, -0.5), (32.5, -0.5), (32.5, 10.0), (21.5, 10.0)],
        [(-0.5, 21.5), (10.0, 21.5), (10.0, 32.5), (-0.5, 32.5)],
        [(21.5, 21.5), (32.5, 21.5), (32.5, 32.5), (21.5, 32.5)],
        stroke((-0.5, 4.0), (20.0, 24.0), 1.0),
        stroke((-4.0, -4.0), (12.0, 12.0), 0.7),
    ] {
        let got = mass(&draw(q));
        assert!(got > 0.0, "nothing drawn for {q:?}");
    }
}
