//! The conjunction: one way in, two ways out.
//!
//! A conjunction says both hold, so stating it takes both proofs and taking it
//! apart gives either half back. Neither direction guesses: the introduction
//! carries two proofs, and each elimination names which half it wants.

use burhan::kernel::*;
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// Stating a conjunction carries both proofs, and each elimination hands back
/// the half it names.
#[test]
fn a_conjunction_carries_both_halves_and_gives_them_back() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(0), lit(0));
    let both = and_intro(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &refl(&lit(0)).expect("0 = 0"))
        .expect("and_intro");

    assert_eq!(both.concl(), &Prop::And(Box::new(p.clone()), Box::new(q.clone())));
    assert!(both.hyps().is_empty());
    assert_eq!(and_elim_left(&both).expect("left").concl(), &p);
    assert_eq!(and_elim_right(&both).expect("right").concl(), &q);
}

/// The hypotheses of both premises are carried: a conjunction of two things
/// assumed is still a theorem about both assumptions.
#[test]
fn a_conjunction_carries_the_hypotheses_of_both_premises() {
    let p = Prop::Eq(lit(1), lit(2));
    let q = Prop::Eq(lit(3), lit(4));
    let both = and_intro(&assume(p.clone()).expect("assume p"), &assume(q.clone()).expect("assume q"))
        .expect("and_intro");

    assert_eq!(both.hyps().len(), 2);
    assert!(both.hyps().contains(&p) && both.hyps().contains(&q));
}

/// A conjunction goes under a binder and substitutes, so it can appear in an
/// induction statement the way a disjunction can.
#[test]
fn the_conjunction_substitutes_under_a_binder() {
    let n = Expr::var("n");
    let both = and_intro(&refl(&n).expect("n = n"), &refl(&lit(0)).expect("0 = 0")).expect("and");
    let all = all_intro("n", &both).expect("forall n");
    let at3 = all_elim(&all, &lit(3)).expect("at 3");

    assert_eq!(
        at3.concl(),
        &Prop::And(Box::new(Prop::Eq(lit(3), lit(3))), Box::new(Prop::Eq(lit(0), lit(0))))
    );
    assert_eq!(peano::show(at3.concl()), "(3 = 3 and 0 = 0)");
}

/// Each elimination needs a conjunction: a theorem that is not one has no half
/// to give back, and a rule that handed one out anyway would be inventing it.
#[test]
fn a_left_elimination_of_something_that_is_not_a_conjunction_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("p -> p");

    assert_eq!(
        and_elim_left(&arrow).unwrap_err(),
        Error::Shape("and_elim_left needs a conjunction")
    );
}

/// The same on the right, and separately, because a rule that names the half it
/// returns has to check the shape on its own side of the conjunction.
#[test]
fn a_right_elimination_of_something_that_is_not_a_conjunction_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("p -> p");

    assert_eq!(
        and_elim_right(&arrow).unwrap_err(),
        Error::Shape("and_elim_right needs a conjunction")
    );
}

/// The trusted base grew by exactly the three conjunction rules, named here so a
/// rule that leaves the list is caught by name. The count itself is pinned at
/// compile time in `peano.rs`.
#[test]
fn the_trusted_base_grew_by_the_three_and_rules() {
    for rule in ["and_intro:", "and_elim_left:", "and_elim_right:"] {
        assert!(
            peano::TRUSTED.iter().any(|r| r.starts_with(rule)),
            "{} is not in the trusted list",
            rule
        );
    }
}
