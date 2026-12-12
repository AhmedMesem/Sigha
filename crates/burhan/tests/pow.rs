//! Powers: built from zero and a successor, opened by inversion, and unique.
//!
//! `Pow(a, b, c)` is `a ^ b = c`, and there is no `^` in a term, so these four
//! rules are the only way to say a power at all. Each one is tested for what it
//! builds or opens, and for the step it must refuse.

use burhan::kernel::*;
use burhan::peano;
use burhan::pow::pow_unique;

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

fn pow_of(a: u128, b: Expr, c: Expr) -> Prop {
    Prop::Pow(lit(a), b, c)
}
/// Each step multiplies by the base: `2 ^ S(0) = 4`, then `2 ^ S(S(0)) = 8`.
/// `a ^ 0 = c` gives back `c = 1`.
/// `a ^ S(b) = c` opens to the exponent below it: some `d` with `a ^ b = d` and
/// `pow_succ` needs a power to step.
/// The step multiplies the power's value by its base, and nothing else: a
/// The product has to arrive as an equation; a bare theorem is not one.
/// `pow_zero_inv` is about exponent zero, and only about it.
/// And it is about powers: something else gives nothing back.
/// `pow_succ_inv` is about a successor exponent.
/// And about powers at all.
/// A power is a function of its base and exponent, as a theorem and not a rule:
/// the whole point of the four rules above is that this comes out of them.
#[test]
fn a_power_is_a_function_of_its_base_and_exponent() {
    let t = pow_unique(&lit(2)).expect("uniqueness of the power");
    assert!(t.hyps().is_empty(), "a theorem, not a conditional");
    assert_eq!(
        peano::show(t.concl()),
        "forall b. forall c. forall __c. (2 ^ b = c -> (2 ^ b = __c -> c = __c))"
    );
    println!("{}", t.measure_line());
}

/// Uniqueness is worth something only if it can be applied: at a concrete
/// exponent it turns two values of the same power into one equation.
#[test]
fn uniqueness_at_an_exponent_ties_two_values_together() {
    let unique = pow_unique(&lit(2)).expect("uniqueness");
    let b = Expr::Succ(Box::new(lit(0)));
    let c = Expr::var("c");
    let other = Expr::var("__c");
    let at = all_elim(
        &all_elim(&all_elim(&unique, &b.clone()).expect("at b"), &c).expect("at c"),
        &other,
    )
    .expect("at __c");

    let first = assume(pow_of(2, b.clone(), c.clone())).expect("assume");
    let second = assume(pow_of(2, b, other.clone())).expect("assume");
    let tied = imp_elim(&imp_elim(&at, &first).expect("first"), &second).expect("second");
    assert_eq!(tied.concl(), &Prop::Eq(c, other));
    println!("{}", tied.measure_line());
}

/// A wrong value for a power collapses to a false equation: assuming
/// `2 ^ 0 = 2` and knowing `2 ^ 0 = 1`, uniqueness ties them into `1 = 2`.
/// Refuting that needs `lit_ne` from the numerals lane, which is not on this
/// branch; what this test pins is that uniqueness does the tying, so the
/// refutation has something to bite on.
#[test]
fn a_wrong_value_for_a_power_collapses_to_a_false_equation() {
    let unique = pow_unique(&lit(2)).expect("uniqueness");
    // At exponent 0 and values 1 and 2: `2 ^ 0 = 1 -> (2 ^ 0 = 2 -> 1 = 2)`.
    let at = all_elim(
        &all_elim(&all_elim(&unique, &lit(0)).expect("at 0"), &lit(1)).expect("at 1"),
        &lit(2),
    )
    .expect("at 2");

    let wrong = assume(pow_of(2, lit(0), lit(2))).expect("assume 2 ^ 0 = 2");
    let known = pow_zero(&lit(2)).expect("2 ^ 0 = 1");
    let tied = imp_elim(&imp_elim(&at, &known).expect("at 1"), &wrong).expect("at 2");
    assert_eq!(tied.concl(), &Prop::Eq(lit(1), lit(2)));
    println!("{}", tied.measure_line());
}

/// A power whose value does not fit the numeral is refused, not wrapped: the
/// step that would multiply past `u128::MAX` fails, and the kernel says so
/// instead of handing back a number the power is not.
#[test]
fn a_power_that_overflows_is_refused() {
    use burhan::pow::pow_at;
    assert!(pow_at(2, 128).is_err(), "2^128 does not fit a u128");
    let top = pow_at(2, 127).expect("2^127 is the last power of two a u128 holds");
    assert!(top.hyps().is_empty(), "it is a theorem, not a conditional");
    assert!(pow_at(3, 81).is_err(), "3^81 is past a u128 too");
}
