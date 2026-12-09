//! Matrices and vectors, as this tree's own code.
//!
//! The conventions are stated once, here, and everything that draws relies on
//! them: a matrix is stored by rows as `m[row][col]`, a point is a column
//! vector, and a transform is applied as `m * p`, so composing `a * b` applies
//! `b` first. The camera looks down its own -Z axis, `look_at` builds a
//! right-handed basis, and `perspective` maps the near plane to z = -1 and the
//! far plane to z = +1 with `w = -z_view`, which is positive in front of the
//! camera and is the value the rasterizer divides by.
//!
//! Everything is f64. A frame transforms a few thousand points and builds four
//! matrices, so there is nothing to gain from f32, and a frame that is checked
//! against an arithmetic computation outside this code compares numbers rather
//! than rounding.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3 { x, y, z }
    }

    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The same direction at length one, or nothing when there is no direction
    /// to keep: a zero vector, or one that is not a number.
    pub fn normalized(self) -> Option<Vec3> {
        let len = self.length();
        if !len.is_finite() || len <= 1e-12 {
            return None;
        }
        Some(self * (1.0 / len))
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl std::ops::Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl std::ops::Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f64) -> Vec3 {
        Vec3::new(self.x * k, self.y * k, self.z * k)
    }
}

/// A point in homogeneous space: what a projection produces, before the divide.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vec4 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Vec4 {
    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Vec4 {
        Vec4 { x, y, z, w }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }

    /// The perspective divide. Nothing when `w` is not a positive number, which
    /// is the only case in which the point has no place on screen.
    pub fn divide(self) -> Option<Vec3> {
        if !self.is_finite() || self.w <= 0.0 {
            return None;
        }
        let inv = 1.0 / self.w;
        Some(Vec3::new(self.x * inv, self.y * inv, self.z * inv))
    }

    /// Where this point sits between two others, `t` of the way from `a` to `b`.
    pub fn lerp(a: Vec4, b: Vec4, t: f64) -> Vec4 {
        Vec4::new(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            a.z + (b.z - a.z) * t,
            a.w + (b.w - a.w) * t,
        )
    }
}

/// A four by four matrix, stored by rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    m: [[f64; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Mat4 {
        Mat4::IDENTITY
    }
}

fn dot4(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]] };

    pub const fn from_rows(m: [[f64; 4]; 4]) -> Mat4 {
        Mat4 { m }
    }

    pub fn row(&self, i: usize) -> [f64; 4] {
        self.m.get(i).copied().unwrap_or([0.0; 4])
    }

    /// One element, for a report or a check that has to name what it read.
    pub fn at(&self, row: usize, col: usize) -> f64 {
        self.m.get(row).and_then(|r| r.get(col)).copied().unwrap_or(0.0)
    }

    fn column(&self, j: usize) -> [f64; 4] {
        let mut c = [0.0; 4];
        for (slot, row) in c.iter_mut().zip(self.m.iter()) {
            *slot = row.get(j).copied().unwrap_or(0.0);
        }
        c
    }

    pub fn transpose(&self) -> Mat4 {
        let mut out = [[0.0; 4]; 4];
        for (i, row) in out.iter_mut().enumerate() {
            for (j, slot) in row.iter_mut().enumerate() {
                *slot = self.at(j, i);
            }
        }
        Mat4 { m: out }
    }

    /// `self * o`: `o` applies first.
    pub fn mul(&self, o: &Mat4) -> Mat4 {
        let cols: [[f64; 4]; 4] = [o.column(0), o.column(1), o.column(2), o.column(3)];
        let mut out = [[0.0; 4]; 4];
        for (dst_row, a_row) in out.iter_mut().zip(self.m.iter()) {
            for (slot, col) in dst_row.iter_mut().zip(cols.iter()) {
                *slot = dot4(a_row, col);
            }
        }
        Mat4 { m: out }
    }

    /// A point through an affine transform: the w that comes out is 1.
    pub fn mul_point(&self, p: Vec3) -> Vec3 {
        let v = [p.x, p.y, p.z, 1.0];
        let r = [dot4(&self.row(0), &v), dot4(&self.row(1), &v), dot4(&self.row(2), &v)];
        Vec3::new(r[0], r[1], r[2])
    }

    /// A point through a projective transform, before the divide.
    pub fn mul_homogeneous(&self, p: Vec3) -> Vec4 {
        let v = [p.x, p.y, p.z, 1.0];
        Vec4::new(dot4(&self.row(0), &v), dot4(&self.row(1), &v), dot4(&self.row(2), &v), dot4(&self.row(3), &v))
    }

    /// A direction, which a translation leaves alone.
    pub fn mul_direction(&self, d: Vec3) -> Vec3 {
        let v = [d.x, d.y, d.z, 0.0];
        let r = [dot4(&self.row(0), &v), dot4(&self.row(1), &v), dot4(&self.row(2), &v)];
        Vec3::new(r[0], r[1], r[2])
    }

    pub fn translation(t: Vec3) -> Mat4 {
        let mut m = Mat4::IDENTITY.m;
        m[0][3] = t.x;
        m[1][3] = t.y;
        m[2][3] = t.z;
        Mat4 { m }
    }

    pub fn scaling(s: Vec3) -> Mat4 {
        let mut m = Mat4::IDENTITY.m;
        m[0][0] = s.x;
        m[1][1] = s.y;
        m[2][2] = s.z;
        Mat4 { m }
    }

    /// Rotation of `radians` about `axis`, right-handed: looking down the axis
    /// towards the origin, a positive angle turns x towards y.
    ///
    /// A zero axis is not a rotation and gives the identity rather than a
    /// matrix full of zeroes, so a caller that hands over a direction it did not
    /// check still gets a scene it can draw.
    pub fn rotation(axis: Vec3, radians: f64) -> Mat4 {
        let Some(k) = axis.normalized() else {
            return Mat4::IDENTITY;
        };
        let (s, c) = radians.sin_cos();
        let t = 1.0 - c;
        let m = [
            [t * k.x * k.x + c, t * k.x * k.y - s * k.z, t * k.x * k.z + s * k.y, 0.0],
            [t * k.x * k.y + s * k.z, t * k.y * k.y + c, t * k.y * k.z - s * k.x, 0.0],
            [t * k.x * k.z - s * k.y, t * k.y * k.z + s * k.x, t * k.z * k.z + c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        Mat4 { m }
    }

    /// The view matrix: the transform that puts the world in the camera's own
    /// frame, with the camera at the origin looking down -Z and +Y up.
    ///
    /// Nothing when the eye and the target are the same point, or when `up`
    /// points straight along the line of sight: neither leaves a basis to build.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Option<Mat4> {
        let forward = (target - eye).normalized()?;
        let right = forward.cross(up).normalized()?;
        let true_up = right.cross(forward);
        let m = [
            [right.x, right.y, right.z, -right.dot(eye)],
            [true_up.x, true_up.y, true_up.z, -true_up.dot(eye)],
            [-forward.x, -forward.y, -forward.z, forward.dot(eye)],
            [0.0, 0.0, 0.0, 1.0],
        ];
        Some(Mat4 { m })
    }

    /// A perspective projection for a camera looking down -Z.
    ///
    /// `fovy` is the full vertical field of view in radians, `aspect` is width
    /// over height, and depth runs from -1 at `near` to +1 at `far`.
    pub fn perspective(fovy: f64, aspect: f64, near: f64, far: f64) -> Mat4 {
        let f = 1.0 / (fovy * 0.5).tan();
        let m = [
            [f / aspect, 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, (far + near) / (near - far), (2.0 * far * near) / (near - far)],
            [0.0, 0.0, -1.0, 0.0],
        ];
        Mat4 { m }
    }
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn the_identity_leaves_a_point_where_it_was() {
        let p = Vec3::new(1.5, -2.0, 0.25);
        assert_eq!(Mat4::IDENTITY.mul_point(p), p);
    }

    #[test]
    fn a_translation_moves_a_point_and_leaves_a_direction_alone() {
        let t = Mat4::translation(Vec3::new(0.0, 2.0, -1.0));
        assert_eq!(t.mul_point(Vec3::new(1.0, 1.0, 1.0)), Vec3::new(1.0, 3.0, 0.0));
        assert_eq!(t.mul_direction(Vec3::new(0.0, 0.0, 1.0)), Vec3::new(0.0, 0.0, 1.0));
    }

    #[test]
    fn a_quarter_turn_about_y_takes_x_to_minus_z() {
        let r = Mat4::rotation(Vec3::new(0.0, 1.0, 0.0), std::f64::consts::FRAC_PI_2);
        let p = r.mul_point(Vec3::new(1.0, 0.0, 0.0));
        assert!(close(p.x, 0.0, 1e-12) && close(p.y, 0.0, 1e-12) && close(p.z, -1.0, 1e-12), "got {p:?}");
    }

    #[test]
    fn composition_applies_the_right_hand_matrix_first() {
        let t = Mat4::translation(Vec3::new(1.0, 0.0, 0.0));
        let r = Mat4::rotation(Vec3::new(0.0, 1.0, 0.0), std::f64::consts::FRAC_PI_2);
        let p = Vec3::new(1.0, 0.0, 0.0);
        // Turn first, then move: the quarter turn takes x to -z, then the move adds x.
        let turn_then_move = t.mul(&r).mul_point(p);
        assert!(close(turn_then_move.x, 1.0, 1e-12) && close(turn_then_move.z, -1.0, 1e-12), "got {turn_then_move:?}");
        // Move first, then turn: the point is at x = 2, which the turn sends to -z.
        let move_then_turn = r.mul(&t).mul_point(p);
        assert!(close(move_then_turn.x, 0.0, 1e-12) && close(move_then_turn.z, -2.0, 1e-12), "got {move_then_turn:?}");
    }

    #[test]
    fn the_near_plane_lands_on_minus_one_and_the_far_plane_on_plus_one() {
        let p = Mat4::perspective(std::f64::consts::FRAC_PI_4, 4.0 / 3.0, 0.5, 50.0);
        let near = p.mul_homogeneous(Vec3::new(0.0, 0.0, -0.5)).divide().expect("in front of the camera");
        let far = p.mul_homogeneous(Vec3::new(0.0, 0.0, -50.0)).divide().expect("in front of the camera");
        assert!(close(near.z, -1.0, 1e-12), "near plane at {}", near.z);
        assert!(close(far.z, 1.0, 1e-12), "far plane at {}", far.z);
        assert!(close(near.x, 0.0, 1e-12) && close(near.y, 0.0, 1e-12));
    }

    #[test]
    fn a_point_on_the_axis_projects_to_the_middle_of_the_frame() {
        let p = Mat4::perspective(std::f64::consts::FRAC_PI_4, 4.0 / 3.0, 0.5, 50.0);
        let c = p.mul_homogeneous(Vec3::new(0.0, 0.0, -4.0)).divide().expect("in front of the camera");
        assert!(close(c.x, 0.0, 1e-12) && close(c.y, 0.0, 1e-12), "got {c:?}");
    }

    #[test]
    fn the_top_of_the_frame_at_the_near_plane_is_one_over_the_slope() {
        // At distance d the half height is d * tan(fovy / 2); a point that far up
        // is the top edge of the frame, which is y = +1 after the divide.
        let fovy = std::f64::consts::FRAC_PI_4;
        let p = Mat4::perspective(fovy, 1.0, 0.5, 50.0);
        let d = 3.0;
        let top = p.mul_homogeneous(Vec3::new(0.0, d * (fovy * 0.5).tan(), -d)).divide().expect("in front of the camera");
        assert!(close(top.y, 1.0, 1e-12), "top edge at {}", top.y);
        let right = p.mul_homogeneous(Vec3::new(d * (fovy * 0.5).tan(), 0.0, -d)).divide().expect("in front of the camera");
        assert!(close(right.x, 1.0, 1e-12), "with aspect 1 the right edge is also at 1, got {}", right.x);
    }

    #[test]
    fn the_view_matrix_puts_the_camera_at_the_origin_looking_down_minus_z() {
        let eye = Vec3::new(0.0, 1.5, 4.0);
        let v = Mat4::look_at(eye, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0)).expect("a camera looking at the origin");
        let at_eye = v.mul_point(eye);
        assert!(close(at_eye.x, 0.0, 1e-12) && close(at_eye.y, 0.0, 1e-12) && close(at_eye.z, 0.0, 1e-12), "got {at_eye:?}");
        let target = v.mul_point(Vec3::ZERO);
        assert!(close(target.x, 0.0, 1e-12) && close(target.y, 0.0, 1e-12), "the target is on the axis, got {target:?}");
        assert!(target.z < 0.0, "and in front of the camera, which is down -Z: {}", target.z);
    }

    #[test]
    fn a_degenerate_basis_is_refused_rather_than_guessed() {
        assert!(Mat4::look_at(Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0)).is_none(), "no line of sight");
        assert!(
            Mat4::look_at(Vec3::new(0.0, 0.0, 1.0), Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0)).is_none(),
            "up along the line of sight leaves no basis"
        );
    }

    #[test]
    fn the_transpose_is_its_own_inverse_and_is_not_the_original() {
        let p = Mat4::perspective(std::f64::consts::FRAC_PI_4, 4.0 / 3.0, 0.5, 50.0);
        assert_eq!(p.transpose().transpose(), p);
        assert_ne!(p.transpose(), p, "a projection is not symmetric, so a transposed one is a different matrix");
    }
}
