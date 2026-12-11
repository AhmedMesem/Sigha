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

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// `imp_intro` gives `p -> q` from a proof of `q` that carries `p`, and the
/// hypothesis it discharges is gone from the result.
#[test]
fn intro_discharges_the_hypothesis_the_premise_carries() {
    let (a, c) = (lit(1), lit(2));
    let p = Prop::Eq(a.clone(), c.clone());
    let t = assume(p.clone()).expect("assume");
    let arrow = imp_intro(&p, &t).expect("imp_intro");

    assert_eq!(arrow.concl(), &Prop::Imp(Box::new(p.clone()), Box::new(p.clone())));
    assert!(arrow.hyps().is_empty(), "the discharged hypothesis is not a hypothesis any more");
}

/// A hypothesis the premise does not carry cannot be discharged. Without this
/// check `imp_intro` would build `p -> q` for any `p` at all, which is the
/// arrow equivalent of an invented witness.
#[test]
fn a_discharge_of_a_hypothesis_the_premise_does_not_carry_is_refused() {
    let p = Prop::Eq(lit(1), lit(2));
    let other = Prop::Eq(lit(2), lit(3));
    let t = assume(other).expect("assume");

    let r = imp_intro(&p, &t);
    assert_eq!(
        r.unwrap_err(),
        Error::Mismatch("imp_intro: the premise does not carry the hypothesis it discharges")
    );
}

/// `imp_elim` applies the arrow and unions the hypotheses of both premises.
#[test]
fn elimination_gives_back_the_consequent() {
    let (a, c) = (lit(3), lit(4));
    let p = Prop::Eq(a.clone(), c.clone());

    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("imp_intro");
    assert!(arrow.hyps().is_empty());

    // the arrow is applied to a proof of `p` that rests on a hypothesis of its
    // own, and that hypothesis is the result's
    let q = Prop::Eq(c.clone(), a.clone());
    let s = sym(&assume(q.clone()).expect("assume")).expect("sym"); // q |- p
    let applied = imp_elim(&arrow, &s).expect("imp_elim");
    assert_eq!(applied.concl(), &p);
    assert_eq!(applied.hyps(), std::slice::from_ref(&q));
}

/// An arrow whose antecedent is not the proposition proved cannot be applied:
/// the rule is not modus ponens with a free pass on what the antecedent was.
#[test]
fn an_application_to_a_different_proposition_is_refused() {
    let p = Prop::Eq(lit(1), lit(2));
    let q = Prop::Eq(lit(2), lit(3));
    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("imp_intro");

    let r = imp_elim(&arrow, &assume(q).expect("assume"));
    assert_eq!(
        r.unwrap_err(),
        Error::Mismatch("imp_elim: the antecedent is not the proposition proved")
    );
}

/// A theorem is not an arrow, and applying it is a shape error rather than a
/// silent `q`.
#[test]
fn eliminating_a_theorem_that_is_not_an_arrow_is_refused() {
    let r = imp_elim(&assume(Prop::Eq(lit(1), lit(1))).expect("assume"), &assume(Prop::Eq(lit(1), lit(1))).expect("assume"));
    assert_eq!(r.unwrap_err(), Error::Shape("imp_elim needs an implication"));
}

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
}

/// `add_cancel_at` gives the arrow at the terms the caller needs, and applying
/// it hands back the equation.
#[test]
fn cancellation_at_the_terms_hands_back_the_equation() {
    let (x, y, d) = (Expr::var("x"), Expr::var("y"), Expr::var("d"));
    let t = peano::add_cancel_at(&x, &y, &d).expect("cancellation at x, y, d");
    assert_eq!(
        t.concl(),
        &Prop::Imp(
            Box::new(Prop::Eq(x.clone() + d.clone(), y.clone() + d.clone())),
            Box::new(Prop::Eq(x.clone(), y.clone()))
        )
    );
    assert!(t.hyps().is_empty());

    let h = assume(Prop::Eq(x.clone() + d.clone(), y.clone() + d.clone())).expect("assume");
    let out = imp_elim(&t, &h).expect("imp_elim");
    assert_eq!(out.concl(), &Prop::Eq(x, y));
}

/// Why the arrow has to be a proposition: `induction` refuses a step that
/// carries a hypothesis mentioning the variable it inducts on, and discharging
/// that hypothesis is the only way it leaves the step.
///
/// This is the measurement the design rests on. `add_cancel`'s step has exactly
/// this shape before `imp_intro` is applied to it.
#[test]
fn a_step_that_carries_an_undischarged_hypothesis_about_the_variable_is_refused() {
    let d = Expr::var("d");
    let p = Prop::Eq(d.clone(), d.clone());
    let base = refl(&lit(0)).expect("0 = 0");

    // {p} |- S(d) = S(d), and the same conclusion under a second hypothesis
    // that mentions d: the two together are a step with both.
    let with_p = succ_congr(&assume(p.clone()).expect("assume")).expect("succ_congr");
    let extra = Prop::Eq(d.clone() + lit(0), d.clone());
    let d_is_d = trans(
        &sym(&peano::add_zero_at(&d).expect("d + 0 = d")).expect("sym"),
        &assume(extra).expect("assume"),
    )
    .expect("trans");
    let with_extra = succ_congr(&d_is_d).expect("succ_congr");
    let step = trans(&with_p, &with_extra).expect("trans");

    let r = induction("d", &p, &base, &step);
    assert_eq!(
        r.unwrap_err(),
        Error::Shape("induction: the step depends on the induction variable")
    );
}
