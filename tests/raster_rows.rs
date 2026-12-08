//! The rows the probe prints, pinned.
//!
//! A stroke at an angle has no rows that are the same as its neighbours: the
//! edge crosses them at different places, so the count of lit pixels moves from
//! row to row while the coverage mass holds at the width of the stroke divided
//! by the cosine of its angle. That makes the count a poor thing to pin and the
//! mass a good one. What is pinned here is the range each group of rows covers,
//! measured through the geometry path, at zoom 1, for four widths and five
//! angles, together with the same measurement from the coverage path that
//! rasterises glyphs, icons and page paths.
//!
//! The last test is the one that would have caught the defect these numbers
//! were taken after: a pixel on the edge the two halves of a quad share carries
//! part of the shape from each half, and if each half is drawn on its own only
//! the half that wins the fill rule reaches the framebuffer. The stroke then
//! fades towards its middle and brightens again towards its ends, which no row
//! count shows and this test does.

use fileconv::base::raster as cov;
use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::wui::draw::Cmd;

const CLEAR: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const W: u32 = 64;
const H: u32 = 64;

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

fn draw(q: [(f32, f32); 4], zoom: f32) -> Vec<u8> {
    let mut b = CpuBackend::headless(W, H);
    let cmds = [Cmd::Quad { p: q, color: WHITE }];
    b.render_offscreen(&cmds, zoom, CLEAR).expect("cpu render")
}

fn mask(q: [(f32, f32); 4], zoom: f32) -> Vec<u8> {
    let pts: Vec<(f32, f32)> = q.to_vec();
    let edges = cov::poly_edges(&[&pts[..]], zoom, 0.0, 0.0);
    cov::fill_edges(&edges, W, H, 0.0, 0.0)
}

/// Lit pixels and coverage mass per row, white over black leaving the red
/// channel equal to the coverage the pixel received.
fn rows(px: &[u8]) -> Vec<(usize, f32)> {
    (0..H)
        .map(|y| {
            let mut lit = 0;
            let mut mass = 0.0;
            for x in 0..W {
                let v = px[((y * W + x) * 4) as usize] as f32 / 255.0;
                if v > 0.0 {
                    lit += 1;
                    mass += v;
                }
            }
            (lit, mass)
        })
        .collect()
}

/// The same rows from a one-byte coverage tile.
fn mask_rows(tile: &[u8]) -> Vec<(usize, f32)> {
    (0..H)
        .map(|y| {
            let mut lit = 0;
            let mut mass = 0.0;
            for x in 0..W {
                let v = tile[(y * W + x) as usize] as f32 / 255.0;
                if v > 0.0 {
                    lit += 1;
                    mass += v;
                }
            }
            (lit, mass)
        })
        .collect()
}

/// Interior rows only: the rows at each end carry the cap of the stroke.
fn core(rows: &[(usize, f32)]) -> Vec<(usize, f32)> {
    let inked: Vec<(usize, f32)> = rows.iter().copied().filter(|r| r.0 > 0).collect();
    if inked.len() < 6 {
        return inked;
    }
    inked[2..inked.len() - 2].to_vec()
}

fn range(rows: &[(usize, f32)], f: fn(&(usize, f32)) -> f32) -> (f32, f32) {
    let core = core(rows);
    let lo = core.iter().map(f).fold(f32::INFINITY, f32::min);
    let hi = core.iter().map(f).fold(f32::NEG_INFINITY, f32::max);
    (lo, hi)
}

const TOL: f32 = 0.02;

/// Rows the probe prints at zoom 1, per group and width: lit widths and
/// coverage mass, low and high over the interior rows.
///
/// Every case starts and ends on a whole device pixel, which is the phase that
/// hurts most: a span end is rounded to a sixteenth of a sub-scanline, and with
/// both ends on whole pixels that rounding falls the same way on every row of
/// the stroke instead of cancelling along it. These are therefore worst-phase
/// pins, not typical rows, and on their own they say nothing about whether the
/// mass is the width of the stroke or one phase of it. The test after this one
/// measures the same strokes averaged over a grid of eighths of a pixel, where
/// the phase is taken out, and that is the one that measures against the
/// geometry.
fn cases() -> Vec<(&'static str, (f32, f32), (f32, f32), f32, (f32, f32), (f32, f32))> {
    vec![
        ("diagonal", (8.0, 8.0), (28.0, 28.0), 1.0, (3.0, 3.0), (1.41, 1.41)),
        ("diagonal", (8.0, 8.0), (28.0, 28.0), 2.0, (5.0, 5.0), (2.84, 2.84)),
        ("diagonal", (8.0, 8.0), (28.0, 28.0), 4.0, (5.0, 7.0), (3.83, 5.66)),
        ("diagonal", (8.0, 8.0), (28.0, 28.0), 0.4, (3.0, 3.0), (0.56, 0.56)),
        ("diagonal", (8.3, 7.7), (28.4, 28.2), 1.0, (3.0, 4.0), (1.40, 1.40)),
        ("diagonal", (8.3, 7.7), (28.4, 28.2), 2.0, (4.0, 5.0), (2.80, 2.81)),
        ("diagonal", (8.3, 7.7), (28.4, 28.2), 4.0, (6.0, 8.0), (4.20, 5.60)),
        ("diagonal", (8.3, 7.7), (28.4, 28.2), 0.4, (2.0, 2.0), (0.56, 0.56)),
        ("slope", (6.0, 10.0), (34.0, 26.0), 1.0, (4.0, 4.0), (1.99, 2.00)),
        ("slope", (6.0, 10.0), (34.0, 26.0), 2.0, (6.0, 6.0), (4.02, 4.03)),
        ("slope", (6.0, 10.0), (34.0, 26.0), 4.0, (7.0, 10.0), (5.20, 8.06)),
        // The one pin this change leaves where it was, at 0.82 against a
        // geometry of 0.8062: the +1.17% the phase mean carries at this angle.
        // It is named rather than tuned to the geometry, because a pin moved to
        // match the arithmetic is a pin that stops reporting the arithmetic.
        ("slope", (6.0, 10.0), (34.0, 26.0), 0.4, (3.0, 3.0), (0.82, 0.82)),
        ("steep", (10.0, 6.0), (16.0, 30.0), 1.0, (2.0, 2.0), (1.03, 1.03)),
        ("steep", (10.0, 6.0), (16.0, 30.0), 2.0, (3.0, 3.0), (2.06, 2.06)),
        ("steep", (10.0, 6.0), (16.0, 30.0), 4.0, (5.0, 6.0), (4.13, 4.13)),
        ("steep", (10.0, 6.0), (16.0, 30.0), 0.4, (1.0, 2.0), (0.41, 0.41)),
    ]
}

#[test]
fn slanted_rows_hold_the_width_of_the_stroke() {
    for (name, a, b, width, lit, mass) in cases() {
        let q = stroke(a, b, width);
        let rows = rows(&draw(q, 1.0));
        let (l0, l1) = range(&rows, |r| r.0 as f32);
        let (m0, m1) = range(&rows, |r| r.1);
        assert!(
            (l0 - lit.0).abs() < 1e-6 && (l1 - lit.1).abs() < 1e-6,
            "{name} w{width}: lit {l0}..{l1}, expected {}..{}",
            lit.0,
            lit.1
        );
        assert!(
            (m0 - mass.0).abs() < TOL && (m1 - mass.1).abs() < TOL,
            "{name} w{width}: mass {m0:.2}..{m1:.2}, expected {:.2}..{:.2}",
            mass.0,
            mass.1
        );
    }
}

/// A shape whose every edge lies on a whole number of device pixels covers
/// whole pixels: every pixel is wholly inside it or wholly outside it, the
/// sampler's rows say which, and the pinned value is the width exactly.
#[test]
fn whole_number_edges_are_whole_pixels() {
    for width in [1.0f32, 2.0, 4.0] {
        let q = [
            (15.0f32, 8.0f32),
            (15.0, 28.0),
            (15.0 + width, 28.0),
            (15.0 + width, 8.0),
        ];
        let rows = rows(&draw(q, 1.0));
        let (l0, l1) = range(&rows, |r| r.0 as f32);
        let (m0, m1) = range(&rows, |r| r.1);
        assert_eq!((l0, l1), (width, width), "lit at w{width}");
        assert_eq!((m0, m1), (width, width), "mass at w{width}");
    }
}

/// A one pixel stroke centred on 16 has its edges at 15.5 and 16.5: half of
/// each of two columns, and one pixel of coverage in total. That row was pinned
/// before as a single lit column carrying 1.00, and the pin was wrong. The mass
/// was right and the edge was not: the sampler lit the column whose centre fell
/// inside the stroke and called the other one empty, which is the same
/// staircase, one pixel wide, that the slanted rows had. Two columns at half
/// brightness is what a line between two pixel centres looks like.
#[test]
fn an_edge_between_two_pixels_covers_half_of_each() {
    let q = stroke((16.0, 8.0), (16.0, 28.0), 1.0);
    let rows = rows(&draw(q, 1.0));
    let (l0, l1) = range(&rows, |r| r.0 as f32);
    let (m0, m1) = range(&rows, |r| r.1);
    assert_eq!((l0, l1), (2.0, 2.0), "two columns carry the stroke");
    assert!(
        m0 >= 1.0 - TOL && m1 <= 1.0 + TOL * 2.0,
        "mass {m0:.2}..{m1:.2}, one pixel of coverage"
    );
}

/// The two paths draw the same shape, so the body of the stroke holds the same
/// width in each. A row is the unit: the rows at the ends are left out because a
/// cap row is one end of a triangle and the corner of a quad, and the two are
/// sampled differently there without either being the wrong width.
#[test]
fn the_two_paths_agree_on_the_width_of_a_slanted_stroke() {
    let mean = |rows: &[(usize, f32)]| {
        let core = core(rows);
        core.iter().map(|r| r.1).sum::<f32>() / core.len() as f32
    };
    for (name, a, b, width, _, _) in cases() {
        let q = stroke(a, b, width);
        let g = mean(&rows(&draw(q, 1.0)));
        let k = mean(&mask_rows(&mask(q, 1.0)));
        assert!(
            (g - k).abs() < k * 0.06,
            "{name} w{width}: geometry {g:.3} per row, mask {k:.3}"
        );
    }
}

/// A stroke thinner than a pixel at an angle that puts no pixel centre inside
/// it: the sampler reported nothing for most rows and the stroke came out
/// dotted, 4 rows of the 20 the shape covers. Every row the tile covers has to
/// be drawn, and the total has to be the tile's.
#[test]
fn a_sliver_draws_every_row_it_covers() {
    for (a, b, w) in [
        ((8.3f32, 7.7f32), (28.4f32, 28.2f32), 0.4f32),
        ((8.0, 8.0), (28.0, 28.0), 0.4),
        ((6.0, 10.0), (34.0, 26.0), 0.4),
    ] {
        let q = stroke(a, b, w);
        let px = rows(&draw(q, 1.0));
        let tile = mask_rows(&mask(q, 1.0));
        let rows_px = px.iter().filter(|r| r.0 > 0).count();
        let rows_tile = tile.iter().filter(|r| r.0 > 0).count();
        assert!(
            rows_px >= rows_tile,
            "{a:?} to {b:?} w{w}: {rows_px} rows drawn, the tile covers {rows_tile}"
        );
        let g: f32 = px.iter().map(|r| r.1).sum();
        let k: f32 = tile.iter().map(|r| r.1).sum();
        assert!(
            (g - k).abs() < k * 0.05,
            "{a:?} to {b:?} w{w}: render {g:.2}, tile {k:.2}"
        );
    }
}

/// The half a pixel on the shared edge of a quad belongs to must not decide how
/// much of the shape that pixel gets. A stroke drawn as two triangles keeps only
/// one half there and fades towards its middle: at width 1 the middle rows
/// carried 0.72 where the ends carried 1.24.
#[test]
fn a_stroke_does_not_fade_towards_its_middle() {
    let q = stroke((8.0, 8.0), (28.0, 28.0), 1.0);
    let (lo, hi) = range(&rows(&draw(q, 1.0)), |r| r.1);
    assert!(
        hi - lo < 0.06,
        "row mass swings {lo:.2}..{hi:.2} along the stroke"
    );
}


/// The width the geometry says, with the phase taken out.
///
/// The pins above hold one phase of the rounding, the one where the stroke's
/// ends sit on whole pixels. Shifting the same stroke over a grid of eighths of
/// a pixel and averaging the row mass removes that phase, so the mean is what
/// the geometry says: a stroke of width w at an angle has a row mass of w times
/// its length divided by the number of rows it spans, whatever the phase. This
/// test is the one that measures against the geometry; the census in the
/// examples measures against another renderer, and the two do not agree on a
/// thin stroke.
///
/// The tolerance on the 0.4 wide shallow stroke is the loose one. That stroke
/// still reads 1.17% heavy over its phases, which is a bias that the rounding
/// of a span end leaves at this width, not something this test may pretend is
/// not there: the number is in the tolerance and in the message the commit
/// carries, and closing it would take finer sub-scanline rounding than the
/// sweep uses.
#[test]
fn mass_over_phases_is_the_geometry() {
    // Name, from, to, width, and the fraction of the geometry the mean may miss
    // it by.
    let cases = [
        ("diagonal", (8.0f32, 8.0f32), (28.0f32, 28.0f32), 2.0f32, 0.015f64),
        ("diagonal", (8.0, 8.0), (28.0, 28.0), 0.4, 0.015),
        ("slope", (6.0, 10.0), (34.0, 26.0), 2.0, 0.015),
        ("slope", (6.0, 10.0), (34.0, 26.0), 0.4, 0.02),
        ("steep", (10.0, 6.0), (16.0, 30.0), 1.0, 0.015),
    ];
    for (name, a, b, width, tol) in cases {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = ((dx * dx + dy * dy) as f64).sqrt();
        let truth = width as f64 * len / dy.abs() as f64;
        // Rows that are wholly inside the run: the rows at each end carry the
        // cap, which the row mass of an infinite stroke does not describe.
        let lo = (a.1.min(b.1) + width + 2.0) as usize;
        let hi = (a.1.max(b.1) - width - 2.0) as usize;
        let (mut sum, mut n) = (0.0f64, 0u32);
        for k in 0..64u32 {
            let (sx, sy) = ((k % 8) as f32 / 8.0, (k / 8) as f32 / 8.0);
            let q = stroke(a, b, width).map(|(x, y)| (x + sx, y + sy));
            let rows = mask_rows(&mask(q, 1.0));
            for row in rows.iter().take(hi).skip(lo) {
                sum += row.1 as f64;
                n += 1;
            }
        }
        let mean = sum / n as f64;
        let off = mean / truth - 1.0;
        assert!(
            off.abs() < tol,
            "{name} w{width}: mean row mass {mean:.4} over 64 phases against the geometry \
             {truth:.4}, {:+.2}%",
            off * 100.0
        );
    }
}
