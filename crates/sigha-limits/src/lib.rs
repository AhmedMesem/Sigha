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

// The limit and the number it is, pinned at compile time: a change to either
// fails the build before any test runs. `const` and outside a test module for
// that reason - `cargo check -p sigha-limits` is what reads these two lines,
// and `cargo test` is not.
const _: () = assert!(MAX_PIXELS == 80_000_000);
// at the limit the byte count is still far below u64::MAX
const _: () = assert!(MAX_PIXELS * 4 == 320_000_000);

/// Bytes a `w` x `h` RGBA8 raster takes, `None` when the product does not fit
/// in `u64`.
pub fn rgba_bytes(w: u32, h: u32) -> Option<u64> {
    sigha_guardmax::law!(limits, certified, "this is exactly sigha_limits::rgba_bytes on lane/burhan-limits, and the second property certifies it under (w*h)*4 <= 320_000_000 with picture_fits_budget. The key named `crates/sigha-base/src/pixels.rs` when this row was written and the claim named `sigha_limits::rgba_bytes`; the site the tree has is the one in `sigha-limits`, and the key now says what the claim always said");
    u64::from(w).checked_mul(u64::from(h))?.checked_mul(4)
}

/// Most bytes one PDF page may be rendered into as RGB8.
///
/// 512 MiB: the number main already carried when this crate was cut, kept here
/// rather than restored to the gigabyte the branch was written against. A page
/// is drawn at a size a person chose, and the largest sheet anyone prints at
/// 300 dpi is 418 MB of RGB.
pub const MAX_RENDER_BYTES: u64 = 536_870_912; // 512 MiB

/// Bytes a `w` x `h` RGB8 render takes, `None` when the product does not fit
/// in `u64`.
pub fn render_rgb_bytes(w: u32, h: u32) -> Option<u64> {
    sigha_guardmax::law!(limits, provable, "with an extended certificate: the whole product is one expression now and widens both operands at the site - `u64::from(w)` and `u64::from(h)` - so the certificate is the one the old row asked for, with the widening visible instead of implied by the field types. This row was two rows in `src/pdf_raster.rs`, `provable` and `provable with an extended certificate`, for the same three-factor product; the stronger of the two is kept and the other is the same claim written weaker");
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
    sigha_guardmax::law!(limits, unclassified);
    let wide = w.checked_add(15)? / 16; // ceil(w / 16)
    sigha_guardmax::law!(limits, unclassified);
    let tall = h.checked_add(15)? / 16; // ceil(h / 16)
    sigha_guardmax::law!(limits, unclassified);
    wide.checked_mul(tall)?.checked_mul(384)
}

/// Whether a `w` x `h` RGB8 render fits the bytes a page may draw.
pub fn rgb_fits_render_budget(w: u32, h: u32) -> bool {
    sigha_guardmax::law!(limits, unclassified);
    matches!(render_rgb_bytes(w, h), Some(n) if n <= MAX_RENDER_BYTES)
}

/// The most zero bits a CAVLC `level_prefix` may run before the stream is called
/// misaligned.
///
/// The reader shifts by `level_prefix - 3`, so this is the number the shift is
/// safe at: a prefix of 32 shifts a one by 29, and the widest suffix the reader
/// grows to is [`CAVLC_MAX_SUFFIX_LENGTH`]. `cavlc::level` refuses a prefix past
/// it, and `crates/burhan/tests/bounds.rs` proves at this number that the power
/// the shift multiplies by stays inside an `i64`.
pub const CAVLC_MAX_LEVEL_PREFIX: u32 = 32;

/// The widest `suffix_length` a CAVLC coefficient level carries.
///
/// The reader grows the suffix while a level needs it and stops here, so the
/// level code's first term is `15 << suffix_length`, at most `15 * 64`.
pub const CAVLC_MAX_SUFFIX_LENGTH: u32 = 6;

const _: () = assert!(CAVLC_MAX_LEVEL_PREFIX == 32);
const _: () = assert!(CAVLC_MAX_SUFFIX_LENGTH == 6);
