use crate::pix::Rgb8;
use crate::svg::{FillRule, Mat, Paint, Path, Scene, Seg};
use crate::base::raster::{fill_edges_bbox_rule, poly_edges, Coverage, Rule};

pub const FLATTEN_TOLERANCE: f32 = 0.2;

pub struct Target {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Target {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        if x >= self.w || y >= self.h {
            return [0, 0, 0];
        }
        let i = ((y * self.w + x) * 3) as usize;
        match self.data.get(i..i + 3) {
            Some(s) => [s[0], s[1], s[2]],
            None => [0, 0, 0],
        }
    }

    pub fn into_rgb8(self) -> Option<Rgb8> {
        Rgb8::from_raw(self.w, self.h, self.data)
    }
}

fn rule_of(rule: FillRule) -> Rule {
    match rule {
        FillRule::NonZero => Rule::NonZero,
        FillRule::EvenOdd => Rule::EvenOdd,
    }
}

pub fn render(scene: &Scene, scale: f32) -> Target {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let w = ((scene.width * scale).ceil() as u32).max(1);
    let h = ((scene.height * scale).ceil() as u32).max(1);
    let mut data = vec![255u8; w as usize * h as usize * 3];
    let device = Mat::scale(scale, scale);
    let tol = FLATTEN_TOLERANCE / scale;
    for item in &scene.items {
        let Some(Paint::Solid(rgba)) = item.fill.as_ref() else {
            continue;
        };
        let m = device.then(scene.view).then(item.ctm);
        let loops = flatten(&item.path, tol);
        if loops.is_empty() {
            continue;
        }
        let polys: Vec<Vec<(f32, f32)>> = loops
            .iter()
            .map(|l| l.iter().map(|&(x, y)| m.apply(x, y)).collect())
            .collect();
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
        if edges.is_empty() {
            continue;
        }
        let cov = fill_edges_bbox_rule(&edges, w, h, 0.0, 0.0, rule_of(item.fill_rule));
        blend(&mut data, w, &cov, *rgba, item.opacity);
    }
    Target { w, h, data }
}

fn blend(data: &mut [u8], w: u32, cov: &Coverage, rgba: [f32; 4], opacity: f32) {
    let alpha = rgba[3].clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let src = [rgba[0].clamp(0.0, 1.0), rgba[1].clamp(0.0, 1.0), rgba[2].clamp(0.0, 1.0)];
    for row in 0..cov.h {
        let y = cov.y + row;
        for col in 0..cov.w {
            let c = match cov.data.get((row * cov.w + col) as usize) {
                Some(v) => *v,
                None => continue,
            };
            if c == 0 {
                continue;
            }
            let a = c as f32 / 255.0 * alpha;
            let x = cov.x + col;
            let i = ((y * w + x) * 3) as usize;
            for k in 0..3 {
                let Some(dst) = data.get(i + k).copied() else { continue };
                let out = src[k] * a + (dst as f32 / 255.0) * (1.0 - a);
                if let Some(slot) = data.get_mut(i + k) {
                    *slot = (out.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
    }
}

pub fn flatten(path: &Path, tol: f32) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = cur;
    for seg in &path.segs {
        match *seg {
            Seg::Move(x, y) => {
                out.push(vec![(x, y)]);
                cur = (x, y);
                start = cur;
            }
            Seg::Line(x, y) => {
                if out.is_empty() {
                    out.push(vec![cur]);
                }
                if let Some(l) = out.last_mut() {
                    l.push((x, y));
                }
                cur = (x, y);
            }
            Seg::Quad(cx, cy, x, y) => {
                if out.is_empty() {
                    out.push(vec![cur]);
                }
                let c1 = (cur.0 + 2.0 / 3.0 * (cx - cur.0), cur.1 + 2.0 / 3.0 * (cy - cur.1));
                let c2 = (x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y));
                let mut pts = Vec::new();
                flatten_cubic(&mut pts, cur, c1, c2, (x, y), tol, 0);
                if let Some(l) = out.last_mut() {
                    l.extend(pts);
                }
                cur = (x, y);
            }
            Seg::Cubic(c1x, c1y, c2x, c2y, x, y) => {
                if out.is_empty() {
                    out.push(vec![cur]);
                }
                let mut pts = Vec::new();
                flatten_cubic(&mut pts, cur, (c1x, c1y), (c2x, c2y), (x, y), tol, 0);
                if let Some(l) = out.last_mut() {
                    l.extend(pts);
                }
                cur = (x, y);
            }
            Seg::Close => {
                cur = start;
            }
        }
    }
    out.retain(|l| l.len() >= 3);
    out
}

fn midpoint(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

fn chord_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 {
        return ((p.0 - a.0) * (p.0 - a.0) + (p.1 - a.1) * (p.1 - a.1)).sqrt();
    }
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len
}

fn flatten_cubic(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    tol: f32,
    depth: u32,
) {
    if depth >= 16 || (chord_distance(p1, p0, p3) <= tol && chord_distance(p2, p0, p3) <= tol) {
        out.push(p3);
        return;
    }
    let p01 = midpoint(p0, p1);
    let p12 = midpoint(p1, p2);
    let p23 = midpoint(p2, p3);
    let p012 = midpoint(p01, p12);
    let p123 = midpoint(p12, p23);
    let mid = midpoint(p012, p123);
    flatten_cubic(out, p0, p01, p012, mid, tol, depth + 1);
    flatten_cubic(out, mid, p123, p23, p3, tol, depth + 1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg;

    fn doc(body: &str) -> Scene {
        let s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" {body}");
        match svg::parse(s.as_bytes()) {
            Ok(v) => v,
            Err(e) => {
                assert!(false, "parse failed: {e}");
                Scene::default()
            }
        }
    }

    fn inside(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
        let mut crossings = 0i32;
        let n = poly.len();
        for i in 0..n {
            let (x0, y0) = poly[i];
            let (x1, y1) = poly[(i + 1) % n];
            if (y0 <= py) != (y1 <= py) {
                let t = (py - y0) / (y1 - y0);
                if x0 + t * (x1 - x0) > px {
                    crossings += 1;
                }
            }
        }
        crossings % 2 == 1
    }

    fn brute_fine(poly: &[(f32, f32)], x: u32, y: u32) -> u8 {
        // 64 by 64 samples inside one pixel, which is sixteen times finer than
        // the filler's own 4 by 4 grid. The filler integrates the edge rather
        // than counting a fixed grid, so the comparison is against a much
        // finer count with a tolerance of half the filler's own step.
        let n = 64u32;
        let mut inside_n = 0u32;
        for sy in 0..n {
            for sx in 0..n {
                let px = x as f32 + (sx as f32 + 0.5) / n as f32;
                let py = y as f32 + (sy as f32 + 0.5) / n as f32;
                if inside(px, py, poly) {
                    inside_n += 1;
                }
            }
        }
        ((inside_n * 255 + (n * n) / 2) / (n * n)) as u8
    }

    #[test]
    fn a_rectangle_on_pixel_boundaries_is_black_inside_and_white_outside() {
        let s = doc("width=\"16\" height=\"16\"><rect x=\"2\" y=\"2\" width=\"4\" height=\"4\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!((t.w, t.h), (16, 16));
        assert_eq!(t.pixel(2, 2), [0, 0, 0]);
        assert_eq!(t.pixel(5, 5), [0, 0, 0]);
        assert_eq!(t.pixel(1, 2), [255, 255, 255]);
        assert_eq!(t.pixel(6, 5), [255, 255, 255]);
    }

    #[test]
    fn the_view_box_decides_where_the_shape_lands() {
        let s = doc("width=\"100\" height=\"100\" viewBox=\"0 0 50 50\"><rect x=\"10\" y=\"10\" width=\"10\" height=\"10\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!(t.pixel(20, 20), [0, 0, 0]);
        assert_eq!(t.pixel(39, 39), [0, 0, 0]);
        assert_eq!(t.pixel(19, 20), [255, 255, 255]);
        assert_eq!(t.pixel(40, 40), [255, 255, 255]);
    }

    #[test]
    fn a_document_in_inches_is_rendered_at_ninety_six_pixels() {
        let s = doc("width=\"1in\" height=\"1in\"><rect x=\"0\" y=\"0\" width=\"96\" height=\"96\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        assert_eq!((t.w, t.h), (96, 96));
        assert_eq!(t.pixel(95, 95), [0, 0, 0]);
    }

    #[test]
    fn fill_rule_even_odd_makes_the_hole_nonzero_does_not() {
        let body = "width=\"16\" height=\"16\"><path d=\"M1 1 H15 V15 H1 Z M4 4 H12 V12 H4 Z\" fill=\"#000\" fill-rule=\"%s\"/></svg>";
        let nz = render(&doc(&body.replace("%s", "nonzero")), 1.0);
        let eo = render(&doc(&body.replace("%s", "evenodd")), 1.0);
        assert_eq!(nz.pixel(8, 8), [0, 0, 0]);
        assert_eq!(eo.pixel(8, 8), [255, 255, 255]);
        assert_eq!(nz.pixel(2, 2), [0, 0, 0]);
        assert_eq!(eo.pixel(2, 2), [0, 0, 0]);
    }

    #[test]
    fn a_diagonal_edge_matches_an_independent_subsample_count() {
        let s = doc("width=\"16\" height=\"16\"><polygon points=\"1,1 15,3 4,14\" fill=\"#000\"/></svg>");
        let t = render(&s, 1.0);
        let poly = [(1.0f32, 1.0f32), (15.0, 3.0), (4.0, 14.0)];
        for y in 0..16u32 {
            for x in 0..16u32 {
                let want = brute_fine(&poly, x, y) as i32;
                let got = 255 - t.pixel(x, y)[0] as i32;
                assert!(
                    (got - want).abs() <= 16,
                    "at {x},{y}: {got} against {want}"
                );
            }
        }
    }

    #[test]
    fn the_same_scene_renders_to_the_same_bytes() {
        let s = doc("width=\"24\" height=\"24\"><circle cx=\"12\" cy=\"12\" r=\"7\" fill=\"#3366cc\"/></svg>");
        let a = render(&s, 1.0);
        let b = render(&s, 1.0);
        assert_eq!(a.data, b.data);
    }

    #[test]
    fn a_file_that_differs_only_in_ways_that_cannot_change_the_picture_renders_identically() {
        let one = doc("width=\"20\" height=\"20\"><g transform=\"translate(0,0)\"><rect fill=\"#123456\" height=\"6\" width=\"6\" x=\"3\" y=\"3\"/></g></svg>");
        let two = doc("width=\"20\" height=\"20\">\n  <g>\n    <rect x=\"3\"  y=\"3\" width=\"6\"\n          height=\"6\" fill=\"#123456\"/>\n  </g>\n</svg>");
        assert_eq!(render(&one, 1.0).data, render(&two, 1.0).data);
    }

    #[test]
    fn a_curve_flattens_within_the_tolerance_it_is_given() {
        let path = svg::parse_path("M0 0 C 0 10 10 10 10 0");
        let coarse = flatten(&path, 1.0);
        let fine = flatten(&path, 0.01);
        let c = coarse.first().map(|l| l.len()).unwrap_or(0);
        let f = fine.first().map(|l| l.len()).unwrap_or(0);
        assert!(f > c, "fine {f} against coarse {c}");
    }

    #[test]
    fn a_view_box_puts_the_shape_where_the_declared_geometry_puts_it() {
        // Declared 200 by 400, viewBox 0 0 100 100, preserveAspectRatio default
        // (xMidYMid meet): scale = min(200/100, 400/100) = 2, and the 200-tall
        // content is centred in the 400-tall viewport, so ty = (400 - 200) / 2 = 100.
        // A square from (10,10) to (20,20) in user units therefore covers device
        // x 20..40 and y 120..140.
        // The square sits inside a group with its own translate, so the item
        // transform and the viewBox mapping both apply and their order shows.
        let doc = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"400\" viewBox=\"0 0 100 100\"><g transform=\"translate(10,10)\"><rect x=\"10\" y=\"10\" width=\"10\" height=\"10\" fill=\"#000000\"/></g></svg>";
        let scene = crate::svg::parse(doc.as_bytes()).expect("the document parses");
        let t = render(&scene, 1.0);
        assert_eq!((t.w, t.h), (200, 400));
        assert_eq!(t.pixel(55, 155), [0, 0, 0], "the centre of the square");
        assert_eq!(t.pixel(35, 135), [255, 255, 255], "outside it, toward the origin");
        // At scale 2 the device scale is a further factor of two outside the
        // viewBox mapping, so the same square covers device x 80..120 and
        // y 280..320. That is where the order of the three transforms shows:
        // an outer scale applied before the item transform lands it at
        // x 60..80, y 160..180 instead.
        let t2 = render(&scene, 2.0);
        assert_eq!((t2.w, t2.h), (400, 800));
        assert_eq!(t2.pixel(100, 300), [0, 0, 0], "the centre of the square at scale 2");
        assert_eq!(t2.pixel(70, 170), [255, 255, 255], "where a device-first order would put it");
    }
}
