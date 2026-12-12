//! What a raster is allowed to cost, in pixels and in bytes.
//!
//! Every decoder that turns a width and a height from a file into an allocation asks here
//! first. The numbers live in one place so the check and the allocation cannot drift apart,
//! and every multiplication is checked, because the values come from the file.

/// Bytes a decoded picture may take as RGBA8.
pub const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;

// The byte counts and the two budgets are `sigha-limits`', re-exported rather than copied.
// That crate is the one the shipped gate reads (`crate::util::check_pixels` asks it for the
// RGBA count and the pixel limit), the one `sigha_codecs::media::video::h264::frame` allocates
// by, and the one the burhan proofs are written about. A copy here is a second answer to the
// same question, and two answers only ever differ by an edit somebody forgot: the copy of
// this file had a pixel limit of 100_000_000 next to the crate's 80_000_000, and the shipped
// decoders enforce the crate's. Measured 2026-12-12 on 18235493: the three byte counts were
// byte-identical to the crate's, which is why this is a re-export and not a port.
pub use sigha_limits::{
    MAX_PIXELS, MAX_RENDER_BYTES, padded_picture_bytes, render_rgb_bytes, rgba_bytes,
};

/// Whether a `w` x `h` RGB8 render fits the bytes a page may draw.
///
/// The count and the budget are `sigha-limits`'; the note is this module's, because the
/// observed maximum is what the guard audit reads and the limits crate does not depend on it.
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
        // The pixel limit is the crate's, and it is the one the shipped gate enforces. Read
        // through a value so the two constants are compared at run time, not folded away.
        let limit = MAX_PIXELS;
        assert_eq!(limit, sigha_limits::MAX_PIXELS);
        assert_eq!(limit, 80_000_000);
        assert_eq!(rgba_bytes(1, 1), Some(4));
        assert_eq!(rgba_bytes(u32::MAX, 2), Some(34_359_738_360));
        assert!(!rgba_fits(16384, 16384, MAX_DECODED_BYTES));
        assert!(rgba_fits(8192, 8192, MAX_DECODED_BYTES));
        // The decode charge is two RGBA buffers, so 8 bytes a pixel.
        assert!(decode_fits(8192, 8192, MAX_DECODED_BYTES));
        assert!(!decode_fits(8193, 8192, MAX_DECODED_BYTES));
        assert!(decode_peak_fits(1024, 1024, 16, MAX_DECODED_BYTES));
        assert!(!decode_peak_fits(8000, 8000, 16, MAX_DECODED_BYTES));
        assert_eq!(fit_pixels(100, 50, MAX_PIXELS), (100, 50));
        // 20_000 x 20_000 is 400 megapixels; scaled down to the one pixel limit the tree has.
        assert_eq!(fit_pixels(20_000, 20_000, MAX_PIXELS), (8_944, 8_944));
        let (fw, fh) = fit_pixels(20_000, 20_000, MAX_PIXELS);
        assert!(u64::from(fw) * u64::from(fh) <= MAX_PIXELS);        assert_eq!(fit_pixels(0, 0, MAX_PIXELS), (1, 1));
        // The base gate and the shipped one are the same number, at the boundary: 8_944 x 8_944
        // is 79_995_136 pixels and is allowed, and one more row is 80_004_080 and is not.
        assert!(check_pixels("test", 8_944, 8_944).is_ok());
        assert!(check_pixels("test", 8_944, 8_945).is_err());
        assert_eq!(MAX_RENDER_BYTES, 536_870_912);
        assert_eq!(render_rgb_bytes(1, 1), Some(3));
        assert_eq!(render_rgb_bytes(u32::MAX, u32::MAX), None);
        assert!(rgb_fits_render_budget(8192, 8192));
        assert!(!rgb_fits_render_budget(65536, 65536));
    }
}
