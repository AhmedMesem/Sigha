//! A scene: one camera, one directional light, one mesh under an animated
//! transform, drawn into a frame at a time you name.
//!
//! The shape of the thing is deliberate. A scene holds data and no state: it is
//! sampled at an absolute time in seconds and produces a picture, and asking for
//! the same time twice gives the same bytes twice, whether or not another time
//! was drawn in between. There is no clock object that ticks, nothing that
//! accumulates a delta, and nothing carried from one frame to the next. That is
//! the property an animation is checked against, and it is a property of the
//! code rather than of a test.
//!
//! Shading is flat: one colour per triangle, from the triangle's own normal and
//! one directional light. That is not a limitation of the rasterizer, it is what
//! this milestone can be checked against: a flat face has one value everywhere
//! inside it, so a sample point taken anywhere on the face has an expected
//! colour that can be computed outside this code and compared exactly. Smooth
//! normals and a perspective-correct attribute are the next step, not this one.

pub mod frame;
pub mod mat;
pub mod raster3d;

pub use frame::{Frame, Stats};
pub use mat::{Mat4, Vec3, Vec4};

/// A perspective camera: where it is, what it looks at, and how wide it sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    /// The full vertical field of view, in degrees.
    pub fovy_deg: f64,
    pub near: f64,
    pub far: f64,
}

impl Camera {
    pub fn view(&self) -> Option<Mat4> {
        Mat4::look_at(self.eye, self.target, self.up)
    }

    pub fn projection(&self, aspect: f64) -> Mat4 {
        Mat4::perspective(self.fovy_deg.to_radians(), aspect, self.near, self.far)
    }

    /// The two together: the transform from world space to clip space.
    pub fn view_projection(&self, aspect: f64) -> Option<Mat4> {
        Some(self.projection(aspect).mul(&self.view()?))
    }
}

/// A light with no position: the same direction everywhere in the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLight {
    /// The direction the light travels, which is the direction the shadows of it
    /// would fall.
    pub travel: Vec3,
    pub color: [f64; 3],
    /// How much of the light reaches a surface that faces it straight on.
    pub intensity: f64,
}

impl DirectionalLight {
    /// The direction a surface has to face to be lit by it.
    pub fn towards_light(&self) -> Vec3 {
        (self.travel * -1.0).normalized().unwrap_or(Vec3::new(0.0, 0.0, 1.0))
    }
}

/// What a surface is made of, as far as this renderer is concerned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub albedo: [f64; 3],
    /// The fraction of the albedo that shows with no light on the face at all.
    pub ambient: f64,
}

fn channel(v: f64) -> u8 {
    let c = v.clamp(0.0, 1.0) * 255.0;
    (c + 0.5).floor() as u8
}

impl Material {
    /// The colour of a face with this normal, before it is rounded to bytes.
    pub fn shade(&self, normal: Vec3, light: &DirectionalLight) -> [f64; 3] {
        let facing = normal.dot(light.towards_light()).max(0.0);
        let k = self.ambient + (1.0 - self.ambient) * facing * light.intensity.max(0.0);
        [
            self.albedo.first().copied().unwrap_or(0.0) * light.color.first().copied().unwrap_or(0.0) * k,
            self.albedo.get(1).copied().unwrap_or(0.0) * light.color.get(1).copied().unwrap_or(0.0) * k,
            self.albedo.get(2).copied().unwrap_or(0.0) * light.color.get(2).copied().unwrap_or(0.0) * k,
        ]
    }

    /// The same colour as the bytes the frame stores.
    pub fn shade_bytes(&self, normal: Vec3, light: &DirectionalLight) -> [u8; 3] {
        let s = self.shade(normal, light);
        [
            channel(s.first().copied().unwrap_or(0.0)),
            channel(s.get(1).copied().unwrap_or(0.0)),
            channel(s.get(2).copied().unwrap_or(0.0)),
        ]
    }
}

/// Triangles over a set of positions, with a normal per vertex when the source
/// had one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

fn from_array(a: &[f64; 3]) -> Vec3 {
    Vec3::new(a.first().copied().unwrap_or(0.0), a.get(1).copied().unwrap_or(0.0), a.get(2).copied().unwrap_or(0.0))
}

impl Geometry {
    /// Takes the mesh this tree already reads from STL, OBJ, PLY, glTF and GLB
    /// and turns it into something a camera can be pointed at.
    ///
    /// Corner normals are averaged onto the vertices they belong to, because the
    /// scene wants one normal per vertex and a file gives one per corner. A mesh
    /// with no normals keeps an empty list rather than a list of guesses.
    pub fn from_mesh(mesh: &crate::mesh::Mesh) -> Geometry {
        let positions: Vec<Vec3> = mesh.positions.iter().map(from_array).collect();
        let triangles = mesh.triangles.clone();
        let mut normals: Vec<Vec3> = Vec::new();
        if let Some(corners) = &mesh.corner_normals {
            let mut sum = vec![Vec3::ZERO; positions.len()];
            for (tri, corner) in triangles.iter().zip(corners.iter()) {
                for (k, index) in tri.iter().enumerate() {
                    if let Some(slot) = sum.get_mut(*index as usize) {
                        let n = corner.get(k).map(from_array).unwrap_or(Vec3::ZERO);
                        *slot = *slot + n;
                    }
                }
            }
            normals = sum.into_iter().map(|n| n.normalized().unwrap_or(Vec3::ZERO)).collect();
        }
        Geometry { positions, normals, triangles }
    }
}

/// How a mesh moves: a turn about an axis and a rise and fall along y, both
/// from the same clock, so the whole transform is one function of time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spin {
    pub axis: Vec3,
    /// Seconds for one full turn. Zero or less means it stands still.
    pub period: f64,
    /// How far it rises and falls, in scene units.
    pub lift: f64,
}

impl Spin {
    pub fn angle(&self, t: f64) -> f64 {
        if self.period <= 0.0 {
            return 0.0;
        }
        std::f64::consts::TAU * t / self.period
    }

    pub fn offset(&self, t: f64) -> Vec3 {
        Vec3::new(0.0, self.lift * self.angle(t).sin(), 0.0)
    }

    /// The model matrix at time `t`: the turn, then the rise, applied to the
    /// mesh in its own space.
    pub fn model(&self, t: f64) -> Mat4 {
        Mat4::translation(self.offset(t)).mul(&Mat4::rotation(self.axis, self.angle(t)))
    }
}

/// Everything needed to draw one picture, and nothing that changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub camera: Camera,
    pub light: DirectionalLight,
    pub material: Material,
    pub geometry: Geometry,
    pub spin: Spin,
}

impl Scene {
    /// Draws the scene at `t` seconds into `frame`, which is cleared first.
    ///
    /// Returns what the draw did, so a caller can tell a frame that drew
    /// something from a frame that quietly drew nothing.
    pub fn render(&self, t: f64, frame: &mut Frame) -> Stats {
        frame.reset();
        let mut stats = Stats::default();
        let Some(view) = self.camera.view() else {
            return stats;
        };
        let projection = self.camera.projection(frame.aspect());
        let model = self.spin.model(t);
        let mvp = projection.mul(&view).mul(&model);
        let mut poly: Vec<Vec4> = Vec::with_capacity(4);
        for tri in &self.geometry.triangles {
            let (Some(i0), Some(i1), Some(i2)) = (tri.first().copied(), tri.get(1).copied(), tri.get(2).copied()) else {
                continue;
            };
            let (Some(p0), Some(p1), Some(p2)) = (
                self.geometry.positions.get(i0 as usize).copied(),
                self.geometry.positions.get(i1 as usize).copied(),
                self.geometry.positions.get(i2 as usize).copied(),
            ) else {
                continue;
            };
            // The normal is taken from the world positions, not from the mesh's
            // own: a light does not turn with the object it lights. Taking it
            // before the transform gives a frame that looks plausible and is
            // shaded as if the mesh had never moved.
            let (w0, w1, w2) = (model.mul_point(p0), model.mul_point(p1), model.mul_point(p2));
            let Some(normal) = (w1 - w0).cross(w2 - w0).normalized() else {
                continue;
            };
            let color = self.material.shade_bytes(normal, &self.light);
            poly.clear();
            poly.extend(raster3d::clip_near(&[mvp.mul_homogeneous(p0), mvp.mul_homogeneous(p1), mvp.mul_homogeneous(p2)]));
            if poly.len() < 3 {
                stats.clipped += 1;
                continue;
            }
            raster3d::fill(frame, &poly, color, &mut stats);
        }
        stats
    }

    /// The world position of every vertex at time `t`, in the order the geometry
    /// lists them. A check compares these against its own arithmetic.
    pub fn world_positions(&self, t: f64) -> Vec<Vec3> {
        let model = self.spin.model(t);
        self.geometry.positions.iter().map(|p| model.mul_point(*p)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle_scene() -> Scene {
        Scene {
            camera: Camera {
                eye: Vec3::new(0.0, 0.0, 4.0),
                target: Vec3::ZERO,
                up: Vec3::new(0.0, 1.0, 0.0),
                fovy_deg: 45.0,
                near: 0.1,
                far: 100.0,
            },
            light: DirectionalLight { travel: Vec3::new(0.0, 0.0, -1.0), color: [1.0, 1.0, 1.0], intensity: 1.0 },
            material: Material { albedo: [1.0, 1.0, 1.0], ambient: 0.0 },
            geometry: Geometry {
                positions: vec![Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0)],
                normals: Vec::new(),
                triangles: vec![[0, 1, 2]],
            },
            spin: Spin { axis: Vec3::new(0.0, 1.0, 0.0), period: 4.0, lift: 0.0 },
        }
    }

    #[test]
    fn a_scene_with_one_triangle_draws_it_and_faces_the_light() {
        let scene = triangle_scene();
        let mut frame = Frame::new(64, 64, [0, 0, 0]);
        let stats = scene.render(0.0, &mut frame);
        assert_eq!(stats.drawn, 1, "one triangle, facing the camera");
        assert!(frame.covered() > 100, "and it covers the middle of the frame: {}", frame.covered());
        assert_eq!(frame.pixel(32, 32), Some([255, 255, 255]), "facing the light straight on, so full albedo");
    }

    #[test]
    fn the_same_time_draws_the_same_bytes_whatever_was_drawn_before_it() {
        let scene = triangle_scene();
        let mut frame = Frame::new(48, 32, [0, 0, 0]);
        scene.render(0.5, &mut frame);
        let alone = frame.rgb().to_vec();
        scene.render(0.125, &mut frame);
        scene.render(0.9, &mut frame);
        scene.render(0.5, &mut frame);
        assert_eq!(frame.rgb(), &alone[..], "time is an argument, not a state");
    }

    #[test]
    fn a_face_turned_away_from_the_light_gets_the_ambient_only() {
        let material = Material { albedo: [1.0, 1.0, 1.0], ambient: 0.2 };
        let light = DirectionalLight { travel: Vec3::new(0.0, 0.0, -1.0), color: [1.0, 1.0, 1.0], intensity: 1.0 };
        let away = material.shade_bytes(Vec3::new(0.0, 0.0, -1.0), &light);
        let towards = material.shade_bytes(Vec3::new(0.0, 0.0, 1.0), &light);
        assert_eq!(away, [51, 51, 51], "a fifth of the albedo");
        assert_eq!(towards, [255, 255, 255], "all of it");
    }

    #[test]
    fn a_mesh_with_no_normals_still_becomes_geometry() {
        let mut mesh = crate::mesh::Mesh::new(crate::mesh::Convention::of(crate::mesh::Format::Obj));
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        let g = Geometry::from_mesh(&mesh);
        assert_eq!(g.positions.len(), 3);
        assert_eq!(g.triangles.len(), 1);
        assert!(g.normals.is_empty(), "no normals were in the file and none are invented");
    }
}
