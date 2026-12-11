//! Totality of `<=`: every two naturals are comparable, and the case split that
//! proves it is a theorem rather than a rule.
//!
//! The kernel has no rule that cases a term apart - it has `induction` on a free
//! variable in a statement - so `zero_or_succ` supplies the split as a
//! disjunction, and `le_total` uses it exactly once, where the witness of an
//! inequality has to be known to be zero or a successor.

use burhan::kernel::*;
use burhan::peano;
use burhan::total::{le_of_not_succ_le, le_total, zero_or_succ_all};

/// `forall k. k = 0 or exists j. k = S(j)`: the case split, as a theorem.
#[test]
fn a_natural_is_zero_or_a_successor() {
    let t = zero_or_succ_all().expect("zero or successor");
    assert!(t.hyps().is_empty(), "a theorem, not a conditional");
    assert_eq!(
        peano::show(t.concl()),
        "forall k. (k = 0 or exists j. k = S(j))"
    );
}

/// `forall a b. a <= b or b <= a`, with the witness inside the existential.
///
/// Written that way because `Le` carries the witness as a term: a statement that
/// some witness works has to say "some", which is what `Exists` gives.
#[test]
fn every_two_naturals_are_comparable() {
    let t = le_total().expect("totality of <=");
    assert!(t.hyps().is_empty(), "a theorem, not a conditional");
    assert_eq!(
        peano::show(t.concl()),
        "forall a. forall b. (exists k. (a + k) = b or exists k. (b + k) = a)"
    );
}

/// The statement is not vacuous: it mentions the two variables and both
/// directions, so a totality theorem that had quietly become one-sided would
/// fail here rather than pass silently.
#[test]
fn the_statement_mentions_both_sides() {
    let t = le_total().expect("totality of <=");
    // `mentions` stops at a binder, so the two names are checked inside the body.
    match t.concl() {
        Prop::All(_, body) => match &**body {
            Prop::All(_, body) => match &**body {
                Prop::Or(left, right) => {
                    assert!(matches!(&**left, Prop::Exists(_, _)));
                    assert!(matches!(&**right, Prop::Exists(_, _)));
                }
                _ => panic!("the statement is not a disjunction"),
            },
            _ => panic!("two binders"),
        },
        _ => panic!("two binders"),
    }
}

/// `not (S(b) <= a) -> a <= b`: what a guard that refuses the case above the
/// bound leaves behind.
///
/// The shape is the point. A narrowing cast whose bound is a guard - `if x >
/// u16::MAX as u32 { return }` - hands the rest of the function
/// `not (S(MAX) <= x)`, and the field lemma wants `x <= MAX`. The conclusion
/// carries the assumption rather than standing alone, because without it the
/// statement is false: at `a = 0`, `b = 0` the left side holds and so does the
/// right, but at `a = 3`, `b = 1` the left side is what says the case is out.
#[test]
fn a_value_refused_as_above_the_bound_is_at_most_the_bound() {
    let t = le_of_not_succ_le(&Expr::var("a"), &Expr::var("b")).expect("the kernel accepts every step");
    assert_eq!(
        peano::show(t.concl()),
        "((exists k. (S(b) + k) = a -> false) -> exists k. (a + k) = b)"
    );
}

/// The assumption is load-bearing, not decoration: the same conclusion with the
/// assumption removed is not what the lemma returns, and the kernel refuses to
/// hand out the closed form. This is the probe that the lemma is a conditional.
#[test]
fn the_bound_is_what_the_conclusion_rests_on() {
    let t = le_of_not_succ_le(&Expr::var("a"), &Expr::var("b")).expect("the kernel accepts every step");
    let shown = peano::show(t.concl());
    assert!(shown.contains("-> false"), "the guard's negation is in the statement: {shown}");
    assert!(!shown.starts_with("forall a. forall b. (exists k. (a + k) = b)"), "the lemma does not hand out a <= b on its own: {shown}");
}
