//! The bounds a guard states, at the numbers the readers write them at.
//!
//! `bounds` proves four lemmas and nothing else: a sum, a product, a power of
//! two and a narrowing cast, each one safe under a bound the caller hands in.
//! What these tests add is the numbers: the field widths the tree's readers
//! write, and the two constants the H.264 reader enforces on values it read from
//! a file. A lemma nobody runs at a number is a lemma about arithmetic; a lemma
//! run at the constant the code refuses past is a claim about the code.
//!
//! `sigha_limits` is where those constants live, and this crate depends on it
//! already, so the number the reader checks and the number the kernel is asked
//! about are the same constant and not two copies that can drift.

use burhan::bounds::{cast_fits, mul_fits, shift_fits, sum_fits, top};
use burhan::kernel::*;

/// The bound a lemma concluded, which every lemma here states as a numeral.
///
/// The shift lemma concludes under an existential - the witness is the one its
/// own elimination opened - so the numeral is one binder down from the top.
fn bound_of(t: &Thm) -> u128 {
    fn inside(p: &Prop) -> Option<u128> {
        match p {
            Prop::Le(_, Expr::Lit(n), _) => Some(*n),
            Prop::Exists(_, body) => inside(body),
            _ => None,
        }
    }
    inside(t.concl())
        .unwrap_or_else(|| panic!("the lemma concludes an inequality at a numeral: {}", burhan::peano::show(t.concl())))
}

/// The four lemmas hold at every width the readers write, and each one refuses
/// the number past the width: a bound is a bound only if the step past it fails.
#[test]
fn the_four_lemmas_hold_at_every_width_the_readers_write() {
    // A byte, a u16, a u32, an i64's top and a u64: the fields the video readers
    // narrow into, and the widest field `bounds::top` will name.
    for bits in [8u32, 16, 32, 63, 64] {
        let max = top(bits).expect("a field of this width has a top");

        let (premises, sum) = sum_fits(bits, max / 2, max / 2).expect("two halves are inside the field");
        assert_eq!(premises.len(), 2, "the lemma is stated from two bounds as assumptions");
        assert_eq!(bound_of(&sum), max, "a sum of two halves is at most the field's top");
        assert_eq!(sum.hyps().len(), 2, "and it still rests on the two bounds it was handed");

        let (_, product) = mul_fits(bits, 1, max).expect("one times the top is the top");
        assert_eq!(bound_of(&product), max);

        let (_, shift) = shift_fits(bits, u128::from(bits - 1)).expect("a shift by one less than the width fits");
        assert_eq!(bound_of(&shift), max, "2^(bits-1) is at most the field's top");

        let (hypothesis, cast) = cast_fits(bits, max).expect("the field carries its own top whole");
        assert_eq!(
            hypothesis,
            Prop::Le(Expr::var("w"), Expr::lit(max), Expr::var("k")),
            "the lemma is stated for every value under the bound, and the bound is the field's top"
        );
        assert_eq!(cast.hyps().len(), 1, "and it still rests on that one bound");
        println!("{}", sum.measure_line());
    }

    // The other direction, at every one of the four: a number past the field is
    // refused rather than proved about.
    assert!(sum_fits(8, 200, 100).is_err(), "200 + 100 is past a byte's top");
    assert!(mul_fits(16, 300, 300).is_err(), "300 * 300 is past a u16's top");
    assert!(shift_fits(32, 32).is_err(), "2^32 is past a u32's top");
    assert!(cast_fits(8, 256).is_err(), "a byte does not carry 256");
    assert!(top(0).is_err(), "a field of no bits has no top");
    assert!(top(127).is_err(), "a field of 127 bits has no top in a u128");
}

/// The H.264 CAVLC level is read from a file, shifted by a prefix count, and
/// narrowed into an `i32`. Both counts are refused past a constant the reader
/// carries, and at those constants the arithmetic is inside the type it is
/// written in.
#[test]
fn h264_cavlc_the_level_shift_stays_inside_an_i64() {
    let prefix = u128::from(sigha_codecs::media::video::h264::cavlc::CAVLC_MAX_LEVEL_PREFIX);
    let suffix = u128::from(sigha_codecs::media::video::h264::cavlc::CAVLC_MAX_SUFFIX_LENGTH);

    // `1i64 << (level_prefix - 3)`: the span a long prefix states.
    let (_, span) = shift_fits(63, prefix - 3).expect("the span of the longest prefix fits an i64");
    assert_eq!(bound_of(&span), top(63).expect("the i64's top"));
    // The same power of two is the one the level code is summed from, and the
    // sum is narrowed into an i32: at the constant, the span fits it too.
    let (_, span32) = shift_fits(31, prefix - 3).expect("the span fits the i32 the level is narrowed into");
    assert_eq!(bound_of(&span32), top(31).expect("the i32's top"));

    // `15i64 << suffix_length`: the level code's first term.
    let (_, first) = mul_fits(31, 15, 1 << suffix).expect("15 * 64 is inside an i32");
    assert_eq!(bound_of(&first), top(31).expect("the i32's top"));
    println!("{}", span.measure_line());

    // The whole level code, computed here from the same two constants the
    // reader enforces, is under `i32::MAX`: the sum is the term above, the
    // suffix the widest prefix can state, and the 4096 the spec subtracts.
    let widest_suffix = (1u128 << (prefix - 3)) - 1;
    let composite = (15u128 << suffix) + widest_suffix + 15 + ((1u128 << (prefix - 3)) - 4096);
    burhan::order::lit_le(composite, i32::MAX as u128)
        .expect("the level code the two constants allow is inside an i32");

    // Two past the prefix constant the span no longer fits an i32, which is
    // what makes the constant the load-bearing number rather than a remark.
    assert!(
        shift_fits(31, prefix + 2 - 3).is_err(),
        "a prefix two past the constant shifts past the i32 the level is narrowed into"
    );
    assert!(
        mul_fits(31, 15, 1 << 30).is_err(),
        "a suffix that let the first term reach 2^30 would leave no room for the rest"
    );
}

/// The SPS states how wide `frame_num` is, and the reader refuses a width
/// outside 4..=16 because `1u32 << width` overflows at 32. At the width it
/// accepts, the shift is inside the u32 the frame number is read into.
#[test]
fn h264_sps_the_frame_num_width_is_a_shift_a_u32_can_take() {
    // The widest `log2_max_frame_num` the reader accepts.
    let widest = 16u128;
    let (_, shift) = shift_fits(32, widest).expect("2^16 is inside a u32");
    assert_eq!(bound_of(&shift), top(32).expect("the u32's top"));
    println!("{}", shift.measure_line());
    // The width the reader refuses is the width the kernel refuses too.
    assert!(shift_fits(32, 32).is_err(), "2^32 is past a u32's top, which is why 32 is refused");
}

/// The HEVC SPS states a bit depth and a smallest coding block, and both are
/// shift widths in the reader: `1 << (bit_depth - 5)` and `1usize << log2_size`
/// in `residual.rs`. At the two constants the reader enforces, each shift is
/// inside the type it is written in, and the number is the same constant the
/// guard uses, not a second copy of it.
#[test]
fn hevc_sps_the_sizes_are_shifts_a_usize_can_take() {
    let depth = u128::from(sigha_codecs::media::video::hevc::sps::HEVC_MAX_BIT_DEPTH);
    let cb = u128::from(sigha_codecs::media::video::hevc::sps::HEVC_MAX_LOG2_MIN_CB);

    // `1u32 << (bit_depth - 5)` at the widest bit depth the reader accepts.
    let (_, depth_shift) = shift_fits(32, depth - 5).expect("the widest bit depth shifts inside a u32");
    assert_eq!(bound_of(&depth_shift), top(32).expect("the u32's top"));

    // `1usize << log2_size` at the widest smallest coding block.
    let (_, cb_shift) = shift_fits(64, cb).expect("the widest smallest block shifts inside a u64");
    assert_eq!(bound_of(&cb_shift), top(64).expect("the u64's top"));

    // How far the bit-depth constant may grow before the shift stops fitting the
    // u32: 21, and not one more. The kernel is what says so.
    assert!(
        shift_fits(32, depth + 21 - 5).is_err(),
        "a bit depth 21 past the constant shifts past the u32 the value is written in"
    );
}

/// The long-term index a DPB keeps is the value the stream stated, less one, and
/// the value is carried whole into the i32 the buffer compares with: a field of
/// 31 bits carries every value up to `i32::MAX`, and one past it is refused.
/// This is the arithmetic half of the dpb guard, and the refusal half is the
/// `i32::try_from` at the site, which `long_term_index_guards` drives.
#[test]
fn dpb_the_long_term_index_is_carried_whole_by_the_i32_it_is_stored_in() {
    let top_i32 = u128::from(i32::MAX as u32);
    let (_, carried) = cast_fits(31, top_i32).expect("31 bits carry every value up to i32::MAX");
    assert!(
        carried.hyps().is_empty() || carried.hyps().len() == 1,
        "the lemma is stated for a value under the bound, and the bound is the i32's own top"
    );
    // One past it is not carried, which is why the site converts rather than casts.
    assert!(cast_fits(31, top_i32 + 1).is_err(), "2^31 is not an i32, so a 31-bit field does not carry it");
}
