//! The order on the integers.
//!
//! `z.rs` has the equality of two pairs of naturals and the arithmetic on them,
//! and no order: `ZEq(a, b, c, d)` says `a + d = c + b`, and nothing there says
//! which of two integers is larger. This module is that order.
//!
//! `a - b` is at most `c - d` exactly when the difference is not negative, and
//! in the pair representation that is `a + d <= c + b`: the kernel's own `<=`
//! between two sums, with the witness it already takes (`Prop::Le(a + d, c + b,
//! k)` is `(a + d) + k = c + b`). No rule is added, nothing is assumed, and the
//! three trusted lists do not move.
//!
//! What is here: the order is reflexive, antisymmetric, transitive and total,
//! and it is compatible with addition and with multiplication by a natural.
//! Every proof ends in `le_intro` and moves summands with `prove::sum_equal`, so
//! the arithmetic is the kernel's and the shuffling is the prover's normal form
//! rather than a second set of lemmas written by hand.

use crate::kernel::{
    Error,
    Expr,
    Prop,
    Thm,
    add_congr,
    all_elim,
    all_intro,
    assume,
    exists_elim,
    exists_intro,
    imp_elim,
    imp_intro,
    le_elim,
    le_intro,
    mul_congr,
    or_elim,
    or_intro_left,
    or_intro_right,
    refl,
    sym,
    z_intro,
};
use crate::order;
use crate::peano;
use crate::prove;
use crate::total;

/// `ZLe(a, b, c, d, k)`: `a - b` is at most `c - d`, and `k` is the difference.
///
/// Written as the kernel's `<=` on the two sums, so the witness is the same
/// witness `le_intro` takes and the statement is a `Prop` the kernel already
/// has: nothing here is a new relation.
pub fn zle(a: &Expr, b: &Expr, c: &Expr, d: &Expr, k: &Expr) -> Prop {
    Prop::Le(a.clone() + d.clone(), c.clone() + b.clone(), k.clone())
}

/// The two sides of `ZLe`, as the `<=` the kernel sees.
fn sides(a: &Expr, b: &Expr, c: &Expr, d: &Expr) -> (Expr, Expr) {
    (a.clone() + d.clone(), c.clone() + b.clone())
}

/// `forall a b. ZLe(a, b, a, b, 0)`: an integer is at most itself.
pub fn z_le_refl(a: &Expr, b: &Expr) -> Result<Thm, Error> {
    let (left, right) = sides(a, b, a, b);
    let zero = Expr::lit(0);
    let eq = peano::add_zero_at(&left)?; // (a + b) + 0 = (a + b)
    let le = le_intro(&left, &right, &zero, &eq)?;
    let t = all_intro("b", &le)?;
    all_intro("a", &t)
}

/// `forall a b c d k j. ZLe(a, b, c, d, k) -> ZLe(c, d, a, b, j) -> ZEq(a, b, c, d)`:
/// two integers each at most the other are the same integer.
///
/// The two witnesses are in hand, so nothing is chosen: `<=` on the naturals is
/// antisymmetric (`order::le_antisym_at`), which gives `a + d = c + b`, and that
/// is the pair equality `z_intro` takes.
pub fn z_le_antisym(
    a: &Expr,
    b: &Expr,
    c: &Expr,
    d: &Expr,
    k: &Expr,
    j: &Expr,
) -> Result<Thm, Error> {
    let first = assume(zle(a, b, c, d, k))?;
    let second = assume(zle(c, d, a, b, j))?;
    let (left, right) = sides(a, b, c, d);
    let antisym = order::le_antisym_at(&left, &right, k, j)?;
    let eq = imp_elim(&imp_elim(&antisym, &first)?, &second)?; // a + d = c + b
    let same = z_intro(a, b, c, d, &eq)?;
    let t = imp_intro(&zle(c, d, a, b, j), &same)?;
    let t = imp_intro(&zle(a, b, c, d, k), &t)?;
    let t = all_intro("j", &t)?;
    let t = all_intro("k", &t)?;
    let t = all_intro("d", &t)?;
    let t = all_intro("c", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// `forall a b c d e f k j. ZLe(a, b, c, d, k) -> ZLe(c, d, e, f, j) ->
/// ZLe(a, b, e, f, k + j)`: the order is transitive, witnesses added.
///
/// The two premises read `(a + d) + k = c + b` and `(c + f) + j = e + d`. Adding
/// `b` to the second gives `(e + b) + d` on the right, and the left side is the
/// same sum of five summands as `((a + k) + (f + j)) + d` once the first premise
/// has replaced `c + b`; `add_cancel` drops the `d` and leaves the claim.
// Eight terms are the rule's own statement: a, b, c, d, e, f and the two witnesses.
// A struct would rename them at the one call site that names the law.
#[allow(clippy::too_many_arguments)]
pub fn z_le_trans(
    a: &Expr,
    b: &Expr,
    c: &Expr,
    d: &Expr,
    e: &Expr,
    f: &Expr,
    k: &Expr,
    j: &Expr,
) -> Result<Thm, Error> {
    let first = assume(zle(a, b, c, d, k))?;
    let second = assume(zle(c, d, e, f, j))?;
    let h1 = le_elim(&first)?; // (a + d) + k = c + b
    let h2 = le_elim(&second)?; // (c + f) + j = e + d
    let (h1_left, _) = equation(&h1)?;

    // ((c + f) + j) + b = (e + d) + b
    let widened = add_congr(&h2, &refl(b)?)?;
    let (wide_left, wide_right) = equation(&widened)?;
    // ((c + f) + j) + b = (c + b) + (f + j)
    let reshaped =
        prove::sum_equal(&wide_left, &((c.clone() + b.clone()) + (f.clone() + j.clone())))?;
    // (c + b) + (f + j) = ((a + d) + k) + (f + j)
    let replaced = add_congr(&h1, &refl(&(f.clone() + j.clone()))?)?;
    // ((a + d) + k) + (f + j) = ((a + k) + (f + j)) + d
    let moved = prove::sum_equal(
        &(h1_left + (f.clone() + j.clone())),
        &(((a.clone() + k.clone()) + (f.clone() + j.clone())) + d.clone()),
    )?;
    // (e + d) + b = (e + b) + d
    let right_moved = prove::sum_equal(&wide_right, &((e.clone() + b.clone()) + d.clone()))?;

    let left_chain = peano::chain(&[reshaped, sym(&replaced)?, moved])?;
    let both = peano::chain(&[sym(&widened)?, left_chain])?;
    let same = peano::chain(&[sym(&right_moved)?, both])?;
    // cancel the `d`: e + b = (a + k) + (f + j)
    let dropped = imp_elim(
        &peano::add_cancel_at(
            &(e.clone() + b.clone()),
            &((a.clone() + k.clone()) + (f.clone() + j.clone())),
            &d.clone(),
        )?,
        &same,
    )?;
    let reordered = prove::sum_equal(
        &((a.clone() + k.clone()) + (f.clone() + j.clone())),
        &((a.clone() + f.clone()) + (k.clone() + j.clone())),
    )?;
    // e + b = (a + k) + (f + j) = (a + f) + (k + j), read the other way round.
    let goal = sym(&peano::chain(&[dropped, reordered])?)?;
    let witness = k.clone() + j.clone();
    let le = le_intro(
        &(a.clone() + f.clone()),
        &(e.clone() + b.clone()),
        &witness,
        &goal,
    )?;
    let t = imp_intro(&zle(c, d, e, f, j), &le)?;
    let t = imp_intro(&zle(a, b, c, d, k), &t)?;
    let t = all_intro("j", &t)?;
    let t = all_intro("k", &t)?;
    let t = all_intro("f", &t)?;
    let t = all_intro("e", &t)?;
    let t = all_intro("d", &t)?;
    let t = all_intro("c", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// The two sides of an equation, or the error that it is not one.
fn equation(t: &Thm) -> Result<(Expr, Expr), Error> {
    match t.concl() {
        Prop::Eq(left, right) => Ok((left.clone(), right.clone())),
        _ => Err(Error::Shape("expected an equation")),
    }
}

/// `forall a b c d e f k. ZLe(a, b, c, d, k) -> ZLe(a + e, b + f, c + e, d + f, k)`:
/// adding the same integer to both sides keeps the order.
///
/// `(a + d) + k = c + b` widened by `e + f` is the same sum of five summands on
/// each side as the claim's two sides, so the proof is the normal form and no
/// arithmetic of its own.
pub fn z_le_add(
    a: &Expr,
    b: &Expr,
    c: &Expr,
    d: &Expr,
    e: &Expr,
    f: &Expr,
    k: &Expr,
) -> Result<Thm, Error> {
    let premise = assume(zle(a, b, c, d, k))?;
    let h = le_elim(&premise)?; // (a + d) + k = c + b
    let widened = add_congr(&h, &refl(&(e.clone() + f.clone()))?)?;
    let (left_from, right_from) = match widened.concl() {
        Prop::Eq(l, r) => (l.clone(), r.clone()),
        _ => return Err(Error::Shape("z_le_add needs an equation")),
    };
    let base_left = (a.clone() + e.clone()) + (d.clone() + f.clone());
    let target_left = base_left.clone() + k.clone();
    let target_right = (c.clone() + e.clone()) + (b.clone() + f.clone());
    let to_left = prove::sum_equal(&left_from, &target_left)?;
    let to_right = prove::sum_equal(&right_from, &target_right)?;
    let goal = peano::chain(&[sym(&to_left)?, widened, to_right])?;
    let le = le_intro(&base_left, &target_right, k, &goal)?;
    let t = imp_intro(&zle(a, b, c, d, k), &le)?;
    let t = all_intro("k", &t)?;
    let t = all_intro("f", &t)?;
    let t = all_intro("e", &t)?;
    let t = all_intro("d", &t)?;
    let t = all_intro("c", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// `forall a b c d k m. ZLe(a, b, c, d, k) -> ZLe(a*m, b*m, c*m, d*m, k*m)`:
/// multiplying both sides by a natural keeps the order.
///
/// A natural is not negative, so scaling an integer by one cannot turn it round.
/// The proof multiplies the premise's equation by `m` and lets the normal form
/// move the factors: `m * ((a + d) + k)` and `(a*m + d*m) + k*m` are the same
/// sum of the same products.
pub fn z_le_scale(
    a: &Expr,
    b: &Expr,
    c: &Expr,
    d: &Expr,
    k: &Expr,
    m: &Expr,
) -> Result<Thm, Error> {
    let premise = assume(zle(a, b, c, d, k))?;
    let h = le_elim(&premise)?; // (a + d) + k = c + b
    let scaled = mul_congr(&refl(m)?, &h)?; // m * ((a + d) + k) = m * (c + b)
    let (left_from, right_from) = match scaled.concl() {
        Prop::Eq(l, r) => (l.clone(), r.clone()),
        _ => return Err(Error::Shape("z_le_scale needs an equation")),
    };
    let base_left = (a.clone() * m.clone()) + (d.clone() * m.clone());
    let witness = k.clone() * m.clone();
    let target_left = base_left.clone() + witness.clone();
    let target_right = (c.clone() * m.clone()) + (b.clone() * m.clone());
    let to_left = prove::sum_equal(&left_from, &target_left)?;
    let to_right = prove::sum_equal(&right_from, &target_right)?;
    let goal = peano::chain(&[sym(&to_left)?, scaled, to_right])?;
    let le = le_intro(&base_left, &target_right, &witness, &goal)?;
    let t = imp_intro(&zle(a, b, c, d, k), &le)?;
    let t = all_intro("m", &t)?;
    let t = all_intro("k", &t)?;
    let t = all_intro("d", &t)?;
    let t = all_intro("c", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// `forall a b c d. (exists k. ZLe(a, b, c, d, k)) or (exists k. ZLe(c, d, a, b, k))`:
/// the order on the integers is total.
///
/// `<=` on the naturals is total (`total::le_total`), and the two disjuncts it
/// gives are the two disjuncts here once each equation is read as the `<=` it
/// is. Nothing is decided: whichever witness the naturals hand over is the one
/// the disjunction carries.
pub fn z_le_total() -> Result<Thm, Error> {
    let (a, b, c, d) = (
        Expr::var("a"),
        Expr::var("b"),
        Expr::var("c"),
        Expr::var("d"),
    );
    let (left, right) = sides(&a, &b, &c, &d);
    let left_body = zle(&a, &b, &c, &d, &Expr::var("k"));
    let right_body = zle(&c, &d, &a, &b, &Expr::var("k"));
    let goal_left = Prop::Exists("k".to_string(), Box::new(left_body.clone()));
    let goal_right = Prop::Exists("k".to_string(), Box::new(right_body.clone()));

    let total = all_elim(&all_elim(&total::le_total()?, &left)?, &right)?;
    let (p, q) = match total.concl() {
        Prop::Or(p, q) => ((*p).clone(), (*q).clone()),
        _ => return Err(Error::Shape("z_le_total needs a disjunction")),
    };

    // The left disjunct: `(a + d) + k = c + b` is `ZLe(a, b, c, d, k)`.
    let left_branch = {
        let assumed = assume(*p.clone())?;
        let k = Expr::var("__k");
        let body = Prop::Eq(left.clone() + k.clone(), right.clone());
        let h = assume(body.clone())?;
        let le = le_intro(&left, &right, &k, &h)?; // ZLe(a, b, c, d, __k)
        let witness = exists_intro(&left_body, "k", &k, &le)?;
        let reached = or_intro_left(&witness, &goal_right)?;
        let opened = exists_elim(&assumed, "__k", &reached)?;
        imp_intro(&p, &opened)?
    };

    // The right disjunct, the same way round.
    let right_branch = {
        let assumed = assume(*q.clone())?;
        let k = Expr::var("__k");
        let body = Prop::Eq(right.clone() + k.clone(), left.clone());
        let h = assume(body.clone())?;
        let le = le_intro(&right, &left, &k, &h)?; // ZLe(c, d, a, b, __k)
        let witness = exists_intro(&right_body, "k", &k, &le)?;
        let reached = or_intro_right(&goal_left, &witness)?;
        let opened = exists_elim(&assumed, "__k", &reached)?;
        imp_intro(&q, &opened)?
    };

    let split = or_elim(&total, &left_branch, &right_branch)?;
    let t = all_intro("d", &split)?;
    let t = all_intro("c", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// The theorems of this module, in the order a reader wants them.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    let (a, b, c, d) = (
        Expr::var("a"),
        Expr::var("b"),
        Expr::var("c"),
        Expr::var("d"),
    );
    let (e, f) = (Expr::var("e"), Expr::var("f"));
    let (k, j, m) = (Expr::var("k"), Expr::var("j"), Expr::var("m"));
    Ok(vec![
        ("z_le_refl", z_le_refl(&a, &b)?),
        ("z_le_antisym", z_le_antisym(&a, &b, &c, &d, &k, &j)?),
        ("z_le_trans", z_le_trans(&a, &b, &c, &d, &e, &f, &k, &j)?),
        ("z_le_add", z_le_add(&a, &b, &c, &d, &e, &f, &k)?),
        ("z_le_scale", z_le_scale(&a, &b, &c, &d, &k, &m)?),
        ("z_le_total", z_le_total()?),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> (Expr, Expr, Expr, Expr) {
        (
            Expr::var("a"),
            Expr::var("b"),
            Expr::var("c"),
            Expr::var("d"),
        )
    }

    /// The order is the kernel's `<=` between the two sums, so a statement about
    /// it is a `Prop` the kernel already has and not a second relation.
    #[test]
    fn the_order_is_the_kernels_less_or_equal_between_two_sums() {
        let (a, b, c, d) = vars();
        let k = Expr::var("k");
        assert_eq!(
            zle(&a, &b, &c, &d, &k),
            Prop::Le(a.clone() + d.clone(), c.clone() + b.clone(), k.clone())
        );
    }

    /// The two premises of antisymmetry are discharged into the arrow, so the
    /// claim is closed and the pair equality is the body.
    #[test]
    fn antisymmetry_is_closed_and_concludes_the_pair_equality() {
        let (a, b, c, d) = vars();
        let t = z_le_antisym(&a, &b, &c, &d, &Expr::var("k"), &Expr::var("j")).expect("antisym");
        assert!(t.hyps().is_empty(), "the two inequalities are discharged");
        let mut current = t.concl().clone();
        loop {
            match current {
                Prop::All(_, next) => current = (*next).clone(),
                Prop::Imp(_, next) => current = (*next).clone(),
                other => {
                    assert_eq!(other, Prop::ZEq(a, b, c, d));
                    break;
                }
            }
        }
    }

    /// Totality is a disjunction of the two orders, each with its witness, and
    /// it is closed: nothing is decided and nothing is assumed.
    #[test]
    fn totality_is_a_closed_disjunction_of_the_two_orders() {
        let t = z_le_total().expect("total");
        assert!(t.hyps().is_empty(), "nothing is assumed");
        let (a, b, c, d) = vars();
        let left = Prop::Exists("k".to_string(), Box::new(zle(&a, &b, &c, &d, &Expr::var("k"))));
        let right = Prop::Exists("k".to_string(), Box::new(zle(&c, &d, &a, &b, &Expr::var("k"))));
        let mut current = t.concl().clone();
        loop {
            match current {
                Prop::All(_, next) => current = (*next).clone(),
                other => {
                    assert_eq!(other, Prop::Or(Box::new(left), Box::new(right)));
                    break;
                }
            }
        }
    }

    /// Transitivity carries the two witnesses as one sum, and the statement says
    /// so: the witness of the conclusion is `k + j`.
    #[test]
    fn transitivity_adds_the_two_witnesses() {
        let (a, b, c, d) = vars();
        let (e, f) = (Expr::var("e"), Expr::var("f"));
        let (k, j) = (Expr::var("k"), Expr::var("j"));
        let t = z_le_trans(&a, &b, &c, &d, &e, &f, &k, &j).expect("trans");
        assert!(t.hyps().is_empty(), "both premises are discharged");
        let expected = zle(&a, &b, &e, &f, &(k + j));
        let mut current = t.concl().clone();
        loop {
            match current {
                Prop::All(_, next) => current = (*next).clone(),
                Prop::Imp(_, next) => current = (*next).clone(),
                other => {
                    assert_eq!(other, expected);
                    break;
                }
            }
        }
    }
}
