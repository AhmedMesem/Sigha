//! What a raster is allowed to cost, in pixels and in bytes.
//!
//! The decoders do not ask here: they ask `crate::util::check_pixels`, which
//! asks `rgba_bytes` and compares the pixel count with `MAX_PIXELS`. The
//! multiplication is checked, because the width and the height come from the
//! file.

/// Bytes a `w` x `h` RGBA8 raster takes, `None` when the product does not fit
/// in `u64`.
pub fn rgba_bytes(w: u32, h: u32) -> Option<u64> {
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)
}

#[cfg(test)]
mod pins {
    //! The boundaries of the byte count.
    use super::*;

    #[test]
    fn the_boundaries_of_the_byte_count() {
        assert_eq!(rgba_bytes(1, 1), Some(4));
        assert_eq!(rgba_bytes(u32::MAX, 2), Some(34_359_738_360));
        // the largest w x h x 4 the type allows does not fit u64
        assert_eq!(rgba_bytes(u32::MAX, u32::MAX), None);
    }
}
