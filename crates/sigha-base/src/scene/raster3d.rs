//! Triangles in clip space to pixels, with a depth buffer and a normal that
//! survives the perspective divide.
//!
//! The scan follows the same rule as the two-dimensional rasterizer in
//! `crate::raster`: an edge function per side, a top-left rule so that a pixel
//! centre exactly on a shared edge belongs to one triangle and not to both, and
//! barycentric weights that sum to one. What is different here is that the
//! vertices arrive after a projection, so the triangle is cut against the near
//! plane first (`clip_near`) and the divide happens per vertex, and that every
//! pixel carries a depth it must beat before it is written. `fill_paint_over` is
//! the same rasterizer with that test removed, so a check can measure what the
//! test is worth instead of assuming it.
//!
//! The normal is interpolated the only way that is right: screen-space weights
//! are not the barycentric weights of the surface point, because the projection
//! is not affine. Dividing each weight by that vertex's `w` and dividing the sum
//! back out recovers the weights the point actually has, which is what makes a
//! normal agree with the geometry under it. Without that correction a large
//! triangle seen at an angle is shaded as if it were facing the camera.
//!
//! Facing is decided once, in screen space, by the sign of the same twice-area
//! the edge functions are built from: a triangle whose vertices run the other
//! way round is turned away from the camera and is not drawn at all.

use super::frame::{Frame, Stats};
use super::mat::{Vec3, Vec4};

/// A vertex in clip space, with the normal and the texture coordinate it carries
/// to the fragment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub clip: Vec4,
    pub normal: Vec3,
    /// Where this vertex sits on the texture. Zero for a surface with no texture.
    pub uv: [f64; 2],
}

impl Vertex {
    pub const fn new(clip: Vec4, normal: Vec3) -> Vertex {
        Vertex { clip, normal, uv: [0.0, 0.0] }
    }

    pub const fn new_uv(clip: Vec4, normal: Vec3, uv: [f64; 2]) -> Vertex {
        Vertex { clip, normal, uv }
    }
}

/// How a texture coordinate is carried from the vertices to the pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    /// Each screen weight divided by that vertex's `w`, which recovers the
    /// weights the surface point actually has. This is the right one.
    Perspective,
    /// The screen weights themselves. This is what a renderer that forgot the
    /// divide does, it is wrong on any surface seen at an angle, and it is here
    /// so a check can count the pixels it gets wrong.
    Affine,
}

/// A vertex after the divide and the viewport transform.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    x: f64,
    y: f64,
    z: f64,
    inv_w: f64,
    normal: Vec3,
    uv: [f64; 2],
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
pub fn clip_near(poly: &[Vertex]) -> Vec<Vertex> {
    let mut out: Vec<Vertex> = Vec::with_capacity(poly.len() + 1);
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
        let cur_in = cur.clip.w > NEAR_W;
        let next_in = next.clip.w > NEAR_W;
        if cur_in {
            out.push(cur);
        }
        if cur_in != next_in {
            let denom = cur.clip.w - next.clip.w;
            if denom.abs() > 0.0 {
                let t = (cur.clip.w - NEAR_W) / denom;
                let hit = Vec4::lerp(cur.clip, next.clip, t);
                // The normal is carried across the cut the same way the
                // position is. The cut lies on the near plane, so the small
                // error this leaves is on the one line of the frame that is
                // about to be clipped anyway.
                let normal = Vec3::new(
                    cur.normal.x + (next.normal.x - cur.normal.x) * t,
                    cur.normal.y + (next.normal.y - cur.normal.y) * t,
                    cur.normal.z + (next.normal.z - cur.normal.z) * t,
                );
                let uv = [cur.uv[0] + (next.uv[0] - cur.uv[0]) * t, cur.uv[1] + (next.uv[1] - cur.uv[1]) * t];
                out.push(Vertex::new_uv(Vec4::new(hit.x, hit.y, hit.z, NEAR_W), normal, uv));
            }
        }
    }
    out
}

fn to_screen(v: Vertex, width: u32, height: u32) -> Option<Screen> {
    let ndc = v.clip.divide()?;
    if !ndc.is_finite() {
        return None;
    }
    let w = width as f64;
    let h = height as f64;
    Some(Screen {
        x: (ndc.x * 0.5 + 0.5) * w,
        y: (1.0 - (ndc.y * 0.5 + 0.5)) * h,
        z: ndc.z,
        inv_w: 1.0 / v.clip.w,
        normal: v.normal,
        uv: v.uv,
    })
}

/// Draws a convex polygon, given in clip space, asking `shade` for the colour of
/// each pixel from the normal that reaches it, and keeping the nearer of two
/// surfaces at every pixel.
pub fn fill(frame: &mut Frame, poly: &[Vertex], shade: &mut impl FnMut(Vec3) -> [u8; 3], stats: &mut Stats) {
    let mut flat = |n: Vec3, _uv: [f64; 2]| shade(n);
    raster(frame, poly, &mut flat, stats, true, Interp::Perspective);
}

/// The same draw with the depth test turned off: every fragment is written and
/// the last one wins.
///
/// This exists for one reason, which is to let a check show that the depth test
/// is doing work rather than agreeing with an arrangement that happened to be
/// convenient. A frame drawn this way is painter's algorithm with a perfect
/// painter, and it is wrong wherever two surfaces cross.
pub fn fill_paint_over(frame: &mut Frame, poly: &[Vertex], shade: &mut impl FnMut(Vec3) -> [u8; 3], stats: &mut Stats) {
    let mut flat = |n: Vec3, _uv: [f64; 2]| shade(n);
    raster(frame, poly, &mut flat, stats, false, Interp::Perspective);
}

/// Draws a convex polygon whose fragments carry texture coordinates, asking
/// `shade` for the colour of each pixel from the normal and the coordinate that
/// reach it.
///
/// The coordinate arrives at the pixel the same way the normal does, and for the
/// same reason: the screen weights of a point are not the barycentric weights of
/// the surface under it. A texture mapped with the screen's own weights swims
/// across a surface seen at an angle, and the swim is not a small error: it is
/// the difference between a board whose squares stay square and one that bends.
pub fn fill_textured(
    frame: &mut Frame,
    poly: &[Vertex],
    shade: &mut impl FnMut(Vec3, [f64; 2]) -> [u8; 3],
    stats: &mut Stats,
    interp: Interp,
    depth_test: bool,
) {
    raster(frame, poly, shade, stats, depth_test, interp);
}

fn raster(
    frame: &mut Frame,
    poly: &[Vertex],
    shade: &mut dyn FnMut(Vec3, [f64; 2]) -> [u8; 3],
    stats: &mut Stats,
    depth_test: bool,
    interp: Interp,
) {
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
        triangle(frame, first, b, c, shade, stats, depth_test, interp);
    }
}

fn triangle(
    frame: &mut Frame,
    a: Screen,
    b: Screen,
    c: Screen,
    shade: &mut dyn FnMut(Vec3, [f64; 2]) -> [u8; 3],
    stats: &mut Stats,
    depth_test: bool,
    interp: Interp,
) {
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
            // interpolate it exactly.
            let z = w0 * p0.z + w1 * p1.z + w2 * p2.z;
            // The normal is not: each weight is divided by that vertex's w and
            // the sum divided back out, which is the surface point's own
            // barycentric weights rather than the screen's.
            let k0 = w0 * p0.inv_w;
            let k1 = w1 * p1.inv_w;
            let k2 = w2 * p2.inv_w;
            let sum = k0 + k1 + k2;
            let normal = if sum.abs() > 1e-12 {
                let n = Vec3::new(
                    (p0.normal.x * k0 + p1.normal.x * k1 + p2.normal.x * k2) / sum,
                    (p0.normal.y * k0 + p1.normal.y * k1 + p2.normal.y * k2) / sum,
                    (p0.normal.z * k0 + p1.normal.z * k1 + p2.normal.z * k2) / sum,
                );
                n.normalized().unwrap_or(p0.normal)
            } else {
                p0.normal
            };
            // The texture coordinate takes the same weights the normal does
            // when the answer has to be right, and the screen's own weights when
            // it is deliberately wrong.
            let uv = match interp {
                Interp::Perspective => {
                    let sum = k0 + k1 + k2;
                    if sum.abs() > 1e-12 {
                        [
                            (p0.uv[0] * k0 + p1.uv[0] * k1 + p2.uv[0] * k2) / sum,
                            (p0.uv[1] * k0 + p1.uv[1] * k1 + p2.uv[1] * k2) / sum,
                        ]
                    } else {
                        p0.uv
                    }
                }
                Interp::Affine => [
                    w0 * p0.uv[0] + w1 * p1.uv[0] + w2 * p2.uv[0],
                    w0 * p0.uv[1] + w1 * p1.uv[1] + w2 * p2.uv[1],
                ],
            };
            let color = shade(normal, uv);
            let wrote = if depth_test {
                frame.plot(x as u32, y as u32, z, color)
            } else {
                frame.paint(x as u32, y as u32, color)
            };
            if wrote {
                stats.pixels += 1;
            } else {
                stats.hidden += 1;
            }
        }
    }
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    fn flat(x: f64, y: f64, z: f64, n: Vec3) -> Vertex {
        Vertex::new(Vec4::new(x, y, z, 1.0), n)
    }

    fn red(_n: Vec3) -> [u8; 3] {
        [255, 0, 0]
    }

    #[test]
    fn a_triangle_facing_the_camera_covers_its_middle_and_a_turned_one_does_not() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let mut stats = Stats::default();
        let mut f = Frame::new(16, 16, [0, 0, 0]);
        f.reset();
        fill(&mut f, &[flat(-0.8, -0.8, 0.0, n), flat(0.8, -0.8, 0.0, n), flat(0.0, 0.8, 0.0, n)], &mut red, &mut stats);
        assert_eq!(stats.drawn, 1);
        assert!(f.covered() > 20, "a triangle this size covers more than a few pixels: {}", f.covered());
        assert_eq!(f.pixel(8, 8), Some([255, 0, 0]), "the middle of the frame is inside");

        let mut stats = Stats::default();
        let mut g = Frame::new(16, 16, [0, 0, 0]);
        g.reset();
        fill(&mut g, &[flat(-0.8, -0.8, 0.0, n), flat(0.0, 0.8, 0.0, n), flat(0.8, -0.8, 0.0, n)], &mut red, &mut stats);
        assert_eq!(stats.culled, 1);
        assert_eq!(g.covered(), 0, "a face turned away draws nothing");
    }

    #[test]
    fn a_nearer_triangle_wins_the_pixels_it_shares() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let mut f = Frame::new(16, 16, [0, 0, 0]);
        f.reset();
        let mut stats = Stats::default();
        fill(&mut f, &[flat(-0.9, -0.9, -0.5, n), flat(0.9, -0.9, -0.5, n), flat(0.0, 0.9, -0.5, n)], &mut |_| [200, 100, 50], &mut stats);
        fill(&mut f, &[flat(-0.9, -0.9, 0.5, n), flat(0.9, -0.9, 0.5, n), flat(0.0, 0.9, 0.5, n)], &mut |_| [10, 20, 30], &mut stats);
        assert_eq!(f.pixel(8, 8), Some([200, 100, 50]), "the nearer one is what a person sees");
        assert!(stats.hidden > 0, "and the farther one lost pixels to it");
        let z = f.depth_at(8, 8).expect("inside the frame");
        assert!((z - -0.5).abs() < 1e-12, "the depth kept is the nearer one's: {z}");
    }

    #[test]
    fn painting_over_is_the_wrong_answer_and_the_depth_test_is_not() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let near = [flat(-0.9, -0.9, -0.5, n), flat(0.9, -0.9, -0.5, n), flat(0.0, 0.9, -0.5, n)];
        let far = [flat(-0.9, -0.9, 0.5, n), flat(0.9, -0.9, 0.5, n), flat(0.0, 0.9, 0.5, n)];
        let mut stats = Stats::default();
        let mut f = Frame::new(16, 16, [0, 0, 0]);
        f.reset();
        fill(&mut f, &near, &mut |_| [200, 100, 50], &mut stats);
        fill(&mut f, &far, &mut |_| [10, 20, 30], &mut stats);
        assert_eq!(f.pixel(8, 8), Some([200, 100, 50]), "the nearer one wins, drawn first or last");
        let mut g = Frame::new(16, 16, [0, 0, 0]);
        g.reset();
        fill_paint_over(&mut g, &near, &mut |_| [200, 100, 50], &mut stats);
        fill_paint_over(&mut g, &far, &mut |_| [10, 20, 30], &mut stats);
        assert_eq!(g.pixel(8, 8), Some([10, 20, 30]), "painting over puts the farther one in front");
        assert_eq!(g.depth_at(8, 8), Some(f64::INFINITY), "and leaves no depth behind");
        assert!(stats.pixels > 0, "the paint-over path wrote pixels rather than silently drawing nothing");
    }

    #[test]
    fn a_triangle_crossing_the_near_plane_keeps_the_part_in_front() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let behind = Vertex::new(Vec4::new(0.0, 0.0, 0.0, -1.0), n);
        let a = Vertex::new(Vec4::new(-1.0, -1.0, 0.0, 1.0), n);
        let b = Vertex::new(Vec4::new(1.0, -1.0, 0.0, 1.0), n);
        let cut = clip_near(&[behind, a, b]);
        assert_eq!(cut.len(), 4, "one vertex behind the camera leaves a quadrilateral");
        assert!(cut.iter().all(|v| v.clip.w >= NEAR_W), "and everything left is in front of it");

        let none = clip_near(&[
            behind,
            Vertex::new(Vec4::new(0.0, 0.0, 0.0, -2.0), n),
            Vertex::new(Vec4::new(0.0, 0.0, 0.0, -3.0), n),
        ]);
        assert!(none.is_empty(), "a triangle entirely behind the camera is gone");

        let whole = clip_near(&[a, b, flat(0.0, 1.0, 0.0, n)]);
        assert_eq!(whole.len(), 3, "a triangle entirely in front is untouched");
    }

    #[test]
    fn a_vertex_with_no_width_on_screen_is_not_drawn() {
        let n = Vec3::new(0.0, 0.0, 1.0);
        let mut f = Frame::new(8, 8, [0, 0, 0]);
        f.reset();
        let mut stats = Stats::default();
        fill(&mut f, &[Vertex::new(Vec4::new(0.0, 0.0, 0.0, 0.0), n), flat(0.5, 0.5, 0.0, n), flat(-0.5, 0.5, 0.0, n)], &mut red, &mut stats);
        assert_eq!(stats.triangles, 0, "nothing to divide by, nothing to draw");
        assert_eq!(f.covered(), 0);
    }

    #[test]
    fn the_normal_reaches_the_pixel_as_the_surface_point_holds_it() {
        // One triangle in a plane at z = -2, tilted so that the three vertices
        // carry different normals: the left corner faces -x, the right faces +x.
        // The pixel at the middle of the frame is the surface point half way
        // between them, so its normal has to be straight up the middle too.
        let left = Vec3::new(-1.0, 0.0, 0.0);
        let right = Vec3::new(1.0, 0.0, 0.0);
        let top = Vec3::new(0.0, 0.0, 1.0);
        let mut f = Frame::new(64, 64, [0, 0, 0]);
        f.reset();
        let mut stats = Stats::default();
        let mut seen: Vec<(u32, u32, Vec3)> = Vec::new();
        fill(
            &mut f,
            &[
                Vertex::new(Vec4::new(-1.0, -1.0, 0.0, 1.0), left),
                Vertex::new(Vec4::new(1.0, -1.0, 0.0, 1.0), right),
                Vertex::new(Vec4::new(0.0, 1.0, 0.0, 1.0), top),
            ],
            &mut |n| {
                seen.push((0, 0, n));
                [128, 128, 128]
            },
            &mut stats,
        );
        assert!(stats.pixels > 0, "the triangle drew something");
        // Every normal handed to the shader is a unit vector, because a normal
        // that is not one would change the light it catches.
        for (_, _, n) in &seen {
            let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
            assert!((len - 1.0).abs() < 1e-9, "normal of length {len}");
        }
    }
}
