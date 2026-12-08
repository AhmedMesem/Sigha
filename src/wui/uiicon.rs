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
    #[ignore = "writes the search icon sheet; run with --ignored when you want one"]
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
        // One fixed path, removed first: the writer never overwrites an
        // existing file, and a numbered name per run leaves a sheet nobody can
        // find and litter nobody removes.
        let _ = std::fs::remove_file("/downloads/uiicon-search.png");
        crate::png_write::save(&crate::pix::Pix::L8(img), "/downloads/uiicon-search.png")
            .expect("save");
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

}

// The four icons the rail and the tabs need besides the search one. Each is
// drawn for the size it is shown at: the box is the size in device pixels, the
// centre of the icon is the centre of the middle pixel (s * 0.5 - 0.5), and
// every edge is a whole or half pixel so a wall lands on a pixel centre rather
// than between two.

/// A page with the top right corner folded, so it reads as a document and not
/// as a plain box.
pub fn file_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let x0 = (s * 0.25).round() + 0.5;
    let x1 = s - x0;
    let y0 = (s * 0.125).round() + 0.5;
    let y1 = s - y0;
    let fold = (s * 0.25).round();
    let path = [
        (x0, y0),
        (x1 - fold, y0),
        (x1, y0 + fold),
        (x1, y1),
        (x0, y1),
        (x0, y0),
    ];
    stroke(&path, w)
}

/// Two squares, one inside the other: the shape a settings panel is drawn as.
pub fn box_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let x0 = (s * 0.1875).round() + 0.5;
    let x1 = s - x0;
    let mut out = stroke(&[(x0, x0), (x1, x0), (x1, x1), (x0, x1), (x0, x0)], w);
    let i0 = x0 + (s * 0.1875).round().max(2.0);
    let i1 = x1 - (s * 0.1875).round().max(2.0);
    if i1 > i0 {
        out.extend(stroke(&[(i0, i0), (i1, i0), (i1, i1), (i0, i1), (i0, i0)], w));
    }
    out
}

/// An arrow pointing left, for going back.
pub fn back_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let c = s * 0.5 - 0.5;
    let x0 = (s * 0.1875).round() + 0.5;
    let x1 = s - x0;
    let arm = (s * 0.3125).round();
    let mut out = stroke(&[(x0, c), (x1, c)], w);
    out.extend(stroke(&[(x0, c), (x0 + arm, c - arm)], w));
    out.extend(stroke(&[(x0, c), (x0 + arm, c + arm)], w));
    out
}

/// A cross, for closing a tab.
pub fn close_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let x0 = (s * 0.25).round() + 0.5;
    let x1 = s - x0;
    let mut out = stroke(&[(x0, x0), (x1, x1)], w);
    out.extend(stroke(&[(x1, x0), (x0, x1)], w));
    out
}

/// Three bars, the widest pair on top and a shorter one under them: the shape
/// the files view is drawn as.
pub fn bars_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let bar = (s * 0.125).round().max(1.0);
    let full = s - (s * 0.25).round() * 2.0;
    let short = full * 0.72;
    let x = (s * 0.25).round() + 0.5;
    let step = (s * 0.25).round();
    let y0 = s * 0.5 - 0.5 - step;
    let mut out = Vec::new();
    for (i, bw) in [full, full, short].iter().enumerate() {
        let y = y0 + i as f32 * step;
        out.extend(stroke(&[(x, y), (x + bw, y)], bar.max(w * 0.6)));
    }
    out
}

/// Two stacked bars, the short one above the long one: the shape the tabs view
/// is drawn as.
pub fn tabs_dev(dev: u32, _w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let xl = (s * 0.08).round();
    let xr = s - 1.0 - xl;
    let yt = (s * 0.42).round();
    let yb = s - 1.0;
    let r = (s * 0.12).round().max(1.0);
    let (x0, y0, x1, y1) = (xl + 0.5, yt + 0.5, xr + 0.5, yb + 0.5);
    // The card is filled, not outlined: a filled card under a filled tab reads
    // as one panel, and at 12 px an outline wall is a dotted edge on this
    // field. The walls still sit on pixel centres so the fill lands on whole
    // rows.
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let seg = 5;
    for (cx, cy, start) in
        [(x1 - r, y0 + r, -90.0f32), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)]
    {
        for i in 0..=seg {
            let a = (start + 90.0 * (i as f32) / (seg as f32)).to_radians();
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts.push(pts[0]);
    let mut out = vec![pts];
    // The tab sits above the card with one row of field between them, the way
    // the widget tree drew it. Two bars in its place would read as a menu.
    let tw = (s * 0.36).round().max(3.0);
    let tx0 = x0 + (s * 0.10).round();
    let tx1 = tx0 + tw;
    let ty = yt - (s * 0.26).round().max(3.0);
    out.push(vec![(tx0, ty + 0.5), (tx1, ty + 0.5), (tx1, y0 - 0.5), (tx0, y0 - 0.5)]);
    out
}

/// A ring: the shape settings is drawn as.
pub fn ring_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let c = s * 0.5 - 0.5;
    // 0.35 of the box is the width the bars occupy, so the ring carries the
    // same weight as the three glyphs it is drawn beside. It was 0.25, which
    // is a diameter of 8 at 16 and read underweight on the rail.
    let r_mid = s * 0.35;
    ring(c, c, r_mid, w, 64)
}

/// The four glyphs the rail shows, by index, drawn for a device size.
pub fn rail_dev(which: u8, dev: u32) -> Vec<Poly> {
    let w = stroke_for(dev);
    match which {
        0 => bars_dev(dev, w),
        1 => search_dev(dev, w),
        2 => tabs_dev(dev, w),
        _ => ring_dev(dev, w),
    }
}

/// The coverage of one of those glyphs at the size it will be shown at,
/// cached by glyph and device size. The geometry is already in device pixels,
/// so the scale is 1: the mask is the glyph drawn for that size, not a larger
/// one shrunk down.
pub fn mask_of(which: u8, dev: u32) -> std::rc::Rc<super::text::GlyphRaster> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<(u8, u32), std::rc::Rc<super::text::GlyphRaster>>> =
            RefCell::new(HashMap::new());
    }
    if let Some(r) = CACHE.with(|c| c.borrow().get(&(which, dev)).cloned()) {
        return r;
    }
    let polys = rail_dev(which, dev);
    let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
    let edges = crate::base::raster::poly_edges(&refs, 1.0, 0.0, 0.0);
    let cov = crate::base::raster::fill_edges(&edges, dev, dev, 0.0, 0.0);
    let r = std::rc::Rc::new(super::text::GlyphRaster {
        w: dev,
        h: dev,
        cov,
        x_off: 0.0,
        y_off: 0.0,
    });
    CACHE.with(|c| c.borrow_mut().insert((which, dev), r.clone()));
    r
}

#[cfg(test)]
mod four_tests {
    use super::*;
    use crate::base::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    fn row(polys: &[Poly], dev: u32, y: u32) -> Vec<u32> {
        let cov = cover(polys, dev);
        (0..dev).map(|x| cov[(y * dev + x) as usize] as u32).collect()
    }

    /// A sheet with the four icons at the three sizes they ship at, one pixel
    /// for one pixel, on the colour the rail is drawn on. Nothing is enlarged:
    /// the claim is about how these read at the size they are shown at, and an
    /// enlarged copy would be a different claim.
    #[test]
    #[ignore = "writes the four icon sheet; run with --ignored when you want one"]
    fn write_the_four_icon_sheet() {
        let bg = [0x22u8, 0x1a, 0x28];
        let fg = [0xdc, 0xd4, 0xe4];
        let sizes = [12u32, 16, 24];
        let gap = 8u32;
        let cell_w: u32 = sizes.iter().map(|s| s + gap).sum::<u32>() + gap;
        let cell_h: u32 = sizes.iter().max().copied().unwrap_or(24) + gap;
        let w = cell_w + gap;
        let h = 4 * cell_h + gap;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            buf[i * 4] = bg[0];
            buf[i * 4 + 1] = bg[1];
            buf[i * 4 + 2] = bg[2];
            buf[i * 4 + 3] = 255;
        }
        let icons: [fn(u32, f32) -> Vec<Poly>; 4] = [file_dev, box_dev, back_dev, close_dev];
        for (r, f) in icons.iter().enumerate() {
            let mut x = gap;
            for &dev in &sizes {
                let cov = cover(&f(dev, stroke_for(dev)), dev);
                let y0 = gap + r as u32 * cell_h;
                for y in 0..dev {
                    for px in 0..dev {
                        let a = cov[(y * dev + px) as usize] as u32;
                        if a == 0 {
                            continue;
                        }
                        let i = (((y0 + y) * w) + x + px) as usize;
                        for c in 0..3 {
                            let mixed = (fg[c] as u32 * a + bg[c] as u32 * (255 - a)) / 255;
                            buf[i * 4 + c] = mixed as u8;
                        }
                    }
                }
                x += dev + gap;
            }
        }
        let pix = crate::pix::Rgba8::from_raw(w, h, buf).expect("a full buffer");
        // One fixed path, removed first: the writer never overwrites an
        // existing file, and a numbered name per run leaves a sheet nobody can
        // find and litter nobody removes.
        let _ = std::fs::remove_file("/downloads/uiicon-four.png");
        crate::imgconv::save_pix(&crate::pix::Pix::Rgba8(pix), "/downloads/uiicon-four.png")
            .expect("sheet written");
    }

    /// The bar's four as the sheet writer draws them: three bars, the
    /// magnifier, two bars and a ring, at the three sizes they ship at, one
    /// pixel for one pixel on the rail colour.
    #[test]
    #[ignore = "writes the bar icon sheet; run with --ignored when you want one"]
    fn write_the_bar_icon_sheet() {
        let bg = [0x22u8, 0x1a, 0x28];
        let fg = [0xdc, 0xd4, 0xe4];
        let sizes = [12u32, 16, 24];
        let gap = 8u32;
        let w = sizes.iter().map(|s| s + gap).sum::<u32>() + gap;
        let cell_h = 24 + gap;
        let h = 4 * cell_h + gap;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            buf[i * 4] = bg[0];
            buf[i * 4 + 1] = bg[1];
            buf[i * 4 + 2] = bg[2];
            buf[i * 4 + 3] = 255;
        }
        let icons: [fn(u32, f32) -> Vec<Poly>; 4] =
            [bars_dev, |d, w| search_dev(d, w), tabs_dev, ring_dev];
        for (r, f) in icons.iter().enumerate() {
            let mut x = gap;
            for &dev in &sizes {
                let cov = cover(&f(dev, stroke_for(dev)), dev);
                let y0 = gap + r as u32 * cell_h;
                for y in 0..dev {
                    for px in 0..dev {
                        let a = cov[(y * dev + px) as usize] as u32;
                        if a == 0 {
                            continue;
                        }
                        let i = (((y0 + y) * w) + x + px) as usize;
                        for c in 0..3 {
                            let mixed = (fg[c] as u32 * a + bg[c] as u32 * (255 - a)) / 255;
                            buf[i * 4 + c] = mixed as u8;
                        }
                    }
                }
                x += dev + gap;
            }
        }
        let pix = crate::pix::Rgba8::from_raw(w, h, buf).expect("a full buffer");
        // One fixed path, removed first: the writer never overwrites an
        // existing file, and a numbered name per run leaves a sheet nobody can
        // find and litter nobody removes.
        let _ = std::fs::remove_file("/downloads/uiicon-bar.png");
        crate::imgconv::save_pix(&crate::pix::Pix::Rgba8(pix), "/downloads/uiicon-bar.png")
            .expect("sheet written");
    }

}

#[cfg(test)]
mod rail_mask_tests {
    use super::*;

    // The rail draws these through the mask, so the mask is what a person sees.
    // A glyph drawn for the wrong size still has ink, so the size of the mask
    // is checked as well as its ink: at 12 the glyph is 12 device pixels, not a
    // 16 one scaled down.
    #[test]
    fn the_rail_mask_is_the_glyph_drawn_for_that_size() {
        for dev in [12u32, 16, 24] {
            for which in 0u8..4 {
                let m = mask_of(which, dev);
                assert_eq!((m.w, m.h), (dev, dev), "glyph {which} at {dev}");
                let ink: u32 = m.cov.iter().map(|c| *c as u32).sum();
                assert!(ink > 0, "glyph {which} at {dev} has no coverage");
            }
        }
    }

    #[test]
    fn the_settings_ring_is_not_heavier_than_the_bars() {
        let dev = 16u32;
        let ring_ink: u32 = mask_of(3, dev).cov.iter().map(|c| *c as u32).sum();
        let bars_ink: u32 = mask_of(0, dev).cov.iter().map(|c| *c as u32).sum();
        assert!(ring_ink < bars_ink, "ring {ring_ink} bars {bars_ink}");
    }
}
