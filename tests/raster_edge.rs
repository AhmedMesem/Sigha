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

fn mask(q: [(f32, f32); 4]) -> Vec<u8> {
    let pts: Vec<(f32, f32)> = q.to_vec();
    let edges = cov::poly_edges(&[&pts[..]], 1.0, 0.0, 0.0);
    cov::fill_edges(&edges, W, H, 0.0, 0.0)
}

fn mask_mass(q: [(f32, f32); 4]) -> f32 {
    mask(q).iter().map(|v| *v as f32 / 255.0).sum()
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

/// The rule: a shape that starts outside the frame paints the part of itself
/// that is on the page, and leaves every other pixel as it was.
///
/// The four cases are the four sides, and every quad's edges sit on whole
/// pixels, so what the frame holds is stated exactly rather than compared to a
/// total. The left and top cases are the ones that reach column -1 and row -1:
/// a slanted span is widened by a pixel on each side before it is read, so the
/// leftmost span of a shape that crosses the left edge asks for a pixel that is
/// not there.
#[test]
fn a_shape_that_starts_outside_the_frame_paints_exactly_the_part_inside() {
    // Name, the quad, and the columns and rows of the frame it covers.
    let cases: [(&str, [(f32, f32); 4], (u32, u32), (u32, u32)); 4] = [
        (
            "left",
            [(-8.0, 8.0), (8.0, 8.0), (8.0, 24.0), (-8.0, 24.0)],
            (0, 8),
            (8, 24),
        ),
        (
            "top",
            [(8.0, -8.0), (24.0, -8.0), (24.0, 8.0), (8.0, 8.0)],
            (8, 24),
            (0, 8),
        ),
        (
            "right",
            [(24.0, 8.0), (40.0, 8.0), (40.0, 24.0), (24.0, 24.0)],
            (24, 32),
            (8, 24),
        ),
        (
            "bottom",
            [(8.0, 24.0), (24.0, 24.0), (24.0, 40.0), (8.0, 40.0)],
            (8, 24),
            (24, 32),
        ),
    ];
    for (name, q, (cx0, cx1), (cy0, cy1)) in cases {
        let px = draw(q);
        for y in 0..H {
            for x in 0..W {
                let inside = (cx0..cx1).contains(&x) && (cy0..cy1).contains(&y);
                let want = if inside { 255 } else { 0 };
                let got = px[((y * W + x) * 4) as usize];
                assert_eq!(got, want, "{name}: pixel ({x},{y}) reads {got}, expected {want}");
            }
        }
    }
}

/// The same rule for a shape with slanted edges, which is the case that widens
/// a span and so asks for a pixel outside the frame.
///
/// The frame is asserted per pixel against the coverage path over the same
/// corners: a pixel the sweep says the shape does not touch is left clear, and
/// a pixel it says the shape covers whole is painted whole. A pixel on the edge
/// itself may differ, because the sampler and the sweep are two measurements of
/// the same edge, and this is not the test that holds them together.
#[test]
fn a_slanted_shape_that_starts_outside_the_frame_stays_inside_it() {
    for (name, q) in [
        ("left", stroke((-6.5, 4.0), (12.0, 26.0), 3.0)),
        ("top", stroke((4.0, -6.5), (26.0, 12.0), 3.0)),
        ("right", stroke((38.0, 4.0), (20.0, 26.0), 3.0)),
        ("bottom", stroke((4.0, 38.0), (26.0, 20.0), 3.0)),
    ] {
        let px = draw(q);
        let tile = mask(q);
        for y in 0..H {
            for x in 0..W {
                let i = ((y * W + x) * 4) as usize;
                match tile[i / 4] {
                    0 => assert_eq!(
                        px[i], 0,
                        "{name}: ({x},{y}) is outside the shape and reads {}",
                        px[i]
                    ),
                    255 => assert_eq!(
                        px[i], 255,
                        "{name}: ({x},{y}) is fully covered and reads {}",
                        px[i]
                    ),
                    _ => {}
                }
            }
        }
    }
}

/// What the span loop leans on when it does not clamp.
///
/// The band's box is passed to the walker as the range of columns it may
/// report, and `SpanWalk::row` only ever narrows that range: `row_span` starts
/// from the two bounds it is given and every crossing either raises the low one
/// or lowers the high one. That is why the loop that turns a span into a
/// framebuffer index is written without a clamp of its own, and this is the
/// test that says so. A triangle reaching far past both ends of the range is
/// the case that would break the loop if the narrowing ever moved.
#[test]
fn the_span_walker_never_reports_a_span_outside_the_range_it_is_given() {
    let tri = cov::Triangle::new(
        cov::Pt::new(-500.0, 4.0),
        cov::Pt::new(900.0, 4.0),
        cov::Pt::new(200.0, 60.0),
    )
    .expect("a triangle")
    .0;
    let mut walk = cov::SpanWalk::new();
    let mut stats = cov::Stats::default();
    let mut seen = 0;
    for row in 0..H {
        let py = row as f32 + 0.5;
        for &(_, lo, hi) in walk.row(&[tri], py, 8, 23, false, &mut stats) {
            seen += 1;
            assert!(
                (8..=23).contains(&lo) && (8..=23).contains(&hi) && lo <= hi,
                "row {row}: span {lo}..{hi} is outside the range 8..=23"
            );
        }
    }
    assert!(seen > 0, "the walker reported nothing, so the range was never tested");
}

/// Every pixel of a frame that is not pure white, as coordinates.
fn covered(px: &[u8], w: u32, h: u32) -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if px[((y * w + x) * 4) as usize] != 255 {
                v.push((x, y));
            }
        }
    }
    v.sort_unstable();
    v
}

fn draw_black_tri(w: u32, h: u32, tri: [(f32, f32); 3]) -> Vec<u8> {
    let mut b = CpuBackend::headless(w, h);
    let white = [1.0f32, 1.0, 1.0, 1.0];
    let cmds = [
        Cmd::Rect { x: 0.0, y: 0.0, w: w as f32, h: h as f32, color: white },
        Cmd::Tri { p: tri, color: [0.0, 0.0, 0.0, 1.0] },
    ];
    b.render_offscreen(&cmds, 1.0, [1.0, 1.0, 1.0, 1.0]).expect("cpu render")
}

/// A triangle from a drawing that ends a tenth of a pixel past the edge.
///
/// This is the shape that was reported as stopping the program, at the size it
/// was reported at: a frame 1000 by 719, one background rectangle, and a
/// triangle whose right vertex sits at x = 1000.0926, so 0.09 of a pixel
/// outside. The frame's contents are asserted pixel by pixel: the pixels the
/// shape covers, by coordinate, and nothing else. The other three sides are the
/// same triangle mirrored, and each must produce the mirrored frame, which is
/// the rule a shape that starts outside the frame has to obey: what is outside
/// is dropped, and what is inside is drawn where the geometry says.
#[test]
fn a_triangle_a_tenth_of_a_pixel_past_the_edge_draws_the_part_inside() {
    const FW: u32 = 1000;
    const FH: u32 = 719;
    let tri = [
        (996.776f32, 362.24466f32),
        (999.3855, 364.8542),
        (1000.0926, 364.14706),
    ];
    let inside = {
        let mut v = vec![
            (996u32, 362u32),
            (997, 362),
            (997, 363),
            (998, 363),
            (999, 363),
            (998, 364),
            (999, 364),
        ];
        v.sort_unstable();
        v
    };
    let mx = |p: [(f32, f32); 3]| p.map(|(x, y)| (FW as f32 - x, y));
    let my = |p: [(f32, f32); 3]| p.map(|(x, y)| (x, FH as f32 - y));
    let fx = |v: &[(u32, u32)]| -> Vec<(u32, u32)> {
        let mut o: Vec<(u32, u32)> = v.iter().map(|&(x, y)| (FW - 1 - x, y)).collect();
        o.sort_unstable();
        o
    };
    let fy = |v: &[(u32, u32)]| -> Vec<(u32, u32)> {
        let mut o: Vec<(u32, u32)> = v.iter().map(|&(x, y)| (x, FH - 1 - y)).collect();
        o.sort_unstable();
        o
    };
    let left = fx(&inside);
    let bottom = fy(&inside);
    let top = fx(&fy(&inside));
    for (name, t, want) in [
        ("right", tri, inside.clone()),
        ("left", mx(tri), left),
        ("bottom", my(tri), bottom),
        ("top", mx(my(tri)), top),
    ] {
        let got = covered(&draw_black_tri(FW, FH, t), FW, FH);
        assert_eq!(
            got, want,
            "{name}: the frame holds {} painted pixels, expected {}",
            got.len(),
            want.len()
        );
    }
}

/// A column left of the band's box reads as nothing, not as the box's first
/// column.
///
/// The band's box starts at the leftmost column the shape's geometry reaches,
/// and the widened span reaches one column further left than that. Reading that
/// column as the box's column zero paints it with the coverage of the first
/// column, which is a wrong pixel at the edge of every shape whose box does not
/// start at the frame's edge, and a wrong pixel at the edge is the kind of
/// defect that gets read as an antialiasing artefact and dismissed.
///
/// Asserted per row against the coverage path over the same corners: the first
/// and last painted columns of a row are the first and last columns the
/// geometry covers in that row.
#[test]
fn the_leftmost_painted_column_is_the_one_the_geometry_covers() {
    for q in [
        stroke((12.4, 4.0), (24.0, 28.0), 2.0),
        stroke((9.7, 2.0), (26.0, 20.0), 1.2),
        [(10.3f32, 6.0f32), (22.0, 6.0), (22.0, 26.0), (10.3, 26.0)],
    ] {
        let px = draw(q);
        let tile = mask(q);
        for y in 0..H {
            let row = |v: &dyn Fn(u32) -> bool| -> Option<(u32, u32)> {
                let first = (0..W).find(|&x| v(x))?;
                let last = (0..W).rev().find(|&x| v(x))?;
                Some((first, last))
            };
            let painted = row(&|x| px[((y * W + x) * 4) as usize] != 0);
            let covered = row(&|x| tile[(y * W + x) as usize] != 0);
            assert_eq!(
                painted, covered,
                "row {y}: painted columns {painted:?}, the geometry covers {covered:?}"
            );
        }
    }
}
