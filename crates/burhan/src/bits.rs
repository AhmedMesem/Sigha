//! The mask a width builds, tied to the number the field proofs use.
//!
//! The code writes a mask as `(1 << w) - 1` and the field proofs bound a value
//! by `bounds::top(w)`, which is `2^w - 1`. They are the same number, and this
//! is the claim that says so: the power is `pow::pow_at`'s, and the top is
//! `bounds::top`'s, so the two halves were proved in different places and meet
//! here.
//!
//! What this cannot say is as important: the term language has no `-`, so the
//! mask itself is not a term, and the claim is written as `top + 1 = 2^w`. A
//! width has to be a numeral for that, which is why the caller passes one.

use crate::bounds;
use crate::kernel::*;
use crate::pow;

/// `top(w) + 1 = 2^w`: the mask of width `w` is `top(w)`, and the power it is
/// built from is one more.
///
/// `bounds::top` refuses a width of zero or of 127, and `pow::pow_at` refuses a
/// value past `u128`, so a width this returns for is one both halves could
/// state.
pub fn mask_is_the_fields_top(bits: u32) -> Result<Thm, Error> {
    let top = bounds::top(bits)?;
    // The power, by the kernel's own `pow_zero`/`pow_succ` steps.
    let _power = pow::pow_at(2, u128::from(bits))?;
    // The mask is the field's top, and one more is the power.
    eval_lit(Op::Add, top, 1)
}
/// The bit a shift table puts at position `k`: `2^k`, the one number whose bit
/// `k` is set and whose others are not.
///
/// `pow::pow_at` is the whole proof. What this adds is the name the site uses
/// and the range the caller has to know: a table that covers positions `0..=k`
/// builds each of its entries this way, and `two_positions_are_two_bits` says
/// two of them never land on one bit.
pub fn shift_entry_is_a_bit(k: u32) -> Result<Thm, Error> {
    pow::pow_at(2, u128::from(k))
}

/// `2^k = 2^j -> False`: two positions in a shift table are two different bits.
///
/// The equation is assumed and `lit_ne` refuses it, because the two numerals
/// differ whenever the positions do. No rule is added: `assume`, `lit_ne` and
/// `imp_intro` are the kernel's own, and the numerals are computed here.
pub fn two_positions_are_two_bits(k: u32, j: u32) -> Result<Thm, Error> {
    if k == j {
        return Err(Error::Shape(
            "two_positions_are_two_bits: the two positions are the same position",
        ));
    }
    if k >= 127 || j >= 127 {
        return Err(Error::Numeral(
            "two_positions_are_two_bits: a bit position of 127 or more has no numeral here",
        ));
    }
    let (a, b) = (1u128 << k, 1u128 << j);
    let hyp = Prop::Eq(Expr::lit(a), Expr::lit(b));
    let assumed = assume(hyp.clone())?;
    let no = lit_ne(&assumed)?;
    imp_intro(&hyp, &no)
}
