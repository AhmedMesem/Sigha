//! Integers as pairs of naturals.
//!
//! `a - b` is the pair `(a, b)`, and two pairs are the same integer exactly when
//! `a + d = c + b`. The kernel owns that meaning (`Prop::ZEq` with `z_intro` and
//! `z_elim`); this module is the arithmetic on top of it, and every step here is
//! a lemma the kernel already proves.
//!
//! What is here: reflexivity, symmetry, and addition of two integers. What is
//! not: transitivity, and therefore any composition of two integer equalities.
//! `x + d = y + d  |-  x = y` is cancellation, and cancellation is an induction
//! whose statement is an implication. The kernel can state one now
//! (`Prop::Imp`, `imp_intro`, `imp_elim`) and `peano::add_cancel` proves it, so
//! `z_trans` is a proof this module is one lemma away from rather than a
//! statement the kernel cannot make. Until that lemma lands the rung proves one
//! integer identity at a time.

use crate::kernel::{add_congr, refl, sym, z_elim, z_intro, Error, Expr, Prop, Thm};
use crate::peano;

/// The four terms of an integer equality.
fn parts(t: &Thm) -> Result<(Expr, Expr, Expr, Expr), Error> {
    match t.concl() {
        Prop::ZEq(a, b, c, d) => Ok((a.clone(), b.clone(), c.clone(), d.clone())),
        _ => Err(Error::Shape("expected an equality of two integers")),
    }
}

/// `ZEq(a, b, a, b)`: a pair is the integer it is.
pub fn z_refl(a: &Expr, b: &Expr) -> Result<Thm, Error> {
    let eq = refl(&(a.clone() + b.clone()))?; // a + b = a + b
    z_intro(a, b, a, b, &eq)
}

/// `ZEq(a, b, c, d)  |-  ZEq(c, d, a, b)`: the same integer equality, reversed.
pub fn z_sym(t: &Thm) -> Result<Thm, Error> {
    let (a, b, c, d) = parts(t)?;
    let eq = z_elim(t)?; // a + d = c + b
    let eq = sym(&eq)?; // c + b = a + d
    z_intro(&c, &d, &a, &b, &eq)
}

/// `ZEq(a, b, c, d)` and `ZEq(e, f, g, h)` give
/// `ZEq(a + e, b + f, c + g, d + h)`: the sum of two differences is the
/// difference of the sums.
///
/// The two eliminations give `a + d = c + b` and `e + h = g + f`, `add_congr`
/// adds them, and `peano::add4_at` interchanges each side back into the shape
/// `z_intro` wants.
pub fn z_add_congr(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, b, c, d) = parts(t1)?;
    let (e, f, g, h) = parts(t2)?;
    let left = z_elim(t1)?; // a + d = c + b
    let right = z_elim(t2)?; // e + h = g + f
    let eq = peano::chain(&[
        peano::add4_at(&a, &e, &d, &h)?,             // (a+e)+(d+h) = (a+d)+(e+h)
        add_congr(&left, &right)?,                   //             = (c+b)+(g+f)
        sym(&peano::add4_at(&c, &g, &b, &f)?)?,      //             = (c+g)+(b+f)
    ])?;
    z_intro(&(a + e), &(b + f), &(c + g), &(d + h), &eq)
}
