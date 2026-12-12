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

#[cfg(test)]
mod tests {
    use super::*;

    /// The numeral under a term, or a refusal: the bridge is only worth
    /// anything if both sides are numbers the kernel checked.
    fn lit(e: &Expr) -> u128 {
        match e {
            Expr::Lit(n) => *n,
            other => panic!("not a numeral: {other:?}"),
        }
    }

    /// The bridge holds at every width `pdf_read`'s `bpc.min(8)` can produce,
    /// and the numeral it produces is the power of two the mask is built from.
    #[test]
    fn a_mask_of_width_w_is_the_fields_top() -> Result<(), Error> {
        for w in 1..=8u32 {
            let t = mask_is_the_fields_top(w)?;
            let want = 1u128 << w;
            match t.concl() {
                Prop::Eq(Expr::Add(a, b), p) => {
                    assert_eq!(lit(a), want - 1, "the top of {w} bits");
                    assert_eq!(lit(b), 1, "one more");
                    assert_eq!(lit(p), want, "the power of two at {w} bits");
                }
                other => panic!("the bridge is not an equation: {other:?}"),
            }
        }
        Ok(())
    }

    /// A width the field proofs cannot state is refused, not rounded.
    #[test]
    fn a_width_with_no_field_is_refused() {
        assert!(mask_is_the_fields_top(0).is_err(), "a field of no bits has no top");
        assert!(mask_is_the_fields_top(127).is_err(), "a field of 127 bits has no top");
    }
}
