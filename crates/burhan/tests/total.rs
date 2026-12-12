//! Totality of `<=`: every two naturals are comparable, and the case split that
//! proves it is a theorem rather than a rule.
//!
//! The kernel has no rule that cases a term apart - it has `induction` on a free
//! variable in a statement - so `zero_or_succ` supplies the split as a
//! disjunction, and `le_total` uses it exactly once, where the witness of an
//! inequality has to be known to be zero or a successor.

use burhan::peano;
use burhan::total::le_total;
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
    println!("{}", t.measure_line());
}
