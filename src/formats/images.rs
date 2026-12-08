





use crate::formats::Error;
use crate::formats::sniff::{self, Family};
use crate::core::model::ImageData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageLimits {
    pub max_images: usize,
    pub max_image_bytes: u64,
    pub max_total_bytes: u64,
}

impl ImageLimits {
    pub const DEFAULT: ImageLimits = ImageLimits { max_images: 512, max_image_bytes: 32 << 20, max_total_bytes: 128 << 20 };
}

impl Default for ImageLimits {
    fn default() -> Self {
        ImageLimits::DEFAULT
    }
}

#[derive(Debug)]
pub struct ImageBudget {
    limits: ImageLimits,
    count: usize,
    bytes: u64,
}

impl ImageBudget {
    pub fn new(limits: ImageLimits) -> Self {
        ImageBudget { limits, count: 0, bytes: 0 }
    }

    
    pub fn admit(&self, size: u64) -> Result<(), Error> {
        if self.count >= self.limits.max_images {
            return Err(Error::ImageLimit { what: "pictures", limit: self.limits.max_images as u64 });
        }
        if size > self.limits.max_image_bytes {
            return Err(Error::ImageLimit { what: "bytes in one picture", limit: self.limits.max_image_bytes });
        }
        if self.bytes.saturating_add(size) > self.limits.max_total_bytes {
            return Err(Error::ImageLimit { what: "bytes of pictures", limit: self.limits.max_total_bytes });
        }
        Ok(())
    }

    
    pub fn charge(&mut self, size: u64) -> Result<(), Error> {
        self.admit(size)?;
        self.count += 1;
        self.bytes += size;
        Ok(())
    }
}


pub fn media_type(bytes: &[u8]) -> Option<&'static str> {
    if let Some(k) = sniff::identify(bytes) {
        return (k.family() == Family::Image).then(|| k.mime_type());
    }
    let head = bytes.get(..bytes.len().min(512)).unwrap_or(bytes);
    let text = String::from_utf8_lossy(head);
    (text.contains("<svg") || (text.trim_start().starts_with("<?xml") && text.contains("svg"))).then_some("image/svg+xml")
}


pub fn image_data(bytes: Vec<u8>, width_emu: Option<u64>, height_emu: Option<u64>) -> Option<ImageData> {
    let media_type = media_type(&bytes)?.to_string();
    Some(ImageData { media_type, bytes, width_emu, height_emu })
}


pub fn emu(length: &str) -> Option<u64> {
    let t = length.trim();
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (n, unit) = t.split_at(split);
    let n: f64 = n.parse().ok()?;
    let per = match unit.trim() {
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "in" => 914_400.0,
        "pt" => 12_700.0,
        "pc" => 152_400.0,
        "px" => 9_525.0,
        _ => return None,
    };
    let v = n * per;
    (v.is_finite() && (0.0..1.0e13).contains(&v)).then_some(v.round() as u64)
}
