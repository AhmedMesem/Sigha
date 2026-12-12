//! A frame: the colour and the depth of every pixel, and nothing else.
//!
//! The colour is three bytes per pixel in sRGB order, which is what the writers
//! in this tree already take. The depth is the value the projection produced,
//! from -1 at the near plane to +1 at the far plane, kept in f64 so that two
//! surfaces a millimetre apart in a metre of scene still compare unequal.
//! A pixel no surface has reached keeps `f64::INFINITY` as its depth, which is
//! what makes "was anything drawn here" a question with one answer.

#[derive(Clone, Debug)]
pub struct Frame {
    width: u32,
    height: u32,
    clear: [u8; 3],
    rgb: Vec<u8>,
    depth: Vec<f64>,
}

/// How many pixels a draw covered, and what it had to skip to get there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Triangles handed to the rasterizer, after clipping.
    pub triangles: u64,
    /// Triangles that came out of the near plane facing the camera.
    pub drawn: u64,
    /// Triangles turned away from the camera and not drawn.
    pub culled: u64,
    /// Triangles with no area on screen at all.
    pub degenerate: u64,
    /// Pixels written.
    pub pixels: u64,
    /// Pixels a triangle covered but lost to a nearer one.
    pub hidden: u64,
    /// Triangles that were entirely behind the camera, or left nothing to draw.
    pub clipped: u64,
}

impl Frame {
    pub fn new(width: u32, height: u32, clear: [u8; 3]) -> Frame {
        let n = width as usize * height as usize;
        let mut frame = Frame { width, height, clear, rgb: vec![0; n * 3], depth: vec![f64::INFINITY; n] };
        frame.reset();
        frame
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn clear_color(&self) -> [u8; 3] {
        self.clear
    }

    pub fn aspect(&self) -> f64 {
        if self.height == 0 {
            return 1.0;
        }
        self.width as f64 / self.height as f64
    }

    /// Back to the frame as it was made: every pixel the clear colour and every
    /// depth infinite.
    ///
    /// This is not an optimisation. A renderer that keeps the previous frame's
    /// depth buffer draws a different picture depending on what was drawn before
    /// it, which is the quietest way for an animation to be wrong.
    pub fn reset(&mut self) {
        self.rgb.fill(0);
        self.depth.fill(f64::INFINITY);
        let clear = self.clear;
        for px in self.rgb.as_chunks_mut::<3>().0 {
            px.copy_from_slice(&clear);
        }
    }

    fn index(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(y as usize * self.width as usize + x as usize)
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        let i = self.index(x, y)?;
        let at = i * 3;
        let px = self.rgb.get(at..at + 3)?;
        Some([*px.first()?, *px.get(1)?, *px.get(2)?])
    }

    pub fn depth_at(&self, x: u32, y: u32) -> Option<f64> {
        let i = self.index(x, y)?;
        self.depth.get(i).copied()
    }

    /// How many pixels a surface reached.
    pub fn covered(&self) -> usize {
        self.depth.iter().filter(|d| d.is_finite()).count()
    }

    pub fn rgb(&self) -> &[u8] {
        &self.rgb
    }

    /// Writes a pixel if nothing nearer has been written there.
    ///
    /// Returns true when the pixel took the colour. A point outside the frame is
    /// not an error: a triangle that hangs off the edge is drawn by the part
    /// that is on it.
    pub fn plot(&mut self, x: u32, y: u32, z: f64, rgb: [u8; 3]) -> bool {
        if !z.is_finite() {
            return false;
        }
        let Some(i) = self.index(x, y) else {
            return false;
        };
        let Some(depth) = self.depth.get_mut(i) else {
            return false;
        };
        if z >= *depth {
            return false;
        }
        *depth = z;
        let at = i * 3;
        if let Some(px) = self.rgb.get_mut(at..at + 3) {
            px.copy_from_slice(&rgb);
        }
        true
    }

    /// Writes a pixel with no depth test at all: whatever is drawn last is what
    /// is seen, and the depth buffer is neither consulted nor changed.
    ///
    /// This is painter's algorithm with a perfect painter. It is here so that a
    /// check can show the depth test is doing work; nothing in this tree draws a
    /// frame this way, and a frame drawn this way has no depths to ask about.
    pub fn paint(&mut self, x: u32, y: u32, rgb: [u8; 3]) -> bool {
        let Some(i) = self.index(x, y) else {
            return false;
        };
        let at = i * 3;
        match self.rgb.get_mut(at..at + 3) {
            Some(px) => {
                px.copy_from_slice(&rgb);
                true
            }
            None => false,
        }
    }
}
