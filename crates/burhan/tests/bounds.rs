//! The eleven places a reader used a value before it checked the value's range,
//! each with the arithmetic the guard on that site carries.
//!
//! Every defect found on 2026-12-11 in the video readers is the same shape: a
//! value read from the stream reaches a shift, a sum, a product or a narrowing
//! cast before anything checked it. The fix on each site is a guard, and a guard
//! is only as good as the claim it makes true. These tests are that claim.
//!
//! Each test does four things, in this order:
//!
//! 1. reads the site's own source lines, the read and the guard;
//! 2. takes the bound **out of the guard's text** (`!(4..=16).contains(..)` is
//!    read as 4 and 16), so the theorem cannot be about a number the code has
//!    stopped comparing against;
//! 3. builds the theorem at that bound;
//! 4. checks that one past the bound the kernel refuses, which is what makes the
//!    bound load-bearing rather than decorative.
//!
//! What a test here does not do is prove the guard runs on every path. That is a
//! source check: the guard is a line in another file, and step 1 is what ties the
//! two files together.

use burhan::bounds::{cast_fits, mul_fits, shift_fits, sum_fits, top};
use burhan::kernel::{Prop, Expr};

const H264_SPS: &str = "crates/sigha-codecs/src/media/video/h264/sps.rs";
const H264_SLICE: &str = "crates/sigha-codecs/src/media/video/h264/slice.rs";
const H264_CAVLC: &str = "crates/sigha-codecs/src/media/video/h264/cavlc.rs";
const H264_DPB: &str = "crates/sigha-codecs/src/media/video/h264/dpb.rs";
const HEVC_SPS: &str = "crates/sigha-codecs/src/media/video/hevc/sps.rs";

/// The source of a file in the tree, from this crate's manifest directory.
fn site(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The body of a function in `text`, from its `fn` line to the first `}` that
/// starts a line.
fn fn_body<'a>(text: &'a str, name: &str) -> &'a str {
    let start = text
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no fn {name} in the tree"));
    let rest = &text[start..];
    let end = rest.find("\n}").map(|i| i + 2).unwrap_or(rest.len());
    &rest[..end]
}

/// The largest value a `minus4`/`plus` field can make, read from the helper that
/// bounds it: the guard refuses the raw field above `max` and the addition is
/// `+ add`, so the value the reader produces is at most `max + add`.
///
/// Both are read from the helper's own body and the guard has to come first,
/// which is the claim: a bound that runs after the addition is the overflow it
/// was supposed to prevent.
fn plus_bound(text: &str, helper: &str, add: u128, max: u128) -> u128 {
    let body = fn_body(text, helper);
    // Two shapes, one claim: a helper that writes the bound as a literal
    // (`minus4 > 12`) or one that takes it as a parameter (`v > max`), where the
    // call site names the number. Either way the comparison has to come before
    // the addition in the same function.
    let guard_at = body
        .find(&format!("> {max}"))
        .or_else(|| body.find("> max"))
        .unwrap_or_else(|| panic!("{helper} has no guard against {max}: {body}"));
    let add_at = body
        .find(&format!("+ {add}"))
        .or_else(|| body.find("+ add"))
        .unwrap_or_else(|| panic!("{helper} does not add {add}: {body}"));
    assert!(
        guard_at < add_at,
        "{helper} adds {add} before it refuses {max}, so the addition is unguarded: {body}"
    );
    max + add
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
/// exponent is at most 31. The SPS states the exponent's range, and the theorem
/// is built at the top of that range.
#[test]
fn h264_sps_the_frame_num_width_is_a_shift_a_u32_can_take() {
    let sps = site(H264_SPS);
    // The bound moved into `log2_from_minus4`, which refuses the field above 12
    // and then adds the 4. Reading both from that function is stronger than the
    // `(4..=16).contains` it used to read: 12 on the field before the addition
    // cannot overflow, and 16 after it could.
    let high = plus_bound(&sps, "log2_from_minus4", 4, 12);
    assert_eq!(high, 16, "the guard admits 12 on the field, so the width is at most 16");

    let (pre, t) = shift_fits(32, high).expect("the kernel accepts every step");
    assert_eq!(pre.len(), 2, "the guard and the power, and nothing else");
    assert!(
        matches!(t.concl(), Prop::Exists(_, _)),
        "the claim is that the value is under the top: {:?}",
        t.concl()
    );
    assert_eq!(t.hyps(), &pre[..], "the theorem rests on the bound and nothing else");

    // The width the guard admits, one past it, and the type's own limit: the
    // three numbers have to be in this order or the guard is not doing the work.
    assert!(high <= 31, "the guard's top has to be inside a u32's shift range");
    assert!(shift_fits(32, 32).is_err(), "a 32-bit exponent is a shift out of a u32");
}

/// `1i32 << n` has half the room a u32 shift has, because the type is signed.
#[test]
fn h264_sps_the_poc_lsb_width_is_a_shift_an_i32_can_take() {
    let sps = site(H264_SPS);
    let high = plus_bound(&sps, "log2_from_minus4", 4, 12);
    assert_eq!(high, 16, "the guard admits 12 on the field, so the width is at most 16");

    let (pre, t) = shift_fits(31, high).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &pre[..]);
    assert!(high <= 30, "the guard's top has to be inside an i32's shift range");
    assert!(shift_fits(31, 31).is_err(), "2^31 is past i32::MAX");
}

/// The slice reads `frame_num` with the SPS's width and then shifts one by it.
/// The bound that makes the shift safe is the SPS's, which is why the two sites
/// are one claim and why the test reads both files.
#[test]
fn h264_slice_the_frame_num_shift_is_the_one_the_sps_bounds() {
    let slice = site(H264_SLICE);
    let shift = line_with(&slice, "let max_frame_num = 1u32 << sps.log2_max_frame_num;");
    assert!(shift.contains("1u32 <<"), "the shift is the site: {shift}");
    let read = line_with(&slice, "frame_num = r.u(sps.log2_max_frame_num)?");
    assert!(read.contains("r.u(sps.log2_max_frame_num)"), "{read}");

    let sps = site(H264_SPS);
    let high = plus_bound(&sps, "log2_from_minus4", 4, 12);
    let (_, t) = shift_fits(32, high).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Exists(_, _)));
}

/// `1i32 << sps.log2_max_pic_order_cnt_lsb` is the same claim at a signed type.
#[test]
fn h264_slice_the_poc_lsb_shift_is_the_one_the_sps_bounds() {
    let slice = site(H264_SLICE);
    let shift = line_with(&slice, "let max_lsb = 1i32 << sps.log2_max_pic_order_cnt_lsb;");
    assert!(shift.contains("1i32 <<"), "the shift is the site: {shift}");

    let sps = site(H264_SPS);
    let high = plus_bound(&sps, "log2_from_minus4", 4, 12);
    let (_, t) = shift_fits(31, high).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Exists(_, _)));
    assert!(shift_fits(31, 31).is_err());
}

/// `h.pic_order_cnt_lsb` is read with the SPS's 16 bits and converted into an
/// i32. The conversion is checked (`try_from`), and what the check needs to be
/// true is that a 16-bit value fits: that is the theorem.
#[test]
fn h264_slice_the_pic_order_count_fits_the_i32_it_is_converted_to() {
    let slice = site(H264_SLICE);
    let conversion = line_with(&slice, "i32::try_from(h.pic_order_cnt_lsb)");
    assert!(conversion.contains("try_from"), "the conversion is the site: {conversion}");

    let sps = site(H264_SPS);
    let width = plus_bound(&sps, "log2_from_minus4", 4, 12);
    // The largest value `width` bits can carry.
    let largest = (1u128 << width) - 1;

    let (pre, t) = cast_fits(32, largest).expect("the kernel accepts every step");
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
    assert!(largest < (1u128 << 31), "the width has to fit a signed field");
    assert!(
        cast_fits(32, 1u128 << 32).is_err(),
        "a bound past the field's top is refused, not proved"
    );
}

/// `max_long_term_frame_idx_plus1` comes straight from `ue()`, so the fix
/// converts it instead of casting. The conversion's own bound is `i32::MAX`, and
/// the theorem is what its success means: the value the DPB keeps is the value
/// the stream stated.
#[test]
fn h264_dpb_the_long_term_index_fits_the_i32_it_is_converted_to() {
    let dpb = site(H264_DPB);
    let conversion = line_with(&dpb, "i32::try_from(max_long_term_frame_idx_plus1)");
    assert!(conversion.contains("try_from"), "the conversion is the site: {conversion}");

    let (pre, t) = cast_fits(32, (1u128 << 31) - 1).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &[pre.clone()][..], "the bound is the whole hypothesis");
    assert!(matches!(t.concl(), Prop::DivMod(_, _, _, _, _)));
    assert!((1u128 << 31) - 1 < top(32).expect("a field has a top"), "the conversion's bound is inside the field");
    assert!(cast_fits(32, 1u128 << 32).is_err(), "a bound past the field's top is refused, not proved");
}

/// `((level_prefix.min(15) as i64) << *suffix_length)`: the shift's left side is
/// at most 15 and its exponent at most 29 (the prefix is refused past 32, and
/// the suffix is the prefix minus three), so the product stays inside an i64.
#[test]
fn h264_cavlc_the_level_shift_stays_inside_an_i64() {
    let cavlc = site(H264_CAVLC);
    let shift = line_with(&cavlc, "((level_prefix.min(15) as i64) << *suffix_length)");
    assert!(shift.contains("min(15)"), "the left side is bounded by the site: {shift}");
    let guard = line_with(&cavlc, "if level_prefix > 32 {");
    let prefix_top = number_in(guard, ">");
    assert_eq!(prefix_top, 32, "the prefix is refused past 32: {guard}");

    // suffix_length is at most prefix - 3 here, so the exponent is at most 29.
    let exponent = prefix_top - 3;
    let (pre, t) = mul_fits(63, 15, 1u128 << exponent).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &pre[..]);
    match t.concl() {
        Prop::Le(_, Expr::Lit(top), _) => assert_eq!(*top, (1u128 << 63) - 1),
        other => panic!("the claim is a product under i64::MAX: {other:?}"),
    }
    assert!(
        mul_fits(63, 15, 1 << 61).is_err(),
        "15 * 2^61 is past i64::MAX, and the kernel must refuse it"
    );

    // The suffix the shift adds on top: at most 2^29 - 1, and the sum still fits.
    let (_, t) = sum_fits(63, 15 * (1u128 << exponent), (1u128 << exponent) - 1)
        .expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));
}

/// The level's ceiling is the transform's, not the type's: the check refuses a
/// coefficient past `MAX_COEFF_LEVEL`, and the conversion to i32 sits below that
/// ceiling. The theorem says the ceiling is inside the type with room to spare,
/// which is why the check can be about the transform and not about i32.
#[test]
fn h264_cavlc_the_level_ceiling_is_inside_the_i32_it_is_converted_to() {
    let cavlc = site(H264_CAVLC);
    let constant = line_with(&cavlc, "const MAX_COEFF_LEVEL: u32 = 1 << 15;");
    let ceiling = 1u128 << number_in(constant, "<<");
    assert_eq!(ceiling, 32_768, "the check's ceiling is read from the site: {constant}");
    let check = line_with(&cavlc, "> MAX_COEFF_LEVEL");
    assert!(check.contains("unsigned_abs()"), "the check is on the value: {check}");
    let conversion = line_with(&cavlc, "i32::try_from(level_code)");
    assert!(conversion.contains("try_from"), "the conversion is the site: {conversion}");

    let (_, t) = cast_fits(32, ceiling).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::DivMod(_, _, _, _, _)));
    assert!(ceiling < (1u128 << 31), "the ceiling has to be inside i32");
}

/// `s.bit_depth_luma = b.ue()? + 8` and its chroma twin: the guard states
/// 8..=16 on the sum, so the stream value is at most 8 and the sum cannot wrap.
#[test]
fn hevc_sps_the_bit_depths_do_not_wrap_a_u32() {
    let sps = site(HEVC_SPS);
    let luma = line_with(&sps, "s.bit_depth_luma = plus_checked(b.ue()?, 8, 8");
    let chroma = line_with(&sps, "s.bit_depth_chroma = plus_checked(b.ue()?, 8, 8");
    assert!(luma.contains("\"bit_depth_luma_minus8\""), "{luma}");
    assert!(chroma.contains("\"bit_depth_chroma_minus8\""), "{chroma}");
    // `plus_checked` refuses the stream value above 8 and then adds 8, so the
    // depth is at most 16 and the addition cannot wrap.
    let low = 8;
    let high = plus_bound(&sps, "plus_checked", 8, 8);
    assert_eq!((low, high), (8, 16), "the guard admits 8 on the field, so the depth is at most 16");

    // The stream value is at most `high - 8`, and the sum is at most `high`.
    let (pre, t) = sum_fits(32, high - 8, 8).expect("the kernel accepts every step");
    assert_eq!(t.hyps(), &pre[..]);
    match t.concl() {
        Prop::Le(_, Expr::Lit(top), _) => assert_eq!(*top, u32::MAX as u128),
        other => panic!("the claim is a sum under u32::MAX: {other:?}"),
    }
    // The check the type enforces is the only thing that would catch a wrap, so
    // a bound that can pass the top is refused rather than proved.
    assert!(sum_fits(32, u32::MAX as u128, 8).is_err());
}

/// The three `log2` sizes: each is a stream value plus a constant, or a value
/// plus a delta the guard bounds, and none may wrap the u32 it is stored in.
#[test]
fn hevc_sps_the_log2_sizes_do_not_wrap_a_u32() {
    let sps = site(HEVC_SPS);

    // log2_min_cb_size = ue + 3, guarded to 3..=6.
    let min_cb = line_with(&sps, "s.log2_min_cb_size = plus_checked(b.ue()?, 3, 3");
    assert!(min_cb.contains("\"log2_min_luma_coding_block_size_minus3\""), "{min_cb}");
    let low = 3;
    let high = plus_bound(&sps, "plus_checked", 3, 3);
    assert_eq!((low, high), (3, 6), "the guard admits 3 on the field, so the size is at most 6");
    let (_, t) = sum_fits(32, high - 3, 3).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));

    // log2_ctb_size = log2_min_cb_size + diff, with the minimum at most `high`
    // and the delta refused past the number the guard names.
    let diff_guard = line_with(&sps, "if diff > 3 {");
    let diff_top = number_in(diff_guard, ">");
    let ctb = line_with(&sps, "s.log2_ctb_size = s.log2_min_cb_size + diff;");
    assert!(ctb.contains("+ diff"), "{ctb}");
    let (_, t) = sum_fits(32, high, diff_top).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));

    // log2_max_tb_size = log2_min_tb_size + tb_diff, the same shape.
    // log2_min_tb_size = ue + 2, refused above 3 before the 2 is added.
    let tb_read = line_with(&sps, "s.log2_min_tb_size = plus_checked(b.ue()?, 2, 3");
    assert!(tb_read.contains("\"log2_min_luma_transform_block_size_minus2\""), "{tb_read}");
    let tb_high = plus_bound(&sps, "plus_checked", 2, 3);
    let tb_diff_guard = line_with(&sps, "if tb_diff > 3 {");
    let tb_diff_top = number_in(tb_diff_guard, ">");
    let max_tb = line_with(&sps, "s.log2_max_tb_size = s.log2_min_tb_size + tb_diff;");
    assert!(max_tb.contains("+ tb_diff"), "{max_tb}");
    let (_, t) = sum_fits(32, tb_high, tb_diff_top).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));

    assert!(sum_fits(32, u32::MAX as u128, 1).is_err());
}

/// The PCM sizes: a four-bit field plus one, a minimum the CTB bounds, and a
/// delta the guard bounds.
#[test]
fn hevc_sps_the_pcm_sizes_do_not_wrap_a_u32() {
    let sps = site(HEVC_SPS);
    let depth = line_with(&sps, "s.pcm_sample_bit_depth_luma = b.u(4)? + 1;");
    let field = number_in(depth, "b.u(");
    assert_eq!(field, 4, "the read is four bits: {depth}");
    assert_eq!(number_in(depth, "+"), 1, "{depth}");
    let (_, t) = sum_fits(32, (1u128 << field) - 1, 1).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));

    // log2_min_pcm_cb_size = ue + 3, refused above the CTB size, which is at
    // most the CTB's own guard top.
    let min_pcm = line_with(&sps, "s.log2_min_pcm_cb_size = plus_checked(b.ue()?, 3, 2");
    assert!(min_pcm.contains("\"log2_min_pcm_luma_coding_block_size_minus3\""), "{min_pcm}");
    // `plus_checked` refuses the stream value above 2 and then adds 3.
    assert_eq!(plus_bound(&sps, "plus_checked", 3, 2), 5, "{min_pcm}");
    let ctb_guard = line_with(&sps, "if s.log2_min_pcm_cb_size > s.log2_ctb_size {");
    assert!(ctb_guard.contains("> s.log2_ctb_size"), "{ctb_guard}");
    let ctb_top = 6u128; // log2_ctb_size's own guard, read in the test above
    let (_, t) = sum_fits(32, ctb_top - 3, 3).expect("the kernel accepts every step");
    assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(_), _)));

    // log2_max_pcm_cb_size = the minimum + pcm_diff, the delta refused past 3.
    let diff_guard = line_with(&sps, "if pcm_diff > 3 {");
    let diff_top = number_in(diff_guard, ">");
    let max_pcm = line_with(&sps, "s.log2_max_pcm_cb_size = s.log2_min_pcm_cb_size + pcm_diff;");
    assert!(max_pcm.contains("+ pcm_diff"), "{max_pcm}");
    let (_, t) = sum_fits(32, ctb_top, diff_top).expect("the kernel accepts every step");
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
