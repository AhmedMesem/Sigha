use crate::refusal::{Refusal, Res};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb8 { r, g, b }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Rgba8 { r, g, b, a }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gray8 {
    pub v: u8,
}

impl Gray8 {
    pub const fn new(v: u8) -> Self {
        Gray8 { v }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RgbF32 {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl RgbF32 {
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        RgbF32 { r, g, b }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RgbaF32 {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl RgbaF32 {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        RgbaF32 { r, g, b, a }
    }
}

#[derive(Debug, Clone)]
pub struct Image<P> {
    width: u32,
    height: u32,
    data: Vec<P>,
}

/// The most pixels this program will hold in one image.
///
/// The guard this replaces could not fail on a 64-bit host: the largest product
/// of two u32 is 18_446_744_065_119_617_025 and usize::MAX is
/// 18_446_744_073_709_551_615, so `checked_mul` never returns None there. A
/// request for a four-billion-square image therefore went to the allocator and
/// died there, or panicked inside it, instead of being refused by name. The
/// number is the one src/util.rs already holds a decoded image to.
pub const MAX_PIXELS: u64 = 80_000_000;

/// The pixel count of `width` by `height`, refused by name when it is past
/// what this program holds in one image.
fn checked_pixels(width: u32, height: u32) -> Res<usize> {
    let n = width as u64 * height as u64;
    if n > MAX_PIXELS {
        return Err(Refusal::from(format!(
            "image: {width}x{height} is {n} pixels, past the {MAX_PIXELS} this program holds in one image"
        )));
    }
    usize::try_from(n).map_err(|_| {
        Refusal::from(format!("image: {width}x{height} does not fit this host's address space"))
    })
}

impl<P: Copy> Image<P> {
    
    pub fn filled(width: u32, height: u32, fill: P) -> Res<Self> {
        let len = checked_pixels(width, height)?;
        Ok(Image {
            width,
            height,
            data: vec![fill; len],
        })
    }

    pub fn from_vec(width: u32, height: u32, data: Vec<P>) -> Res<Self> {
        let len = checked_pixels(width, height)?;
        if data.len() != len {
            return Err(Refusal::from(format!(
                "image: {} x {} wants {len} pixels, got {}",
                width,
                height,
                data.len()
            )));
        }
        Ok(Image { width, height, data })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn index(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        (y as usize)
            .checked_mul(self.width as usize)
            .and_then(|row| row.checked_add(x as usize))
    }

    pub fn get(&self, x: u32, y: u32) -> Option<&P> {
        self.index(x, y).and_then(|i| self.data.get(i))
    }

    pub fn set(&mut self, x: u32, y: u32, value: P) -> bool {
        match self.index(x, y) {
            Some(i) => {
                if let Some(slot) = self.data.get_mut(i) {
                    *slot = value;
                }
                true
            }
            None => false,
        }
    }

    pub fn row(&self, y: u32) -> Option<&[P]> {
        let start = (y < self.height)
            .then_some(y as usize)
            .and_then(|row| row.checked_mul(self.width as usize))?;
        self.data.get(start..start + self.width as usize)
    }

    pub fn as_slice(&self) -> &[P] {
        &self.data
    }

    pub fn view(&self) -> View<'_, P> {
        View {
            data: &self.data,
            width: self.width,
            height: self.height,
            stride: self.width as usize,
        }
    }
}

#[derive(Debug, Clone)]
pub struct View<'a, P> {
    data: &'a [P],
    width: u32,
    height: u32,
    stride: usize,
}

impl<'a, P: Copy> View<'a, P> {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn get(&self, x: u32, y: u32) -> Option<&P> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize)
            .checked_mul(self.stride)
            .and_then(|row| row.checked_add(x as usize))?;
        self.data.get(i)
    }

    pub fn sub(&self, x: u32, y: u32, width: u32, height: u32) -> Option<View<'a, P>> {
        let right = x.checked_add(width)?;
        let bottom = y.checked_add(height)?;
        if right > self.width || bottom > self.height {
            return None;
        }
        let start = (y as usize)
            .checked_mul(self.stride)
            .and_then(|row| row.checked_add(x as usize))?;
        let data = self.data.get(start..)?;
        Some(View {
            data,
            width,
            height,
            stride: self.stride,
        })
    }
}

#[cfg(test)]
mod tests {
    // A test that finds the refusal missing has to say so, and `panic!` is how a
    // test says it: the two sites below are the test failing, not the reader.
    #![allow(clippy::panic)]
    use super::*;

    /// A request for an image that cannot exist is refused by name, not handed
    /// to the allocator.
    ///
    /// The guard that was supposed to do this cannot fire on a 64-bit host: the
    /// largest product of two u32 is 18_446_744_065_119_617_025, and usize::MAX
    /// is 18_446_744_073_709_551_615, so `checked_mul` never returns None there
    /// and the request goes on to `vec![fill; len]`. This asks for the largest
    /// image there is, which on the unfixed tree panics inside the allocator
    /// rather than being refused.
    #[test]
    fn an_impossible_image_is_refused_rather_than_allocated() {
        let asked = std::panic::catch_unwind(|| Image::filled(u32::MAX, u32::MAX, Rgb8::new(0, 0, 0)));
        match asked {
            Ok(Ok(img)) => panic!(
                "{}x{} was built instead of refused",
                img.width(),
                img.height()
            ),
            Ok(Err(why)) => {
                let said = why.to_string();
                assert!(
                    said.contains("pixels"),
                    "refused, but the words do not say what was refused: {said}"
                );
            }
            Err(_) => panic!(
                "the request went to the allocator and panicked there instead of being refused by name"
            ),
        }
    }
}
