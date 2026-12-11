//! The existential: a statement that some term makes a proposition true.
//!
//! `Exists(x, p)` says there is a term for `x` that makes `p` true, and it does
//! not say which. That is why the introduction needs the witness handed to it
//! and the elimination needs a branch that assumes the body at a variable
//! nothing else knows: the eigenvariable condition is what keeps the elimination
//! from pretending it knows the witness.

use burhan::kernel::*;
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// A witness states the existential: `2 + 3 = 5`, so something added to `2` is
/// `5`.
#[test]
fn a_witness_states_the_existential() {
    let body = Prop::Eq(lit(2) + Expr::var("k"), lit(5));
    let at3 = eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5");
    let some = exists_intro(&body, "k", &lit(3), &at3).expect("exists k");

    assert_eq!(some.concl(), &Prop::Exists("k".to_string(), Box::new(body.clone())));
    assert!(some.hyps().is_empty());
    assert_eq!(peano::show(some.concl()), "exists k. (2 + k) = 5");
}

/// The elimination: the branch assumes the body at a name of its own, and the
/// goal it reaches does not mention that name, so the result is about the
/// existential and not about the invented variable.
#[test]
fn the_branch_reaches_a_goal_that_does_not_mention_its_variable() {
    let body = Prop::Eq(lit(2) + Expr::var("k"), lit(5));
    let some = exists_intro(&body, "k", &lit(3), &eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5"))
        .expect("exists k");

    // Under `2 + fresh = 5`, the same fact read the other way is `5 = 2 + fresh`,
    // so the same existential with its two sides swapped follows.
    let assumed = Prop::Eq(lit(2) + Expr::var("fresh"), lit(5));
    let flipped_body = Prop::Eq(lit(5), lit(2) + Expr::var("k"));
    let branch = {
        let h = assume(assumed.clone()).expect("assume the body at a fresh name");
        let flipped = sym(&h).expect("5 = 2 + fresh");
        exists_intro(&flipped_body, "k", &Expr::var("fresh"), &flipped).expect("exists k")
    };

    let out = exists_elim(&some, "fresh", &branch).expect("exists_elim");
    assert_eq!(
        out.concl(),
        &Prop::Exists("k".to_string(), Box::new(flipped_body))
    );
    assert!(out.hyps().is_empty(), "the branch's assumption was discharged");
}

/// An existential goes under a binder and substitutes like any other `Prop`.
#[test]
fn the_existential_substitutes_under_a_binder() {
    let body = Prop::Eq(Expr::var("n"), Expr::var("k"));
    let some = exists_intro(&body, "k", &Expr::var("n"), &refl(&Expr::var("n")).expect("n = n"))
        .expect("exists k. n = k");
    let all = all_intro("n", &some).expect("forall n");
    let at3 = all_elim(&all, &lit(3)).expect("at 3");

    assert_eq!(
        at3.concl(),
        &Prop::Exists("k".to_string(), Box::new(Prop::Eq(lit(3), Expr::var("k"))))
    );
}

/// The introduction needs the body at the witness: a theorem about something
/// else is not a witness for this existential.
#[test]
fn stating_an_existential_from_something_else_is_refused() {
    let body = Prop::Eq(lit(2) + Expr::var("k"), lit(5));
    let other = eval_lit(Op::Add, 2, 4).expect("2 + 4 = 6");

    assert_eq!(
        exists_intro(&body, "k", &lit(3), &other).unwrap_err(),
        Error::Mismatch("exists_intro: the premise is not the body at the witness")
    );
}

/// The elimination needs an existential to eliminate.
#[test]
fn eliminating_something_that_is_not_an_existential_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("p -> p");

    assert_eq!(
        exists_elim(&arrow, "fresh", &assume(Prop::Eq(lit(0), lit(0))).expect("assume")).unwrap_err(),
        Error::Shape("exists_elim needs an existential")
    );
}

/// The branch has to assume the body at the variable it claims to be fresh,
/// otherwise it is not working under the existential at all.
#[test]
fn a_branch_that_assumes_something_else_is_refused() {
    let body = Prop::Eq(lit(2) + Expr::var("k"), lit(5));
    let some = exists_intro(&body, "k", &lit(3), &eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5"))
        .expect("exists k");
    // A theorem that proves the same existential without assuming anything: it
    // is not a branch of the elimination, because it never works under the body.
    let branch = exists_intro(&body, "k", &lit(3), &eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5"))
        .expect("exists k");

    assert_eq!(
        exists_elim(&some, "fresh", &branch).unwrap_err(),
        Error::Mismatch("exists_elim: the branch does not assume the body at the fresh name")
    );
}

/// The eigenvariable condition, on the goal: if the conclusion mentions the name
/// the branch invented, the result would be a claim about that name rather than
/// about the existential.
#[test]
fn a_goal_that_mentions_the_fresh_name_is_refused() {
    let body = Prop::Eq(lit(2) + Expr::var("k"), lit(5));
    let some = exists_intro(&body, "k", &lit(3), &eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5"))
        .expect("exists k");

    // The branch proves `2 + fresh = 5` again, a goal that names the fresh
    // variable, which is exactly what the elimination must not allow.
    let assumed = Prop::Eq(lit(2) + Expr::var("fresh"), lit(5));
    let branch = assume(assumed.clone()).expect("assume");

    assert_eq!(
        exists_elim(&some, "fresh", &branch).unwrap_err(),
        Error::Mismatch("exists_elim: the fresh name occurs in the goal")
    );
}

/// The eigenvariable condition, on the other hypotheses: if something else in
/// the branch is about the invented name, that something else came from nowhere.
#[test]
fn another_hypothesis_that_mentions_the_fresh_name_is_refused() {
    let body = Prop::Eq(lit(2) + Expr::var("k"), lit(5));
    let some = exists_intro(&body, "k", &lit(3), &eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5"))
        .expect("exists k");

    // Two assumptions: the body at the fresh name, and an unrelated claim that
    // also mentions it. The branch's goal is an existential that names neither,
    // so the goal check passes and only the other-hypothesis check can refuse.
    let assumed = Prop::Eq(lit(2) + Expr::var("fresh"), lit(5));
    let unrelated = Prop::Eq(Expr::var("fresh"), lit(9));
    let branch = {
        let h = assume(assumed.clone()).expect("assume the body");
        let other = assume(unrelated.clone()).expect("assume the unrelated claim");
        // `5 = 2 + fresh` then `2 + fresh = 2 + 9`, so `5 = 2 + 9`: a conclusion
        // that names neither variable, carrying both assumptions.
        let flipped = sym(&h).expect("5 = 2 + fresh");
        let shifted = add_congr(&refl(&lit(2)).expect("2 = 2"), &other).expect("2 + fresh = 2 + 9");
        trans(&flipped, &shifted).expect("5 = 2 + 9")
    };

    assert_eq!(
        exists_elim(&some, "fresh", &branch).unwrap_err(),
        Error::Mismatch("exists_elim: the fresh name occurs in another hypothesis")
    );
}

/// The trusted base grew by exactly the two existential rules.
#[test]
fn the_trusted_base_grew_by_the_two_existential_rules() {
    assert_eq!(peano::TRUSTED.len(), 29);
    for rule in ["exists_intro:", "exists_elim:"] {
        assert!(
            peano::TRUSTED.iter().any(|r| r.starts_with(rule)),
            "{} is not in the trusted list",
            rule
        );
    }
}
