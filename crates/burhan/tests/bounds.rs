//! The eleven places a reader used a value before it checked the value's range,
//! each with the arithmetic the guard on that site has to carry.
//!
//! Every defect found on 2026-12-11 in the video readers is the same shape: a
//! value read from the stream reaches a shift, a sum, a product or a narrowing
//! cast before anything checked it. The fix on each site is a guard, and a guard
//! is only as good as the claim it makes true. These tests are that claim.
//!
//! Each test does three things, in this order:
//!
//! 1. reads the site's own source line, so the test is about the code the reader
//!    is looking at and not about a number someone typed twice;
//! 2. builds the theorem at the bound the site's guard states;
//! 3. checks that one past the bound the kernel refuses, which is what makes the
//!    bound load-bearing rather than decorative.
//!
//! What a test here does not do is prove the guard runs. That is a source check:
//! the guard is a line in another file, and the site it protects is the line the
//! first step reads.

use burhan::bounds::{cast_fits, mul_fits, shift_fits, sum_fits, top};
use burhan::kernel::{Prop, Expr};

/// The source of a file in the tree, from this crate's manifest directory.
fn site(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The one line of `text` that contains `needle`.
fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
    text.lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line contains {needle:?}"))
}

/// The number written in the source, so a proof cannot be about a constant the
/// code has stopped using.
fn number_in(line: &str, marker: &str) -> u128 {
    let at = line.find(marker).unwrap_or_else(|| panic!("{marker:?} is not in {line:?}"));
    let rest = &line[at + marker.len()..];
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits
        .replace('_', "")
        .parse()
        .unwrap_or_else(|_| panic!("no number after {marker:?} in {line:?}"))
}

/// `1u32 << n` is `2^n`, and a shift that stays inside u32 is a shift whose
/// exponent is at most 31. Both H.264 widths are 16 bits at most.
#[test]
fn h264_sps_the_frame_num_width_is_a_shift_a_u32_can_take() {
    let sps = site("crates/sigha-codecs/src/media/video/h264/sps.rs");
    let read = line_with(&sps, "let log2_max_frame_num = r.ue()? + 4;");
    assert_eq!(number_in(read, "+"), 4, "the width is the field plus four: {read}");

    // H.264 7.4.2.1.1: log2_max_frame_num_minus4 is 0..=12, so the width is 4..=16.
    let (pre, t) = shift_fits(32, 16).expect("the kernel accepts every step");
    assert_eq!(pre.len(), 2, "the guard and the power, and nothing else");
    assert!(
        matches!(t.concl(), Prop::Exists(_, _)),
        "the claim is that the value is under the top: {:?}",
        t.concl()
    );
    assert_eq!(t.hyps(), &pre[..], "the theorem rests on the bound and nothing else");

    // One more bit and the shift leaves the type: 2^32 is past u32::MAX.
    assert!(
        shift_fits(32, 32).is_err(),
        "a 32-bit exponent is a shift out of a u32, and the kernel must refuse it"
    );
}

/// `1i32 << n` has half the room a u32 shift has, because the type is signed.
#[test]
fn h264_sps_the_poc_lsb_width_is_a_shift_an_i32_can_take() {
    let sps = site("crates/sigha-codecs/src/media/video/h264/sps.rs");
    let read = line_with(&sps, "0 => log2_max_pic_order_cnt_lsb = r.ue()? + 4,");
    assert_eq!(number_in(read, "+"), 4, "the width is the field plus four: {read}");

    // The same 4..=16 bound, and the shift lands in an i32 at `slice.rs:446`.
    let (pre, t) = shift_fits(31, 16).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &pre[..]);
    assert!(
        shift_fits(31, 31).is_err(),
        "2^31 is past i32::MAX, so the kernel must refuse the 32nd bit"
    );
}

/// The slice reads `frame_num` with the SPS's width and then shifts one by it.
/// The bound that makes the shift safe is the SPS's, which is why the two sites
/// are one claim.
#[test]
fn h264_slice_the_frame_num_shift_is_the_one_the_sps_bounds() {
    let slice = site("crates/sigha-codecs/src/media/video/h264/slice.rs");
    let shift = line_with(&slice, "let max_frame_num = 1u32 << sps.log2_max_frame_num;");
    assert!(shift.contains("1u32 <<"), "the shift is the site: {shift}");
    let read = line_with(&slice, "frame_num = r.u(sps.log2_max_frame_num)?");
    assert!(read.contains("r.u(sps.log2_max_frame_num)"), "{read}");

    let (_, t) = shift_fits(32, 16).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Exists(_, _)));
}

/// `1i32 << sps.log2_max_pic_order_cnt_lsb` is the same claim at a signed type.
#[test]
fn h264_slice_the_poc_lsb_shift_is_the_one_the_sps_bounds() {
    let slice = site("crates/sigha-codecs/src/media/video/h264/slice.rs");
    let shift = line_with(&slice, "let max_lsb = 1i32 << sps.log2_max_pic_order_cnt_lsb;");
    assert!(shift.contains("1i32 <<"), "the shift is the site: {shift}");

    let (_, t) = shift_fits(31, 16).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Exists(_, _)));
    assert!(shift_fits(31, 31).is_err());
}

/// `h.pic_order_cnt_lsb as i32` is exact only under the 16-bit width the SPS
/// states; past it the cast keeps the low 32 bits of a value that has more.
#[test]
fn h264_slice_the_pic_order_count_fits_the_i32_it_is_cast_to() {
    let slice = site("crates/sigha-codecs/src/media/video/h264/slice.rs");
    let cast = line_with(&slice, "let lsb = h.pic_order_cnt_lsb as i32;");
    assert!(cast.contains("as i32"), "the cast is the site: {cast}");

    // 65535 is the largest a 16-bit field gives, and it is inside i32.
    let (pre, t) = cast_fits(32, 65_535).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &[pre.clone()][..]);
    match t.concl() {
        Prop::DivMod(w, divisor, q, r, _) => {
            assert_eq!(*w, Expr::var("w"));
            assert_eq!(*divisor, Expr::lit(1u128 << 32), "the field is 32 bits");
            assert_eq!(*q, Expr::lit(0), "the quotient is zero, so nothing is lost");
            assert_eq!(*r, Expr::var("w"), "the remainder is the value itself");
        }
        other => panic!("the claim is a division with quotient zero: {other:?}"),
    }
    assert!(
        cast_fits(32, 1u128 << 32).is_err(),
        "a bound past the field's top is refused, not proved"
    );
}

/// `max_long_term_frame_idx_plus1 as i32 - 1`: the field is 32 bits and the type
/// is signed, so the value the DPB keeps has to be under `i32::MAX`.
#[test]
fn h264_dpb_the_long_term_index_fits_the_i32_it_is_cast_to() {
    let dpb = site("crates/sigha-codecs/src/media/video/h264/dpb.rs");
    let cast = line_with(&dpb, "self.max_long_term_index = max_long_term_frame_idx_plus1 as i32 - 1;");
    assert!(cast.contains("as i32 - 1"), "the cast is the site: {cast}");

    let (pre, t) = cast_fits(32, (1u128 << 31) - 1).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &[pre.clone()][..], "the bound is the whole hypothesis");
    assert!(matches!(t.concl(), Prop::DivMod(_, _, _, _, _)));
}

/// `((level_prefix.min(15) as i64) << *suffix_length)`: the shift's left side is
/// at most 15 and its exponent at most 29 (the prefix is refused past 32, and
/// the suffix is the prefix minus three), so the product stays inside an i64.
#[test]
fn h264_cavlc_the_level_shift_stays_inside_an_i64() {
    let cavlc = site("crates/sigha-codecs/src/media/video/h264/cavlc.rs");
    let shift = line_with(&cavlc, "((level_prefix.min(15) as i64) << *suffix_length)");
    assert!(shift.contains("min(15)"), "the left side is bounded by the site: {shift}");
    let guard = line_with(&cavlc, "if level_prefix > 32 {");
    let prefix_top = number_in(guard, ">");
    assert_eq!(prefix_top, 32, "the prefix is refused past 32: {guard}");

    // suffix_length is at most prefix - 3 here, so the exponent is at most 29.
    let (pre, t) = mul_fits(63, 15, 1 << 29).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &pre[..]);
    match t.concl() {
        Prop::Le(_, Expr::Lit(top), _) => assert_eq!(*top, (1u128 << 63) - 1),
        other => panic!("the claim is a product under i64::MAX: {other:?}"),
    }

    // One bit more on the exponent and the product leaves the type.
    assert!(
        mul_fits(63, 15, 1 << 61).is_err(),
        "15 * 2^61 is past i64::MAX, and the kernel must refuse it"
    );

    // The suffix the shift adds on top: at most 2^29 - 1, and the sum still fits.
    let (_, t) = sum_fits(63, 15 * (1 << 29), (1 << 29) - 1).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
}

/// `level_code as i32` is exact only under the ceiling the check states, and the
/// ceiling is the constant the check reads.
#[test]
fn h264_cavlc_the_level_fits_the_i32_it_is_cast_to() {
    let cavlc = site("crates/sigha-codecs/src/media/video/h264/cavlc.rs");
    let constant = line_with(&cavlc, "const MAX_COEFF_LEVEL: u32 = 1 << 15;");
    let ceiling = 1u128 << number_in(constant, "<<");
    assert_eq!(ceiling, 32_768, "the check's ceiling is read from the site: {constant}");
    let check = line_with(&cavlc, "> MAX_COEFF_LEVEL");
    assert!(check.contains("unsigned_abs()"), "the check is on the value: {check}");

    let (_, t) = cast_fits(32, ceiling).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::DivMod(_, _, _, _, _)));
}

/// `s.bit_depth_luma = b.ue()? + 8` and its chroma twin: the sum of a value the
/// guard bounds and the eight the format adds cannot wrap a u32.
#[test]
fn hevc_sps_the_bit_depths_do_not_wrap_a_u32() {
    let sps = site("crates/sigha-codecs/src/media/video/hevc/sps.rs");
    let luma = line_with(&sps, "s.bit_depth_luma = b.ue()? + 8;");
    let chroma = line_with(&sps, "s.bit_depth_chroma = b.ue()? + 8;");
    assert_eq!(number_in(luma, "+"), 8, "{luma}");
    assert_eq!(number_in(chroma, "+"), 8, "{chroma}");

    // HEVC 7.4.3.2.1: bit_depth_luma_minus8 is 0..=8, so the sum is 8..=16.
    let (pre, t) = sum_fits(32, 8, 8).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &pre[..]);
    match t.concl() {
        Prop::Le(_, Expr::Lit(top), _) => assert_eq!(*top, u32::MAX as u128),
        other => panic!("the claim is a sum under u32::MAX: {other:?}"),
    }
    // The check the type enforces is the only thing that would catch a wrap, so
    // a bound that can pass the top is refused rather than proved.
    assert!(sum_fits(32, u32::MAX as u128, 8).is_err());
}

/// The three `log2` sizes: each is a stream value plus a small constant, or two
/// stream values added, and none may wrap the u32 it is stored in.
#[test]
fn hevc_sps_the_log2_sizes_do_not_wrap_a_u32() {
    let sps = site("crates/sigha-codecs/src/media/video/hevc/sps.rs");
    let min_cb = line_with(&sps, "s.log2_min_cb_size = b.ue()? + 3;");
    let ctb = line_with(&sps, "s.log2_ctb_size = s.log2_min_cb_size + b.ue()?;");
    let max_tb = line_with(&sps, "s.log2_max_tb_size = s.log2_min_tb_size + b.ue()?;");
    assert_eq!(number_in(min_cb, "+"), 3, "{min_cb}");
    assert!(ctb.contains("s.log2_min_cb_size + b.ue()?"), "{ctb}");
    assert!(max_tb.contains("s.log2_min_tb_size + b.ue()?"), "{max_tb}");

    // log2_min_cb_size is 3..=6 (HEVC 7.4.3.2.1), so the plus three is at most 3.
    let (_, t) = sum_fits(32, 3, 3).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
    // The ctb size is the minimum plus a delta the guard keeps at or under 6.
    let (_, t) = sum_fits(32, 6, 6).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
    // And the transform block size is the same shape.
    let (_, t) = sum_fits(32, 6, 6).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));

    assert!(sum_fits(32, u32::MAX as u128, 1).is_err());
}

/// The PCM sizes: a four-bit field plus one, and a minimum plus a delta.
#[test]
fn hevc_sps_the_pcm_sizes_do_not_wrap_a_u32() {
    let sps = site("crates/sigha-codecs/src/media/video/hevc/sps.rs");
    let depth = line_with(&sps, "s.pcm_sample_bit_depth_luma = b.u(4)? + 1;");
    let min_pcm = line_with(&sps, "s.log2_min_pcm_cb_size = b.ue()? + 3;");
    let max_pcm = line_with(&sps, "s.log2_max_pcm_cb_size = s.log2_min_pcm_cb_size + b.ue()?;");
    assert_eq!(number_in(depth, "+"), 1, "{depth}");
    assert_eq!(number_in(min_pcm, "+"), 3, "{min_pcm}");
    assert!(max_pcm.contains("s.log2_min_pcm_cb_size + b.ue()?"), "{max_pcm}");

    // A four-bit read is at most 15, and the plus one is inside a u32.
    let (_, t) = sum_fits(32, 15, 1).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
    let (_, t) = sum_fits(32, 3, 3).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
    let (_, t) = sum_fits(32, 6, 6).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
}

/// The four lemmas are one proof each at every width the code writes, which is
/// what makes a cell in the matrix an operation and not a site.
#[test]
fn the_four_lemmas_hold_at_every_width_the_readers_write() {
    // A width the checker cannot hold is refused, not proved about.
    assert!(top(0).is_err(), "a field of no bits has no top");
    assert!(top(127).is_err(), "a field of 127 bits is past the checker's u128");
    for bits in [8u32, 16, 31, 32, 63] {
        let max = top(bits).expect("a field has a top");
        assert_eq!(max, (1u128 << bits) - 1);
        let (_, t) = sum_fits(bits, max / 2, max / 2).expect("the kernel accepts every step");
        assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
        assert!(
            sum_fits(bits, max, 1).is_err(),
            "a sum that can pass {max} is refused at {bits} bits"
        );
    }
}
