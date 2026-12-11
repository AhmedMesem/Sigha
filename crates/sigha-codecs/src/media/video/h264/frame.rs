#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub stride_y: usize,
    pub stride_c: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

/// The luma plane a picture of this size is allocated at: whole macroblocks in
/// both directions, because the decoder reconstructs 16x16 blocks.
///
/// This used to sit beside a `padded` that answered `stride_c * rows` with the
/// luma row count, which is twice what the two chroma planes hold and a shape
/// nothing allocated: 162,688 bytes for a 641x481 picture where `Frame::new`
/// takes 81,344 for the same two planes. It had no caller, and a ceiling written
/// on it would have counted a number that is not the one the allocation makes.
pub fn luma_plane(width: usize, height: usize) -> (usize, usize) {
    (width.div_ceil(16) * 16, height.div_ceil(16) * 16)
}

/// What `Frame::new` allocates for a picture of this size: 384 bytes a
/// macroblock, being 256 for luma and 128 for the two chroma planes. A ceiling
/// on the memory held at once has to count this, not the visible samples.
///
/// The number is `sigha_limits::padded_picture_bytes`', not a second copy of it:
/// that function is the rule the burhan certificate in `crates/burhan` proves a
/// ceiling over, and this is one of its readers. `usize::MAX` stands for "no
/// allocation this large", which is what `None` says.
pub fn allocation_bytes(width: usize, height: usize) -> usize {
    match sigha_limits::padded_picture_bytes(width as u64, height as u64) {
        Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
        None => usize::MAX,
    }
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Frame {
        let (stride_y, rows_y) = luma_plane(width, height);
        let stride_c = stride_y / 2;
        let rows_c = rows_y / 2;
        let frame = Frame {
            width,
            height,
            stride_y,
            stride_c,
            y: vec![0; stride_y * rows_y],
            u: vec![0; stride_c * rows_c],
            v: vec![0; stride_c * rows_c],
        };
        // The planes are allocated from the geometry, because the strides are
        // what the decoder indexes with. The total is the rule's, and this is
        // the check that the geometry still makes that number: a picture that
        // allocates something else is a different picture, and a ceiling proved
        // over the rule would not be about it.
        debug_assert_eq!(
            allocation_bytes(width, height),
            frame.y.len() + frame.u.len() + frame.v.len(),
            "Frame::new({width}, {height}) allocates a number the ceiling is not about"
        );
        frame
    }

    pub fn sample(&self, plane: usize, x: usize, y: usize) -> u8 {
        let (w, h) = if plane == 0 {
            (self.width, self.height)
        } else {
            (self.width.div_ceil(2), self.height.div_ceil(2))
        };
        let x = x.min(w.saturating_sub(1));
        let y = y.min(h.saturating_sub(1));
        match plane {
            0 => self.y[y * self.stride_y + x],
            1 => self.u[y * self.stride_c + x],
            _ => self.v[y * self.stride_c + x],
        }
    }

    pub fn set_sample(&mut self, plane: usize, x: usize, y: usize, value: u8) {
        match plane {
            0 => self.y[y * self.stride_y + x] = value,
            1 => self.u[y * self.stride_c + x] = value,
            _ => self.v[y * self.stride_c + x] = value,
        }
    }

    #[inline]
    pub fn residual_4x4(&self, plane: usize, x: usize, y: usize, pred: &[i32], pred_stride: usize, pred_at: usize) -> [i32; 16] {
        let (w, h) = if plane == 0 {
            (self.width, self.height)
        } else {
            (self.width.div_ceil(2), self.height.div_ceil(2))
        };
        let mut out = [0i32; 16];
        if x + 4 <= w && y + 4 <= h {
            let (buf, stride) = match plane {
                0 => (&self.y, self.stride_y),
                1 => (&self.u, self.stride_c),
                _ => (&self.v, self.stride_c),
            };
            for yy in 0..4 {
                let row = &buf[(y + yy) * stride + x..][..4];
                for xx in 0..4 {
                    out[yy * 4 + xx] = row[xx] as i32 - pred[pred_at + yy * pred_stride + xx];
                }
            }
        } else {
            for yy in 0..4 {
                for xx in 0..4 {
                    out[yy * 4 + xx] = self.sample(plane, x + xx, y + yy) as i32 - pred[pred_at + yy * pred_stride + xx];
                }
            }
        }
        out
    }

    pub fn samples_4x4(
        &self,
        x: usize,
        y: usize,
        have: super::intra::Neighbours,
        top_right: bool,
    ) -> super::intra::Samples4x4 {
        let mut top = [0i32; 8];
        let mut left = [0i32; 5];
        if have.top {
            for (i, t) in top.iter_mut().take(4).enumerate() {
                *t = self.sample(0, x + i, y - 1) as i32;
            }
            if top_right {
                for (i, t) in top.iter_mut().enumerate().skip(4) {
                    *t = self.sample(0, x + i, y - 1) as i32;
                }
            }
        }
        if have.left {
            for (i, l) in left.iter_mut().enumerate() {
                *l = self.sample(0, x - 1, y + i) as i32;
            }
        }
        let top_left = if have.top_left {
            self.sample(0, x - 1, y - 1) as i32
        } else {
            0
        };
        super::intra::Samples4x4 { top, left, top_left, have, top_right }
    }

    pub fn samples_block(
        &self,
        plane: usize,
        x: usize,
        y: usize,
        size: usize,
        have: super::intra::Neighbours,
    ) -> ([i32; 16], [i32; 16], i32) {
        
        debug_assert!(size <= 16);
        let mut top = [0i32; 16];
        let mut left = [0i32; 16];
        if have.top {
            for (i, t) in top.iter_mut().take(size).enumerate() {
                *t = self.sample(plane, x + i, y - 1) as i32;
            }
        }
        if have.left {
            for (i, l) in left.iter_mut().take(size).enumerate() {
                *l = self.sample(plane, x - 1, y + i) as i32;
            }
        }
        let top_left = if have.top_left {
            self.sample(plane, x - 1, y - 1) as i32
        } else {
            0
        };
        (top, left, top_left)
    }

    pub fn planes(&self) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut y = Vec::with_capacity(self.width * self.height);
        for row in 0..self.height {
            let start = row * self.stride_y;
            y.extend_from_slice(&self.y[start..start + self.width]);
        }
        let (cw, ch) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut u = Vec::with_capacity(cw * ch);
        let mut v = Vec::with_capacity(cw * ch);
        for row in 0..ch {
            let start = row * self.stride_c;
            u.extend_from_slice(&self.u[start..start + cw]);
            v.extend_from_slice(&self.v[start..start + cw]);
        }
        (y, u, v)
    }
}

#[cfg(test)]
mod allocation_binding {
    use super::*;

    /// The three sizes the burhan certificate names, the boundaries of a 16x16
    /// macroblock, and a sweep that lands on both sides of one.
    fn sizes() -> Vec<(usize, usize)> {
        let mut v = vec![(0, 0), (1, 1), (3, 3), (15, 15), (16, 16), (17, 15), (641, 481), (1920, 1080)];
        let mut s = 0x9E37_79B9_7F4A_7C15u64;
        for _ in 0..500 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            v.push(((s % 600) as usize, ((s >> 32) % 600) as usize));
        }
        v
    }

    /// The number a proof is about has to be the number the allocation makes.
    ///
    /// `allocation_bytes` is the rule, `Frame::new` is the allocation, and
    /// `sigha_limits::padded_picture_bytes` is what the burhan certificate in
    /// `crates/burhan` proves a ceiling over. All three are compared here
    /// because two of them agreeing with each other and not with the third is
    /// exactly the defect this test exists for: a ceiling on a number nothing
    /// allocates.
    #[test]
    fn the_allocation_the_kernel_proves_is_the_one_frame_new_makes() {
        for (w, h) in sizes() {
            let counted = allocation_bytes(w, h);
            let f = Frame::new(w, h);
            let real = f.y.len() + f.u.len() + f.v.len();
            assert_eq!(
                real, counted,
                "Frame::new({w}, {h}) allocates {real} bytes; allocation_bytes says {counted}"
            );
            assert_eq!(
                sigha_limits::padded_picture_bytes(w as u64, h as u64),
                Some(counted as u64),
                "sigha_limits::padded_picture_bytes disagrees with allocation_bytes at {w}x{h}"
            );
        }
    }
}
