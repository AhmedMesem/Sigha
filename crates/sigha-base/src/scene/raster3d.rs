//! Triangles in clip space to pixels, with a depth buffer.
//!
//! The scan follows the same rule as the two-dimensional rasterizer in
//! `crate::raster`: an edge function per side, a top-left rule so that a pixel
//! centre exactly on a shared edge belongs to one triangle and not to both, and
//! barycentric weights that sum to one. What is different here is that the
//! vertices arrive after a projection, so the triangle is cut against the near
//! plane first (`clip_near`) and the divide happens per vertex, and that every
//! pixel carries a depth it must beat before it is written.
//!
//! Facing is decided once, in screen space, by the sign of the same twice-area
//! the edge functions are built from: a triangle whose vertices run the other
//! way round is turned away from the camera and is not drawn at all.

use super::frame::{Frame, Stats};
use super::mat::Vec4;

/// A vertex after the divide and the viewport transform.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    x: f64,
    y: f64,
    z: f64,
}

/// Below this width in front of the camera a vertex has no place on screen, so
/// clipping stops just short of zero rather than at it.
pub const NEAR_W: f64 = 1e-6;

/// Cuts a convex polygon in clip space against the near plane.
///
/// A triangle with any part in front of the camera keeps the part that is in
/// front: the crossing vertices are found by interpolation in homogeneous
/// space, which is where a straight line is straight, and the result is a
/// triangle or a quadrilateral. Everything behind the camera is dropped, which
/// is the only case that has to be handled separately: the divide would
/// otherwise put a point behind the eye on the wrong side of the frame.
pub fn clip_near(poly: &[Vec4]) -> Vec<Vec4> {
    let mut out: Vec<Vec4> = Vec::with_capacity(poly.len() + 1);
    let n = poly.len();
    if n < 3 {
        return out;
    }
    for i in 0..n {
        let cur = match poly.get(i) {
            Some(v) => *v,
            None => return out,
        };
        let next = match poly.get((i + 1) % n) {
            Some(v) => *v,
            None => return out,
        };
        let cur_in = cur.w > NEAR_W;
        let next_in = next.w > NEAR_W;
        if cur_in {
            out.push(cur);
        }
        if cur_in != next_in {
            let denom = cur.w - next.w;
            if denom.abs() > 0.0 {
                let t = (cur.w - NEAR_W) / denom;
                let hit = Vec4::lerp(cur, next, t);
                out.push(Vec4::new(hit.x, hit.y, hit.z, NEAR_W));
            }
        }
    }
    out
}

fn to_screen(v: Vec4, width: u32, height: u32) -> Option<Screen> {
    let ndc = v.divide()?;
    if !ndc.is_finite() {
        return None;
    }
    let w = width as f64;
    let h = height as f64;
    Some(Screen { x: (ndc.x * 0.5 + 0.5) * w, y: (1.0 - (ndc.y * 0.5 + 0.5)) * h, z: ndc.z })
}

/// Draws a convex polygon, given in clip space, in one flat colour.
pub fn fill(frame: &mut Frame, poly: &[Vec4], color: [u8; 3], stats: &mut Stats) {
    let mut pts: Vec<Screen> = Vec::with_capacity(poly.len());
    for v in poly {
        match to_screen(*v, frame.width(), frame.height()) {
            Some(s) => pts.push(s),
            None => return,
        }
    }
    let Some(first) = pts.first().copied() else {
        return;
    };
    let count = pts.len();
    for i in 1..count.saturating_sub(1) {
        let (Some(b), Some(c)) = (pts.get(i).copied(), pts.get(i + 1).copied()) else {
            continue;
        };
        stats.triangles += 1;
        triangle(frame, first, b, c, color, stats);
    }
}

fn triangle(frame: &mut Frame, a: Screen, b: Screen, c: Screen, color: [u8; 3], stats: &mut Stats) {
    let twice_area = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if !twice_area.is_finite() || twice_area.abs() < 1e-12 {
        stats.degenerate += 1;
        return;
    }
    // The projection flips nothing, but the viewport does: y runs down the
    // frame. A face turned towards the camera therefore comes out with a
    // negative twice-area, and one turned away with a positive one.
    if twice_area >= 0.0 {
        stats.culled += 1;
        return;
    }
    stats.drawn += 1;
    let (p0, p1, p2) = (a, c, b);
    let inv_d = 1.0 / twice_area.abs();

    // Edge functions as barycentric weights that sum to one, with the same
    // top-left rule as the two-dimensional rasterizer.
    let e0 = |px: f64, py: f64| ((p1.y - p2.y) * (px - p2.x) + (p2.x - p1.x) * (py - p2.y)) * inv_d;
    let e1 = |px: f64, py: f64| ((p2.y - p0.y) * (px - p2.x) + (p0.x - p2.x) * (py - p2.y)) * inv_d;
    let e2 = |px: f64, py: f64| ((p0.y - p1.y) * (px - p1.x) + (p1.x - p0.x) * (py - p1.y)) * inv_d;
    let tl = |ax: f64, ay: f64, bx: f64, by: f64| {
        let (dx, dy) = (bx - ax, by - ay);
        dy < 0.0 || (dy == 0.0 && dx > 0.0)
    };
    let tl0 = tl(p1.x, p1.y, p2.x, p2.y);
    let tl1 = tl(p2.x, p2.y, p0.x, p0.y);
    let tl2 = tl(p0.x, p0.y, p1.x, p1.y);

    let x_lo = p0.x.min(p1.x).min(p2.x).floor().max(0.0) as i64;
    let x_hi = p0.x.max(p1.x).max(p2.x).ceil().min(frame.width() as f64) as i64;
    let y_lo = p0.y.min(p1.y).min(p2.y).floor().max(0.0) as i64;
    let y_hi = p0.y.max(p1.y).max(p2.y).ceil().min(frame.height() as f64) as i64;

    for y in y_lo..y_hi {
        let py = y as f64 + 0.5;
        for x in x_lo..x_hi {
            let px = x as f64 + 0.5;
            let w0 = e0(px, py);
            let w1 = e1(px, py);
            let w2 = e2(px, py);
            let inside = (w0 > 0.0 || (w0 == 0.0 && tl0))
                && (w1 > 0.0 || (w1 == 0.0 && tl1))
                && (w2 > 0.0 || (w2 == 0.0 && tl2));
            if !inside {
                continue;
            }
            // Depth after the divide is affine in screen space, so the weights
            // interpolate it exactly; this is the one attribute that does not
            // need the perspective correction a colour or a normal would.
            let z = w0 * p0.z + w1 * p1.z + w2 * p2.z;
            if frame.plot(x as u32, y as u32, z, color) {
                stats.pixels += 1;
            } else {
                stats.hidden += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(x: f64, y: f64, z: f64) -> Vec4 {
        Vec4::new(x, y, z, 1.0)
    }

    #[test]
    fn a_triangle_facing_the_camera_covers_its_middle_and_a_turned_one_does_not() {
        // Front: counter-clockwise in NDC, which the viewport turns into a
        // negative twice-area.
        let mut stats = Stats::default();
        let mut f = Frame::new(16, 16, [0, 0, 0]);
        f.reset();
        fill(&mut f, &[clip(-0.8, -0.8, 0.0), clip(0.8, -0.8, 0.0), clip(0.0, 0.8, 0.0)], [255, 0, 0], &mut stats);
        assert_eq!(stats.drawn, 1);
        assert!(f.covered() > 20, "a triangle this size covers more than a few pixels: {}", f.covered());
        assert_eq!(f.pixel(8, 8), Some([255, 0, 0]), "the middle of the frame is inside");

        // The same triangle with two vertices swapped is turned away.
        let mut stats = Stats::default();
        let mut g = Frame::new(16, 16, [0, 0, 0]);
        g.reset();
        fill(&mut g, &[clip(-0.8, -0.8, 0.0), clip(0.0, 0.8, 0.0), clip(0.8, -0.8, 0.0)], [255, 0, 0], &mut stats);
        assert_eq!(stats.culled, 1);
        assert_eq!(g.covered(), 0, "a face turned away draws nothing");
    }

    #[test]
    fn a_nearer_triangle_wins_the_pixels_it_shares() {
        let mut f = Frame::new(16, 16, [0, 0, 0]);
        f.reset();
        let mut stats = Stats::default();
        // The near one first, so the far one has to be turned away from pixels
        // that are already nearer than it is.
        fill(&mut f, &[clip(-0.9, -0.9, -0.5), clip(0.9, -0.9, -0.5), clip(0.0, 0.9, -0.5)], [200, 100, 50], &mut stats);
        fill(&mut f, &[clip(-0.9, -0.9, 0.5), clip(0.9, -0.9, 0.5), clip(0.0, 0.9, 0.5)], [10, 20, 30], &mut stats);
        assert_eq!(f.pixel(8, 8), Some([200, 100, 50]), "the nearer one is what a person sees");
        assert!(stats.hidden > 0, "and the farther one lost pixels to it");
        let z = f.depth_at(8, 8).expect("inside the frame");
        assert!((z - -0.5).abs() < 1e-12, "the depth kept is the nearer one's: {z}");
    }

    #[test]
    fn a_triangle_crossing_the_near_plane_keeps_the_part_in_front() {
        let behind = Vec4::new(0.0, 0.0, 0.0, -1.0);
        let a = Vec4::new(-1.0, -1.0, 0.0, 1.0);
        let b = Vec4::new(1.0, -1.0, 0.0, 1.0);
        let cut = clip_near(&[behind, a, b]);
        assert_eq!(cut.len(), 4, "one vertex behind the camera leaves a quadrilateral");
        assert!(cut.iter().all(|v| v.w >= NEAR_W), "and everything left is in front of it");

        let none = clip_near(&[behind, Vec4::new(0.0, 0.0, 0.0, -2.0), Vec4::new(0.0, 0.0, 0.0, -3.0)]);
        assert!(none.is_empty(), "a triangle entirely behind the camera is gone");

        let whole = clip_near(&[a, b, clip(0.0, 1.0, 0.0)]);
        assert_eq!(whole.len(), 3, "a triangle entirely in front is untouched");
    }

    #[test]
    fn a_vertex_with_no_width_on_screen_is_not_drawn() {
        let mut f = Frame::new(8, 8, [0, 0, 0]);
        f.reset();
        let mut stats = Stats::default();
        fill(&mut f, &[Vec4::new(0.0, 0.0, 0.0, 0.0), clip(0.5, 0.5, 0.0), clip(-0.5, 0.5, 0.0)], [1, 2, 3], &mut stats);
        assert_eq!(stats.triangles, 0, "nothing to divide by, nothing to draw");
        assert_eq!(f.covered(), 0);
    }
}
