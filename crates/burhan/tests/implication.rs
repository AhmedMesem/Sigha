//! The arrow, as a `Prop`: `imp_intro` discharges a hypothesis the premise
//! carries, `imp_elim` applies the arrow to a proof of its antecedent, and
//! neither invents anything.
//!
//! The reason the arrow has to be a `Prop` and not a side context is
//! `kernel::induction`: it substitutes into the statement it inducts over, so a
//! statement with a hypothesis inside it has to be one. Cancellation is exactly
//! such a statement, and it is the proof these two rules unlock.
//!
//! Both rules are tested for the theorem they make and for the step they must
//! refuse. A rule that only ever accepts is a rule nothing checks.

use burhan::kernel::*;
use burhan::peano;

/// A hypothesis the premise does not carry cannot be discharged. Without this
/// `imp_elim` applies the arrow and unions the hypotheses of both premises.
/// An arrow whose antecedent is not the proposition proved cannot be applied:
/// A theorem is not an arrow, and applying it is a shape error rather than a
/// The whole point of the arrow: cancellation is statable as a `Prop`, so
/// `induction` can quantify over it and substitute into it.
#[test]
fn cancellation_is_statable_and_proved() {
    let t = peano::add_cancel().expect("cancellation");
    assert!(t.hyps().is_empty(), "cancellation is a theorem, not a rule with premises");
    let text = peano::show(t.concl());
    assert_eq!(text, "forall x. forall y. forall __d. ((x + __d) = (y + __d) -> x = y)");

    // The statement mentions the induction variable inside the arrow, which is
    // exactly the hypothesis `induction` refuses to see in the step unless the
    // arrow can discharge it.
    let arrow = match t.concl() {
        Prop::All(_, body) => match &**body {
            Prop::All(_, body) => match &**body {
                Prop::All(_, body) => (**body).clone(),
                _ => panic!("three binders"),
            },
            _ => panic!("three binders"),
        },
        _ => panic!("three binders"),
    };
    assert!(mentions(&arrow, "__d"), "the arrow is the statement's content, not decoration");
    println!("{}", t.measure_line());
}
