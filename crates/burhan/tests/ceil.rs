//! The ceiling rule: `a <= c*k`, `c*k <= a + e` and `e + 1 = k` give
//! `Ceil(a, k, c, e)`, with `u` and `d` the two premises' witnesses.
//!
//! The rule used to check only the left side of its second premise and to store
//! two fresh variables as the witnesses. Three premise-free theorems were then
//! enough to derive `1 <= 0`. These tests pin the refusal, keep a true instance
//! working, and check that the witnesses handed back are the ones the premises
//! proved.

use burhan::kernel::*;
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

fn chain(steps: &[Thm]) -> Thm {
    let mut it = steps.iter();
    let mut acc = it.next().expect("a step").clone();
    for t in it {
        acc = trans(&acc, t).expect("transitivity");
    }
    acc
}

/// `1 <= 0` must not be derivable. The second premise is `1*1 <= 1*1`, whose
/// right side is not `0 + 0`, so it is a proof of a different inequality.
#[test]
fn a_ceiling_from_the_wrong_second_premise_is_refused() {
    let one = lit(1) * lit(1); // 1 * 1
    let up = le_intro(&lit(0), &one, &one, &zero_add_ax(&one).expect("0 + x = x")).expect("0 <= 1*1");
    let down = le_intro(
        &one,
        &one,
        &lit(0),
        &all_elim(&peano::add_zero().expect("add_zero"), &one).expect("x + 0 = x"),
    )
    .expect("1*1 <= 1*1");
    let ek = succ_lit(0).expect("S(0) = 1");

    let r = ceil_intro(&lit(0), &lit(1), &lit(1), &lit(0), &up, &down, &ek);
    assert!(
        r.is_err(),
        "the kernel accepted a ceiling whose second premise is not c*k <= a + e: {:?}",
        r.map(|t| t.concl().clone())
    );
}

/// A true ceiling still goes through, and it carries the witnesses its premises
/// proved rather than fresh variables.
#[test]
fn a_true_ceiling_carries_the_premises_witnesses() {
    // a = 2, k = 2, c = 1, e = 1: 2 <= 1*2, 1*2 <= 2+1, and 1+1 = 2.
    let (a, k, c, e) = (lit(2), lit(2), lit(1), lit(1));
    let ck = c.clone() * k.clone();

    // 2 + 0 = 1*2, witness 0 for 2 <= 1*2
    let up_proof = chain(&[
        eval_lit(Op::Add, 2, 0).expect("2 + 0 = 2"),
        sym(&eval_lit(Op::Mul, 1, 2).expect("1 * 2 = 2")).expect("symmetry"),
    ]);
    let up = le_intro(&a, &ck, &lit(0), &up_proof).expect("2 <= 1*2");

    // (1*2) + 1 = 2 + 1, witness 1 for 1*2 <= 2+1
    let down_proof = add_congr(
        &eval_lit(Op::Mul, 1, 2).expect("1 * 2 = 2"),
        &refl(&lit(1)).expect("reflexivity"),
    )
    .expect("congruence");
    let down = le_intro(&ck, &(a.clone() + e.clone()), &lit(1), &down_proof).expect("1*2 <= 2+1");

    let ek = succ_lit(1).expect("S(1) = 2");

    let t = ceil_intro(&a, &k, &c, &e, &up, &down, &ek).expect("a true ceiling");
    assert_eq!(t.concl(), &Prop::Ceil(a.clone(), k.clone(), c.clone(), e.clone(), lit(0), lit(1)));
    assert!(t.hyps().is_empty(), "no hypotheses: every premise was proved");

    // and the two eliminations hand back the premises' witnesses
    assert_eq!(ceil_up(&t).expect("ceil_up").concl(), &Prop::Le(a.clone(), ck.clone(), lit(0)));
    assert_eq!(
        ceil_down(&t).expect("ceil_down").concl(),
        &Prop::Le(ck, a + e, lit(1))
    );
}
