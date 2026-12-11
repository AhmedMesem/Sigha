#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    
    L8,
    
    La8,
    
    L16,
    
    La16,
    
    Rgb8,
    
    Rgba8,
    
    Rgb16,
    
    Rgba16,
}

impl Color {
    
    pub fn channels(self) -> usize {
        match self {
            Color::L8 | Color::L16 => 1,
            Color::La8 | Color::La16 => 2,
            Color::Rgb8 | Color::Rgb16 => 3,
            Color::Rgba8 | Color::Rgba16 => 4,
        }
    }

    pub fn depth(self) -> usize {
        match self {
            Color::L16 | Color::La16 | Color::Rgb16 | Color::Rgba16 => 16,
            _ => 8,
        }
    }

    pub fn row_bytes(self, width: u32) -> usize {
        width as usize * self.channels() * self.depth() / 8
    }
}

macro_rules! buffer8 {
    ($name:ident, $color:ident, $ch:expr, $px:ty) => {
        
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name {
            width: u32,
            height: u32,
            data: Vec<u8>,
        }

        impl $name {
            
            pub const COLOR: Color = Color::$color;

            pub fn new(width: u32, height: u32) -> $name {
                $name { width, height, data: vec![0u8; Color::$color.row_bytes(width) * height as usize] }
            }

            pub fn from_raw(width: u32, height: u32, data: Vec<u8>) -> Option<$name> {
                if data.len() != Color::$color.row_bytes(width) * height as usize {
                    return None;
                }
                Some($name { width, height, data })
            }

            pub fn from_pixel(width: u32, height: u32, value: $px) -> $name {
                let mut b = $name::new(width, height);
                for p in b.data.chunks_exact_mut($ch) {
                    p.copy_from_slice(&value);
                }
                b
            }

            pub fn from_fn(width: u32, height: u32, mut f: impl FnMut(u32, u32) -> $px) -> $name {
                let mut b = $name::new(width, height);
                for y in 0..height {
                    for x in 0..width {
                        let i = (y as usize * width as usize + x as usize) * $ch;
                        b.data[i..i + $ch].copy_from_slice(&f(x, y));
                    }
                }
                b
            }

            pub fn width(&self) -> u32 {
                self.width
            }

            pub fn height(&self) -> u32 {
                self.height
            }

            pub fn dimensions(&self) -> (u32, u32) {
                (self.width, self.height)
            }

            pub fn as_raw(&self) -> &[u8] {
                &self.data
            }

            pub fn into_raw(self) -> Vec<u8> {
                self.data
            }

            pub fn pixels(&self) -> impl Iterator<Item = &$px> {
                self.data.chunks_exact($ch).map(|c| {
                    let p: &$px = c.try_into().expect("chunks_exact yields one pixel");
                    p
                })
            }

            pub fn get_pixel(&self, x: u32, y: u32) -> $px {
                let i = (y as usize * self.width as usize + x as usize) * $ch;
                let p: $px = self.data[i..i + $ch].try_into().expect("one pixel");
                p
            }

            pub fn put_pixel(&mut self, x: u32, y: u32, v: $px) {
                let i = (y as usize * self.width as usize + x as usize) * $ch;
                self.data[i..i + $ch].copy_from_slice(&v);
            }

            pub fn rows(&self) -> impl Iterator<Item = &[u8]> {
                let rb = self.width as usize * $ch;
                self.data.chunks_exact(rb.max(1))
            }

            pub fn pixels_mut(&mut self) -> impl Iterator<Item = &mut $px> {
                self.data.chunks_exact_mut($ch).map(|c| {
                    let p: &mut $px = c.try_into().expect("chunks_exact yields one pixel");
                    p
                })
            }

            pub fn enumerate_pixels_mut(&mut self) -> impl Iterator<Item = (u32, u32, &mut $px)> {
                let w = self.width as usize;
                self.data.chunks_exact_mut($ch).enumerate().map(move |(i, c)| {
                    let p: &mut $px = c.try_into().expect("chunks_exact yields one pixel");
                    ((i % w) as u32, (i / w) as u32, p)
                })
            }
        }
    };
}

macro_rules! buffer16 {
    ($name:ident, $color:ident, $ch:expr, $px:ty) => {
        
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name {
            width: u32,
            height: u32,
            data: Vec<u16>,
        }

        impl $name {
            
            pub const COLOR: Color = Color::$color;

            pub fn new(width: u32, height: u32) -> $name {
                let n = width as usize * height as usize * $ch;
                $name { width, height, data: vec![0u16; n] }
            }

            pub fn from_raw(width: u32, height: u32, data: Vec<u16>) -> Option<$name> {
                if data.len() != width as usize * height as usize * $ch {
                    return None;
                }
                Some($name { width, height, data })
            }

            pub fn width(&self) -> u32 {
                self.width
            }

            pub fn height(&self) -> u32 {
                self.height
            }

            pub fn dimensions(&self) -> (u32, u32) {
                (self.width, self.height)
            }

            pub fn as_raw(&self) -> &[u16] {
                &self.data
            }

            pub fn into_raw(self) -> Vec<u16> {
                self.data
            }

            pub fn get_pixel(&self, x: u32, y: u32) -> [u16; $ch] {
                let i = (y as usize * self.width as usize + x as usize) * $ch;
                let mut out = [0u16; $ch];
                out.copy_from_slice(&self.data[i..i + $ch]);
                out
            }
        }
    };
}

buffer8!(L8, L8, 1, [u8; 1]);
buffer8!(La8, La8, 2, [u8; 2]);
buffer8!(Rgb8, Rgb8, 3, [u8; 3]);
buffer8!(Rgba8, Rgba8, 4, [u8; 4]);
buffer16!(L16, L16, 1, u16);
buffer16!(La16, La16, 2, u16);
buffer16!(Rgb16, Rgb16, 3, u16);
buffer16!(Rgba16, Rgba16, 4, u16);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pix {
    L8(L8),
    La8(La8),
    L16(L16),
    La16(La16),
    Rgb8(Rgb8),
    Rgba8(Rgba8),
    Rgb16(Rgb16),
    Rgba16(Rgba16),
}

impl Pix {
    pub fn width(&self) -> u32 {
        match self {
            Pix::L8(b) => b.width(),
            Pix::La8(b) => b.width(),
            Pix::L16(b) => b.width(),
            Pix::La16(b) => b.width(),
            Pix::Rgb8(b) => b.width(),
            Pix::Rgba8(b) => b.width(),
            Pix::Rgb16(b) => b.width(),
            Pix::Rgba16(b) => b.width(),
        }
    }

    pub fn height(&self) -> u32 {
        match self {
            Pix::L8(b) => b.height(),
            Pix::La8(b) => b.height(),
            Pix::L16(b) => b.height(),
            Pix::La16(b) => b.height(),
            Pix::Rgb8(b) => b.height(),
            Pix::Rgba8(b) => b.height(),
            Pix::Rgb16(b) => b.height(),
            Pix::Rgba16(b) => b.height(),
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width(), self.height())
    }

    pub fn color(&self) -> Color {
        match self {
            Pix::L8(_) => Color::L8,
            Pix::La8(_) => Color::La8,
            Pix::L16(_) => Color::L16,
            Pix::La16(_) => Color::La16,
            Pix::Rgb8(_) => Color::Rgb8,
            Pix::Rgba8(_) => Color::Rgba8,
            Pix::Rgb16(_) => Color::Rgb16,
            Pix::Rgba16(_) => Color::Rgba16,
        }
    }

    pub fn orient(&self, o: u8) -> Pix {
        macro_rules! go8 {
            ($b:expr, $v:ident, $bpp:expr) => {{
                let (w, h) = $b.dimensions();
                let (data, nw, nh) = orient_bytes($b.as_raw(), w, h, $bpp, o);
                Pix::$v($v::from_raw(nw, nh, data).expect("oriented length"))
            }};
        }
        macro_rules! go16 {
            ($b:expr, $v:ident, $bpp:expr) => {{
                let (w, h) = $b.dimensions();
                let mut bytes = Vec::with_capacity($b.as_raw().len() * 2);
                for s in $b.as_raw() {
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
                let (data, nw, nh) = orient_bytes(&bytes, w, h, $bpp, o);
                let samples: Vec<u16> =
                    data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                Pix::$v($v::from_raw(nw, nh, samples).expect("oriented length"))
            }};
        }
        match self {
            Pix::L8(b) => go8!(b, L8, 1),
            Pix::La8(b) => go8!(b, La8, 2),
            Pix::Rgb8(b) => go8!(b, Rgb8, 3),
            Pix::Rgba8(b) => go8!(b, Rgba8, 4),
            Pix::L16(b) => go16!(b, L16, 2),
            Pix::La16(b) => go16!(b, La16, 4),
            Pix::Rgb16(b) => go16!(b, Rgb16, 6),
            Pix::Rgba16(b) => go16!(b, Rgba16, 8),
        }
    }

    pub fn flatten_on_white(&self) -> Pix {
        let (w, h) = self.dimensions();
        let over = |c: u8, a: u8| -> u8 {
            let (c, a) = (c as u32, a as u32);
            ((c * a + 255 * (255 - a) + 127) / 255) as u8
        };
        match self {
            Pix::Rgba8(b) => Pix::Rgb8(Rgb8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 4;
                let a = b.data[i + 3];
                [over(b.data[i], a), over(b.data[i + 1], a), over(b.data[i + 2], a)]
            })),
            Pix::Rgba16(b) => Pix::Rgb8(Rgb8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 4;
                let a = high_byte(b.data[i + 3]);
                [
                    over(high_byte(b.data[i]), a),
                    over(high_byte(b.data[i + 1]), a),
                    over(high_byte(b.data[i + 2]), a),
                ]
            })),
            Pix::La8(b) => Pix::L8(L8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 2;
                [over(b.data[i], b.data[i + 1])]
            })),
            Pix::La16(b) => Pix::L8(L8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 2;
                [over(high_byte(b.data[i]), high_byte(b.data[i + 1]))]
            })),
            other => other.clone(),
        }
    }

    /// How many bits each sample of this picture is.
    ///
    /// A format that writes 8-bit samples cannot hold a 16-bit one, and the
    /// difference is not visible in the result: the picture still looks like the
    /// picture, with the finer steps gone. It is worth saying out loud.
    pub fn bits_per_sample(&self) -> u8 {
        match self {
            Pix::L16(_) | Pix::La16(_) | Pix::Rgb16(_) | Pix::Rgba16(_) => 16,
            _ => 8,
        }
    }

    /// How many pixels are not fully opaque.
    ///
    /// A format with no alpha channel has to decide what a see-through pixel
    /// becomes, and this is the count that lets the conversion say how much of
    /// the picture that decision touched, rather than leaving a person to find
    /// out by looking at the result.
    pub fn translucent(&self) -> usize {
        match self {
            Pix::La8(b) => b.pixels().filter(|p| p[1] != u8::MAX).count(),
            Pix::Rgba8(b) => b.pixels().filter(|p| p[3] != u8::MAX).count(),
            Pix::La16(b) => b.as_raw().as_chunks::<2>().0.iter().filter(|p| p[1] != u16::MAX).count(),
            Pix::Rgba16(b) => b.as_raw().as_chunks::<4>().0.iter().filter(|p| p[3] != u16::MAX).count(),
            _ => 0,
        }
    }

    pub fn to_rgb8(&self) -> Rgb8 {
        let (w, h) = self.dimensions();
        match self {
            Pix::Rgb8(b) => b.clone(),
            Pix::Rgba8(b) => {
                let mut out = Rgb8::new(w, h);
                for (i, px) in b.pixels().enumerate() {
                    out.data[i * 3..i * 3 + 3].copy_from_slice(&px[0..3]);
                }
                out
            }
            Pix::L8(b) => Rgb8::from_fn(w, h, |x, y| {
                let v = b.data[(y as usize) * (w as usize) + x as usize];
                [v, v, v]
            }),
            Pix::La8(b) => Rgb8::from_fn(w, h, |x, y| {
                let v = b.data[((y as usize) * (w as usize) + x as usize) * 2];
                [v, v, v]
            }),
            Pix::L16(b) => Rgb8::from_fn(w, h, |x, y| {
                let v = high_byte(b.data[(y as usize) * (w as usize) + x as usize]);
                [v, v, v]
            }),
            Pix::La16(b) => Rgb8::from_fn(w, h, |x, y| {
                let v = high_byte(b.data[((y as usize) * (w as usize) + x as usize) * 2]);
                [v, v, v]
            }),
            Pix::Rgb16(b) => Rgb8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 3;
                [
                    high_byte(b.data[i]),
                    high_byte(b.data[i + 1]),
                    high_byte(b.data[i + 2]),
                ]
            }),
            Pix::Rgba16(b) => Rgb8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 4;
                [
                    high_byte(b.data[i]),
                    high_byte(b.data[i + 1]),
                    high_byte(b.data[i + 2]),
                ]
            }),
        }
    }

    pub fn to_luma8(&self) -> L8 {
        let (w, h) = self.dimensions();
        match self {
            Pix::L8(b) => b.clone(),
            Pix::L16(b) => L8::from_fn(w, h, |x, y| {
                [high_byte(b.data[(y as usize) * (w as usize) + x as usize])]
            }),
            Pix::La8(b) => L8::from_fn(w, h, |x, y| {
                [b.data[((y as usize) * (w as usize) + x as usize) * 2]]
            }),
            Pix::La16(b) => L8::from_fn(w, h, |x, y| {
                [high_byte(b.data[((y as usize) * (w as usize) + x as usize) * 2])]
            }),
            Pix::Rgb8(b) => L8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 3;
                [luma(b.data[i], b.data[i + 1], b.data[i + 2])]
            }),
            Pix::Rgba8(b) => L8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 4;
                [luma(b.data[i], b.data[i + 1], b.data[i + 2])]
            }),
            Pix::Rgb16(b) => L8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 3;
                [luma(
                    high_byte(b.data[i]),
                    high_byte(b.data[i + 1]),
                    high_byte(b.data[i + 2]),
                )]
            }),
            Pix::Rgba16(b) => L8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 4;
                [luma(
                    high_byte(b.data[i]),
                    high_byte(b.data[i + 1]),
                    high_byte(b.data[i + 2]),
                )]
            }),
        }
    }

    pub fn to_rgba8(&self) -> Rgba8 {
        let (w, h) = self.dimensions();
        match self {
            Pix::Rgba8(b) => b.clone(),
            Pix::La8(b) => Rgba8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 2;
                let v = b.data[i];
                [v, v, v, b.data[i + 1]]
            }),
            Pix::La16(b) => Rgba8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 2;
                let v = high_byte(b.data[i]);
                [v, v, v, high_byte(b.data[i + 1])]
            }),
            Pix::Rgba16(b) => Rgba8::from_fn(w, h, |x, y| {
                let i = ((y as usize) * (w as usize) + x as usize) * 4;
                [
                    high_byte(b.data[i]),
                    high_byte(b.data[i + 1]),
                    high_byte(b.data[i + 2]),
                    high_byte(b.data[i + 3]),
                ]
            }),
            _ => {
                let rgb = self.to_rgb8();
                Rgba8::from_fn(w, h, |x, y| {
                    let i = ((y as usize) * (w as usize) + x as usize) * 3;
                    [rgb.data[i], rgb.data[i + 1], rgb.data[i + 2], 255]
                })
            }
        }
    }
}

fn high_byte(v: u16) -> u8 {
    (v >> 8) as u8
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((77 * r as u32 + 150 * g as u32 + 29 * b as u32) >> 8) as u8
}

fn orient_bytes(raw: &[u8], w: u32, h: u32, bpp: usize, o: u8) -> (Vec<u8>, u32, u32) {
    if !(2..=8).contains(&o) {
        return (raw.to_vec(), w, h);
    }
    let (nw, nh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; raw.len()];
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let si = (sy as usize * w as usize + sx as usize) * bpp;
            let di = (y as usize * nw as usize + x as usize) * bpp;
            out[di..di + bpp].copy_from_slice(&raw[si..si + bpp]);
        }
    }
    (out, nw, nh)
}
