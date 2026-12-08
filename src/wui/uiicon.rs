pub const GRID: f32 = 16.0;
pub const STROKE: f32 = 1.5;

pub const STROKE_12: f32 = 1.25;
pub const STROKE_16: f32 = 1.5;
pub const STROKE_24: f32 = 2.0;

pub fn stroke_for(dev: u32) -> f32 {
    match dev {
        0..=12 => STROKE_12,
        13..=16 => STROKE_16,
        _ => STROKE_24,
    }
}

pub type Poly = Vec<(f32, f32)>;

pub fn quad(a: (f32, f32), b: (f32, f32), w: f32) -> Poly {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy * w * 0.5, ux * w * 0.5);
    let e = w * 0.5;
    let (ax, ay) = (a.0 - ux * e, a.1 - uy * e);
    let (bx, by) = (b.0 + ux * e, b.1 + uy * e);
    vec![
        (ax + nx, ay + ny),
        (bx + nx, by + ny),
        (bx - nx, by - ny),
        (ax - nx, ay - ny),
    ]
}

pub fn stroke(points: &[(f32, f32)], w: f32) -> Vec<Poly> {
    points.windows(2).map(|s| quad(s[0], s[1], w)).collect()
}

pub fn ring(cx: f32, cy: f32, r: f32, w: f32, n: usize) -> Vec<Poly> {
    let outer = r + w * 0.5;
    let inner = (r - w * 0.5).max(0.0);
    let mut poly = Vec::with_capacity(2 * (n + 1));
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        poly.push((cx + a.cos() * outer, cy + a.sin() * outer));
    }
    for i in (0..=n).rev() {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        poly.push((cx + a.cos() * inner, cy + a.sin() * inner));
    }
    vec![poly]
}

pub fn search() -> Vec<Poly> {
    search_w(STROKE)
}

pub fn search_w(w: f32) -> Vec<Poly> {
    let mut out = ring(6.75, 6.75, 4.0, w, 48);
    out.extend(stroke(&[(9.75, 9.75), (13.25, 13.25)], w));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let k = dev as f32 / GRID;
        let edges = poly_edges(&refs, k, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    #[test]
    fn the_search_icon_edge_profile_at_three_sizes() {
        let polys = search();
        for &dev in &[12u32, 16, 24] {
            let cov = cover(&polys, dev);
            let y = dev / 2;
            let row: Vec<u32> = (0..dev)
                .map(|x| cov[(y * dev + x) as usize] as u32)
                .collect();
            eprintln!("size {dev}: row {y} coverage {row:?}");
            let lit = cov.iter().filter(|c| **c > 127).count();
            let ink: u32 = cov.iter().map(|c| *c as u32).sum();
            eprintln!(
                "size {dev}: {lit} pixels at or above half, ink {:.2} px",
                ink as f32 / 255.0
            );
        }
    }

    #[test]
    fn write_the_search_icon_sheet() {
        let polys = search();
        let sizes = [12u32, 16, 24];
        let zoom = 8u32;
        let gap = 6u32;
        let mut panels: Vec<(u32, u32, Vec<u8>)> = Vec::new();
        for &dev in &sizes {
            let cov = cover(&polys, dev);
            let w = dev + gap + dev * zoom;
            let h = (dev * zoom).max(dev);
            let mut buf = vec![20u8; (w * h) as usize];
            for y in 0..dev {
                for x in 0..dev {
                    let v = cov[(y * dev + x) as usize];
                    buf[(y * w + x) as usize] = 20 + (v as u32 * 235 / 255) as u8;
                }
            }
            for y in 0..dev * zoom {
                for x in 0..dev * zoom {
                    let v = cov[((y / zoom) * dev + x / zoom) as usize];
                    let px = dev + gap + x;
                    buf[(y * w + px) as usize] = 20 + (v as u32 * 235 / 255) as u8;
                }
            }
            panels.push((w, h, buf));
        }
        let h = panels.iter().map(|p| p.1).max().unwrap();
        let w: u32 = panels.iter().map(|p| p.0 + gap).sum::<u32>() + gap;
        let mut sheet = vec![20u8; (w * h) as usize];
        let mut ox = gap;
        for (pw, ph, buf) in &panels {
            for y in 0..*ph {
                for x in 0..*pw {
                    sheet[(y * w + ox + x) as usize] = buf[(y * pw + x) as usize];
                }
            }
            ox += pw + gap;
        }
        let img = crate::pix::L8::from_raw(w, h, sheet).expect("sheet");
        crate::png_write::save(&crate::pix::Pix::L8(img), "/downloads/uiicon-search.png")
            .expect("save");
        eprintln!("wrote /downloads/uiicon-search.png {w}x{h}");
    }
}

#[cfg(test)]
mod width_tests {
    use super::*;
    use crate::base::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let k = dev as f32 / GRID;
        let edges = poly_edges(&refs, k, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    fn walls(cov: &[u8], dev: u32, y: u32) -> (u32, u32) {
        let mut peaks: Vec<u32> = Vec::new();
        let mut run: Vec<u32> = Vec::new();
        for x in 0..dev {
            let v = cov[(y * dev + x) as usize] as u32;
            if v > 0 {
                run.push(v);
            } else if !run.is_empty() {
                peaks.push(*run.iter().max().unwrap());
                run.clear();
            }
        }
        if !run.is_empty() {
            peaks.push(*run.iter().max().unwrap());
        }
        if peaks.len() >= 2 { (peaks[0], peaks[1]) } else { (0, 0) }
    }

    #[test]
    fn the_walls_of_one_circle_at_each_width_and_size() {
        for &w in &[1.0f32, 1.25, 1.5, 2.0] {
            for &dev in &[12u32, 16, 24] {
                let polys = search_w(w);
                let cov = cover(&polys, dev);
                let mut worst = 0i32;
                let mut worst_row = 0u32;
                let mut broken = 0u32;
                let mut rows = 0u32;
                for y in 0..dev {
                    let (l, r) = walls(&cov, dev, y);
                    if l == 0 || r == 0 { continue; }
                    rows += 1;
                    let d = (l as i32 - r as i32).abs();
                    if d > worst { worst = d; worst_row = y; }
                    if l < 200 || r < 200 { broken += 1; }
                }
                eprintln!("width {w} size {dev}: worst wall difference {worst} at row {worst_row}, rows with a wall under 200: {broken} of {rows}");
            }
        }
    }
}

#[cfg(test)]
mod twelve_tests {
    use super::*;
    use crate::base::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let k = dev as f32 / GRID;
        let edges = poly_edges(&refs, k, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    #[test]
    fn the_twelve_pixel_profile_at_four_widths() {
        for &w in &[1.0f32, 1.25, 1.5, 2.0] {
            let cov = cover(&search_w(w), 12);
            let y = 6u32;
            let row: Vec<u32> = (0..12).map(|x| cov[(y * 12 + x) as usize] as u32).collect();
            let grey = cov.iter().filter(|c| **c >= 40 && **c <= 215).count();
            let lit = cov.iter().filter(|c| **c > 0).count();
            let full = cov.iter().filter(|c| **c >= 250).count();
            eprintln!("w {w} at 12, row {y}: {row:?} | full {full}, grey {grey} of {lit} lit");
        }
    }
}

pub fn search_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let c = s * 0.5 - 0.5;
    let r_mid = (s * 0.25).round();
    let mut out = ring(c, c, r_mid, w, 64);
    let d = r_mid * 0.7071;
    let h0 = ((c + d) * 2.0).round() / 2.0;
    let h1 = (s - 1.5).max(h0 + 1.0);
    out.extend(stroke(&[(h0, h0), (h1, h1)], w));
    out
}

#[cfg(test)]
mod dev_tests {
    use super::*;
    use crate::base::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    #[test]
    fn the_drawn_for_twelve_icon_at_four_widths() {
        for &w in &[1.0f32, 1.25, 1.5, 2.0] {
            let cov = cover(&search_dev(12, w), 12);
            let y = 5u32;
            let row: Vec<u32> = (0..12).map(|x| cov[(y * 12 + x) as usize] as u32).collect();
            eprintln!("drawn for 12, width {w}, row {y}: {row:?}");
        }
    }
}
