//! What a raster is allowed to cost, in pixels and in bytes.
//!
//! Every decoder that turns a width and a height from a file into an allocation asks here
//! first. The numbers live in one place so the check and the allocation cannot drift apart,
//! and every multiplication is checked, because the values come from the file.

/// Bytes a decoded picture may take as RGBA8.
pub const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;

/// Most pixels one page raster may hold; larger requests are scaled down.
pub const MAX_RASTER_PIXELS: u64 = 100_000_000;

/// Bytes of a `w` x `h` RGBA8 raster, `None` when the product does not fit in `u64`.
pub fn rgba_bytes(w: u32, h: u32) -> Option<u64> {
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)
}

/// Most bytes one PDF page may be rendered into as RGB8.
///
/// 512 MiB draws an A0 sheet (841 by 1189 mm) at 300 dpi, which is 9933 by
/// 14043 pixels and 418 MB of RGB, and it is half of the gigabyte this used to
/// allow: a page is drawn at a size a person chose, so the number is what the
/// largest sheet anyone prints needs, not what the largest file did.
pub const MAX_RENDER_BYTES: u64 = 536_870_912; // 512 MiB

/// Bytes a `w` x `h` RGB8 render takes, `None` when the product does not fit
/// in `u64`.
pub fn render_rgb_bytes(w: u32, h: u32) -> Option<u64> {
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(3)
}

/// Bytes one decoded picture occupies in a frame buffer, which is what
/// `Frame::new` allocates: a luma plane and two chroma planes, each padded up
/// to a whole macroblock.
///
/// Contract: `384 * ceil(w/16) * ceil(h/16)` bytes, `None` when a product does
/// not fit in `u64`. The 384 is `16*16 + 2*8*8`: a 16x16 luma macroblock and its
/// two 8x8 chroma blocks.
///
/// This is not the picture's sample count. The samples of a `w` x `h` yuv420p
/// picture are `w*h + 2*ceil(w/2)*ceil(h/2)` bytes, which is smaller whenever a
/// side is not a multiple of 16, and a guard that measures the samples admits
/// allocations over its own budget: at 641x481 the samples are 463_043 and the
/// allocation is 488_064.
pub fn padded_picture_bytes(w: u64, h: u64) -> Option<u64> {
    let wide = w.checked_add(15)? / 16; // ceil(w / 16)
    let tall = h.checked_add(15)? / 16; // ceil(h / 16)
    wide.checked_mul(tall)?.checked_mul(384)
}

/// Whether a `w` x `h` RGB8 render fits the bytes a page may draw.
pub fn rgb_fits_render_budget(w: u32, h: u32) -> bool {
    let bytes = render_rgb_bytes(w, h);
    if let Some(n) = bytes {
        sigha_guardmax::note(sigha_guardmax::PIXELS_RENDER_BUDGET, n);
    }
    matches!(bytes, Some(n) if n <= MAX_RENDER_BYTES)
}

/// Whether a `w` x `h` RGBA8 raster fits `budget` bytes. A zero side is not a raster.
pub fn rgba_fits(w: u32, h: u32, budget: u64) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    matches!(rgba_bytes(w, h), Some(bytes) if bytes <= budget)
}

/// Bytes a decoder holds at its peak for a `w` x `h` picture: the decoder's own buffer and the
/// RGBA8 conversion are alive together, and a premultiplied copy may sit beside the conversion,
/// so the charge is the larger of `native + 4` and `8` bytes a pixel.
fn peak_bytes(w: u32, h: u32, native: u64) -> Option<u64> {
    let per_pixel = native.saturating_add(4).max(8);
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(per_pixel)
}

/// Whether decoding a `w` x `h` picture fits `budget` bytes at its peak, for a decoder whose
/// own buffer is four bytes a pixel.
pub fn decode_fits(w: u32, h: u32, budget: u64) -> bool {
    decode_peak_fits(w, h, 4, budget)
}

/// [`decode_fits`] for a decoder whose buffer is `native` bytes a pixel: 8 for 16-bit RGBA,
/// 16 for float RGBA.
pub fn decode_peak_fits(w: u32, h: u32, native: u64, budget: u64) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    matches!(peak_bytes(w, h, native), Some(bytes) if bytes <= budget)
}

/// `w` x `h` with its aspect kept, shrunk until it holds at most `max_pixels`, each side at
/// least 1. A size already inside the budget comes back unchanged.
/// It has no caller in the tree: measured 2026-12-11, the only calls are the
/// three assertions in this file's own tests. The `limits.txt` rows over it
/// guard a number no shipped path computes.
pub fn fit_pixels(w: u32, h: u32, max_pixels: u64) -> (u32, u32) {
    let (w, h) = (w.max(1), h.max(1));
    let max_pixels = max_pixels.max(1);
    let area = u64::from(w) * u64::from(h);
    if area <= max_pixels {
        return (w, h);
    }
    // Integer-only scaling: multiply both sides by the largest whole ratio that fits, found by
    // binary search, so no float rounding can put the result over the budget.
    let (mut lo, mut hi) = (1u64, 1u64 << 32);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let fits = u64::from(w).saturating_mul(mid).checked_div(1 << 32).unwrap_or(0)
            * u64::from(h).saturating_mul(mid).checked_div(1 << 32).unwrap_or(0)
            <= max_pixels;
        if fits { lo = mid } else { hi = mid - 1 }
    }
    let scale = lo;
    let new_w = (u64::from(w).saturating_mul(scale) >> 32).max(1);
    let new_h = (u64::from(h).saturating_mul(scale) >> 32).max(1);
    (u32::try_from(new_w).unwrap_or(w).min(w).max(1), u32::try_from(new_h).unwrap_or(h).min(h).max(1))
}

/// Most pixels one conversion will open, counted from the RGBA bytes it would
/// hold. A decoder that reads a width and a height from a file asks here before
/// it allocates, so the number and the allocation cannot drift apart.
pub const MAX_PIXELS: u64 = 80_000_000;

/// Refuse a `w` x `h` picture that is past [`MAX_PIXELS`], in a sentence that
/// names the file's own claim and the limit it passed.
pub fn check_pixels(what: &str, w: u32, h: u32) -> crate::refusal::Res<()> {
    // The pixel count comes from the same RGBA arithmetic every decoder uses, so the limit and
    // the allocation it guards cannot drift apart.
    let n = rgba_bytes(w, h).map_or(u64::MAX, |bytes| bytes / 4);
    sigha_guardmax::note(sigha_guardmax::PIXELS_MAX, n);
    if n > MAX_PIXELS {
        return Err(crate::refusal::Refusal::from(format!(
            "{what}: the picture claims {w} x {h} pixels ({} megapixels), which is too large to open safely; the limit is {} megapixels",
            n / 1_000_000,
            MAX_PIXELS / 1_000_000
        )));
    }
    Ok(())
}
#[cfg(test)]
mod pins {
    //! The budgets the app relies on.
    use super::*;

    #[test]
    fn the_budgets_and_the_boundaries_between_them() {
        assert_eq!(MAX_DECODED_BYTES, 536_870_912);
        assert_eq!(MAX_RASTER_PIXELS, 100_000_000);
        assert_eq!(rgba_bytes(1, 1), Some(4));
        assert_eq!(rgba_bytes(u32::MAX, 2), Some(34_359_738_360));
        assert!(!rgba_fits(16384, 16384, MAX_DECODED_BYTES));
        assert!(rgba_fits(8192, 8192, MAX_DECODED_BYTES));
        // The decode charge is two RGBA buffers, so 8 bytes a pixel.
        assert!(decode_fits(8192, 8192, MAX_DECODED_BYTES));
        assert!(!decode_fits(8193, 8192, MAX_DECODED_BYTES));
        assert!(decode_peak_fits(1024, 1024, 16, MAX_DECODED_BYTES));
        assert!(!decode_peak_fits(8000, 8000, 16, MAX_DECODED_BYTES));
        assert_eq!(fit_pixels(100, 50, MAX_RASTER_PIXELS), (100, 50));
        assert_eq!(fit_pixels(20_000, 20_000, MAX_RASTER_PIXELS), (10_000, 10_000));
        assert_eq!(fit_pixels(0, 0, MAX_RASTER_PIXELS), (1, 1));
        assert_eq!(MAX_RENDER_BYTES, 536_870_912);
        assert_eq!(render_rgb_bytes(1, 1), Some(3));
        assert_eq!(render_rgb_bytes(u32::MAX, u32::MAX), None);
        assert!(rgb_fits_render_budget(8192, 8192));
        assert!(!rgb_fits_render_budget(65536, 65536));
    }
}
