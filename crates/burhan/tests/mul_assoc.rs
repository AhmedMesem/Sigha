//! Associativity of multiplication: `(a * b) * c = a * (b * c)`.
//!
//! The fourth law of the semiring, and the one nothing in the tree needed until
//! three factors showed up. It is a theorem in `peano`, so `TRUSTED` must not
//! move; the last test here says so with the number.

use burhan::kernel::*;
use burhan::peano;

fn chain(steps: &[Thm]) -> Thm {
    let mut it = steps.iter();
    let mut acc = it.next().expect("a step").clone();
    for t in it {
        acc = trans(&acc, t).expect("transitivity");
    }
    acc
}

/// The statement, with all three factors bound and nothing assumed.
#[test]
fn the_theorem_is_what_it_says() {
    let (a, b, c) = (Expr::var("a"), Expr::var("b"), Expr::var("c"));
    let want = Prop::All(
        "a".into(),
        Box::new(Prop::All(
            "b".into(),
            Box::new(Prop::All(
                "c".into(),
                Box::new(Prop::Eq(
                    (a.clone() * b.clone()) * c.clone(),
                    a.clone() * (b.clone() * c.clone()),
                )),
            )),
        )),
    );
    let t = peano::mul_assoc().expect("the kernel accepts every step");
    assert_eq!(t.concl(), &want);
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
    // and the report rebuilds it, so `peano::report` cannot quietly drop it
    let report = peano::report().expect("report");
    assert!(report.contains("mul_assoc:"), "report names mul_assoc");
}

/// The numeral instance is 24 on both sides, computed by the kernel, not by us.
#[test]
fn the_numeral_instance_is_twenty_four() {
    let (two, three, four) = (Expr::lit(2), Expr::lit(3), Expr::lit(4));
    let t = peano::mul_assoc_at(&two, &three, &four).expect("the instance");
    assert_eq!(
        t.concl(),
        &Prop::Eq(
            (two.clone() * three.clone()) * four.clone(),
            two.clone() * (three.clone() * four.clone()),
        )
    );

    // (2 * 3) * 4 = 6 * 4 = 24
    let left = chain(&[
        mul_congr(&eval_lit(Op::Mul, 2, 3).expect("2 * 3 = 6"), &refl(&four).expect("refl")).expect("congruence"),
        eval_lit(Op::Mul, 6, 4).expect("6 * 4 = 24"),
    ]);
    // 2 * (3 * 4) = 2 * 12 = 24
    let right = chain(&[
        mul_congr(&refl(&two).expect("refl"), &eval_lit(Op::Mul, 3, 4).expect("3 * 4 = 12")).expect("congruence"),
        eval_lit(Op::Mul, 2, 12).expect("2 * 12 = 24"),
    ]);
    assert_eq!(left.concl(), &Prop::Eq((two.clone() * three.clone()) * four.clone(), Expr::lit(24)));
    assert_eq!(right.concl(), &Prop::Eq(two.clone() * (three.clone() * four.clone()), Expr::lit(24)));
}

/// A theorem, not a rule: the trusted list does not name it.
///
/// The number is the branch's, not this lane's: `mul_assoc` adds nothing to it,
/// and the power lane above this one raises it to 35. A pin left at the base's
/// number would pass here and fail on the branch it was measured on.
#[test]
fn it_adds_no_trusted_rule() {
    assert_eq!(peano::TRUSTED.len(), 35);
    assert!(!peano::TRUSTED.iter().any(|r| r.contains("mul_assoc")));
}
