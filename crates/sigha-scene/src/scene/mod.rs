//! A scene: one camera, one directional light, and a list of objects, each with
//! its own mesh, material and animated transform, drawn into a frame at a time
//! you name.
//!
//! The shape of the thing is deliberate. A scene holds data and no state: it is
//! sampled at an absolute time in seconds and produces a picture, and asking for
//! the same time twice gives the same bytes twice, whether or not another time
//! was drawn in between. There is no clock object that ticks, nothing that
//! accumulates a delta, and nothing carried from one frame to the next. That is
//! the property an animation is checked against, and it is a property of the
//! code rather than of a test.
//!
//! Objects are drawn in the order they are listed and each fragment carries the
//! depth the projection gave it, so the order is not a claim about what is in
//! front of what: two objects that cross are drawn correctly whichever comes
//! first. `render_paint_over` is the same draw with the depth test turned off,
//! which exists so a check can show that this is true rather than assumed.
//!
//! A triangle carries a normal at each of its three corners. Where the source
//! had corner normals they are used and interpolated with the weights the
//! surface point actually has; where it had none, the triangle's own face normal
//! is used, which is flat shading. Both paths take the normal in world space,
//! after the transform: a light does not turn with the object it lights.
//!
//! A triangle can also carry a texture coordinate at each corner, and an object
//! can carry a texture. The coordinate reaches the pixel through the same
//! divide-by-`w` the normal does, because a coordinate interpolated with the
//! screen's own weights is a coordinate that swims across any surface seen at an
//! angle. `render_affine_uv` is that swim, drawn on purpose, so a check can count
//! what it costs.

pub mod frame;
pub mod mat;
pub mod raster3d;
pub mod texture;

pub use frame::{Frame, Stats};
pub use mat::{Mat4, Vec3, Vec4};
pub use raster3d::{Interp, Vertex};
pub use texture::{modulate, Sampler, Texture};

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

/// Triangles over a set of positions, with the normal each corner carries when
/// the source had one.
///
/// The normals are kept per corner and not per vertex, which is what a mesh file
/// gives and what makes a crease possible: two triangles that share a vertex can
/// carry different normals there, and each is shaded with its own. A mesh with
/// no normals keeps an empty list rather than a list of guesses, and the
/// renderer falls back to the triangle's own face normal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// One entry per triangle, three normals each, in the same order as
    /// `triangles`. Empty when the source had none.
    pub corner_normals: Vec<[Vec3; 3]>,
    /// One entry per triangle, three texture coordinates each, in the same order
    /// as `triangles`. Empty when the source had none, which is every file this
    /// tree reads today: the readers record texture coordinates as a loss and do
    /// not carry them.
    pub corner_uvs: Vec<[[f64; 2]; 3]>,
}

fn from_array(a: &[f64; 3]) -> Vec3 {
    Vec3::new(a.first().copied().unwrap_or(0.0), a.get(1).copied().unwrap_or(0.0), a.get(2).copied().unwrap_or(0.0))
}

impl Geometry {
    /// Takes the mesh this tree already reads from STL, OBJ, PLY, glTF and GLB
    /// and turns it into something a camera can be pointed at.
    ///
    /// Corner normals are carried across unchanged. Averaging them onto vertices
    /// would be a decision this layer has no business making: a file that gives
    /// two normals at one corner is telling us there is a crease there.
    pub fn from_mesh(mesh: &sigha_base::mesh::Mesh) -> Geometry {
        let positions: Vec<Vec3> = mesh.positions.iter().map(from_array).collect();
        let triangles = mesh.triangles.clone();
        let corner_normals = match &mesh.corner_normals {
            Some(corners) => corners
                .iter()
                .map(|t| [from_array(&t[0]), from_array(&t[1]), from_array(&t[2])])
                .collect(),
            None => Vec::new(),
        };
        Geometry { positions, triangles, corner_normals, corner_uvs: Vec::new() }
    }

    /// Geometry with no normals: every triangle is shaded by its own face.
    pub fn flat(positions: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Geometry {
        Geometry { positions, triangles, corner_normals: Vec::new(), corner_uvs: Vec::new() }
    }

    /// Geometry with texture coordinates at every corner: what a textured
    /// surface needs, and nothing else.
    pub fn textured(positions: Vec<Vec3>, triangles: Vec<[u32; 3]>, corner_uvs: Vec<[[f64; 2]; 3]>) -> Geometry {
        Geometry { positions, triangles, corner_normals: Vec::new(), corner_uvs }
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
    /// A transform that does not move: what an object that only stands there has.
    pub const STILL: Spin = Spin { axis: Vec3::new(0.0, 1.0, 0.0), period: 0.0, lift: 0.0 };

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

/// One thing in the scene: a mesh, what it is made of, and how it moves.
///
/// An object owns no depth and no position on screen; those belong to the frame
/// and to the pixel. Two objects that intersect are two objects that intersect,
/// and which of them a pixel shows is decided per pixel by the depth test, not
/// by their order in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub geometry: Geometry,
    pub material: Material,
    pub spin: Spin,
    /// What is written across the surface, if anything. The texture multiplies
    /// the shaded colour, so a surface with no light on it is dark whatever is
    /// written on it.
    pub texture: Option<Texture>,
}

impl Object {
    pub fn new(geometry: Geometry, material: Material, spin: Spin) -> Object {
        Object { geometry, material, spin, texture: None }
    }

    /// An object that stands still.
    pub fn still(geometry: Geometry, material: Material) -> Object {
        Object { geometry, material, spin: Spin::STILL, texture: None }
    }

    /// An object with something written on it.
    pub fn textured(geometry: Geometry, material: Material, spin: Spin, texture: Texture) -> Object {
        Object { geometry, material, spin, texture: Some(texture) }
    }

    /// The same object with a texture, or without one when the argument is none.
    pub fn with_texture(mut self, texture: Option<Texture>) -> Object {
        self.texture = texture;
        self
    }
}

/// Which of the three draws this is: the right one, or one of the two wrong ones
/// that exist to be counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Depth,
    PaintOver,
    AffineUv,
}

/// Everything needed to draw one picture, and nothing that changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub camera: Camera,
    pub light: DirectionalLight,
    /// Drawn in this order. The order decides which triangle is offered to a
    /// pixel first, and nothing else: a pixel keeps the nearest surface that
    /// reached it, so the order cannot change the picture.
    pub objects: Vec<Object>,
}

impl Scene {
    /// Draws the scene at `t` seconds into `frame`, which is cleared first.
    ///
    /// Returns what the draw did, so a caller can tell a frame that drew
    /// something from a frame that quietly drew nothing.
    pub fn render(&self, t: f64, frame: &mut Frame) -> Stats {
        self.draw(t, frame, Mode::Depth)
    }

    /// The same draw with the depth test turned off: every fragment is written
    /// and the last one wins.
    ///
    /// This exists for one reason. A check that a frame is right has to be able
    /// to show that the depth test is doing work, and the way to show that is to
    /// draw the same scene without it and count the pixels that change. A
    /// renderer that agrees with painter's order has not been shown to have a
    /// depth buffer at all.
    pub fn render_paint_over(&self, t: f64, frame: &mut Frame) -> Stats {
        self.draw(t, frame, Mode::PaintOver)
    }

    /// The same draw with every texture coordinate interpolated affinely instead
    /// of through the perspective divide.
    ///
    /// This exists for the same reason `render_paint_over` does. A check that a
    /// texture is placed correctly has to be able to show what placing it
    /// incorrectly looks like, and the way to show that is to draw the affine
    /// answer and count the pixels it costs. A texture that is merely present is
    /// not a texture that is placed.
    pub fn render_affine_uv(&self, t: f64, frame: &mut Frame) -> Stats {
        self.draw(t, frame, Mode::AffineUv)
    }

    fn draw(&self, t: f64, frame: &mut Frame, mode: Mode) -> Stats {
        frame.reset();
        let mut stats = Stats::default();
        let Some(view) = self.camera.view() else {
            return stats;
        };
        let projection = self.camera.projection(frame.aspect());
        let view_projection = projection.mul(&view);
        let light = self.light;
        let mut poly: Vec<Vertex> = Vec::with_capacity(4);
        for object in &self.objects {
            let model = object.spin.model(t);
            let mvp = view_projection.mul(&model);
            let material = object.material;
            for (i, tri) in object.geometry.triangles.iter().enumerate() {
                let (Some(i0), Some(i1), Some(i2)) = (tri.first().copied(), tri.get(1).copied(), tri.get(2).copied()) else {
                    continue;
                };
                let (Some(p0), Some(p1), Some(p2)) = (
                    object.geometry.positions.get(i0 as usize).copied(),
                    object.geometry.positions.get(i1 as usize).copied(),
                    object.geometry.positions.get(i2 as usize).copied(),
                ) else {
                    continue;
                };
                // The normal is taken in world space, not in the mesh's own: a
                // light does not turn with the object it lights. Taking it
                // before the transform gives a frame that looks plausible and is
                // shaded as if the mesh had never moved.
                let (w0, w1, w2) = (model.mul_point(p0), model.mul_point(p1), model.mul_point(p2));
                let corners = object.geometry.corner_normals.get(i);
                let (n0, n1, n2) = match corners {
                    Some(c) => {
                        let turn = |n: Vec3| model.mul_direction(n).normalized().unwrap_or(Vec3::new(0.0, 0.0, 1.0));
                        (turn(c[0]), turn(c[1]), turn(c[2]))
                    }
                    None => match (w1 - w0).cross(w2 - w0).normalized() {
                        Some(f) => (f, f, f),
                        None => continue,
                    },
                };
                let uv = object.geometry.corner_uvs.get(i).copied().unwrap_or([[0.0, 0.0]; 3]);
                poly.clear();
                poly.push(Vertex::new_uv(mvp.mul_homogeneous(p0), n0, uv[0]));
                poly.push(Vertex::new_uv(mvp.mul_homogeneous(p1), n1, uv[1]));
                poly.push(Vertex::new_uv(mvp.mul_homogeneous(p2), n2, uv[2]));
                let cut = raster3d::clip_near(&poly);
                if cut.len() < 3 {
                    stats.clipped += 1;
                    continue;
                }
                let textured = object.texture.is_some() && object.geometry.corner_uvs.get(i).is_some();
                match (mode, object.texture.as_ref()) {
                    (Mode::Depth, Some(texture)) if textured => {
                        let mut written =
                            |n: Vec3, uv: [f64; 2]| modulate(material.shade_bytes(n, &light), texture.sample(uv));
                        raster3d::fill_textured(frame, &cut, &mut written, &mut stats, Interp::Perspective, true);
                    }
                    (Mode::AffineUv, Some(texture)) if textured => {
                        let mut written =
                            |n: Vec3, uv: [f64; 2]| modulate(material.shade_bytes(n, &light), texture.sample(uv));
                        raster3d::fill_textured(frame, &cut, &mut written, &mut stats, Interp::Affine, true);
                    }
                    (Mode::PaintOver, _) => {
                        let mut flat = |n: Vec3| material.shade_bytes(n, &light);
                        raster3d::fill_paint_over(frame, &cut, &mut flat, &mut stats);
                    }
                    _ => {
                        let mut flat = |n: Vec3| material.shade_bytes(n, &light);
                        raster3d::fill(frame, &cut, &mut flat, &mut stats);
                    }
                }
            }
        }
        stats
    }

    /// The world position of every vertex at time `t`, one list per object, in
    /// the order the scene lists them. A check compares these against its own
    /// arithmetic.
    pub fn world_positions(&self, t: f64) -> Vec<Vec<Vec3>> {
        self.objects
            .iter()
            .map(|o| {
                let model = o.spin.model(t);
                o.geometry.positions.iter().map(|p| model.mul_point(*p)).collect()
            })
            .collect()
    }
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used)]
#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera {
            eye: Vec3::new(0.0, 0.0, 4.0),
            target: Vec3::ZERO,
            up: Vec3::new(0.0, 1.0, 0.0),
            fovy_deg: 45.0,
            near: 0.1,
            far: 100.0,
        }
    }

    fn light() -> DirectionalLight {
        DirectionalLight { travel: Vec3::new(0.0, 0.0, -1.0), color: [1.0, 1.0, 1.0], intensity: 1.0 }
    }

    fn white() -> Material {
        Material { albedo: [1.0, 1.0, 1.0], ambient: 0.0 }
    }

    fn triangle_scene() -> Scene {
        Scene {
            camera: camera(),
            light: light(),
            objects: vec![Object::new(
                Geometry::flat(
                    vec![Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0)],
                    vec![[0, 1, 2]],
                ),
                white(),
                Spin { axis: Vec3::new(0.0, 1.0, 0.0), period: 4.0, lift: 0.0 },
            )],
        }
    }

    /// A square facing the camera at depth `z`, in the colour given.
    fn plate(z: f64, albedo: [f64; 3]) -> Object {
        Object::still(
            Geometry::flat(
                vec![
                    Vec3::new(-1.0, -1.0, z),
                    Vec3::new(1.0, -1.0, z),
                    Vec3::new(1.0, 1.0, z),
                    Vec3::new(-1.0, 1.0, z),
                ],
                vec![[0, 1, 2], [0, 2, 3]],
            ),
            Material { albedo, ambient: 0.0 },
        )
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
        let away = material.shade_bytes(Vec3::new(0.0, 0.0, -1.0), &light());
        let towards = material.shade_bytes(Vec3::new(0.0, 0.0, 1.0), &light());
        assert_eq!(away, [51, 51, 51], "a fifth of the albedo");
        assert_eq!(towards, [255, 255, 255], "all of it");
    }

    #[test]
    fn a_mesh_with_no_normals_still_becomes_geometry() {
        let mut mesh = sigha_base::mesh::Mesh::new(sigha_base::mesh::Convention::of(sigha_base::mesh::Format::Obj));
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        let g = Geometry::from_mesh(&mesh);
        assert_eq!(g.positions.len(), 3);
        assert_eq!(g.triangles.len(), 1);
        assert!(g.corner_normals.is_empty(), "no normals were in the file and none are invented");
    }

    #[test]
    fn the_nearer_object_is_what_a_person_sees_whichever_is_drawn_first() {
        let near = plate(-1.0, [1.0, 0.0, 0.0]);
        let far = plate(-2.0, [0.0, 0.0, 1.0]);
        let forward = Scene { camera: camera(), light: light(), objects: vec![near.clone(), far.clone()] };
        let backward = Scene { camera: camera(), light: light(), objects: vec![far, near] };
        let mut a = Frame::new(32, 32, [0, 0, 0]);
        let mut b = Frame::new(32, 32, [0, 0, 0]);
        forward.render(0.0, &mut a);
        backward.render(0.0, &mut b);
        assert_eq!(a.pixel(16, 16), Some([255, 0, 0]), "the nearer plate is red");
        assert_eq!(a.rgb(), b.rgb(), "and the order of the list does not change one byte");
    }

    #[test]
    fn painting_over_puts_the_farther_object_in_front_and_the_depth_test_does_not() {
        let near = plate(-1.0, [1.0, 0.0, 0.0]);
        let far = plate(-2.0, [0.0, 0.0, 1.0]);
        let scene = Scene { camera: camera(), light: light(), objects: vec![near, far] };
        let mut painted = Frame::new(32, 32, [0, 0, 0]);
        scene.render_paint_over(0.0, &mut painted);
        assert_eq!(painted.pixel(16, 16), Some([0, 0, 255]), "the far plate was drawn last, so it wins");
        assert_eq!(painted.depth_at(16, 16), Some(f64::INFINITY), "and no depth was kept to disagree with it");
        let mut tested = Frame::new(32, 32, [0, 0, 0]);
        scene.render(0.0, &mut tested);
        assert_eq!(tested.pixel(16, 16), Some([255, 0, 0]), "the depth test keeps the nearer one");
        assert_ne!(painted.rgb(), tested.rgb(), "so the two draws are not the same picture");
    }

    /// A board on a quad tilted away from the camera.
    fn board_scene(sampler: Sampler) -> Scene {
        // Two colours that are neither the clear colour nor each other, so a
        // shade count can tell a board that reached the frame from a frame that
        // was never drawn into.
        let board = Texture::checkerboard(4, [255, 255, 255], [40, 60, 200], sampler);
        let quad = Geometry::textured(
            vec![
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(1.0, 1.0, -6.0),
                Vec3::new(-1.0, 1.0, -6.0),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
            vec![[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
        );
        Scene {
            camera: camera(),
            light: light(),
            objects: vec![Object::textured(quad, white(), Spin::STILL, board)],
        }
    }

    fn differing(a: &Frame, b: &Frame) -> usize {
        let mut n = 0;
        for y in 0..a.height() {
            for x in 0..a.width() {
                if a.pixel(x, y) != b.pixel(x, y) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn a_textured_surface_shows_its_texture_and_the_sampler_changes_the_picture() {
        let mut nearest = Frame::new(64, 64, [0, 0, 0]);
        board_scene(Sampler::Nearest).render(0.0, &mut nearest);
        let mut bilinear = Frame::new(64, 64, [0, 0, 0]);
        board_scene(Sampler::Bilinear).render(0.0, &mut bilinear);
        assert!(nearest.covered() > 100, "the board was drawn: {}", nearest.covered());
        let mut shades: Vec<[u8; 3]> = Vec::new();
        for y in 0..64 {
            for x in 0..64 {
                if let Some(px) = nearest.pixel(x, y)
                    && px != [0, 0, 0] && !shades.contains(&px) {
                        shades.push(px);
                    }
            }
        }
        assert!(shades.len() > 1, "a board of two colours reaches the frame: {}", shades.len());
        let d = differing(&nearest, &bilinear);
        assert!(d > 50, "the two samplers have to disagree on a board: {d} pixels");
    }

    #[test]
    fn the_affine_draw_of_a_textured_surface_is_a_different_picture() {
        let scene = board_scene(Sampler::Nearest);
        let mut correct = Frame::new(64, 64, [0, 0, 0]);
        scene.render(0.0, &mut correct);
        let mut affine = Frame::new(64, 64, [0, 0, 0]);
        scene.render_affine_uv(0.0, &mut affine);
        let d = differing(&correct, &affine);
        assert!(d > 50, "a board on a surface running away from the camera is not mapped the same affinely: {d} pixels");
    }

    #[test]
    fn every_object_reports_its_own_world_positions() {
        let scene = Scene {
            camera: camera(),
            light: light(),
            objects: vec![plate(-1.0, [1.0, 0.0, 0.0]), plate(-2.0, [0.0, 0.0, 1.0])],
        };
        let world = scene.world_positions(0.0);
        assert_eq!(world.len(), 2, "one list per object");
        assert_eq!(world.first().expect("one list per object").len(), 4);
        assert_eq!(world.get(1).and_then(|o| o.first()).expect("a second object").z, -2.0);
    }
}
