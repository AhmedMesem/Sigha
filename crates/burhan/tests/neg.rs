//! `False`, negation, and the Peano axiom that was missing: a successor is not
//! zero.
//!
//! Negation is not a rule here. `not p` is `p -> False`, so `imp_intro` states it
//! and `imp_elim` uses it, and nothing new is trusted for that. What negation
//! needs is a way to reach `False`, and that is `succ_ne_zero`: the arithmetic
//! axioms could add, multiply, cancel, divide and take ceilings, and not one of
//! them could refute `S(a) = 0`.

use burhan::kernel::*;
use burhan::neg::{not, not_elim, not_intro};
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// A negation is an arrow to `False`, and the kernel needs no new shape for it.
#[test]
fn a_negation_is_an_arrow_to_false() {
    let p = Prop::Eq(lit(1), lit(2));
    assert_eq!(not(&p), Prop::Imp(Box::new(p.clone()), Box::new(Prop::False)));
    assert_eq!(peano::show(&not(&p)), "(1 = 2 -> false)");
}

/// A successor is not zero, so assuming one equal to zero reaches `False` and
/// discharging that assumption states a negation with no hypothesis left.
///
/// This is the theorem the rung is for, and it is the one the arithmetic axioms
/// could not reach before: `S(0) = 0` is refuted here, and nothing in the
/// seventeen rules could refute it.
#[test]
fn a_successor_is_not_zero() {
    let claim = Prop::Eq(Expr::Succ(Box::new(lit(0))), lit(0));
    let h = assume(claim.clone()).expect("assume S(0) = 0");
    let no = succ_ne_zero(&h).expect("S(0) = 0 refutes itself");
    let stated = not_intro(&claim, &no).expect("not (S(0) = 0)");

    assert_eq!(stated.concl(), &not(&claim));
    assert!(stated.hyps().is_empty(), "the assumption was discharged");
}

/// The same at a variable, under a binder: no natural is its own successor at
/// zero, which is the Peano axiom stated as a theorem about every term.
#[test]
fn no_term_has_a_successor_equal_to_zero() {
    let x = Expr::var("x");
    let claim = Prop::Eq(Expr::Succ(Box::new(x.clone())), lit(0));
    let no = succ_ne_zero(&assume(claim.clone()).expect("assume S(x) = 0")).expect("False");
    let stated = not_intro(&claim, &no).expect("not (S(x) = 0)");
    let all = all_intro("x", &stated).expect("forall x");

    assert_eq!(peano::show(all.concl()), "forall x. (S(x) = 0 -> false)");
    assert!(all.hyps().is_empty());
}

/// `False` gives any proposition at all, and the hypothesis it came from is
/// carried: ex falso is a rule about a proof, not a licence.
#[test]
fn false_gives_any_proposition() {
    let claim = Prop::Eq(Expr::Succ(Box::new(lit(0))), lit(0));
    let no = succ_ne_zero(&assume(claim.clone()).expect("assume")).expect("False");
    let anything = Prop::Le(lit(7), lit(0), lit(0));

    let out = false_elim(&no, &anything).expect("ex falso");
    assert_eq!(out.concl(), &anything);
    assert_eq!(out.hyps(), &[claim], "the assumption that reached False is still there");
}

/// Negation eliminates to `False`, which is what a proof by contradiction needs.
#[test]
fn a_negation_used_against_its_proposition_gives_false() {
    let claim = Prop::Eq(Expr::Succ(Box::new(lit(0))), lit(0));
    let stated = not_intro(
        &claim,
        &succ_ne_zero(&assume(claim.clone()).expect("assume")).expect("False"),
    )
    .expect("not (S(0) = 0)");

    let out = not_elim(&stated, &assume(claim.clone()).expect("assume")).expect("apply");
    assert_eq!(out.concl(), &Prop::False);
    assert_eq!(out.hyps(), &[claim]);
}

/// `succ_ne_zero` is only about `S(a) = 0`. Handing it any other equation is
/// refused, and that refusal is the whole of its soundness: `S(a) = S(b)` is
/// true whenever `a = b`, so refuting it would make the kernel inconsistent.
#[test]
fn refuting_something_that_is_not_a_successor_at_zero_is_refused() {
    let same = refl(&lit(1)).expect("1 = 1");
    assert_eq!(
        succ_ne_zero(&same).unwrap_err(),
        Error::Shape("succ_ne_zero needs S(a) = 0")
    );

    let successors = refl(&Expr::Succ(Box::new(Expr::var("x")))).expect("S(x) = S(x)");
    assert_eq!(
        succ_ne_zero(&successors).unwrap_err(),
        Error::Shape("succ_ne_zero needs S(a) = 0")
    );
}

/// Ex falso needs `False`: a theorem that is not `False` proves what it proves
/// and nothing else.
#[test]
fn ex_falso_from_something_that_is_not_false_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let same = refl(&lit(1)).expect("1 = 1");
    assert_eq!(
        false_elim(&same, &p).unwrap_err(),
        Error::Shape("false_elim needs a proof of False")
    );
}

/// A negation is what `not_elim` takes, and nothing else is.
#[test]
fn eliminating_a_negation_that_is_not_one_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("p -> p");

    assert_eq!(
        not_elim(&arrow, &assume(p).expect("assume")).unwrap_err(),
        Error::Shape("not_elim needs a negation")
    );
}

/// `not_intro` discharges a hypothesis only when what is left behind is `False`.
#[test]
fn stating_a_negation_without_false_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let same = refl(&lit(1)).expect("1 = 1");

    assert_eq!(
        not_intro(&p, &same).unwrap_err(),
        Error::Shape("not_intro needs a proof of False")
    );
}

/// The trusted base grew by exactly the two rules this rung needed, and both are
/// named here so the count cannot move quietly: `succ_ne_zero` is arithmetic,
/// `false_elim` is logic. The count is 30 on this branch because the disjunction,
/// conjunction, existential and numerals lanes were stacked on top of it.
#[test]
fn the_trusted_base_grew_by_the_two_rules_of_false() {
    assert_eq!(peano::TRUSTED.len(), 34);
    for rule in ["false_elim:", "succ_ne_zero:"] {
        assert!(
            peano::TRUSTED.iter().any(|r| r.starts_with(rule)),
            "{} is not in the trusted list",
            rule
        );
    }
}
