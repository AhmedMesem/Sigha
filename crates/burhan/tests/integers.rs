//! The integer rung: `a - b` as the pair `(a, b)`, with `a + d = c + b` as the
//! meaning of `(a, b) = (c, d)`.
//!
//! What these tests pin down, and what they deliberately do not:
//!
//! - a pair is the integer it is (`z_refl`), the equality reverses (`z_sym`), and
//!   the sum of two differences is the difference of the sums (`z_add_congr`);
//! - one integer identity between numerals can be stated and checked end to end;
//! - two integer equalities compose (`z_trans`), which is what cancellation was
//!   proved for: `peano::add_cancel` turns `(a + f) + d = (e + b) + d` into
//!   `a + f = e + b`, and the rest of the proof is `+`'s own laws;
//! - a composition whose middle integers differ is refused, because two
//!   equalities that do not meet state nothing about each other.

use burhan::kernel::*;
use burhan::peano;
use burhan::z;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// A run of steps, each joined to the last by transitivity. `peano::chain` does
/// this inside the crate; a test reads better with the same shape.
fn chain(steps: &[Thm]) -> Thm {
    let mut it = steps.iter();
    let mut acc = it.next().expect("a step").clone();
    for t in it {
        acc = trans(&acc, t).expect("transitivity");
    }
    acc
}

/// `(3 - 5) + (7 - 2) = (3 + 7) - (5 + 2)`: the sum of two differences is the
/// difference of the sums, which is the only thing integer addition means.
#[test]
fn the_sum_of_two_differences_is_the_difference_of_the_sums() {
    let left = z::z_refl(&lit(3), &lit(5)).expect("3 - 5 is 3 - 5");
    let right = z::z_refl(&lit(7), &lit(2)).expect("7 - 2 is 7 - 2");
    let sum = z::z_add_congr(&left, &right).expect("congruence");

    assert_eq!(
        sum.concl(),
        &Prop::ZEq(
            lit(3) + lit(7),
            lit(5) + lit(2),
            lit(3) + lit(7),
            lit(5) + lit(2)
        )
    );
    assert!(sum.hyps().is_empty(), "no hypotheses: nothing was assumed");
    assert_eq!(
        peano::show(sum.concl()),
        "((3 + 7) - (5 + 2)) = ((3 + 7) - (5 + 2))"
    );
}

/// The one identity a reader can check by hand without knowing the code:
/// `(3 + 7) - (5 + 2)` is `10 - 7`, because both sides are 3.
#[test]
fn one_integer_identity_between_numerals() {
    // 3 + 7 = 10 and 5 + 2 = 7, each one kernel numeral step.
    let a = eval_lit(Op::Add, 3, 7).expect("3 + 7 = 10");
    let b = eval_lit(Op::Add, 5, 2).expect("5 + 2 = 7");
    let seventeen = eval_lit(Op::Add, 10, 7).expect("10 + 7 = 17");

    // (3 + 7) + 7 = 10 + 7 = 17
    let lhs = chain(&[
        add_congr(&a, &refl(&lit(7)).expect("reflexivity")).expect("congruence"),
        seventeen.clone(),
    ])
    ;
    // 10 + (5 + 2) = 10 + 7 = 17
    let rhs = chain(&[
        add_congr(&refl(&lit(10)).expect("reflexivity"), &b).expect("congruence"),
        seventeen,
    ])
    ;
    // (3 + 7) + 7 = 10 + (5 + 2), which is what z_intro asks for
    let eq = chain(&[lhs, sym(&rhs).expect("symmetry")]);

    let t = z_intro(&(lit(3) + lit(7)), &(lit(5) + lit(2)), &lit(10), &lit(7), &eq)
        .expect("z_intro");
    assert_eq!(
        t.concl(),
        &Prop::ZEq(lit(3) + lit(7), lit(5) + lit(2), lit(10), lit(7))
    );
    assert!(t.hyps().is_empty());
    assert_eq!(peano::show(t.concl()), "((3 + 7) - (5 + 2)) = (10 - 7)");
    // and the equation behind it is exactly the one the kernel checked
    assert_eq!(
        z_elim(&t).expect("z_elim").concl(),
        &Prop::Eq(lit(3) + lit(7) + lit(7), lit(10) + (lit(5) + lit(2)))
    );
}

/// Reversing an integer equality gives the equality the other way round, and
/// reversing twice gives the original statement back.
#[test]
fn symmetry_is_reversible() {
    let a = eval_lit(Op::Add, 3, 7).expect("3 + 7 = 10");
    let b = eval_lit(Op::Add, 5, 2).expect("5 + 2 = 7");
    let seventeen = eval_lit(Op::Add, 10, 7).expect("10 + 7 = 17");
    let lhs = chain(&[
        add_congr(&a, &refl(&lit(7)).expect("reflexivity")).expect("congruence"),
        seventeen.clone(),
    ])
    ;
    let rhs = chain(&[
        add_congr(&refl(&lit(10)).expect("reflexivity"), &b).expect("congruence"),
        seventeen,
    ])
    ;
    let eq = chain(&[lhs, sym(&rhs).expect("symmetry")]);
    let t = z_intro(&(lit(3) + lit(7)), &(lit(5) + lit(2)), &lit(10), &lit(7), &eq)
        .expect("z_intro");

    let back = z::z_sym(&t).expect("symmetry");
    assert_eq!(
        back.concl(),
        &Prop::ZEq(lit(10), lit(7), lit(3) + lit(7), lit(5) + lit(2))
    );
    let again = z::z_sym(&back).expect("symmetry twice");
    assert_eq!(again.concl(), t.concl());
}

/// A wrong integer identity is refused, and the refusal names the shape it
/// wanted: `3 - 5` is not `10 - 7`.
#[test]
fn a_wrong_integer_identity_is_refused() {
    // 3 - 5 = -2 and 10 - 7 = 3, so the equation z_intro would need is
    // 3 + 7 = 10 + 5, which is 10 = 15: false, and there is no proof of it.
    let not_it = eval_lit(Op::Add, 10, 5).expect("10 + 5 = 15");
    let claim = z_intro(&lit(3), &lit(5), &lit(10), &lit(7), &not_it);
    assert!(matches!(claim, Err(Error::Mismatch(_))), "must not accept a false equation");

    // z_elim only takes an equality of two integers.
    assert!(matches!(
        z_elim(&refl(&lit(0)).expect("reflexivity")),
        Err(Error::Shape(_))
    ));
    // and so does z_sym.
    assert!(matches!(
        z::z_sym(&refl(&lit(0)).expect("reflexivity")),
        Err(Error::Shape(_))
    ));
}

/// The trusted base grew by exactly the two rules that define the integer
/// equality, and both are named here so the count cannot move quietly.
///
/// The count is 30 because the implication lane added `imp_intro` and
/// `imp_elim`, the disjunction lane added `or_intro_left`, `or_intro_right` and
/// `or_elim`, the conjunction lane added `and_intro`, `and_elim_left` and
/// `and_elim_right`, the false lane added `false_elim` and `succ_ne_zero`, the
/// existential lane added `exists_intro` and `exists_elim`, and the numerals lane
/// added `lit_ne`
/// after this lane landed; the claim this test makes is about the two integer
/// rules, and they are still the only integer rules in the list.
#[test]
fn the_trusted_base_grew_by_the_two_integer_rules() {
    assert_eq!(peano::TRUSTED.len(), 35);
    assert!(peano::TRUSTED.iter().any(|r| r.starts_with("z_intro:")));
    assert!(peano::TRUSTED.iter().any(|r| r.starts_with("z_elim:")));
}

/// Two integer equalities compose: `z_trans` is the lemma cancellation exists
/// for.
#[test]
fn two_integer_equalities_compose() {
    // 5 - 3 = 2 - 0 and 2 - 0 = 7 - 5, so 5 - 3 = 7 - 5.
    let left = {
        let a = eval_lit(Op::Add, 5, 0).expect("5 + 0 = 5");
        let b = eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5");
        let eq = chain(&[a, sym(&b).expect("symmetry")]); // 5 + 0 = 2 + 3
        z_intro(&lit(5), &lit(3), &lit(2), &lit(0), &eq).expect("5 - 3 = 2 - 0")
    };
    let right = {
        let a = eval_lit(Op::Add, 2, 5).expect("2 + 5 = 7");
        let b = eval_lit(Op::Add, 7, 0).expect("7 + 0 = 7");
        let eq = chain(&[a, sym(&b).expect("symmetry")]); // 2 + 5 = 7 + 0
        z_intro(&lit(2), &lit(0), &lit(7), &lit(5), &eq).expect("2 - 0 = 7 - 5")
    };

    let t = z::z_trans(&left, &right).expect("composition");
    assert_eq!(t.concl(), &Prop::ZEq(lit(5), lit(3), lit(7), lit(5)));
    assert!(t.hyps().is_empty(), "both premises were theorems, so the composition is one");

    // and the composed equality is the equation it claims: 5 + 5 = 7 + 3
    let eq = z_elim(&t).expect("z_elim");
    let want = chain(&[
        eval_lit(Op::Add, 5, 5).expect("5 + 5 = 10"),
        sym(&eval_lit(Op::Add, 7, 3).expect("7 + 3 = 10")).expect("symmetry"),
    ]);
    assert_eq!(eq.concl(), want.concl());
}

/// Two integer equalities that do not meet state nothing about each other, so
/// the composition is refused rather than guessed.
#[test]
fn a_composition_whose_middle_integers_differ_is_refused() {
    // 5 - 3 = 2 - 0 and 9 - 1 = 8 - 0: the first ends at 2 - 0, the second
    // starts at 9 - 1, and there is nothing to chain.
    let left = {
        let a = eval_lit(Op::Add, 5, 0).expect("5 + 0 = 5");
        let b = eval_lit(Op::Add, 2, 3).expect("2 + 3 = 5");
        let eq = chain(&[a, sym(&b).expect("symmetry")]);
        z_intro(&lit(5), &lit(3), &lit(2), &lit(0), &eq).expect("5 - 3 = 2 - 0")
    };
    let elsewhere = {
        let a = eval_lit(Op::Add, 9, 0).expect("9 + 0 = 9");
        let b = eval_lit(Op::Add, 8, 1).expect("8 + 1 = 9");
        let eq = chain(&[a, sym(&b).expect("symmetry")]);
        z_intro(&lit(9), &lit(1), &lit(8), &lit(0), &eq).expect("9 - 1 = 8 - 0")
    };

    assert_eq!(
        z::z_trans(&left, &elsewhere).unwrap_err(),
        Error::Mismatch("z_trans: the middle integers differ")
    );
}

/// The rule reads two integer equalities and nothing else: an equation of
/// naturals is not one, and passing it is a shape error rather than a
/// composition with the wrong meaning.
#[test]
fn composing_something_that_is_not_an_integer_equality_is_refused() {
    let eq = eval_lit(Op::Add, 1, 1).expect("1 + 1 = 2");
    assert_eq!(
        z::z_trans(&eq, &eq).unwrap_err(),
        Error::Shape("expected an equality of two integers")
    );
}
