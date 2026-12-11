//! Two different numerals are different numerals.
//!
//! The second arithmetic axiom the list was missing. `succ_ne_zero` refutes
//! `S(a) = 0`; it cannot refute `1 = 2`, because `Lit 1` is not syntactically
//! `S(_)` and no rule rewrites it into that shape. A kernel that cannot refute
//! `1 = 2` cannot state that a constant is not another constant, which is what
//! every bound in real code says.

use burhan::kernel::*;
use burhan::neg::{not, not_intro};
use burhan::peano;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// `1` is not `2`, as a theorem with no hypothesis left. One pair: the rule
/// says every pair, and what this test checks is that the pair reaches a
/// theorem with the assumption discharged.
#[test]
fn one_pair_of_different_numerals_is_refuted_with_no_hypothesis_left() {
    let claim = Prop::Eq(lit(1), lit(2));
    let no = lit_ne(&assume(claim.clone()).expect("assume 1 = 2")).expect("False");
    let stated = not_intro(&claim, &no).expect("not (1 = 2)");

    assert_eq!(stated.concl(), &not(&claim));
    assert!(stated.hyps().is_empty(), "the assumption was discharged");
    assert_eq!(peano::show(stated.concl()), "(1 = 2 -> false)");
}

/// The refusal that carries the rule's soundness: the same numeral twice is not
/// a refutation, it is a true equation, so concluding `False` from it would make
/// the kernel inconsistent.
#[test]
fn refuting_a_numeral_against_itself_is_refused() {
    let same = refl(&lit(1)).expect("1 = 1");
    assert_eq!(
        lit_ne(&same).unwrap_err(),
        Error::Mismatch("lit_ne: the two numerals are equal, so there is nothing to refute")
    );

    let zero = refl(&lit(0)).expect("0 = 0");
    assert_eq!(
        lit_ne(&zero).unwrap_err(),
        Error::Mismatch("lit_ne: the two numerals are equal, so there is nothing to refute")
    );
}

/// An equation with a term that is not a numeral has nothing for `lit_ne` to
/// refute: `x = y` for two variables is not a claim about numerals at all.
#[test]
fn refuting_something_that_is_not_two_numerals_is_refused() {
    let x = Expr::var("x");
    assert_eq!(
        lit_ne(&refl(&x).expect("x = x")).unwrap_err(),
        Error::Shape("lit_ne needs an equation between two numerals")
    );

    let mixed = refl(&(lit(1) + lit(0))).expect("1 + 0 = 1 + 0");
    assert_eq!(
        lit_ne(&mixed).unwrap_err(),
        Error::Shape("lit_ne needs an equation between two numerals")
    );
}

/// The trusted base grew by exactly one rule, and it is arithmetic.
#[test]
fn the_trusted_base_grew_by_one_arithmetic_rule() {
    assert_eq!(peano::TRUSTED.len(), 35);
    assert!(peano::TRUSTED.iter().any(|r| r.starts_with("lit_ne:")));
}
