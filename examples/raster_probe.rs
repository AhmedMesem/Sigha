//! Dev harness: the raster lane's own instrument. Every number this lane
//! reports about diagonals, axis-aligned strokes or a rendered page comes from
//! here, so it can be re-measured from the tree instead of quoted.
//!
//! usage: raster_probe shapes [--rows]
//!        raster_probe digest
//!        raster_probe pdf FILE.pdf [dpi]
//!        raster_probe dump OUT.ppm [zoom] [width] [half] [frac]
//!        raster_probe time [frames]
//!
//! `shapes` draws a stroke through the CPU geometry path at three zooms and
//! four widths, and prints for each row how many pixels are lit and how much
//! coverage those pixels carry.
//!
//! The two numbers answer different questions. A staircase is a lit count that
//! swings from row to row, because the edge lands on a pixel boundary or it
//! does not. A smooth edge is a coverage mass that holds steady while the lit
//! count varies, because the mass is the width of the stroke and the count is
//! only how many pixels that width happened to fall across.
//!
//! The same quad is also drawn through the coverage path that rasterises glyphs,
//! icons and PDF paths, and the two are compared per pixel. That is the local
//! oracle for what the edge of a shape should look like, and it does not need a
//! graphics device to be present.
//!
//! `dump` writes one quad twice, side by side at eight times life size: on the
//! left what the geometry path drew, on the right what the coverage path says
//! the mask is. A row count cannot show a staircase. A picture can, and it also
//! shows where a level is wrong and by how much, which no count of rows does.
//!
//! `digest` renders a fixed set of scenes and prints one hash per scene. It is
//! how a change to this machinery is shown to have left the pixels alone: the
//! hashes before the change and after it are the same list or they are not.

use std::collections::BTreeMap;

use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::wui::draw::Cmd;

// The coverage path lives with the span walker in the raster module. This is
// the only line that moves when the module does; everything below calls it
// through `cov`, so the instrument itself is the same before and after.
use fileconv::base::raster as cov;

const CLEAR: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// The stroke as the UI builds it: a quad, one shape.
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

fn quad_cmds(q: [(f32, f32); 4]) -> Vec<Cmd> {
    vec![Cmd::Quad { p: q, color: WHITE }]
}

#[derive(Clone, Copy, Default)]
struct Row {
    lit: usize,
    mass: f32,
}

/// Lit pixels and coverage mass per row. White over a black clear leaves the
/// red channel equal to the coverage the pixel received, so the mass is the sum
/// of that channel and the count is how many pixels it was spread over.
fn rows_of(px: &[u8], w: u32, h: u32) -> Vec<Row> {
    let mut out = Vec::new();
    for y in 0..h {
        let mut r = Row::default();
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let v = px[i] as f32 / 255.0;
            if v > 0.0 {
                r.lit += 1;
                r.mass += v;
            }
        }
        out.push(r);
    }
    out
}

fn histogram(rows: &[Row]) -> String {
    let mut h: BTreeMap<usize, usize> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.lit > 0) {
        *h.entry(r.lit).or_insert(0) += 1;
    }
    h.iter().map(|(k, v)| format!("{k}px x{v}")).collect::<Vec<_>>().join(", ")
}

/// Interior rows only: the rows at each end carry the cap of the stroke and
/// would hide a smooth edge under their own shape.
fn core_rows(rows: &[Row]) -> Vec<Row> {
    let inked: Vec<Row> = rows.iter().filter(|r| r.lit > 0).copied().collect();
    if inked.len() < 6 {
        return inked;
    }
    inked[2..inked.len() - 2].to_vec()
}

fn swing(rows: &[Row], f: fn(&Row) -> f32) -> (f32, f32) {
    let core = core_rows(rows);
    let lo = core.iter().map(f).fold(f32::INFINITY, f32::min);
    let hi = core.iter().map(f).fold(f32::NEG_INFINITY, f32::max);
    (lo, hi)
}

fn draw(q: [(f32, f32); 4], zoom: f32, w: u32, h: u32) -> Vec<u8> {
    let mut b = CpuBackend::headless(w, h);
    b.render_offscreen(&quad_cmds(q), zoom, CLEAR).expect("cpu render")
}

/// The coverage path: the same quad through the scanline sweep that rasterises
/// glyphs, icons and PDF paths.
fn mask_cov(q: [(f32, f32); 4], zoom: f32, w: u32, h: u32) -> Vec<u8> {
    let pts: Vec<(f32, f32)> = q.to_vec();
    let edges = cov::poly_edges(&[&pts[..]], zoom, 0.0, 0.0);
    cov::fill_edges(&edges, w, h, 0.0, 0.0)
}

/// Per-pixel distance between the geometry path and the coverage path: how far
/// the worst pixel is from the mask, and how many pixels are more than 8 levels
/// (about 3% of a step) away from it.
fn gap(px: &[u8], cov: &[u8]) -> (i32, usize) {
    let mut worst = 0i32;
    let mut off = 0usize;
    for (i, c) in cov.iter().enumerate() {
        let got = px[i * 4] as i32;
        let d = (got - *c as i32).abs();
        worst = worst.max(d);
        if d > 8 {
            off += 1;
        }
    }
    (worst, off)
}

fn shapes(detail: bool) {
    let (w, h) = (64u32, 64u32);
    println!(
        "{:<10} {:>4} {:>4} {:>5} {:>10} {:>15} {:>15} {:>6} {:>6}",
        "shape", "zoom", "w", "rows", "lit widths", "coverage mass", "mask mass", "worst", "off>8"
    );
    let cases = [
        ("diagonal", (8.0f32, 8.0f32), (28.0f32, 28.0f32)),
        ("diagonal", (8.3f32, 7.7f32), (28.4f32, 28.2f32)),
        ("slope", (6.0f32, 10.0f32), (34.0f32, 26.0f32)),
        ("steep", (10.0f32, 6.0f32), (16.0f32, 30.0f32)),
        ("axis", (16.0f32, 8.0f32), (16.0f32, 28.0f32)),
    ];
    for &(name, a, b) in &cases {
        for zoom in [1.0f32, 2.0, 3.0] {
            for width in [1.0f32, 2.0, 4.0, 0.4] {
                let q = stroke(a, b, width);
                let px = draw(q, zoom, w, h);
                let cov = mask_cov(q, zoom, w, h);
                let rows = rows_of(&px, w, h);
                let mut mrows = Vec::new();
                for y in 0..h {
                    let mut r = Row::default();
                    for x in 0..w {
                        let v = cov[(y * w + x) as usize] as f32 / 255.0;
                        if v > 0.0 {
                            r.lit += 1;
                            r.mass += v;
                        }
                    }
                    mrows.push(r);
                }
                let (lo, hi) = swing(&rows, |r| r.lit as f32);
                let (mlo, mhi) = swing(&rows, |r| r.mass);
                let (klo, khi) = swing(&mrows, |r| r.mass);
                let (worst, off) = gap(&px, &cov);
                println!(
                    "{name:<10} {zoom:>4} {width:>4} {:>5} {:>10} {:>15} {:>15} {worst:>6} {off:>6}",
                    rows.iter().filter(|r| r.lit > 0).count(),
                    format!("{}..{}", lo as i32, hi as i32),
                    format!("{mlo:.2}..{mhi:.2}"),
                    format!("{klo:.2}..{khi:.2}"),
                );
                if detail {
                    println!("      widths: {}", histogram(&rows));
                    for (y, r) in rows.iter().enumerate() {
                        if r.lit > 0 {
                            println!("      row {y:>3}  lit {:>3}  mass {:.3}", r.lit, r.mass);
                        }
                    }
                }
            }
        }
    }
}

/// The scenes a change to the machinery must leave alone: the primitives the UI
/// draws with, at a whole and a fractional zoom, plus the two shapes that are
/// supposed to change when an edge gets coverage.
fn scenes() -> Vec<(&'static str, Vec<Cmd>, f32)> {
    let mut v: Vec<(&'static str, Vec<Cmd>, f32)> = Vec::new();
    let red = [0.8, 0.1, 0.1, 1.0];
    let half = [0.2, 0.4, 0.9, 0.5];
    for z in [1.0f32, 1.5] {
        v.push((
            if z == 1.0 { "rect-int" } else { "rect-int-z15" },
            vec![Cmd::Rect { x: 4.0, y: 4.0, w: 40.0, h: 20.0, color: red }],
            z,
        ));
        v.push((
            if z == 1.0 { "rect-frac" } else { "rect-frac-z15" },
            vec![Cmd::Rect { x: 4.5, y: 4.25, w: 40.0, h: 20.0, color: red }],
            z,
        ));
        v.push((
            if z == 1.0 { "rect-alpha" } else { "rect-alpha-z15" },
            vec![
                Cmd::Rect { x: 2.0, y: 2.0, w: 30.0, h: 30.0, color: red },
                Cmd::Rect { x: 10.0, y: 10.0, w: 30.0, h: 30.0, color: half },
            ],
            z,
        ));
        v.push((
            if z == 1.0 { "gradient" } else { "gradient-z15" },
            vec![Cmd::Gradient {
                x: 2.0,
                y: 2.0,
                w: 30.0,
                h: 40.0,
                top: [0.1, 0.2, 0.3, 1.0],
                bottom: [0.9, 0.8, 0.7, 1.0],
            }],
            z,
        ));
        v.push((
            if z == 1.0 { "roundrect" } else { "roundrect-z15" },
            vec![Cmd::RoundRect { x: 3.0, y: 3.0, w: 34.0, h: 26.0, r: 6.0, color: red }],
            z,
        ));
        v.push((
            if z == 1.0 { "arc" } else { "arc-z15" },
            vec![Cmd::Arc {
                x: 20.0,
                y: 20.0,
                r_outer: 15.0,
                thickness: 3.0,
                start: 0.0,
                sweep: 3.0,
                color: red,
            }],
            z,
        ));
        v.push((
            if z == 1.0 { "clip" } else { "clip-z15" },
            vec![
                Cmd::Clip(Some((5.0, 5.0, 20.0, 20.0))),
                Cmd::Rect { x: 2.0, y: 2.0, w: 40.0, h: 40.0, color: red },
                Cmd::Clip(None),
            ],
            z,
        ));
        v.push((
            if z == 1.0 { "diagonal" } else { "diagonal-z15" },
            quad_cmds(stroke((6.3, 5.7), (30.4, 30.2), 3.0)),
            z,
        ));
        v.push((
            if z == 1.0 { "thin" } else { "thin-z15" },
            quad_cmds(stroke((6.0, 6.0), (34.0, 34.0), 0.4)),
            z,
        ));
    }
    v
}

fn hex(b: &[u8; 32]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<String>()[..16].to_string()
}

fn digest() {
    for (name, cmds, z) in scenes() {
        let mut b = CpuBackend::headless(64, 64);
        match b.render_offscreen(&cmds, z, CLEAR) {
            Ok(px) => println!("{name:<16} z{z:<4} {}", hex(&sigha_base::hash::sha2::sha256(&px))),
            Err(e) => println!("{name:<16} z{z:<4} failed: {e}"),
        }
    }
}

fn rows_of_rgb(px: &[u8], w: u32, h: u32) -> Vec<Row> {
    let mut out = Vec::new();
    for y in 0..h {
        let mut r = Row::default();
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            let v = (255 - px[i]) as f32 / 255.0;
            if v > 0.0 {
                r.lit += 1;
                r.mass += v;
            }
        }
        out.push(r);
    }
    out
}

/// Two pictures of the same shape side by side, eight times life size: on the
/// left what the geometry path drew, on the right what the sweep says the
/// coverage is. The eye settles in a second what a table of rows takes a page to
/// say.
fn dump(path: &str, zoom: f32, width: f32, half: bool, frac: bool) {
    let (w, h) = (64u32, 64u32);
    let (a, b) = if frac {
        ((8.3, 7.7), (28.4, 28.2))
    } else {
        ((8.0, 8.0), (28.0, 28.0))
    };
    let q = stroke(a, b, width);
    let px = if half {
        let mut b = CpuBackend::headless(w, h);
        b.render_offscreen(
            &[Cmd::Tri { p: [q[0], q[1], q[2]], color: WHITE }],
            zoom,
            CLEAR,
        )
        .expect("cpu render")
    } else {
        draw(q, zoom, w, h)
    };
    let cov = mask_cov(q, zoom, w, h);
    let (s, seam) = (8u32, 8u32);
    let (ow, oh) = (w * s * 2 + seam, h * s);
    let mut out = format!("P6\n{ow} {oh}\n255\n").into_bytes();
    for y in 0..oh {
        for x in 0..ow {
            let v: u8 = if x < w * s {
                let i = (((y / s) * w + x / s) as usize) * 4;
                if px.len() > i + 2 {
                    ((px[i] as u32 * 299 + px[i + 1] as u32 * 587 + px[i + 2] as u32 * 114)
                        / 1000) as u8
                } else {
                    0
                }
            } else if x >= w * s + seam {
                let i = (((y / s) * w) + (x - w * s - seam) / s) as usize;
                if cov.len() > i {
                    cov[i]
                } else {
                    0
                }
            } else {
                40
            };
            out.extend_from_slice(&[v, v, v]);
        }
    }
    let t1 = [q[0], q[1], q[2]];
    let t2 = [q[0], q[2], q[3]];
    let one = |t: &[(f32, f32); 3]| {
        let pts = t.to_vec();
        let e = cov::poly_edges(&[&pts[..]], zoom, 0.0, 0.0);
        cov::fill_edges(&e, w, h, 0.0, 0.0)
    };
    let (m1, m2) = (one(&t1), one(&t2));
    for y in 15..21 {
        for x in 15..21 {
            let i = (y * w + x) as usize;
            if cov[i] > 0 {
                println!(
                    "  ({x}, {y}) tri1 {} tri2 {} union {} render {}",
                    m1[i], m2[i], cov[i], px[i * 4]
                );
            }
        }
    }
    let tot = |t: &[u8], step: usize| -> f32 {
        t.chunks(step).map(|c| c[0] as f32 / 255.0).sum()
    };
    println!(
        "totals: quad path {:.2}  tri1 {:.2}  tri2 {:.2}  render {:.2}",
        tot(&cov, 1),
        tot(&m1, 1),
        tot(&m2, 1),
        tot(&px, 4)
    );
    let (worst, off) = gap(&px, &cov);
    println!("worst pixel {worst} levels, {off} pixels off by more than 8");
    let mut idx: Vec<usize> = (0..cov.len()).filter(|i| cov[*i] > 0).collect();
    idx.sort_by_key(|i| std::cmp::Reverse(cov[*i]));
    for i in idx.iter().take(6) {
        let (x, y) = (*i % w as usize, *i / w as usize);
        println!(
            "  ({x}, {y}) tile {} render {:?}",
            cov[*i],
            &px[*i * 4..*i * 4 + 4]
        );
    }
    std::fs::write(path, out).expect("write the picture");
    println!("wrote {path}");
}

/// What a full frame costs. A 1920x1080 rectangle drawn once, through whichever
/// path the shape lands on: one whose edges are on whole numbers, which the
/// sampler answers exactly, and one whose edges are between pixels, which is
/// swept. Both draw the same pixels; the difference is the work per pixel.
fn time(frames: usize) {
    let (w, h) = (1920u32, 1080u32);
    let cases = [
        (
            "whole number edges",
            [(100.0f32, 100.0f32), (1801.0, 100.0), (1801.0, 1001.0), (100.0, 1001.0)],
        ),
        (
            "fractional edges",
            [(100.3f32, 100.3f32), (1800.7, 100.3), (1800.7, 1000.7), (100.3, 1000.7)],
        ),
    ];
    for (name, q) in cases {
        let mut b = CpuBackend::headless(w, h);
        let cmds = vec![Cmd::Quad { p: q, color: WHITE }];
        b.render_offscreen(&cmds, 1.0, CLEAR).expect("cpu render");
        let t0 = std::time::Instant::now();
        for _ in 0..frames {
            b.render_offscreen(&cmds, 1.0, CLEAR).expect("cpu render");
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        println!("{name:<20} {ms:>8.2} ms a frame at {w}x{h}");
    }
    // The frame on its own, with nothing drawn: the clear and the buffer.
    let mut b = CpuBackend::headless(w, h);
    let t0 = std::time::Instant::now();
    for _ in 0..frames {
        b.render_offscreen(&[], 1.0, CLEAR).expect("cpu render");
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    println!("{:<20} {ms:>8.2} ms a frame at {w}x{h}", "nothing drawn");
    // The coverage of the fractional rectangle on its own, which is the sweep
    // without the blend.
    let pts = [(100.3f32, 100.3f32), (1800.7, 100.3), (1800.7, 1000.7), (100.3, 1000.7)];
    let edges = cov::poly_edges(&[&pts[..]], 1.0, 0.0, 0.0);
    let t0 = std::time::Instant::now();
    for _ in 0..frames {
        let c = cov::fill_edges_bbox(&edges, w, h, 0.0, 0.0);
        std::hint::black_box(c.data.len());
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    println!("{:<20} {ms:>8.2} ms a tile at {w}x{h}", "coverage only");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("dump") => dump(
            args.get(1).map(|s| s.as_str()).unwrap_or("/tmp/shape.ppm"),
            args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.0f32),
            args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.0f32),
            args.iter().any(|a| a == "half"),
            args.iter().any(|a| a == "frac"),
        ),
        Some("shapes") => shapes(args.iter().any(|a| a == "--rows")),
        Some("digest") => digest(),
        Some("time") => time(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60)),
        Some("pdf") => {
            let path = match args.get(1) {
                Some(p) => p,
                None => {
                    eprintln!("usage: raster_probe pdf FILE.pdf [dpi]");
                    std::process::exit(2);
                }
            };
            let dpi: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(96);
            let drawn = std::fs::read(path)
                .map_err(|e| format!("{}: {}", path, e))
                .and_then(|bytes| {
                    let doc = fileconv::pdf_raster::Doc::open(path, &bytes)?;
                    doc.render(1, dpi, None)
                });
            match drawn {
                Ok((r, _st)) => {
                    let rows = rows_of_rgb(&r.rgb, r.w, r.h);
                    let (lo, hi) = swing(&rows, |r| r.lit as f32);
                    let (mlo, mhi) = swing(&rows, |r| r.mass);
                    println!(
                        "{path}: {}x{} at {dpi} dpi, {} rows inked, lit {}..{}, mass {:.2}..{:.2}",
                        r.w,
                        r.h,
                        rows.iter().filter(|r| r.lit > 0).count(),
                        lo as i32,
                        hi as i32,
                        mlo,
                        mhi
                    );
                }
                Err(e) => {
                    eprintln!("refused: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: raster_probe shapes [--rows]");
            eprintln!("       raster_probe digest");
            eprintln!("       raster_probe pdf FILE.pdf [dpi]");
            std::process::exit(2);
        }
    }
}
