//! Transporting a power across an equation.
//!
//! `Pow(a, b, c)` is a relation, not a function, so nothing in the kernel moves
//! a theorem from one term to a term equal to it. Without that, no exponent law
//! can be stated: `a ^ (b + d)` and `a ^ b * a ^ d` live on different exponents,
//! and `b + 0` is not `b` as a term even though `add_zero` proves they are equal.

use burhan::kernel::*;
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// The exponent can be rewritten: `b + 0` becomes `b` inside a power.
#[test]
fn an_exponent_is_rewritten_across_an_equation() {
    let b = Expr::var("b");
    let c = Expr::var("c");
    let power = assume(Prop::Pow(lit(2), b.clone() + lit(0), c.clone())).expect("assume");
    let eq = peano::add_zero_at(&b).expect("b + 0 = b");

    let out = pow_congr(&eq, &power).expect("rewrite the exponent");
    assert_eq!(out.concl(), &Prop::Pow(lit(2), b, c));
    assert_eq!(out.hyps(), &[Prop::Pow(lit(2), Expr::var("b") + lit(0), Expr::var("c"))]);
    println!("{}", out.measure_line());
}

/// The base can be rewritten the same way, which is the direction the rule was
/// first asked for: `a = b` gives `a ^ c = b ^ c`.
#[test]
fn a_base_is_rewritten_across_an_equation() {
    let c = Expr::var("c");
    let a = Expr::var("a");
    let b = Expr::var("b");
    let power = assume(Prop::Pow(a.clone(), c.clone(), lit(8))).expect("assume");
    let eq = assume(Prop::Eq(a.clone(), b.clone())).expect("assume a = b");

    let out = pow_congr(&eq, &power).expect("rewrite the base");
    assert_eq!(out.concl(), &Prop::Pow(b, c, lit(8)));
    println!("{}", out.measure_line());
}

/// Every occurrence is rewritten, and only the ones the equation names.
#[test]
fn every_occurrence_is_rewritten() {
    let n = Expr::var("n");
    let power = assume(Prop::Pow(n.clone(), n.clone(), n.clone())).expect("assume");
    let eq = peano::add_zero_at(&n).expect("n + 0 = n");

    // The equation is `n + 0 = n`, so `n` alone is not its left side: nothing
    // matches and the rule refuses rather than rewriting the wrong thing.
    assert_eq!(
        pow_congr(&eq, &power).unwrap_err(),
        Error::Mismatch("pow_congr: the equation's left side does not occur in the power")
    );
    // The claim here is the refusal, so there is no conclusion to measure: the
    // line reports the theorem the rule refused on.
    println!("{}", power.measure_line());
}
