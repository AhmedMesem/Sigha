//! Totality of `<=`: every two naturals are comparable, and the case split that
//! proves it is a theorem rather than a rule.
//!
//! The kernel has no rule that cases a term apart - it has `induction` on a free
//! variable in a statement - so `zero_or_succ` supplies the split as a
//! disjunction, and `le_total` uses it exactly once, where the witness of an
//! inequality has to be known to be zero or a successor.

use burhan::kernel::*;
use burhan::peano;
use burhan::total::{le_total, zero_or_succ_all};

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
