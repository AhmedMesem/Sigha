//! The numbers a raster is allowed to cost, in one place.
//!
//! `sigha::util::check_pixels` asks `rgba_bytes` for the byte count of a
//! `w` x `h` RGBA8 picture and compares the pixel count with `MAX_PIXELS`
//! before any decoder allocates. The multiplication and the limit live here
//! together so the check and the allocation it guards cannot drift apart, and
//! so a proof about the multiplication can name the limit it is bounded by.
//!
//! Nothing is in here that the check does not read.

/// Most pixels one raster may hold; a picture larger than this is refused
/// before it is decoded.
pub const MAX_PIXELS: u64 = 80_000_000;

/// Bytes a `w` x `h` RGBA8 raster takes, `None` when the product does not fit
/// in `u64`.
pub fn rgba_bytes(w: u32, h: u32) -> Option<u64> {
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)
}

/// Most bytes one PDF page may be rendered into as RGB8.
pub const MAX_RENDER_BYTES: u64 = 1 << 30;

/// Bytes a `w` x `h` RGB8 render takes, `None` when the product does not fit
/// in `u64`.
pub fn render_rgb_bytes(w: u32, h: u32) -> Option<u64> {
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(3)
}

/// Bytes one yuv420p picture occupies: one luma sample per pixel, and one
/// chroma sample per 2x2 cell where an odd side still takes a whole cell.
///
/// Contract: `w*h + 2*(w/2 + w%2)*(h/2 + h%2)` bytes, `None` when a product
/// does not fit in `u64`. `w/2 + w%2` is `ceil(w/2)`, so the chroma plane of an
/// odd side costs one row or column more and no more: the form `(3*w*h)/2` this
/// replaced was 562 bytes a picture short at 641x481 (462481 against 463043)
/// and 4 short at 3x3.
pub fn yuv420_picture_bytes(w: u64, h: u64) -> Option<u64> {
    let wide = w / 2 + w % 2; // ceil(w / 2)
    let tall = h / 2 + h % 2; // ceil(h / 2)
    w.checked_mul(h)?
        .checked_add(wide.checked_mul(tall)?.checked_mul(2)?)
}

/// Whether a `w` x `h` RGB8 render fits the bytes a page may draw.
pub fn rgb_fits_render_budget(w: u32, h: u32) -> bool {
    matches!(render_rgb_bytes(w, h), Some(n) if n <= MAX_RENDER_BYTES)
}

#[cfg(test)]
mod pins {
    //! The boundaries of the byte count and the limit that gates it.
    use super::*;

    #[test]
    fn the_boundaries_of_the_byte_count() {
        assert_eq!(rgba_bytes(1, 1), Some(4));
        assert_eq!(rgba_bytes(u32::MAX, 2), Some(34_359_738_360));
        // the largest w x h x 4 the type allows does not fit u64
        assert_eq!(rgba_bytes(u32::MAX, u32::MAX), None);
    }

    #[test]
    fn the_render_budget_and_its_boundaries() {
        assert_eq!(MAX_RENDER_BYTES, 1_073_741_824);
        assert_eq!(render_rgb_bytes(1, 1), Some(3));
        assert_eq!(render_rgb_bytes(u32::MAX, u32::MAX), None);
        assert!(rgb_fits_render_budget(8192, 8192));
        assert!(!rgb_fits_render_budget(65536, 65536));
    }

    #[test]
    fn the_limit_is_the_one_the_check_compares_against() {
        assert_eq!(MAX_PIXELS, 80_000_000);
        // at the limit the byte count is still far below u64::MAX
        assert_eq!(MAX_PIXELS * 4, 320_000_000);
    }
}
