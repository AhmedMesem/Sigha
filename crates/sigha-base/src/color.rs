use crate::pixel::RgbF32;

pub fn srgb_channel_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// No caller in the tree: measured 2026-12-11, no mention outside this file and
/// none inside it. The `limits.txt` row over its comparison guards a number no
/// shipped path computes, which is worth knowing before that row reads as
/// coverage.
pub fn linear_channel_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

pub fn luminance_linear(rgb: RgbF32) -> f32 {
    0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b
}

pub fn luminance_srgb(rgb: RgbF32) -> f32 {
    luminance_linear(RgbF32::new(
        srgb_channel_to_linear(rgb.r),
        srgb_channel_to_linear(rgb.g),
        srgb_channel_to_linear(rgb.b),
    ))
}
