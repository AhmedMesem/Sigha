//! A texture, and the two ways of reading it.
//!
//! A texture is a grid of bytes with a coordinate system on it: `u` runs across,
//! `v` runs down, and both repeat, so a coordinate outside 0 to 1 wraps round.
//! Texel centres sit at half-integer positions in that coordinate space, which
//! is why the bilinear tap subtracts a half before it takes the floor: the texel
//! a coordinate is nearest to is the one whose centre is nearest, not the one
//! whose corner it is past.
//!
//! Nearest takes the texel the coordinate falls inside. Bilinear takes the four
//! around it and weights them by how close the coordinate is to each, which is
//! the difference that shows up on a checkerboard seen at a grazing angle: the
//! nearest sampler turns the board into blocks a texel wide, and the bilinear
//! one smears each boundary across the width of a texel, and the two disagree on
//! a countable number of pixels. If they ever agree everywhere, the sampler is
//! not doing anything.

/// Which texel a coordinate lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampler {
    /// The one texel the coordinate falls inside.
    Nearest,
    /// The four around it, weighted by distance.
    Bilinear,
}

/// A grid of colour with a sampler attached.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub width: usize,
    pub height: usize,
    /// Row-major, first row first, three bytes per texel.
    pub texels: Vec<[u8; 3]>,
    pub sampler: Sampler,
}

impl Texture {
    /// A texture from texels that have to be the right number of them.
    pub fn new(width: usize, height: usize, texels: Vec<[u8; 3]>, sampler: Sampler) -> Option<Texture> {
        if width == 0 || height == 0 || texels.len() != width * height {
            return None;
        }
        Some(Texture { width, height, texels, sampler })
    }

    /// A board of `cells` by `cells` squares over the whole texture, alternating
    /// between two colours. The edge of every square is a place where the two
    /// samplers must disagree, which is what makes it a fixture rather than
    /// decoration.
    pub fn checkerboard(cells: usize, a: [u8; 3], b: [u8; 3], sampler: Sampler) -> Texture {
        let cells = cells.max(1);
        let width = cells * 4;
        let height = cells * 4;
        let mut texels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let odd = (x * cells / width + y * cells / height) % 2 == 1;
                texels.push(if odd { b } else { a });
            }
        }
        Texture { width, height, texels, sampler }
    }

    /// The texel at a grid position, with the coordinate wrapped, so a caller
    /// never has to know about the edges.
    pub fn texel(&self, x: usize, y: usize) -> [u8; 3] {
        if self.width == 0 || self.height == 0 {
            return [0, 0, 0];
        }
        let x = x % self.width;
        let y = y % self.height;
        self.texels.get(y * self.width + x).copied().unwrap_or([0, 0, 0])
    }

    /// The colour at a coordinate, by whichever sampler this texture carries.
    pub fn sample(&self, uv: [f64; 2]) -> [u8; 3] {
        match self.sampler {
            Sampler::Nearest => self.sample_nearest(uv),
            Sampler::Bilinear => self.sample_bilinear(uv),
        }
    }

    fn wrapped(&self, u: f64) -> f64 {
        let f = u - u.floor();
        if f.is_finite() { f } else { 0.0 }
    }

    pub fn sample_nearest(&self, uv: [f64; 2]) -> [u8; 3] {
        if self.width == 0 || self.height == 0 {
            return [0, 0, 0];
        }
        let x = (self.wrapped(uv[0]) * self.width as f64).floor() as usize;
        let y = (self.wrapped(uv[1]) * self.height as f64).floor() as usize;
        self.texel(x.min(self.width - 1), y.min(self.height - 1))
    }

    // k is the 0..4 loop index and every texel in this file is four bytes wide.
    #[allow(clippy::indexing_slicing)]
    pub fn sample_bilinear(&self, uv: [f64; 2]) -> [u8; 3] {
        if self.width == 0 || self.height == 0 {
            return [0, 0, 0];
        }
        // Texel centres are at half-integer positions in texture space, so the
        // tap position is the coordinate scaled to texels and moved back by half
        // a texel.
        let fu = self.wrapped(uv[0]) * self.width as f64 - 0.5;
        let fv = self.wrapped(uv[1]) * self.height as f64 - 0.5;
        let x0 = fu.floor();
        let y0 = fv.floor();
        let tx = fu - x0;
        let ty = fv - y0;
        let x0 = x0 as i64;
        let y0 = y0 as i64;
        let at = |x: i64, y: i64| {
            let xi = x.rem_euclid(self.width as i64) as usize;
            let yi = y.rem_euclid(self.height as i64) as usize;
            self.texel(xi, yi)
        };
        let (c00, c10, c01, c11) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
        let mut out = [0u8; 3];
        for k in 0..3 {
            let a = c00[k] as f64 * (1.0 - tx) + c10[k] as f64 * tx;
            let b = c01[k] as f64 * (1.0 - tx) + c11[k] as f64 * tx;
            out[k] = (a * (1.0 - ty) + b * ty).round().clamp(0.0, 255.0) as u8;
        }
        out
    }
}

/// A texel over a shaded surface: the light's colour and the texture's, each
/// scaled by the other in sixteenths of a byte.
// k is the 0..4 loop index and both colours are three bytes wide.
#[allow(clippy::indexing_slicing)]
pub fn modulate(base: [u8; 3], texel: [u8; 3]) -> [u8; 3] {
    let mut out = [0u8; 3];
    for k in 0..3 {
        out[k] = ((base[k] as u32 * texel[k] as u32 + 127) / 255) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(sampler: Sampler) -> Texture {
        Texture::checkerboard(2, [255, 255, 255], [0, 0, 0], sampler)
    }

    #[test]
    fn a_checkerboard_alternates_and_the_edges_line_up() {
        let t = board(Sampler::Nearest);
        assert_eq!((t.width, t.height), (8, 8), "two cells of four texels");
        assert_eq!(t.texel(0, 0), [255, 255, 255]);
        assert_eq!(t.texel(4, 0), [0, 0, 0], "the next cell along is the other colour");
        assert_eq!(t.texel(0, 4), [0, 0, 0]);
        assert_eq!(t.texel(4, 4), [255, 255, 255]);
        assert_eq!(t.texel(8, 0), [255, 255, 255], "and the coordinate wraps");
    }

    #[test]
    fn nearest_takes_the_texel_the_coordinate_is_inside() {
        let t = board(Sampler::Nearest);
        assert_eq!(t.sample_nearest([0.01, 0.01]), [255, 255, 255], "inside the first cell");
        assert_eq!(t.sample_nearest([0.51, 0.01]), [0, 0, 0], "just past its middle, in the second");
        assert_eq!(t.sample_nearest([0.49, 0.01]), [255, 255, 255], "just short of it, still in the first");
        assert_eq!(t.sample_nearest([-0.01, 0.01]), [0, 0, 0], "and it wraps the other way too");
    }

    #[test]
    fn bilinear_blends_across_a_boundary_and_nearest_does_not() {
        let n = board(Sampler::Nearest);
        let b = board(Sampler::Bilinear);
        // The boundary between the first and second cell is at u = 0.5, which is
        // texel 4 of 8: a coordinate a quarter of a texel either side of it is
        // inside one cell or the other for nearest, and a blend for bilinear.
        let just_before = [0.5 - 0.25 / 8.0, 0.03];
        let just_after = [0.5 + 0.25 / 8.0, 0.03];
        assert_eq!(n.sample_nearest(just_before), [255, 255, 255]);
        assert_eq!(n.sample_nearest(just_after), [0, 0, 0]);
        let a = b.sample_bilinear(just_before)[0];
        let c = b.sample_bilinear(just_after)[0];
        assert!(a > 100 && a < 200, "a quarter of a texel from the boundary is a quarter of the way over: {a}");
        assert_eq!(255 - a, c, "and the same distance on the other side is the same distance over");
        assert_ne!(n.sample_nearest(just_before), b.sample_bilinear(just_before), "the two samplers disagree here");
    }

    #[test]
    fn bilinear_returns_the_texel_itself_at_a_texel_centre() {
        let b = board(Sampler::Bilinear);
        // Texel 0 of 8 covers 0 to 0.125, so its centre is at 0.0625.
        assert_eq!(b.sample_bilinear([0.0625, 0.0625]), [255, 255, 255]);
        assert_eq!(b.sample_bilinear([0.5625, 0.0625]), [0, 0, 0]);
    }

    #[test]
    fn a_texture_with_the_wrong_number_of_texels_is_not_a_texture() {
        assert!(Texture::new(2, 2, vec![[0, 0, 0]; 3], Sampler::Nearest).is_none());
        assert!(Texture::new(2, 2, vec![[0, 0, 0]; 4], Sampler::Nearest).is_some());
        assert!(Texture::new(0, 2, vec![], Sampler::Nearest).is_none());
    }

    #[test]
    fn modulating_a_texel_by_a_surface_scales_both_ways() {
        assert_eq!(modulate([255, 255, 255], [255, 255, 255]), [255, 255, 255]);
        assert_eq!(modulate([255, 0, 128], [0, 255, 0]), [0, 0, 0]);
        assert_eq!(modulate([128, 128, 128], [255, 255, 255]), [128, 128, 128]);
        assert_eq!(modulate([0, 0, 0], [255, 255, 255]), [0, 0, 0]);
    }
}
