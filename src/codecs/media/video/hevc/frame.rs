







use crate::codecs::media::util::{err, Result};

#[derive(Clone, Debug)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Plane {
    pub fn new(width: usize, height: usize) -> Plane {
        Plane { width, height, data: vec![0; width * height] }
    }

    #[inline]
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.data[y * self.width + x]
    }

    #[inline]
    pub fn put(&mut self, x: usize, y: usize, v: u8) {
        self.data[y * self.width + x] = v;
    }

    
    
    
    #[inline]
    pub fn clamped(&self, x: isize, y: isize) -> u8 {
        let x = x.clamp(0, self.width as isize - 1) as usize;
        let y = y.clamp(0, self.height as isize - 1) as usize;
        self.data[y * self.width + x]
    }

    pub fn fill(&mut self, v: u8) {
        self.data.iter_mut().for_each(|s| *s = v);
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub y: Plane,
    pub u: Plane,
    pub v: Plane,
    
    
    
    pub poc: i32,
    
    pub decode_index: usize,
    
    pub is_idr: bool,
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Frame {
        Frame {
            width,
            height,
            y: Plane::new(width, height),
            u: Plane::new((width + 1) / 2, (height + 1) / 2),
            v: Plane::new((width + 1) / 2, (height + 1) / 2),
            poc: 0,
            decode_index: 0,
            is_idr: false,
        }
    }

    
    
    pub fn to_yuv420(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.y.data.len() + 2 * self.u.data.len());
        out.extend_from_slice(&self.y.data);
        out.extend_from_slice(&self.u.data);
        out.extend_from_slice(&self.v.data);
        out
    }

    
    
    
    pub fn cropped(&self, width: usize, height: usize) -> Result<Frame> {
        if width > self.width || height > self.height {
            return err("hevc: crop is larger than the coded picture");
        }
        let mut out = Frame::new(width, height);
        for y in 0..height {
            out.y.data[y * width..(y + 1) * width].copy_from_slice(&self.y.data[y * self.width..y * self.width + width]);
        }
        let cw = (width + 1) / 2;
        let ch = (height + 1) / 2;
        for y in 0..ch {
            out.u.data[y * cw..(y + 1) * cw].copy_from_slice(&self.u.data[y * self.u.width..y * self.u.width + cw]);
            out.v.data[y * cw..(y + 1) * cw].copy_from_slice(&self.v.data[y * self.v.width..y * self.v.width + cw]);
        }
        out.poc = self.poc;
        out.decode_index = self.decode_index;
        out.is_idr = self.is_idr;
        Ok(out)
    }
}

