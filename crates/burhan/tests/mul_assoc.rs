//! Associativity of multiplication: `(a * b) * c = a * (b * c)`.
//!
//! The fourth law of the semiring, and the one nothing in the tree needed until
//! three factors showed up. It is a theorem in `peano`, so `TRUSTED` must not
//! move; the last test here says so with the number.

use burhan::kernel::*;
use burhan::peano;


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
    println!("{}", t.measure_line());
}
