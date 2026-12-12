use fileconv::base::scale::{Scale, Step};
use crate::theme::Rgba;

/// The icon design grid, in points: the box every icon's geometry is drawn in.
pub const GRID: f32 = Step::Medium.points();

/// The raster size in device pixels for an icon asked for as a step.
///
/// The one place an icon size becomes pixels, so a window that moves to another
/// display asks again and gets a different raster instead of the old one
/// stretched across it.
pub fn dev_px(step: Step, scale: Scale) -> u32 {
    let dev = step.whole(scale);
    if dev < 1 { 1 } else { dev as u32 }
}

/// The stroke width for an icon drawn at `dev` device pixels.
///
/// One rule for every icon at every size, and always a whole number of pixels:
/// the grid is 16, so the stroke is the drawn size over the grid, rounded, and
/// never below one. 12 and 16 take one pixel, 24 takes two, 48 takes three.
///
/// It used to be three constants chosen by thresholds, 1.25 at 12, 1.5 at 16
/// and 2.0 at 24. A 1.25 pixel stroke cannot land on a pixel: every edge is
/// covered by a fraction of itself, which is why the twelve pixel shapes were
/// lumpy rather than thin.
pub fn stroke_for(dev: u32) -> f32 {
    (dev as f32 / GRID).round().max(1.0)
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
    search_w(stroke_for(GRID as u32))
}

pub fn search_w(w: f32) -> Vec<Poly> {
    let mut out = ring(6.75, 6.75, 4.0, w, 48);
    out.extend(stroke(&[(9.75, 9.75), (13.25, 13.25)], w));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sigha_raster::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let k = dev as f32 / GRID;
        let edges = poly_edges(&refs, k, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    fn mark_cover(dev: u32) -> Vec<u8> {
        let polys = mark_dev(dev);
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
    }

    #[test]
    fn the_mark_keeps_its_own_purple_on_every_dark_surface() {
        use crate::theme::{BG_BASE, BG_CANVAS, BG_RAISED, BG_SIDEBAR, BG_SUNKEN};
        for bg in [BG_SUNKEN, BG_BASE, BG_SIDEBAR, BG_CANVAS, BG_RAISED] {
            assert_eq!(mark_fill(bg), MARK_FILL, "the agreed purple on {:?}", bg);
            assert!(
                contrast(MARK_FILL, bg) >= MARK_MIN_CONTRAST,
                "{:?} is {:.2}:1",
                bg,
                contrast(MARK_FILL, bg)
            );
        }
    }

    #[test]
    fn a_light_ground_darkens_the_mark_to_the_floor_and_no_further() {
        let bar: Rgba = [0xF4, 0xF1, 0xF8, 0xFF];
        assert!(contrast(MARK_FILL, bar) < MARK_MIN_CONTRAST, "the purple alone is {:.2}:1 on the light bar", contrast(MARK_FILL, bar));
        let fill = mark_fill(bar);
        assert_eq!(fill, [141, 131, 201, 0xFF]);
        assert!(contrast(fill, bar) >= MARK_MIN_CONTRAST, "{:.3}:1", contrast(fill, bar));
        assert!(
            contrast(fill, bar) < MARK_MIN_CONTRAST + 0.1,
            "no darker than the floor: {:.3}:1",
            contrast(fill, bar)
        );
    }

    #[test]
    fn the_mark_clears_three_to_one_on_any_ground() {
        let steps = [0u8, 32, 64, 85, 96, 128, 192, 240, 255];
        let mut worst = f32::MAX;
        let mut worst_ground = [0u8; 4];
        for r in steps {
            for g in steps {
                for b in steps {
                    let ground = [r, g, b, 0xFF];
                    let c = contrast(mark_fill(ground), ground);
                    assert!(c >= MARK_MIN_CONTRAST, "{:?} falls to {:.3}:1", ground, c);
                    if c < worst {
                        worst = c;
                        worst_ground = ground;
                    }
                }
            }
        }
        assert!(
            worst < MARK_MIN_CONTRAST + 0.1,
            "the rule never overshoots the floor: worst {:?} at {:.3}:1",
            worst_ground,
            worst
        );
    }

    /// The mark at the four sizes the bar and the sheets are judged at, each on
    /// the dark and the light ground, at 1x and 8x, so the gap and the stem can
    /// be counted in pixels rather than argued about.
    #[test]
    #[ignore = "writes the bar icon sheet; run with --ignored when you want one"]
    fn write_the_mark_sheet() {
        let sizes = [16u32, 20, 24, 32];
        let zoom = 8u32;
        let gap = 8u32;
        let pad = 8u32;
        let cell_w: u32 = sizes.iter().map(|d| d + gap + d * zoom + gap).sum();
        let row_h = sizes.iter().map(|d| d * zoom).max().unwrap() + 2 * gap;
        let w = cell_w + 2 * pad;
        let h = 2 * row_h + 2 * pad;
        let mut buf = vec![0u8; (w * h * 3) as usize];
        let grounds = [(20u8, 20u8, 20u8), (240u8, 240u8, 240u8)];
        for (row, ground) in grounds.iter().enumerate() {
            let fill = mark_fill([ground.0, ground.1, ground.2, 0xFF]);
            for y in 0..row_h {
                for x in 0..cell_w {
                    let px = pad + x;
                    let py = pad + row as u32 * row_h + y;
                    let i = ((py * w + px) * 3) as usize;
                    buf[i] = ground.0;
                    buf[i + 1] = ground.1;
                    buf[i + 2] = ground.2;
                }
            }
            let mut ox = pad;
            for &dev in &sizes {
                let cov = mark_cover(dev);
                let oy = pad + row as u32 * row_h + gap;
                for y in 0..dev {
                    for x in 0..dev {
                        let a = cov[(y * dev + x) as usize] as u32;
                        let i = (((oy + y) * w + ox + x) * 3) as usize;
                        for c in 0..3 {
                            let g = match c {
                                0 => ground.0 as u32,
                                1 => ground.1 as u32,
                                _ => ground.2 as u32,
                            };
                            let m = fill[c] as u32;
                            buf[i + c] = ((g * (255 - a) + m * a) / 255) as u8;
                        }
                    }
                }
                let zx = ox + dev + gap;
                for y in 0..dev * zoom {
                    for x in 0..dev * zoom {
                        let a = cov[((y / zoom) * dev + x / zoom) as usize] as u32;
                        let i = (((oy + y) * w + zx + x) * 3) as usize;
                        for c in 0..3 {
                            let g = match c {
                                0 => ground.0 as u32,
                                1 => ground.1 as u32,
                                _ => ground.2 as u32,
                            };
                            let m = fill[c] as u32;
                            buf[i + c] = ((g * (255 - a) + m * a) / 255) as u8;
                        }
                    }
                }
                ox += dev + gap + dev * zoom + gap;
            }
        }
        let img = fileconv::pix::Rgb8::from_raw(w, h, buf).expect("sheet");
        let _ = std::fs::remove_file("/downloads/shots/logo-sheet.png");
        fileconv::png_write::save(&fileconv::pix::Pix::Rgb8(img), "/downloads/shots/logo-sheet.png")
            .expect("save");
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
        let img = fileconv::pix::L8::from_raw(w, h, sheet).expect("sheet");
        // One fixed path, removed first: the writer never overwrites an
        // existing file, and a numbered name per run leaves a sheet nobody can
        // find and litter nobody removes.
        let _ = std::fs::remove_file("/downloads/uiicon-search.png");
        fileconv::png_write::save(&fileconv::pix::Pix::L8(img), "/downloads/uiicon-search.png")
            .expect("save");
    }
}

pub fn search_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    let c = s * 0.5 - 0.5;
    let r_mid = (s * 0.25).round();
    let mut out = ring(c, c, r_mid, w, 64);
    // The diagonal of a square of side `r_mid`: `1/sqrt(2)` and not a decimal
    // that stops five digits short of it.
    let d = r_mid * std::f32::consts::FRAC_1_SQRT_2;
    let h0 = ((c + d) * 2.0).round() / 2.0;
    let h1 = (s - 1.5).max(h0 + 1.0);
    out.extend(stroke(&[(h0, h0), (h1, h1)], w));
    out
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

/// The mark's own purple, agreed with the owner. It is the answer on every
/// ground where it already clears the 3:1 a graphical object needs, and it is
/// never mixed with the accent: the mark does not take its colour from the
/// accent, which is what leaves the accent the owner's to choose.
pub const MARK_FILL: Rgba = [0xA5, 0x99, 0xE9, 0xFF];

/// The contrast a graphical object needs against the surface it sits on.
pub const MARK_MIN_CONTRAST: f32 = 3.0;

fn srgb_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    sigha_guardmax::note(sigha_guardmax::UIICON_SRGB_FORWARD, (v * 1_000_000.0) as u64);
    if v <= 0.040_45 {
        sigha_base::law!(limits, unclassified);
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    sigha_guardmax::note(sigha_guardmax::UIICON_SRGB_INVERSE, (v * 1_000_000.0) as u64);
    let s = if v <= 0.003_130_8 {
        sigha_base::law!(limits, unclassified);
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).floor().clamp(0.0, 255.0) as u8
}

/// The same conversion rounded the other way, for a fill that has to land above
/// a luminance rather than below one. Flooring a fill that must be lighter
/// would put it back under the floor it was computed to clear.
fn linear_srgb_up(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).ceil().clamp(0.0, 255.0) as u8
}

/// Relative luminance: the quantity contrast is defined on.
pub fn luminance(c: Rgba) -> f32 {
    0.2126 * srgb_linear(c[0]) + 0.7152 * srgb_linear(c[1]) + 0.0722 * srgb_linear(c[2])
}

pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The fill the mark is drawn with on this ground.
///
/// The agreed purple is the default and it is used unchanged wherever it
/// already clears 3:1, which is every dark surface the window has. A light
/// ground cannot carry it: against a near-white bar it falls to 2.25:1, under
/// the floor. There the fill is the same purple moved to the nearest luminance
/// the floor allows, which is the highest one below the ground:
/// (ground luminance + 0.05) / 3 - 0.05. Scaling the linear channels lands on
/// that luminance exactly and leaves the hue alone, and rounding down can only
/// make it darker, so the result never slips back under the floor.
///
/// A mid ground is the one case that cannot be met from below: at a ground
/// luminance just under a tenth, nothing darker than the ground reaches 3:1,
/// and the fill goes over it instead, by mixing the same purple toward white
/// in linear light. That band is narrow, but it is the band a background image
/// behind the bar would land in.
///
/// It is one rule rather than a second constant so that a ground neither of us
/// has thought of yet, a light theme, a print ground, a picture behind the bar,
/// is handled by the same code instead of by somebody remembering to switch.
pub fn mark_fill(ground: Rgba) -> Rgba {
    sigha_guardmax::note(
        sigha_guardmax::UIICON_CONTRAST,
        (contrast(MARK_FILL, ground) * 1000.0) as u64,
    );
    if contrast(MARK_FILL, ground) >= MARK_MIN_CONTRAST {
        sigha_base::law!(limits, unclassified);
        return MARK_FILL;
    }
    let lp = luminance(MARK_FILL);
    let lg = luminance(ground);
    let darker = (lg + 0.05) / MARK_MIN_CONTRAST - 0.05;
    if darker >= 0.0 {
        let k = darker / lp;
        return [
            linear_srgb(srgb_linear(MARK_FILL[0]) * k),
            linear_srgb(srgb_linear(MARK_FILL[1]) * k),
            linear_srgb(srgb_linear(MARK_FILL[2]) * k),
            MARK_FILL[3],
        ];
    }
    let lighter = MARK_MIN_CONTRAST * (lg + 0.05) - 0.05;
    let t = ((lighter - lp) / (1.0 - lp)).clamp(0.0, 1.0);
    let to_white = |c: u8| linear_srgb_up(srgb_linear(c) + (1.0 - srgb_linear(c)) * t);
    [
        to_white(MARK_FILL[0]),
        to_white(MARK_FILL[1]),
        to_white(MARK_FILL[2]),
        MARK_FILL[3],
    ]
}

/// The program's own mark: an arch over a stem, drawn for the size it is shown
/// at rather than scaled from a bitmap. The 256 canvas it was drawn on gives
/// the proportions: the arch is an annulus of outer radius 91.7 and inner 44.0
/// centred at (127.5, 115.7) with its legs cut by a chamfer, and the stem runs
/// from y=179 to y=231, widest 75 at y=223 with a curved bottom.
///
/// Below 24 device pixels the mark is not the same shape made smaller. The gap
/// between the arch and the stem is 31 of 256, which is under two pixels at 16,
/// and antialiasing closes it from both sides until the two parts read as one
/// blob. So the small form widens the gap to three pixels and grows the stem,
/// which is what every icon family does and what a straight scale cannot do.
pub fn mark_dev(dev: u32) -> Vec<Poly> {
    let s = dev as f32;
    let q = |v: f32| (v * 2.0).round() / 2.0;
    let small = dev < 24;
    let k = s / 256.0;

    // The arch. Its legs stop above the stem, and the gap between them is the
    // number that decides whether the mark survives the size.
    let cx = q(s * 0.5 - 0.5);
    let cy = if small { q(s * 0.34) } else { q(115.7 * k) };
    let ro = if small { q(s * 0.36) } else { q(91.7 * k) };
    let ri = if small {
        q((ro - (s * 0.14).round().max(2.0)).max(ro * 0.45))
    } else {
        q(44.0 * k)
    };
    let gap = if small { 3.0 } else { (31.0 * k).max(1.0) };

    // The stem, measured up from the bottom margin so its curve keeps its room.
    let bot = q(s - s * 0.09);
    let stem_h = if small {
        (s * 0.36).round().max(5.0)
    } else {
        (52.0 * k).round().max(3.0)
    };
    let top = q(bot - stem_h);
    let wt = q(if small { s * 0.22 } else { 44.0 * k });
    let wb = q(if small { s * 0.34 } else { 75.0 * k });

    // The arch's feet sit one gap above the stem's top.
    let foot = q(top - gap);
    let chamfer = q((foot - s * 0.06).max(cy + 1.0));

    let n = 48;
    let mut arch: Poly = Vec::new();
    for i in 0..=n {
        let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / n as f32;
        let (x, y) = (cx + a.cos() * ro, cy + a.sin() * ro);
        if y <= foot {
            arch.push((q(x), q(y)));
        }
    }
    arch.push((q(cx + ro), foot));
    arch.push((q(cx + ri), chamfer));
    for i in (0..=n).rev() {
        let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / n as f32;
        let (x, y) = (cx + a.cos() * ri, cy + a.sin() * ri);
        if y <= chamfer {
            arch.push((q(x), q(y)));
        }
    }
    arch.push((q(cx - ri), chamfer));
    arch.push((q(cx - ro), foot));

    // The stem: straight sides, a bottom that curves under rather than a box.
    let r = q((wb * 0.22).max(1.0));
    let mut stem: Poly = vec![(q(cx - wt * 0.5), top), (q(cx + wt * 0.5), top)];
    stem.push((q(cx + wb * 0.5), q(bot - r)));
    for i in 0..=12 {
        let a = std::f32::consts::PI * i as f32 / 12.0;
        stem.push((q(cx + a.cos() * wb * 0.5), q(bot - r + a.sin() * r)));
    }
    stem.push((q(cx - wb * 0.5), q(bot - r)));

    vec![arch, stem]
}

/// Three bars, the widest pair on top and a shorter one under them: the shape
/// the files view is drawn as.
pub fn bars_dev(dev: u32, w: f32) -> Vec<Poly> {
    let s = dev as f32;
    // One stroke thick, like every other line in the set: at 12 that is a
    // single row per bar with two rows of field between them, which is what
    // makes three bars read as three at the smallest size. It used to be a
    // thickness of its own, 2 at 12, so the bars filled five of the nine rows
    // they sat in and the gaps came out uneven.
    let bar = w;
    let full = s - (s * 0.125).round() * 2.0;
    let short = full * 0.72;
    let x = (s * 0.125).round() + 0.5;
    let step = (s * 0.25).round();
    let y0 = s * 0.5 - 0.5 - step;
    let mut out = Vec::new();
    for (i, bw) in [full, full, short].iter().enumerate() {
        let y = y0 + i as f32 * step;
        out.extend(stroke(&[(x, y), (x + bw, y)], bar));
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
    // A closed shape reads heavier than three open lines at the same ink, so
    // the ring is drawn smaller than the box: 0.30 of it, which keeps its ink
    // under the bars' now that both are one whole pixel thick. It was 0.25,
    // which is a diameter of 8 at 16 and read underweight, then 0.35, which
    // read over it once the stroke stopped being a fraction.
    let r_mid = s * 0.30;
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
    let edges = sigha_raster::raster::poly_edges(&refs, 1.0, 0.0, 0.0);
    let cov = sigha_raster::raster::fill_edges(&edges, dev, dev, 0.0, 0.0);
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
    use sigha_raster::raster::{fill_edges, poly_edges};

    fn cover(polys: &[Poly], dev: u32) -> Vec<u8> {
        let refs: Vec<&[(f32, f32)]> = polys.iter().map(|p| p.as_slice()).collect();
        let edges = poly_edges(&refs, 1.0, 0.0, 0.0);
        fill_edges(&edges, dev, dev, 0.0, 0.0)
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
        let pix = fileconv::pix::Rgba8::from_raw(w, h, buf).expect("a full buffer");
        // One fixed path, removed first: the writer never overwrites an
        // existing file, and a numbered name per run leaves a sheet nobody can
        // find and litter nobody removes.
        let _ = std::fs::remove_file("/downloads/uiicon-four.png");
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(pix), "/downloads/uiicon-four.png")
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
        let pix = fileconv::pix::Rgba8::from_raw(w, h, buf).expect("a full buffer");
        // One fixed path, removed first: the writer never overwrites an
        // existing file, and a numbered name per run leaves a sheet nobody can
        // find and litter nobody removes.
        let _ = std::fs::remove_file("/downloads/uiicon-bar.png");
        fileconv::imgconv::save_pix(&fileconv::pix::Pix::Rgba8(pix), "/downloads/uiicon-bar.png")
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

#[cfg(test)]
mod scale_tests {
    use super::{dev_px, stroke_for, GRID};
    use fileconv::base::scale::{Scale, Step};

    #[test]
    fn an_icon_size_is_a_step_and_the_stroke_follows_the_drawn_size() {
        let one = Scale::new(1.0).unwrap_or(Scale::ONE);
        let half = Scale::new(1.5).unwrap_or(Scale::ONE);
        assert_eq!(dev_px(Step::Base, one), 12);
        assert_eq!(dev_px(Step::Medium, one), 16);
        assert_eq!(dev_px(Step::Medium, half), 24);
        assert_eq!(dev_px(Step::XXLarge, one), 48);
        // One rule, read from the raster the scale produced rather than from the
        // step: the same Medium icon takes one pixel at 1.0 and two at 1.5.
        assert_eq!(stroke_for(dev_px(Step::Base, one)), 1.0);
        assert_eq!(stroke_for(dev_px(Step::Medium, one)), 1.0);
        assert_eq!(stroke_for(dev_px(Step::Medium, half)), 2.0);
        assert_eq!(stroke_for(dev_px(Step::XXLarge, one)), 3.0);
        assert_eq!(GRID, 16.0);
    }

    // The one thing the stroke must never be is a fraction: a width that does
    // not land on a pixel is covered by a fraction of itself on every edge.
    #[test]
    fn every_stroke_is_a_whole_number_of_pixels_and_never_zero() {
        for dev in 1..=96u32 {
            let w = stroke_for(dev);
            assert!(w >= 1.0, "a {dev} pixel icon asked for a {w} pixel stroke");
            assert_eq!(w, w.round(), "a {dev} pixel icon asked for a {w} pixel stroke");
        }
    }
}
