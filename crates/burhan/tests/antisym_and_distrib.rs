//! The two laws the semiring and the order were missing.
//!
//! `distrib` states `x * (y + z) = x*y + x*z`, so a sum on the left of a product
//! had no law: `(y + z) * x` could not be moved anywhere. And `<=` had `le_refl`,
//! `le_trans` and `le_of_eq` but not antisymmetry, so `a <= b` and `b <= a` did
//! not give `a = b` and an order argument could not close.
//!
//! Both are theorems. `TRUSTED` does not move.

use burhan::kernel::*;
use burhan::order::le_antisym_of;
use burhan::peano::{self, mul_distrib_right, zero_sum_at};

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// `(y + z) * x = y*x + z*x`, with nothing assumed.
#[test]
fn a_sum_on_the_left_of_a_product_splits() {
    let (x, y, z) = (Expr::var("x"), Expr::var("y"), Expr::var("z"));
    let t = mul_distrib_right(&x, &y, &z).expect("(y+z)*x = y*x + z*x");
    assert_eq!(
        t.concl(),
        &Prop::Eq((y.clone() + z.clone()) * x.clone(), y * x.clone() + z * x)
    );
    assert!(t.hyps().is_empty(), "the law carries no hypothesis");
    assert_eq!(
        peano::show(t.concl()),
        "((y + z) * x) = ((y * x) + (z * x))"
    );
}

/// At numerals the law states what it should, and both sides are the number the
/// kernel computes for them.
#[test]
fn the_law_holds_at_numerals() {
    let t = mul_distrib_right(&lit(5), &lit(3), &lit(4)).expect("the law at 5, 3, 4");
    assert_eq!(
        t.concl(),
        &Prop::Eq((lit(3) + lit(4)) * lit(5), lit(3) * lit(5) + lit(4) * lit(5))
    );
    assert!(t.hyps().is_empty());
    // The two sides, each computed by the kernel: (3+4)*5 and 3*5 + 4*5.
    let left = eval_lit(Op::Mul, 7, 5).expect("7 * 5 = 35");
    let right = eval_lit(Op::Add, 15, 20).expect("15 + 20 = 35");
    assert_eq!(left.concl(), &Prop::Eq(lit(7) * lit(5), lit(35)));
    assert_eq!(right.concl(), &Prop::Eq(lit(15) + lit(20), lit(35)));
}

/// Nothing adds to zero except zero: `k + j = 0` gives `k = 0`.
#[test]
fn a_sum_is_zero_only_when_both_are() {
    let (k, j) = (Expr::var("k"), Expr::var("j"));
    let t = zero_sum_at(&k, &j).expect("k + j = 0 -> k = 0");
    assert_eq!(
        t.concl(),
        &Prop::Imp(
            Box::new(Prop::Eq(k.clone() + j.clone(), lit(0))),
            Box::new(Prop::Eq(k, lit(0))),
        )
    );
    assert!(t.hyps().is_empty(), "the lemma carries no hypothesis of its own");
}

/// `a <= b` and `b <= a` give `a = b`, and the two witnesses stay in the
/// hypotheses where they belong.
#[test]
fn two_inequalities_in_both_directions_give_an_equality() {
    let (a, b) = (Expr::var("a"), Expr::var("b"));
    let h1 = assume(Prop::Le(a.clone(), b.clone(), lit(1))).expect("assume a <= b");
    let h2 = assume(Prop::Le(b.clone(), a.clone(), lit(2))).expect("assume b <= a");
    let t = le_antisym_of(&h1, &h2).expect("a = b");
    assert_eq!(t.concl(), &Prop::Eq(a.clone(), b.clone()));
    assert_eq!(t.hyps(), &[h1.concl().clone(), h2.concl().clone()]);
}

/// The two inequalities have to be about the same two terms, or the rule has
/// nothing to say.
#[test]
fn inequalities_about_different_terms_are_refused() {
    let (a, b, c) = (Expr::var("a"), Expr::var("b"), Expr::var("c"));
    let h1 = assume(Prop::Le(a.clone(), b.clone(), lit(1))).expect("assume");
    let h2 = assume(Prop::Le(b.clone(), c.clone(), lit(2))).expect("assume");
    match le_antisym_of(&h1, &h2) {
        Ok(t) => panic!("a <= b and b <= c was read as {}", peano::show(t.concl())),
        Err(e) => assert!(format!("{e:?}").contains("not a <= b and b <= a"), "{e:?}"),
    }
}

/// At numerals, with the witnesses the kernel can check: `2 + 3 = 5` and
/// `5 + 0 = 2` cannot both hold, so the theorem is exercised on a pair that can:
/// `7 <= 7` twice, and the result is `7 = 7`.
#[test]
fn antisymmetry_at_numerals() {
    let seven = lit(7);
    let h1 = assume(Prop::Le(seven.clone(), seven.clone(), lit(0))).expect("assume");
    let h2 = assume(Prop::Le(seven.clone(), seven.clone(), lit(0))).expect("assume");
    let t = le_antisym_of(&h1, &h2).expect("7 = 7");
    assert_eq!(t.concl(), &Prop::Eq(seven.clone(), seven));
}
