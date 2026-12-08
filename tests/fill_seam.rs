//! What one stroke reports as coverage when it is sent as one shape and when it
//! is sent as two triangles that share a diagonal.
//!
//! The numbers here are measured, at a row and a set of columns named in each
//! test. No cause is claimed: these hold what each engine does today, so that a
//! change to either engine shows up as a change in this file rather than as a
//! difference nobody looked at.

use fileconv::gfx_backend::Backend;
use fileconv::gfx_cpu::CpuBackend;
use fileconv::pdf_raster::Doc;
use fileconv::wui::draw::Cmd;

const N: u32 = 64;
const CLEAR: [f64; 4] = [1.0, 1.0, 1.0, 1.0];
const INK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const Y0: f32 = 8.0;
const Y1: f32 = 56.0;
/// The row every figure in this file is read at.
const ROW: u32 = 32;
/// The first column the figures are read from.
const COL0: u32 = 28;
/// How many columns are read.
const COLS: u32 = 10;

fn row_of(px: &[u8], ch: usize) -> Vec<f64> {
    (COL0..COL0 + COLS)
        .map(|x| 1.0 - px[((ROW * N + x) as usize) * ch] as f64 / 255.0)
        .collect()
}

fn cpu(cmds: &[Cmd]) -> Vec<u8> {
    let mut b = CpuBackend::headless(N, N);
    b.render_offscreen(cmds, 1.0, CLEAR).expect("cpu render")
}

/// The two triangles a quad becomes when it is split along the p0 to p2 diagonal.
fn split(x0: f32, w: f32) -> Vec<Cmd> {
    let p = [(x0, Y0), (x0 + w, Y0), (x0 + w, Y1), (x0, Y1)];
    vec![
        Cmd::Tri { p: [p[0], p[1], p[2]], color: INK },
        Cmd::Tri { p: [p[0], p[2], p[3]], color: INK },
    ]
}

/// One page, 64 by 64 units, drawn at 72 dpi so a unit is a pixel.
fn page(content: &str, tag: &str) -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 64 64] /Resources << >> /Contents 4 0 R >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), content),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut offs = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for o in &offs {
        out.push_str(&format!("{o:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    ));
    let path = std::env::temp_dir().join(format!("sigha-seam-{tag}.pdf"));
    std::fs::write(&path, out.as_bytes()).expect("write the fixture");
    let p = path.to_string_lossy().into_owned();
    let bytes = std::fs::read(&path).expect("read the fixture back");
    let doc = Doc::open(&p, &bytes).expect("the fixture opens");
    let (r, _stats) = doc.render(1, 72, None).expect("the page renders");
    let _ = std::fs::remove_file(&path);
    assert_eq!((r.w, r.h), (N, N), "{tag}: the page is {N} by {N} pixels");
    r.rgb
}

fn close(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 0.004, "{what}: {got:.3}, expected {want:.3}");
}

/// A two pixel wide vertical stroke, from x 31.5 to 33.5, read at row 32.
///
/// What this catches: the middle column is the whole point, exactly 1.000 for
/// one shape, and the outer two are the antialiasing ramp at each edge of a two
/// pixel stroke. Two triangles drop that middle column to 0.749 and the row from
/// 2.004 to 1.753.
#[test]
fn a_stroke_two_pixels_wide_as_one_shape_and_as_two_triangles() {
    let one = vec![Cmd::Rect { x: 31.5, y: Y0, w: 2.0, h: Y1 - Y0, color: INK }];
    let r = row_of(&cpu(&one), 4);
    close(r[3], 0.502, "one shape, column 31");
    close(r[4], 1.000, "one shape, column 32");
    close(r[5], 0.502, "one shape, column 33");
    close(r.iter().sum::<f64>(), 2.004, "one shape, the row's total");

    let r = row_of(&cpu(&split(31.5, 2.0)), 4);
    close(r[3], 0.502, "two triangles, column 31");
    close(r[4], 0.749, "two triangles, column 32");
    close(r[5], 0.502, "two triangles, column 33");
    close(r.iter().sum::<f64>(), 1.753, "two triangles, the row's total");
}

/// A stroke three quarters of a pixel wide, inside one column, read at row 32.
///
/// What this catches: a stroke narrower than a pixel reads its own width, 0.749
/// as one shape, and two triangles read 0.612 because they are composited rather
/// than summed.
#[test]
fn a_stroke_under_a_pixel_wide_as_one_shape_and_as_two_triangles() {
    let one = vec![Cmd::Rect { x: 32.0, y: Y0, w: 0.75, h: Y1 - Y0, color: INK }];
    close(row_of(&cpu(&one), 4)[4], 0.749, "one shape, column 32");

    close(row_of(&cpu(&split(32.0, 0.75)), 4)[4], 0.612, "two triangles, column 32");
}

/// The same stroke on a page, as one path and as two paths sharing a diagonal.
///
/// What this catches: the same defect reads as a gain here, 2.255 for two paths
/// against 2.004 for one, where the window engine reads it as a loss.
#[test]
fn a_stroke_two_pixels_wide_as_one_path_and_as_two_paths_on_a_page() {
    let one = page("0 0 0 rg 31.5 8 2 48 re f", "one");
    let r = row_of(&one, 3);
    close(r[3], 0.502, "one path, column 31");
    close(r[4], 1.000, "one path, column 32");
    close(r[5], 0.502, "one path, column 33");
    close(r.iter().sum::<f64>(), 2.004, "one path, the row's total");

    let two = page(
        "0 0 0 rg 31.5 8 m 33.5 8 l 33.5 56 l 31.5 56 l h f \
         0 0 0 rg 31.5 8 m 33.5 56 l 31.5 56 l h f",
        "two",
    );
    let r = row_of(&two, 3);
    close(r[3], 0.753, "two paths, column 31");
    close(r[4], 1.000, "two paths, column 32");
    close(r[5], 0.502, "two paths, column 33");
    close(r.iter().sum::<f64>(), 2.255, "two paths, the row's total");
}
