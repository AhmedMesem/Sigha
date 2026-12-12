//! The disjunction: two ways in, one way out, and the way out needs both
//! branches.
//!
//! A disjunction says one of the two holds and does not say which. That is why
//! the introductions take either side and the elimination has to carry a proof
//! of the same proposition from each side: a case split is not a rule that
//! guesses, it is a rule that demands the work be done twice.
//!
//! Every rule here is tested for the theorem it makes and for the step it must
//! refuse. A rule that only ever accepts is a rule nothing checks.

use burhan::kernel::*;
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// Either side states the disjunction, and the side that is not used is still
/// written down, because the disjunction has to say what the other possibility
/// was.
#[test]
fn either_side_states_the_disjunction() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(4), lit(2) + lit(2));
    let left = or_intro_left(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &q).expect("left");
    let right =
        or_intro_right(&p, &sym(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4")).expect("sym"))
            .expect("right");

    assert_eq!(left.concl(), &Prop::Or(Box::new(p.clone()), Box::new(q.clone())));
    assert_eq!(right.concl(), &Prop::Or(Box::new(p), Box::new(q)));
    assert!(left.hyps().is_empty() && right.hyps().is_empty());
}

/// The split: `S(2 + 2) = 5` follows from `2 + 2 = 4` and from `4 = 2 + 2`, but
/// each derivation uses its own assumption, so neither branch proves it on its
/// own and the disjunction is what makes it a theorem.
#[test]
fn a_split_lands_on_a_theorem_neither_branch_gives_alone() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(4), lit(2) + lit(2));

    let from_p = {
        let h = assume(p.clone()).expect("assume p");
        let s = succ_congr(&h).expect("S of the assumption"); // S(2+2) = S(4)
        let t = trans(&s, &succ_lit(4).expect("S(4) = 5")).expect("trans"); // S(2+2) = 5
        imp_intro(&p, &t).expect("p -> S(2+2) = 5")
    };
    let from_q = {
        let h = assume(q.clone()).expect("assume q");
        let s = succ_congr(&h).expect("S of the assumption"); // S(4) = S(2+2)
        let s = sym(&s).expect("sym"); // S(2+2) = S(4)
        let t = trans(&s, &succ_lit(4).expect("S(4) = 5")).expect("trans");
        imp_intro(&q, &t).expect("q -> S(2+2) = 5")
    };

    let disj =
        or_intro_left(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &q).expect("disjunction");
    let out = or_elim(&disj, &from_p, &from_q).expect("or_elim");

    assert_eq!(out.concl(), &Prop::Eq(Expr::Succ(Box::new(lit(2) + lit(2))), lit(5)));
    assert!(out.hyps().is_empty(), "both assumptions were discharged by their branches");
}

/// A disjunction is a `Prop`, so it goes under a binder and comes back with the
/// variable replaced. A case split inside an induction needs exactly this: the
/// statement being inducted over is a disjunction, and `induction` substitutes
/// into it.
#[test]
fn the_disjunction_substitutes_under_a_binder() {
    let n = Expr::var("n");
    let other = Prop::Eq(lit(0), lit(0));
    let disj = or_intro_left(&refl(&n).expect("n = n"), &other).expect("n = n or 0 = 0");
    let all = all_intro("n", &disj).expect("forall n");
    let at3 = all_elim(&all, &lit(3)).expect("at 3");

    assert_eq!(at3.concl(), &Prop::Or(Box::new(Prop::Eq(lit(3), lit(3))), Box::new(other)));
    assert_eq!(peano::show(at3.concl()), "(3 = 3 or 0 = 0)");
}

/// The split needs a disjunction to split. Without this check `or_elim` would
/// take any theorem and pretend its two halves were branches.
#[test]
fn a_split_of_something_that_is_not_a_disjunction_is_refused() {
    let p = Prop::Eq(lit(1), lit(1));
    let arrow = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("p -> p");
    let branch = imp_intro(&p, &assume(p.clone()).expect("assume")).expect("branch");

    let err = or_elim(&arrow, &branch, &branch).expect_err("not a disjunction");
    assert_eq!(err, Error::Shape("or_elim needs a disjunction"));
}

/// A branch that starts from the other disjunct was not reached by assuming
/// this side of the disjunction, so it says nothing about this side.
#[test]
fn a_branch_that_does_not_start_from_its_disjunct_is_refused() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(4), lit(2) + lit(2));
    let disj =
        or_intro_left(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &q).expect("disjunction");

    let from_q = {
        let h = assume(q.clone()).expect("assume q");
        let s = succ_congr(&h).expect("S");
        let s = sym(&s).expect("sym");
        let t = trans(&s, &succ_lit(4).expect("S(4) = 5")).expect("trans");
        imp_intro(&q, &t).expect("q -> S(2+2) = 5")
    };

    // The right branch handed in as the left one: it starts from `q`, not `p`.
    let err = or_elim(&disj, &from_q, &from_q).expect_err("the left branch starts from q");
    assert_eq!(
        err,
        Error::Mismatch("or_elim: the left branch does not start from the left disjunct")
    );
    let _ = p;
}

/// The same on the other side.
#[test]
fn the_right_branch_that_does_not_start_from_its_disjunct_is_refused() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(4), lit(2) + lit(2));
    let disj =
        or_intro_left(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &q).expect("disjunction");

    let from_p = {
        let h = assume(p.clone()).expect("assume p");
        let s = succ_congr(&h).expect("S");
        let t = trans(&s, &succ_lit(4).expect("S(4) = 5")).expect("trans");
        imp_intro(&p, &t).expect("p -> S(2+2) = 5")
    };

    let err = or_elim(&disj, &from_p, &from_p).expect_err("the right branch starts from p");
    assert_eq!(
        err,
        Error::Mismatch("or_elim: the right branch does not start from the right disjunct")
    );
    let _ = q;
}

/// A branch has to be an arrow: it is the work done after assuming one side,
/// and work done without assuming anything is not a branch.
#[test]
fn a_branch_that_is_not_an_implication_is_refused() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(4), lit(2) + lit(2));
    let disj =
        or_intro_left(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &q).expect("disjunction");
    let bare = refl(&lit(1)).expect("1 = 1");

    let err = or_elim(&disj, &bare, &bare).expect_err("not an arrow");
    assert_eq!(err, Error::Shape("or_elim needs an implication on the left branch"));
    let _ = p;
}

/// Two branches that end somewhere different prove nothing that can be written
/// outside the split: the split is only a theorem when both sides reach the
/// same proposition.
#[test]
fn branches_that_end_somewhere_different_are_refused() {
    let p = Prop::Eq(lit(2) + lit(2), lit(4));
    let q = Prop::Eq(lit(4), lit(2) + lit(2));
    let disj =
        or_intro_left(&eval_lit(Op::Add, 2, 2).expect("2 + 2 = 4"), &q).expect("disjunction");

    let from_p = {
        let h = assume(p.clone()).expect("assume p");
        let s = succ_congr(&h).expect("S");
        imp_intro(&p, &s).expect("p -> S(2+2) = S(4)")
    };
    let from_q = {
        let h = assume(q.clone()).expect("assume q");
        let s = succ_congr(&h).expect("S");
        let s = sym(&s).expect("sym");
        let t = trans(&s, &succ_lit(4).expect("S(4) = 5")).expect("trans");
        imp_intro(&q, &t).expect("q -> S(2+2) = 5")
    };

    let err = or_elim(&disj, &from_p, &from_q).expect_err("different conclusions");
    assert_eq!(err, Error::Mismatch("or_elim: the branches prove different propositions"));
}

/// The trusted base grew by exactly the three disjunction rules, and all three
/// are named here so a rule that leaves the list is caught by name. The count
/// itself is pinned at compile time in `peano.rs`.
#[test]
fn the_trusted_base_grew_by_the_three_or_rules() {
    for rule in ["or_intro_left:", "or_intro_right:", "or_elim:"] {
        assert!(
            peano::TRUSTED.iter().any(|r| r.starts_with(rule)),
            "{} is not in the trusted list",
            rule
        );
    }
}
