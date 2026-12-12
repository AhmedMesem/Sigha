//! The merge seam: a video frame as a surface in the scene, with the mesh drawn
//! over it, in one picture.
//!
//! Nothing here touches a window, a decoder or a file. A frame that has already
//! been decoded is turned into a texture, the texture becomes a surface the
//! camera sees whole, and the overlay is an ordinary object in front of it. The
//! two go through one renderer with one depth buffer, so "3D over video" is not
//! two pictures composited afterwards: a triangle that is behind the surface is
//! hidden by it, and a triangle in front of it covers it, from the same depth
//! test.
//!
//! The colour conversion from a decoder's planes to texels is not here. It is
//! one conversion in one place, in the video module that already owns it, and a
//! second copy in this file would be a second answer to what a YUV triple means.

use crate::scene::{Camera, DirectionalLight, Frame, Geometry, Material, Object, Sampler, Scene, Texture, Vec3};
use crate::codecs::media::video::color::{self, Matrix, Range};
use crate::codecs::media::video::mpeg4_decode::Frame as Decoded;

/// The full vertical field of view of the preview camera, in degrees.
pub const FOVY_DEG: f64 = 45.0;

/// How far in front of the camera the video surface stands, in world units.
pub const SURFACE_DISTANCE: f64 = 4.0;

/// The camera that looks at the surface square on. The surface is sized for it,
/// so the frame fills the picture exactly at this distance and a mesh with a
/// radius up to about one unit sits between the camera and the surface.
pub fn camera() -> Camera {
    Camera {
        eye: Vec3::new(0.0, 0.0, SURFACE_DISTANCE - 1.0),
        target: Vec3::new(0.0, 0.0, -1.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fovy_deg: FOVY_DEG,
        near: 0.05,
        far: 100.0,
    }
}

/// A quad, one unit behind the origin, that the camera sees exactly.
///
/// The texture's `v` runs down and the world's `y` runs up, so the bottom of the
/// surface carries `v = 1`. Getting that backwards shows a video upside down and
/// is worth a test rather than a comment.
pub fn surface(view_aspect: f64, frame_aspect: f64) -> Geometry {
    let view_half_h = SURFACE_DISTANCE * (FOVY_DEG.to_radians() * 0.5).tan();
    let view_half_w = view_half_h * view_aspect.max(1e-6);
    // The frame keeps its own shape. A frame wider than the picture is as wide
    // as the picture and shorter than it; a narrower one is as tall as the
    // picture and narrower. Stretching a 16:9 frame into a 4:3 picture is a
    // defect a person sees immediately and no assertion on a square frame
    // catches, which is why this is a test and not a comment.
    let frame_aspect = frame_aspect.max(1e-6);
    let (half_w, half_h) = if frame_aspect >= view_aspect.max(1e-6) {
        (view_half_w, view_half_w / frame_aspect)
    } else {
        (view_half_h * frame_aspect, view_half_h)
    };
    let z = -1.0;
    let positions = vec![
        Vec3::new(-half_w, -half_h, z),
        Vec3::new(half_w, -half_h, z),
        Vec3::new(half_w, half_h, z),
        Vec3::new(-half_w, half_h, z),
    ];
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    let corner_uvs = vec![
        [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        [[0.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    ];
    Geometry::textured(positions, triangles, corner_uvs)
}

/// A material that shows a texture exactly as it is: full albedo, fully lit
/// without needing a light, so the frame's colours are not shaded by the scene's
/// lighting model.
pub fn surface_material() -> Material {
    Material { albedo: [1.0, 1.0, 1.0], ambient: 1.0 }
}

/// A light from the camera's side, so a mesh in front of the frame is lit rather
/// than black. It does not reach the video surface, which is fully ambient.
pub fn light() -> DirectionalLight {
    DirectionalLight { travel: Vec3::new(-0.35, -0.55, -0.75), color: [1.0, 1.0, 1.0], intensity: 1.0 }
}

/// The frame as a surface, with `overlay` in front of it when there is one.
pub fn scene(aspect: f64, frame: Texture, overlay: Option<Object>) -> Scene {
    let frame_aspect = if frame.height == 0 { 1.0 } else { frame.width as f64 / frame.height as f64 };
    let mut objects = Vec::with_capacity(1 + usize::from(overlay.is_some()));
    // The surface first, so the overlay's triangles are offered to each pixel
    // afterwards. The depth test decides what is in front, not this order.
    objects.push(Object::textured(surface(aspect, frame_aspect), surface_material(), crate::scene::Spin::STILL, frame));
    if let Some(object) = overlay {
        objects.push(object);
    }
    Scene { camera: camera(), light: light(), objects }
}

/// The picture: a frame of `width` by `height` pixels.
pub fn render(width: u32, height: u32, background: [u8; 3], frame: Texture, overlay: Option<Object>, t: f64) -> Frame {
    let mut picture = Frame::new(width, height, background);
    let aspect = if height == 0 { 1.0 } else { width as f64 / height as f64 };
    scene(aspect, frame, overlay).render(t, &mut picture);
    picture
}

/// A texture from a grid of texels that are already colour. The decoder's planes
/// become these through the video module's own conversion, which is why this
/// takes texels rather than a frame.
pub fn texture(width: usize, height: usize, texels: Vec<[u8; 3]>, sampler: Sampler) -> Option<Texture> {
    Texture::new(width, height, texels, sampler)
}

/// A decoded frame as a texture, through the video module's own conversion.
///
/// The decoder's planes are padded to a macroblock grid or left tight, and the
/// frame says which; `visible()` trims the padding, so the texture is the
/// picture rather than the picture plus the rows the decoder had to round up to.
/// The colour matrix and range are the caller's, because which pair applies is a
/// property of the stream rather than of the frame.
pub fn texture_from_frame(frame: &Decoded, matrix: Matrix, range: Range, sampler: Sampler) -> Option<Texture> {
    let visible = frame.visible();
    let (w, h) = (visible.width, visible.height);
    if w == 0 || h == 0 {
        return None;
    }
    let (stride_y, stride_c) = visible.strides();
    let mut rgb = vec![0u8; w * h * 3];
    color::yuv420p_to_rgb24(&visible.y, &visible.u, &visible.v, w, h, stride_y, stride_c, matrix, range, &mut rgb);
    let texels: Vec<[u8; 3]> = rgb.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect();
    Texture::new(w, h, texels, sampler)
}


/// The picture of a real video at a time: the last frame at or before `at` as the
/// surface, with `overlay` in front of it.
///
/// Returns the picture, the time of the frame that was actually drawn, and the
/// note the colour choice made. The note is the interesting third value: a file
/// that names its matrix and range gets none, and a file that does not gets the
/// sentence saying what was assumed, which is the same distinction the mesh side
/// makes between what a file said and what was adopted.
///
/// Decoding is forward from the first frame, because there is no seek in the
/// source: a time costs the frames before it. That is honest for a preview and
/// wrong for playback, and the caller is a preview.
pub fn render_video_at(
    path: &str,
    at: f64,
    width: u32,
    height: u32,
    overlay: Option<Object>,
) -> Result<(Frame, f64, Option<String>), String> {
    let mut source = crate::codecs::media::video::source::Source::open(path).map_err(|e| format!("{path}: {e:?}"))?;
    let choice = source.color_choice();
    let mut last: Option<(f64, Texture)> = None;
    while let Some((time, frame)) = source.next_frame().map_err(|e| format!("{path}: {e:?}"))? {
        let texture = texture_from_frame(frame, choice.matrix, choice.range, Sampler::Bilinear)
            .ok_or_else(|| format!("{path}: a frame at {time} has no pixels"))?;
        last = Some((time, texture));
        if time >= at {
            break;
        }
    }
    let (time, texture) = last.ok_or_else(|| format!("{path}: no frames decoded"))?;
    Ok((render(width, height, [0, 0, 0], texture, overlay, time), time, choice.note))
}
