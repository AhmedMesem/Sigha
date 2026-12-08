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

use crate::base::scene::{Camera, DirectionalLight, Frame, Geometry, Material, Object, Sampler, Scene, Texture, Vec3};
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
    objects.push(Object::textured(surface(aspect, frame_aspect), surface_material(), crate::base::scene::Spin::STILL, frame));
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
    let texels: Vec<[u8; 3]> = rgb.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::scene::Spin;

    fn solid(w: usize, h: usize, colour: [u8; 3]) -> Texture {
        texture(w, h, vec![colour; w * h], Sampler::Nearest).expect("a texture of the right size")
    }

    fn pixel(picture: &Frame, x: u32, y: u32) -> [u8; 3] {
        picture.pixel(x, y).expect("inside the picture")
    }

    #[test]
    fn the_frame_fills_the_picture_when_it_has_the_picture_shape() {
        // 8 by 6 is 4:3, the same shape as a 64 by 48 picture.
        let picture = render(64, 48, [0, 0, 0], solid(8, 6, [200, 40, 20]), None, 0.0);
        for (x, y) in [(0, 0), (63, 0), (0, 47), (63, 47), (32, 24)] {
            assert_eq!(pixel(&picture, x, y), [200, 40, 20], "the frame covers {x},{y}");
        }
    }

    /// The surface's v runs down and the world's y runs up. A frame whose top
    /// row is red and whose bottom row is blue has to come out red on top.
    #[test]
    fn the_frame_is_not_upside_down() {
        let texels: Vec<[u8; 3]> = (0..16)
            .map(|i| if i < 8 { [255, 0, 0] } else { [0, 0, 255] })
            .collect();
        let tex = texture(4, 4, texels, Sampler::Nearest).expect("4 by 4");
        let _ = &tex;
        let picture = render(64, 48, [0, 0, 0], tex, None, 0.0);
        assert_eq!(pixel(&picture, 32, 2), [255, 0, 0], "the top of the picture is the top of the frame");
        assert_eq!(pixel(&picture, 32, 45), [0, 0, 255], "the bottom is the bottom");
    }

    /// The mesh is in front of the frame, and the depth test is what puts it
    /// there: the same draw with the depth test off must not put it behind.
    #[test]
    fn the_mesh_is_drawn_over_the_frame() {
        let positions = vec![
            Vec3::new(-0.5, -0.5, 0.0),
            Vec3::new(0.5, -0.5, 0.0),
            Vec3::new(0.5, 0.5, 0.0),
            Vec3::new(-0.5, 0.5, 0.0),
        ];
        let geometry = Geometry::flat(positions, vec![[0, 1, 2], [0, 2, 3]]);
        let material = Material { albedo: [0.0, 1.0, 0.0], ambient: 1.0 };
        let overlay = Object::still(geometry, material);
        let picture = render(64, 48, [0, 0, 0], solid(8, 6, [200, 40, 20]), Some(overlay), 0.0);
        let middle = pixel(&picture, 32, 24);
        assert!(middle[1] > 200 && middle[0] < 40, "the mesh is over the frame at the centre: {middle:?}");
        assert_eq!(pixel(&picture, 1, 1), [200, 40, 20], "the frame shows where the mesh is not");
    }

    /// A mesh behind the surface is hidden by it. This is what "one renderer"
    /// buys: a second composite would have drawn it on top of the video.
    #[test]
    fn a_mesh_behind_the_surface_is_hidden_by_it() {
        let positions = vec![
            Vec3::new(-0.5, -0.5, -2.0),
            Vec3::new(0.5, -0.5, -2.0),
            Vec3::new(0.5, 0.5, -2.0),
            Vec3::new(-0.5, 0.5, -2.0),
        ];
        let geometry = Geometry::flat(positions, vec![[0, 1, 2], [0, 2, 3]]);
        let material = Material { albedo: [0.0, 1.0, 0.0], ambient: 1.0 };
        let overlay = Object::still(geometry, material);
        let picture = render(64, 48, [0, 0, 0], solid(8, 6, [200, 40, 20]), Some(overlay), 0.0);
        assert_eq!(pixel(&picture, 32, 24), [200, 40, 20], "the surface covers the mesh behind it");
    }

    #[test]
    fn a_spinning_overlay_moves_with_the_clock() {
        let positions = vec![
            Vec3::new(-0.4, -0.6, 0.0),
            Vec3::new(0.4, -0.6, 0.0),
            Vec3::new(0.0, 0.6, 0.0),
        ];
        let geometry = Geometry::flat(positions, vec![[0, 1, 2]]);
        let material = Material { albedo: [0.0, 1.0, 0.0], ambient: 1.0 };
        let spin = Spin { axis: Vec3::new(0.0, 1.0, 0.0), period: 4.0, lift: 0.0 };
        let overlay = Object::new(geometry, material, spin);
        let frame = solid(8, 6, [200, 40, 20]);
        let a = render(64, 48, [0, 0, 0], frame.clone(), Some(overlay.clone()), 0.0);
        let b = render(64, 48, [0, 0, 0], frame, Some(overlay), 1.0);
        assert_ne!(a.rgb(), b.rgb(), "a quarter turn later the picture is different");
    }


    /// The plane walk is the part that is easy to get wrong: a frame whose top
    /// half is white and bottom half black has to give a texture whose first row
    /// is bright and whose last row is dark. If the rows are swapped the video
    /// is upside down, and if the chroma stride is wrong the colours smear.
    #[test]
    fn a_decoded_frame_becomes_a_texture_the_right_way_up() {
        let (w, h) = (4usize, 4usize);
        let mut y = vec![235u8; w * h];
        for row in 2..4 {
            for col in 0..w {
                y[row * w + col] = 16;
            }
        }
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let frame = Decoded { width: w, height: h, y, u: vec![128u8; cw * ch], v: vec![128u8; cw * ch] };
        let tex = texture_from_frame(&frame, Matrix::Bt709, Range::Limited, Sampler::Nearest).expect("a texture");
        assert_eq!((tex.width, tex.height), (w, h), "the texture is the picture, not the padding");
        let top = tex.texel(0, 0);
        let bottom = tex.texel(0, 3);
        assert!(top[0] > 200 && top[1] > 200 && top[2] > 200, "the white half is bright: {top:?}");
        assert!(bottom[0] < 60 && bottom[1] < 60 && bottom[2] < 60, "the black half is dark: {bottom:?}");
        assert_eq!(top, tex.texel(3, 0), "the row is uniform across");
    }



    /// The function reads a file, so the case that has to be pinned in the tree
    /// is the one where the file is not there: an error that names the path
    /// rather than a panic or an empty picture. The decoded case is measured by
    /// the probe in the report, because a fixture video is not something to add
    /// to this tree.
    #[test]
    fn a_path_that_is_not_a_video_is_an_error_that_names_it() {
        let err = render_video_at("/tmp/sigha-no-such-clip.mp4", 0.0, 64, 48, None).unwrap_err();
        assert!(err.contains("sigha-no-such-clip.mp4"), "the error names the file: {err}");
    }

    /// A frame that is not the picture's shape keeps its own shape, and the
    /// space it does not fill is the background the caller chose.
    ///
    /// Two things are asserted rather than described. The drawn shape is
    /// measured as a width-to-height ratio and compared with 16 by 9, not with a
    /// pixel count, so a change to the picture size cannot make it pass. And the
    /// band is compared with the background the scene was given, which is not
    /// black here, so a letterbox that hardcodes black fails.
    #[test]
    fn a_wider_frame_keeps_its_shape_and_leaves_bands_of_the_background() {
        let background = [10, 20, 30];
        let frame_colour = [200, 40, 20];
        let picture = render(64, 48, background, solid(16, 9, frame_colour), None, 0.0);

        assert_eq!(pixel(&picture, 32, 0), background, "the top band is the background");
        assert_eq!(pixel(&picture, 32, 47), background, "the bottom band is the background");
        assert_eq!(pixel(&picture, 32, 24), frame_colour, "the frame is in the middle");

        // The drawn shape, measured: how far the frame reaches across and down
        // through the centre.
        let mut wide = 0;
        for x in 0..64 {
            if pixel(&picture, x, 24) == frame_colour {
                wide += 1;
            }
        }
        let mut tall = 0;
        for y in 0..48 {
            if pixel(&picture, 32, y) == frame_colour {
                tall += 1;
            }
        }
        let ratio = wide as f64 / tall as f64;
        assert!(
            (ratio - 16.0 / 9.0).abs() < 0.05,
            "the frame keeps its own shape: {wide} by {tall} is {ratio:.3}, and 16 by 9 is 1.778"
        );

        // And the bands are equal, because the frame is centred.
        let mut top = 0;
        while top < 48 && pixel(&picture, 32, top) == background {
            top += 1;
        }
        let mut bottom = 0;
        while bottom < 48 && pixel(&picture, 32, 47 - bottom) == background {
            bottom += 1;
        }
        assert_eq!(top, bottom, "the bars are equal: {top} above, {bottom} below");
    }
}
