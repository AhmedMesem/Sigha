//! A frame split across row bands, and whether the split shows.
//!
//! The renderer cuts the frame into horizontal bands and renders them on
//! separate threads, each with its own slice of the framebuffer. Two bands that
//! both blend a pixel, or a band that writes a row past its slice, would show as
//! a darker line across the frame at every band boundary, and only where the
//! shape is translucent: an opaque shape hides it. That is a defect a user sees
//! on a large screen and a single threaded test cannot find, so this file draws
//! the same frame on one band and on several and compares the bytes.

use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::wui::draw::Cmd;

const W: u32 = 1920;
const H: u32 = 1080;
const CLEAR: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const HALF: [f32; 4] = [1.0, 1.0, 1.0, 0.5];

/// The band count is the one the renderer reads for itself, so it is set the way
/// a caller sets it. The lock keeps the tests in this file from writing it at
/// the same time; they render one frame at a time and each frame reads it once.
static BANDS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn frame(cmds: &[Cmd], threads: usize, zoom: f32) -> Vec<u8> {
    let _one_at_a_time = BANDS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the lock above is held for the whole call, and nothing else in
    // this process sets this variable.
    unsafe { std::env::set_var("SIGHA_CPU_THREADS", threads.to_string()) };
    let mut b = CpuBackend::headless(W, H);
    b.render_offscreen(cmds, zoom, CLEAR).expect("cpu render")
}

fn quad(p: [(f32, f32); 4], color: [f32; 4]) -> Cmd {
    Cmd::Quad { p, color }
}

/// A square of half transparent white, turned about its middle.
fn turned(cx: f32, cy: f32, half: f32, deg: f32) -> [(f32, f32); 4] {
    let (s, c) = deg.to_radians().sin_cos();
    let corner = |dx: f32, dy: f32| (cx + dx * c - dy * s, cy + dx * s + dy * c);
    [
        corner(-half, -half),
        corner(half, -half),
        corner(half, half),
        corner(-half, half),
    ]
}

/// Every row of a column, so a boundary shows up as a row that differs from the
/// one above it rather than being averaged into a total.
fn column(px: &[u8], x: u32) -> Vec<u8> {
    (0..H).map(|y| px[((y * W + x) * 4) as usize]).collect()
}

fn distinct(v: &[u8]) -> Vec<u8> {
    let mut d: Vec<u8> = v.to_vec();
    d.sort_unstable();
    d.dedup();
    d
}

/// A half transparent shape covering the whole frame is one value everywhere,
/// whichever way the frame was cut up. The bands here are 270 rows at four
/// threads, 540 at two, 154 at seven: every one of them has its boundaries
/// inside the shape.
#[test]
fn a_translucent_shape_is_one_value_across_the_band_boundaries() {
    let shape = quad([(-50.0, -50.0), (1970.0, -50.0), (1970.0, 1130.0), (-50.0, 1130.0)], HALF);
    for threads in [1usize, 2, 3, 4, 7] {
        let px = frame(&[shape.clone()], threads, 1.0);
        let col = column(&px, W / 2);
        assert_eq!(
            distinct(&col).len(),
            1,
            "{threads} threads: the column reads {:?}",
            distinct(&col)
        );
        let all = distinct(&px.iter().step_by(4).copied().collect::<Vec<u8>>());
        assert_eq!(all.len(), 1, "{threads} threads: the frame reads {all:?}");
        assert!(all[0] > 100 && all[0] < 155, "half of white is about 128, got {}", all[0]);
    }
}

/// The same frame drawn on one band and on four, byte for byte: a shape turned
/// to an angle nothing lands on, at two zooms, so its edges cross the band
/// boundaries at a fractional place on both axes.
#[test]
fn a_slanted_translucent_shape_lands_on_the_same_bytes_however_many_bands() {
    for zoom in [1.0f32, 1.5] {
        for deg in [33.0f32, 45.0, 17.5] {
            let shape = quad(turned(960.0, 540.0, 1400.0, deg), HALF);
            let one = frame(&[shape.clone()], 1, zoom);
            for threads in [2usize, 3, 4, 7] {
                let many = frame(&[shape.clone()], threads, zoom);
                let diff = one.iter().zip(many.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(diff, 0, "{deg} degrees at zoom {zoom}: {threads} bands differ in {diff} bytes");
            }
        }
    }
}

/// Edges exactly on the rows the bands are cut at, which is where a band that
/// owns one row too many would show, and two translucent shapes meeting inside
/// a band so the second is drawn over the first's result.
#[test]
fn edges_on_a_band_boundary_and_overlapping_shapes_are_the_same_frame() {
    let on = quad([(200.0, 270.0), (1700.0, 270.0), (1700.0, 810.0), (200.0, 810.0)], HALF);
    let over = quad([(100.0, 200.0), (1800.0, 200.0), (1800.0, 900.0), (100.0, 900.0)], HALF);
    let under = quad([(400.0, 100.0), (1500.0, 100.0), (1500.0, 1000.0), (400.0, 1000.0)], [0.2, 0.4, 1.0, 0.4]);
    for (name, cmds) in [
        ("an edge on the cut", vec![on]),
        ("two shapes meeting inside a band", vec![over, under]),
    ] {
        let one = frame(&cmds, 1, 1.0);
        for threads in [2usize, 4, 5] {
            let many = frame(&cmds, threads, 1.0);
            let diff = one.iter().zip(many.iter()).filter(|(a, b)| a != b).count();
            assert_eq!(diff, 0, "{name}: {threads} bands differ in {diff} bytes");
        }
    }
}
