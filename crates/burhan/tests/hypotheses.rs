//! What a theorem carries when it is built from other theorems.
//!
//! `merge` in the kernel is the one place that decides which hypotheses a
//! combined theorem keeps. If it drops one, nothing else in the kernel notices:
//! the conclusion is still the one the rule computes, and `hyps()` simply
//! reports fewer assumptions than the proof actually rested on. A theorem that
//! claims more than it was given is the one failure mode a proof kernel must
//! not have, so each binary rule is checked here by hand, with the shape of the
//! failure named in the message rather than left to a count.

use burhan::kernel::*;

fn hyp(p: Prop) -> Prop { p }

/// `trans`, `add_congr` and `mul_congr` each take two theorems. The result must
/// carry the hypotheses of both, and the message says which rule and how many
/// it kept, so a failure names the defect instead of printing a Vec.
#[test]
fn a_theorem_carries_every_hypothesis_of_the_theorems_it_was_built_from() {
    let x = Expr::var("x");
    let y = Expr::var("y");
    let one = Expr::lit(1);
    let two = Expr::lit(2);
    let three = Expr::lit(3);

    let x_is_one = assume(hyp(Prop::Eq(x.clone(), one.clone()))).expect("a hypothesis is a theorem");      // h1
    let x_is_two = assume(hyp(Prop::Eq(x.clone(), two.clone()))).expect("a hypothesis is a theorem");      // h2
    let y_is_three = assume(hyp(Prop::Eq(y.clone(), three.clone()))).expect("a hypothesis is a theorem");  // h3

    // trans: h1 gives 1 = x (after sym), h2 gives x = 2, so 1 = 2 under both.
    let one_is_x = sym(&x_is_one).expect("sym of an equation");
    let t = trans(&one_is_x, &x_is_two).expect("trans with equal middles");
    assert_eq!(
        t.hyps().len(), 2,
        "trans: a theorem built from two theorems must carry the hypotheses of both; it carried {:?}",
        t.hyps()
    );
    assert!(t.hyps().contains(&Prop::Eq(x.clone(), one.clone())), "trans lost the first premise's hypothesis");
    assert!(t.hyps().contains(&Prop::Eq(x.clone(), two.clone())), "trans lost the second premise's hypothesis");

    // add_congr with a hypothesis on both sides.
    let a = add_congr(&x_is_one, &y_is_three).expect("add_congr of two equations");
    assert_eq!(
        a.hyps().len(), 2,
        "add_congr: must carry the hypotheses of both premises; it carried {:?}",
        a.hyps()
    );

    // mul_congr with a hypothesis on both sides.
    let m = mul_congr(&x_is_one, &y_is_three).expect("mul_congr of two equations");
    assert_eq!(
        m.hyps().len(), 2,
        "mul_congr: must carry the hypotheses of both premises; it carried {:?}",
        m.hyps()
    );

    // A premise with no hypotheses must not erase the other's: the result still
    // carries exactly the one hypothesis that was used.
    let r = refl(&Expr::var("z")).expect("refl is always a theorem");
    let mixed = add_congr(&x_is_one, &r).expect("add_congr with a closed premise");
    assert_eq!(
        mixed.hyps(), &[Prop::Eq(x.clone(), one.clone())][..],
        "add_congr: a closed premise must not add or remove hypotheses; got {:?}",
        mixed.hyps()
    );

    // A hypothesis repeated in both premises is carried once, not twice: the
    // kernel dedups, and a theorem that listed it twice would still be sound but
    // would make every later comparison of hypothesis lists lie.
    let one_is_x_again = sym(&x_is_one).expect("sym of an equation");
    let twice = trans(&x_is_one, &one_is_x_again).expect("trans of a theorem with its own converse");
    assert_eq!(
        twice.hyps().len(), 1,
        "trans: the same hypothesis from both premises must be carried once; got {:?}",
        twice.hyps()
    );
}
