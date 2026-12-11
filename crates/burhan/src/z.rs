//! Integers as pairs of naturals.
//!
//! `a - b` is the pair `(a, b)`, and two pairs are the same integer exactly when
//! `a + d = c + b`. The kernel owns that meaning (`Prop::ZEq` with `z_intro` and
//! `z_elim`); this module is the arithmetic on top of it, and every step here is
//! a lemma the kernel already proves.
//!
//! What is here: reflexivity, symmetry, addition of two integers, and
//! transitivity - so two integer equalities compose. `z_trans` is what
//! cancellation was proved for: `x + d = y + d  |-  x = y` is an induction
//! whose statement is an implication, the kernel can state one (`Prop::Imp`,
//! `imp_intro`, `imp_elim`), and `peano::add_cancel` proves it. The rest of the
//! composition is `+`'s own laws: associativity and commutativity carry
//! `(a + f) + d` and `(e + b) + d` out of the two premises, and cancellation
//! drops the `d`.

use crate::kernel::{
    add_congr, assume, imp_elim, imp_intro, refl, sym, z_elim, z_intro, Error, Expr, Prop, Thm,
};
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

/// `ZEq(a+c, b+d, e+c, f+d)  |-  ZEq(a, b, e, f)`: an integer cancels out of a
/// sum.
///
/// The hypothesis is `(a+c) + (f+d) = (e+c) + (b+d)`, and `add4_at` interchanges
/// each side into the shape `(a+f) + (c+d)`, which is the shape `add_cancel_at`
/// needs. Dropping the `c+d` leaves `a + f = e + b`, which is `ZEq(a, b, e, f)`.
pub fn z_cancel_right(
    a: &Expr,
    b: &Expr,
    c: &Expr,
    d: &Expr,
    e: &Expr,
    f: &Expr,
) -> Result<Thm, Error> {
    let (ac, bd) = (a.clone() + c.clone(), b.clone() + d.clone());
    let (ec, fd) = (e.clone() + c.clone(), f.clone() + d.clone());
    let hyp = Prop::ZEq(ac, bd, ec, fd);
    let h = assume(hyp.clone())?;
    let eq = z_elim(&h)?; // (a+c)+(f+d) = (e+c)+(b+d)
    let left = peano::add4_at(a, c, f, d)?; // (a+c)+(f+d) = (a+f)+(c+d)
    let right = peano::add4_at(e, c, b, d)?; // (e+c)+(b+d) = (e+b)+(c+d)
    let to = peano::chain(&[sym(&left)?, eq, right])?; // (a+f)+(c+d) = (e+b)+(c+d)
    let (af, eb, cd) = (a.clone() + f.clone(), e.clone() + b.clone(), c.clone() + d.clone());
    let cancel = peano::add_cancel_at(&af, &eb, &cd)?;
    let wanted = imp_elim(&cancel, &to)?; // a + f = e + b
    let z = z_intro(a, b, e, f, &wanted)?;
    imp_intro(&hyp, &z)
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

/// `ZEq(a, b, c, d)` and `ZEq(c, d, e, f)` give `ZEq(a, b, e, f)`: the
/// composition of two integer equalities.
///
/// The two eliminations give `a + d = c + b` and `c + f = e + d`. Adding `f` to
/// the first and `b` to the second puts both sides in the shape `_ + d`, which
/// is what `add_cancel_at` needs: `(a + f) + d = (e + b) + d` gives
/// `a + f = e + b`, which is `ZEq(a, b, e, f)`.
///
/// The middle integers have to be the same pair on both sides. Two equalities
/// that do not meet say nothing about each other, and composing them anyway
/// would be the same defect as `trans` accepting two equations whose middle
/// terms differ.
pub fn z_trans(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, b, c, d) = parts(t1)?; // ZEq(a, b, c, d)
    let (a2, b2, e, f) = parts(t2)?; // ZEq(a2, b2, e, f)
    if c != a2 || d != b2 {
        return Err(Error::Mismatch("z_trans: the middle integers differ"));
    }

    let left = z_elim(t1)?; // a + d = c + b
    let right = z_elim(t2)?; // c + f = e + d

    let steps = [
        peano::add_assoc_at(&a, &f, &d)?, // (a+f)+d = a+(f+d)
        add_congr(&refl(&a)?, &peano::add_comm_at(&f, &d)?)?, // a+(f+d) = a+(d+f)
        sym(&peano::add_assoc_at(&a, &d, &f)?)?, // a+(d+f) = (a+d)+f
        add_congr(&left, &refl(&f)?)?, // (a+d)+f = (c+b)+f
        peano::add_assoc_at(&c, &b, &f)?, // (c+b)+f = c+(b+f)
        add_congr(&refl(&c)?, &peano::add_comm_at(&b, &f)?)?, // c+(b+f) = c+(f+b)
        sym(&peano::add_assoc_at(&c, &f, &b)?)?, // c+(f+b) = (c+f)+b
        add_congr(&right, &refl(&b)?)?, // (c+f)+b = (e+d)+b
        peano::add_assoc_at(&e, &d, &b)?, // (e+d)+b = e+(d+b)
        add_congr(&refl(&e)?, &peano::add_comm_at(&d, &b)?)?, // e+(d+b) = e+(b+d)
        sym(&peano::add_assoc_at(&e, &b, &d)?)?, // e+(b+d) = (e+b)+d
    ];
    let with_d = peano::chain(&steps)?; // (a+f)+d = (e+b)+d

    let cancel = peano::add_cancel_at(&(a.clone() + f.clone()), &(e.clone() + b.clone()), &d)?;
    let eq = imp_elim(&cancel, &with_d)?; // a + f = e + b
    z_intro(&a, &b, &e, &f, &eq)
}
