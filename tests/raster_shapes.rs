//! What the rasteriser does with shapes the fixtures do not contain.
//!
//! The probe and the census cover strokes, rects, arcs, gradients and the pages
//! in the tree. They do not cover a shape inside a shape, a path that crosses
//! itself, a hole, or a shape whose edge is exactly on the frame. This file
//! measures those against the coverage path and against what the geometry says
//! they should be.

use fileconv::base::raster as cov;
use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::wui::draw::Cmd;

const CLEAR: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const W: u32 = 64;
const H: u32 = 64;

fn draw(cmds: &[Cmd]) -> Vec<u8> {
    draw_at(cmds, 1.0)
}

fn draw_at(cmds: &[Cmd], zoom: f32) -> Vec<u8> {
    let mut b = CpuBackend::headless(W, H);
    b.render_offscreen(cmds, zoom, CLEAR).expect("cpu render")
}

fn quad(p: [(f32, f32); 4], color: [f32; 4]) -> Cmd {
    Cmd::Quad { p, color }
}

fn px(px: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2], px[i + 3]]
}

fn mass(px: &[u8]) -> f32 {
    (0..(W * H) as usize).map(|i| px[i * 4] as f32 / 255.0).sum()
}

fn tile(paths: &[&[(f32, f32)]]) -> Vec<u8> {
    let edges = cov::poly_edges(paths, 1.0, 0.0, 0.0);
    cov::fill_edges(&edges, W, H, 0.0, 0.0)
}

fn tile_mass(t: &[u8]) -> f32 {
    t.iter().map(|v| *v as f32 / 255.0).sum()
}

#[test]
fn report() {
    // A: one shape inside another, the inner one half transparent.
    let outer = quad([(8.0, 8.0), (40.0, 8.0), (40.0, 40.0), (8.0, 40.0)], WHITE);
    let inner = quad(
        [(16.0, 16.0), (32.0, 16.0), (32.0, 32.0), (16.0, 32.0)],
        [0.0, 0.0, 0.0, 0.5],
    );
    let p = draw(&[outer, inner]);
    println!(
        "A nested: outer only {:?}  inner {:?}  ring corner {:?}",
        px(&p, 10, 10),
        px(&p, 24, 24),
        px(&p, 16, 24)
    );

    // B: a quad whose corners cross, so its two triangles overlap in the middle.
    let bow = quad([(8.0, 8.0), (40.0, 40.0), (8.0, 40.0), (40.0, 8.0)], WHITE);
    let p = draw(&[bow]);
    let path = [(8.0f32, 8.0f32), (40.0, 40.0), (8.0, 40.0), (40.0, 8.0)];
    let t = tile(&[&path[..]]);
    println!(
        "B bowtie: render mass {:.2}  path tile {:.2}  centre render {:?} tile {}",
        mass(&p),
        tile_mass(&t),
        px(&p, 24, 24),
        t[(24 * W + 24) as usize]
    );

    // C: a five pointed star as a path, and a ring drawn as two contours with
    // opposite winding. Both go through the same sweep the pages use.
    let mut star = Vec::new();
    for k in 0..5 {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU * 2.0 / 5.0;
        star.push((32.0 + 24.0 * a.cos(), 32.0 + 24.0 * a.sin()));
    }
    let t = tile(&[&star[..]]);
    println!(
        "C star: tile mass {:.2}  centre {}  arm {}",
        tile_mass(&t),
        t[(32 * W + 32) as usize],
        t[(32 * W + 12) as usize]
    );

    let ring_out = [(16.0f32, 16.0f32), (48.0, 16.0), (48.0, 48.0), (16.0, 48.0)];
    let ring_in = [(24.0f32, 24.0f32), (24.0, 40.0), (40.0, 40.0), (40.0, 24.0)];
    let t = tile(&[&ring_out[..], &ring_in[..]]);
    println!(
        "C ring: tile mass {:.2} (square 1024 minus hole 256 = 768)  centre {}  ring {}",
        tile_mass(&t),
        t[(32 * W + 32) as usize],
        t[(32 * W + 20) as usize]
    );
    let same = [(24.0f32, 24.0f32), (40.0, 24.0), (40.0, 40.0), (24.0, 40.0)];
    let t = tile(&[&ring_out[..], &same[..]]);
    println!(
        "C ring, both contours the same way round: tile mass {:.2}  centre {}",
        tile_mass(&t),
        t[(32 * W + 32) as usize]
    );

    // E: the same quad with its corners the other way round.
    let cw = [(8.0f32, 8.0f32), (40.0, 8.0), (40.0, 40.0), (8.0, 40.0)];
    let ccw = [(8.0f32, 40.0f32), (40.0, 40.0), (40.0, 8.0), (8.0, 8.0)];
    let (a, b) = (draw(&[quad(cw, WHITE)]), draw(&[quad(ccw, WHITE)]));
    let diff = (0..(W * H) as usize)
        .filter(|i| a[i * 4] != b[i * 4])
        .count();
    println!(
        "E winding: cw mass {:.2} ccw mass {:.2}, {diff} pixels differ",
        mass(&a),
        mass(&b)
    );

    // F: quads that are degenerate, which a layout can produce for a zero sized
    // or zero length shape.
    let cases: [(&str, [(f32, f32); 4]); 4] = [
        ("all four the same", [(20.0, 20.0); 4]),
        ("two the same", [(8.0, 8.0), (40.0, 8.0), (40.0, 8.0), (8.0, 8.0)]),
        ("a line", [(8.0, 20.0), (40.0, 20.0), (40.0, 20.0), (8.0, 20.0)]),
        ("a sliver", [(8.0, 20.0), (40.0, 20.2), (40.0, 20.2), (8.0, 20.0)]),
    ];
    for (name, q) in cases {
        let p = draw(&[quad(q, WHITE)]);
        println!("F {name}: mass {:.2} centre {:?}", mass(&p), px(&p, 20, 20));
    }

    // G: axis aligned shapes whose edges are not on whole pixels. The point
    // sampler is exact only when every edge sits on a pixel boundary.
    let cases: [(&str, [(f32, f32); 4]); 5] = [
        ("0.4px tall band", [(8.0, 20.0), (40.0, 20.0), (40.0, 20.4), (8.0, 20.4)]),
        ("0.5px tall band", [(8.0, 20.0), (40.0, 20.0), (40.0, 20.5), (8.0, 20.5)]),
        ("1.5px tall band", [(8.0, 20.0), (40.0, 20.0), (40.0, 21.5), (8.0, 21.5)]),
        ("fractional rect", [(8.3, 20.3), (40.7, 20.3), (40.7, 44.7), (8.3, 44.7)]),
        ("whole rect", [(8.0, 20.0), (40.0, 20.0), (40.0, 44.0), (8.0, 44.0)]),
    ];
    for (name, q) in cases {
        let p = draw(&[quad(q, WHITE)]);
        let t = tile(&[&q[..]]);
        println!(
            "G {name}: render mass {:.2} tile {:.2}  first row {:?}",
            mass(&p),
            tile_mass(&t),
            px(&p, 20, 20)
        );
    }

    // D: a shape whose edges are exactly on the frame.
    for (name, q) in [
        ("full", [(0.0, 0.0), (64.0, 0.0), (64.0, 64.0), (0.0, 64.0)]),
        ("left-top", [(0.0, 0.0), (32.0, 0.0), (32.0, 32.0), (0.0, 32.0)]),
        ("right-bottom", [(32.0, 32.0), (64.0, 32.0), (64.0, 64.0), (32.0, 64.0)]),
    ] {
        let p = draw(&[quad(q, WHITE)]);
        let t = tile(&[&q[..]]);
        println!(
            "D {name}: render mass {:.2} tile {:.2}  corner {:?} far corner {:?}",
            mass(&p),
            tile_mass(&t),
            px(&p, 0, 0),
            px(&p, 63, 63)
        );
    }
}

/// A shape drawn over another one paints its own edges and leaves the shape
/// underneath alone: the inner square at half alpha is half the colour inside it
/// and the outer one is untouched around it, with no seam where they meet.
#[test]
fn a_shape_inside_a_shape_keeps_both_edges() {
    let outer = quad([(8.0, 8.0), (40.0, 8.0), (40.0, 40.0), (8.0, 40.0)], WHITE);
    let inner = quad(
        [(16.0, 16.0), (32.0, 16.0), (32.0, 32.0), (16.0, 32.0)],
        [0.0, 0.0, 0.0, 0.5],
    );
    let p = draw(&[outer, inner]);
    assert_eq!(px(&p, 4, 4)[0], 0, "outside both");
    assert_eq!(px(&p, 12, 24)[0], 255, "the outer shape on its own");
    assert!(
        (px(&p, 24, 24)[0] as i32 - 128).abs() <= 1,
        "half alpha over white is half the colour, got {:?}",
        px(&p, 24, 24)
    );
    assert_eq!(px(&p, 16, 24)[0], 128, "the inner edge is on the pixel, not beside it");
    assert_eq!(px(&p, 40, 24)[0], 0, "the outer edge is the shape's, not the inner one's");
}

/// Winding decides what is inside. A five pointed star crosses itself, and a
/// ring is a hole only when its inner contour runs the other way round: the same
/// contour the same way round fills the hole in.
#[test]
fn winding_decides_what_is_inside() {
    let mut star = Vec::new();
    for k in 0..5 {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU * 2.0 / 5.0;
        star.push((32.0 + 24.0 * a.cos(), 32.0 + 24.0 * a.sin()));
    }
    let t = tile(&[&star[..]]);
    assert_eq!(t[(32 * W + 32) as usize], 255, "the middle of the star is inside it");
    assert_eq!(t[(32 * W + 12) as usize], 0, "between two arms is outside it");

    let out = [(16.0f32, 16.0f32), (48.0, 16.0), (48.0, 48.0), (16.0, 48.0)];
    let hole = [(24.0f32, 24.0f32), (24.0, 40.0), (40.0, 40.0), (40.0, 24.0)];
    let t = tile(&[&out[..], &hole[..]]);
    assert!((tile_mass(&t) - 768.0).abs() < 0.01, "1024 less 256 is 768, got {:.2}", tile_mass(&t));
    assert_eq!(t[(32 * W + 32) as usize], 0, "the hole is empty");
    assert_eq!(t[(32 * W + 20) as usize], 255, "the ring is solid");

    let same = [(24.0f32, 24.0f32), (40.0, 24.0), (40.0, 40.0), (24.0, 40.0)];
    let t = tile(&[&out[..], &same[..]]);
    assert!((tile_mass(&t) - 1024.0).abs() < 0.01, "a hole wound the same way is filled, got {:.2}", tile_mass(&t));
    assert_eq!(t[(32 * W + 32) as usize], 255, "and the middle with it");
}

/// A shape whose edges are exactly on the frame is drawn in full and nothing
/// beyond it: the mass is the area the geometry says, and every pixel it covers
/// is solid.
#[test]
fn a_shape_on_the_frame_draws_every_pixel_it_covers() {
    for (name, q, area) in [
        ("the whole frame", [(0.0f32, 0.0f32), (64.0, 0.0), (64.0, 64.0), (0.0, 64.0)], 4096.0f32),
        ("a corner", [(0.0, 0.0), (32.0, 0.0), (32.0, 32.0), (0.0, 32.0)], 1024.0),
        ("the far corner", [(32.0, 32.0), (64.0, 32.0), (64.0, 64.0), (32.0, 64.0)], 1024.0),
    ] {
        let p = draw(&[quad(q, WHITE)]);
        assert!((mass(&p) - area).abs() < 0.01, "{name}: mass {:.2}, area {area}", mass(&p));
        let t = tile(&[&q[..]]);
        assert!((tile_mass(&t) - area).abs() < 0.01, "{name}: the tile says {:.2}", tile_mass(&t));
        for i in 0..(W * H) as usize {
            let want = if t[i] > 0 { 255 } else { 0 };
            assert_eq!(p[i * 4], want, "{name}: pixel {} is {:?}, the tile says {}", i, p[i * 4], t[i]);
        }
    }
}

/// A shape with no area draws nothing at all. A layout that sizes something to
/// zero produces these, and none of them is an error or a lit pixel.
#[test]
fn a_shape_with_no_area_draws_nothing() {
    for (name, q) in [
        ("all four corners the same", [(20.0f32, 20.0f32); 4]),
        ("two of them the same", [(8.0, 8.0), (40.0, 8.0), (40.0, 8.0), (8.0, 8.0)]),
        ("a line", [(8.0, 20.0), (40.0, 20.0), (40.0, 20.0), (8.0, 20.0)]),
        ("a line at a slant", [(8.0, 8.0), (40.0, 40.0), (40.0, 40.0), (8.0, 8.0)]),
    ] {
        let p = draw(&[quad(q, WHITE)]);
        assert_eq!(mass(&p), 0.0, "{name} drew {:.2}", mass(&p));
    }
}

/// The other way round from the four above: a shape whose edges are between
/// pixels. The sampler cannot be exact for it, and the sweep has to hold the
/// same coverage the tile holds, at every zoom.
#[test]
fn an_edge_between_pixels_carries_the_tiles_coverage() {
    for (name, q) in [
        ("a 0.4px band", [(8.0f32, 20.0f32), (40.0, 20.0), (40.0, 20.4), (8.0, 20.4)]),
        ("a 0.5px band", [(8.0, 20.0), (40.0, 20.0), (40.0, 20.5), (8.0, 20.5)]),
        ("a 1.5px band", [(8.0, 20.0), (40.0, 20.0), (40.0, 21.5), (8.0, 21.5)]),
        ("a rect on nothing in particular", [(8.3, 20.3), (40.7, 20.3), (40.7, 44.7), (8.3, 44.7)]),
    ] {
        let p = draw(&[quad(q, WHITE)]);
        let t = tile(&[&q[..]]);
        let (got, want) = (mass(&p), tile_mass(&t));
        assert!(want > 1.0, "{name}: the tile is empty");
        assert!(
            (got - want).abs() < want * 0.01,
            "{name}: the render carries {got:.2}, the tile {want:.2}"
        );
    }
    // and a shape that is on whole numbers is exact, not merely close
    let q = [(8.0f32, 20.0f32), (40.0, 20.0), (40.0, 44.0), (8.0, 44.0)];
    assert_eq!(mass(&draw(&[quad(q, WHITE)])), 768.0, "a whole pixel rect is exact");
}

/// A solid stroke is solid everywhere inside it. The two triangles of a quad
/// meet along a diagonal, and where that diagonal runs down the middle of a
/// pixel column the two halves each round their share of the column up: the
/// column's coverage came out one unit past full, and the cast to a byte wrapped
/// that past 255 and back to 3. Every other row of a three pixel wide stroke had
/// a near black dot in it.
#[test]
fn a_solid_stroke_has_no_dark_dot_inside_it() {
    // a one pixel stroke on 16 at three times life size: 46.5 to 49.5 across,
    // 24 to 84 down, and the frame cuts it off at 64.
    let q = [(15.5f32, 8.0f32), (15.5, 28.0), (16.5, 28.0), (16.5, 8.0)];
    let p = draw_at(&[quad(q, WHITE)], 3.0);
    for y in 26..62u32 {
        let mut row = 0.0f32;
        for x in 40..56u32 {
            let v = p[((y * W + x) * 4) as usize] as f32 / 255.0;
            row += v;
            if v > 0.0 {
                assert!(v > 0.4, "row {y} column {x} carries {:.2} of a pixel", v);
            }
        }
        assert!((row - 3.0).abs() < 0.05, "row {y} carries {row:.2} of three pixels");
    }
}
