//! Shapes that start outside the frame, and whether the CPU rasteriser returns a
//! page instead of dying.
//!
//! This exists because of a real panic: `attempt to add with overflow` in the
//! span's framebuffer index, thrown on 2026-12-08 at 09:35:52 while exporting a
//! floor plan to a 1000 px page. Every stroke quad is centred on its line, so
//! half of every quad at the page's edge lies outside the framebuffer, and the
//! span arithmetic on those coordinates overflowed. It is not a `panic!`, an
//! `unwrap` or a `todo!`, which is why grepping for those finds nothing: it is
//! `+` on a coordinate outside the frame, which panics in a debug build and
//! wraps silently in a release build. The silent case is the worse one.
//!
//! WHAT WAS MEASURED, because the first version of this comment named a single
//! guard and that was wrong. Two clamps stop it, and either one alone is
//! enough: the tile box clamp in `span_band`, `(min_x.floor() as i32).clamp(0,
//! fw as i32)` and the same for `bx1`, and the clip applied just after it,
//! `bx0 = bx0.max(c.x0)` and `bx1 = bx1.min(c.x1)`. Removing the tile box clamp
//! alone leaves all nine cases green. Removing the clip alone leaves all nine
//! green. Removing both turns four of the nine red - entirely left, straddling
//! left, huge coords and two triangles outside - at the framebuffer index. So
//! this pins the pair, not one line, and it cannot say which of the two is
//! carrying the work; it fails only when both are gone.
//!
//! The cases are chosen so each one fails for a different reason if the guards
//! go: small negative coordinates (the ordinary page-edge stroke), far outside
//! (a coordinate the sweep must reject without arithmetic), +/-1e6 (an overflow
//! before a clamp can help), NaN (a comparison that must not be trusted), and a
//! hairline straddling the last column (the boundary a clamp is inclusive
//! about). `two triangles outside` is the same shape in the primitive the
//! export used to send, because the export sent two triangles per span until
//! the same day.
//!
//! The assertions are pixels by coordinate, not the inked count: a case that
//! returns a page and draws nothing where the shape is on the page would pass a
//! count of zero and fail a coordinate. The inked count is printed as well, so
//! a case that stops drawing anything at all is visible in the output rather
//! than silently green.

use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::wui::draw::Cmd;

const W: u32 = 64;
const H: u32 = 64;
const CLEAR: [f64; 4] = [1.0, 1.0, 1.0, 1.0];
const INK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn q(x0: f32, y0: f32, x1: f32, y1: f32) -> Cmd {
    Cmd::Quad { p: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color: INK }
}

/// Render one case and report what came back. The page length and the named
/// pixels are the assertions; the inked count is printed so a case that returns
/// the page and draws nothing where it should have drawn something is visible
/// rather than silently passing.
fn run(name: &str, cmds: &[Cmd], inked_at: &[(u32, u32)], clear_at: &[(u32, u32)]) {
    let mut b = CpuBackend::headless(W, H);
    let px = match b.render_offscreen(cmds, 1.0, CLEAR) {
        Ok(px) => px,
        Err(e) => panic!("{name}: the renderer refused it: {e}"),
    };
    assert_eq!(px.len(), (W as usize) * (H as usize) * 4, "{name}: a full page");
    let inked = px.chunks(4).filter(|p| p[0] < 200).count();
    println!("{name}: {} bytes, {inked} inked", px.len());
    for &(x, y) in inked_at {
        let p = &px[((y * W + x) as usize) * 4..][..4];
        assert!(p[0] < 200, "{name}: ({x},{y}) is on the page and is not inked: {p:?}");
    }
    for &(x, y) in clear_at {
        let p = &px[((y * W + x) as usize) * 4..][..4];
        assert!(p[0] >= 200, "{name}: ({x},{y}) is off the shape and is inked: {p:?}");
    }
}

#[test]
fn shapes_outside_the_frame_return_a_page() {
    // Wholly left of the frame: nothing is on the page, and the left column is
    // not painted by a shape that never reaches it.
    run("entirely left", &[q(-60.0, 10.0, -50.0, 40.0)], &[], &[(0, 20), (63, 20)]);
    // Straddling the left edge: the part on the page is drawn, from column 0.
    run("straddling left", &[q(-10.0, 10.0, 10.0, 40.0)], &[(0, 20), (9, 20)], &[(10, 20)]);
    run("straddling right", &[q(54.0, 10.0, 74.0, 40.0)], &[(54, 20), (63, 20)], &[(53, 20)]);
    run("straddling bottom", &[q(10.0, 54.0, 40.0, 74.0)], &[(20, 54), (20, 63)], &[(20, 53)]);
    run("far outside", &[q(1000.0, 1000.0, 1060.0, 1060.0)], &[], &[(0, 0), (63, 63)]);
    // A shape far larger than the page covers all of it.
    run("huge coords", &[q(-1.0e6, -1.0e6, 1.0e6, 1.0e6)], &[(0, 0), (63, 63)], &[]);
    // A NaN corner must not be trusted as a coordinate, and must not be read as
    // an empty shape that paints the whole page either.
    run("nan", &[q(f32::NAN, 0.0, 10.0, 10.0)], &[], &[(5, 5), (0, 0)]);
    run(
        "two triangles outside",
        &[
            Cmd::Tri { p: [(-60.0, 10.0), (-50.0, 10.0), (-50.0, 40.0)], color: INK },
            Cmd::Tri { p: [(-60.0, 10.0), (-50.0, 40.0), (-60.0, 40.0)], color: INK },
        ],
        &[],
        &[(0, 20), (63, 20)],
    );
    // Half a pixel of a shape on the last column is still a column.
    run("hairline at the edge", &[q(63.5, 0.0, 64.5, 64.0)], &[(63, 0), (63, 63)], &[(62, 0)]);
}
