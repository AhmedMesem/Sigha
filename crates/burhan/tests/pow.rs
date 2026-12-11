//! Powers: built from zero and a successor, opened by inversion, and unique.
//!
//! `Pow(a, b, c)` is `a ^ b = c`, and there is no `^` in a term, so these four
//! rules are the only way to say a power at all. Each one is tested for what it
//! builds or opens, and for the step it must refuse.

use burhan::kernel::*;
use burhan::peano;
use burhan::pow::{pow_at, pow_unique};

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

fn pow_of(a: u128, b: Expr, c: Expr) -> Prop {
    Prop::Pow(lit(a), b, c)
}

/// `a ^ 0 = 1`, with nothing assumed.
#[test]
fn a_power_starts_at_one() {
    let t = pow_zero(&lit(2)).expect("2 ^ 0 = 1");
    assert_eq!(t.concl(), &pow_of(2, lit(0), lit(1)));
    assert!(t.hyps().is_empty());
    assert_eq!(peano::show(t.concl()), "2 ^ 0 = 1");
}

/// Each step multiplies by the base: `2 ^ S(0) = 4`, then `2 ^ S(S(0)) = 8`.
#[test]
fn a_power_steps_by_the_product() {
    let zero = pow_zero(&lit(2)).expect("2 ^ 0 = 1");
    let step1 = pow_succ(&zero, &eval_lit(Op::Mul, 1, 2).expect("1 * 2 = 2")).expect("2 ^ S(0) = 2");
    assert_eq!(step1.concl(), &pow_of(2, Expr::Succ(Box::new(lit(0))), lit(2)));

    let step2 = pow_succ(&step1, &eval_lit(Op::Mul, 2, 2).expect("2 * 2 = 4")).expect("2 ^ S(S(0)) = 4");
    assert_eq!(
        step2.concl(),
        &pow_of(2, Expr::Succ(Box::new(Expr::Succ(Box::new(lit(0))))), lit(4))
    );
    assert!(step2.hyps().is_empty());
}

/// `a ^ 0 = c` gives back `c = 1`.
#[test]
fn a_power_at_zero_gives_one_back() {
    let at_zero = assume(pow_of(2, lit(0), Expr::var("c"))).expect("assume");
    let t = pow_zero_inv(&at_zero).expect("c = 1");
    assert_eq!(t.concl(), &Prop::Eq(Expr::var("c"), lit(1)));
    assert_eq!(t.hyps(), &[pow_of(2, lit(0), Expr::var("c"))]);
}

/// `a ^ S(b) = c` opens to the exponent below it: some `d` with `a ^ b = d` and
/// `d * a = c`, and the witness stays inside the proof.
#[test]
fn a_power_at_a_successor_opens_to_the_step_below() {
    let claim = pow_of(2, Expr::Succ(Box::new(Expr::var("b"))), Expr::var("c"));
    let opened = pow_succ_inv(&assume(claim.clone()).expect("assume")).expect("exists d");

    let d = Expr::var("__d");
    let body = Prop::And(
        Box::new(pow_of(2, Expr::var("b"), d.clone())),
        Box::new(Prop::Eq(d.clone() * lit(2), Expr::var("c"))),
    );
    assert_eq!(opened.concl(), &Prop::Exists("__d".to_string(), Box::new(body)));

    // And it is usable: opening it gives back both halves at a name of our own.
    let assumed = Prop::And(
        Box::new(pow_of(2, Expr::var("b"), Expr::var("e"))),
        Box::new(Prop::Eq(Expr::var("e") * lit(2), Expr::var("c"))),
    );
    let branch = assume(assumed.clone()).expect("assume the body at e");
    let back = and_elim_left(&branch).expect("2 ^ b = e");
    // The goal must not name `e`, or the elimination would be claiming something
    // about the invented variable; a fresh existential over the same body is the
    // honest conclusion.
    let goal_body = pow_of(2, Expr::var("b"), Expr::var("k"));
    let reached = exists_intro(&goal_body, "k", &Expr::var("e"), &back).expect("exists k");
    let out = exists_elim(&opened, "e", &reached).expect("exists k. 2 ^ b = k");
    assert_eq!(
        out.concl(),
        &Prop::Exists("k".to_string(), Box::new(goal_body))
    );
    assert_eq!(out.hyps(), &[claim], "the existential's own premise is what is left");
}

/// `pow_succ` needs a power to step.
#[test]
fn stepping_something_that_is_not_a_power_is_refused() {
    let same = refl(&lit(1)).expect("1 = 1");
    assert_eq!(
        pow_succ(&same, &eval_lit(Op::Mul, 1, 1).expect("1 * 1 = 1")).unwrap_err(),
        Error::Shape("pow_succ needs a power")
    );
}

/// The step multiplies the power's value by its base, and nothing else: a
/// product of some other terms is a different power.
#[test]
fn stepping_by_a_different_product_is_refused() {
    let zero = pow_zero(&lit(2)).expect("2 ^ 0 = 1");
    assert_eq!(
        pow_succ(&zero, &eval_lit(Op::Mul, 1, 3).expect("1 * 3 = 3")).unwrap_err(),
        Error::Mismatch("pow_succ: the product is not c * a")
    );
}

/// The product has to arrive as an equation; a bare theorem is not one.
#[test]
fn stepping_by_something_that_is_not_an_equation_is_refused() {
    let zero = pow_zero(&lit(2)).expect("2 ^ 0 = 1");
    assert_eq!(
        pow_succ(&zero, &zero).unwrap_err(),
        Error::Shape("pow_succ needs the product as an equation")
    );
}

/// `pow_zero_inv` is about exponent zero, and only about it.
#[test]
fn opening_a_successor_as_if_it_were_zero_is_refused() {
    let claim = pow_of(2, Expr::Succ(Box::new(lit(0))), lit(2));
    assert_eq!(
        pow_zero_inv(&assume(claim).expect("assume")).unwrap_err(),
        Error::Shape("pow_zero_inv needs an exponent of 0")
    );
}

/// And it is about powers: something else gives nothing back.
#[test]
fn opening_something_that_is_not_a_power_as_zero_is_refused() {
    let same = refl(&lit(1)).expect("1 = 1");
    assert_eq!(
        pow_zero_inv(&same).unwrap_err(),
        Error::Shape("pow_zero_inv needs a power")
    );
}

/// `pow_succ_inv` is about a successor exponent.
#[test]
fn opening_an_exponent_that_is_not_a_successor_is_refused() {
    let claim = pow_of(2, lit(0), lit(1));
    assert_eq!(
        pow_succ_inv(&assume(claim).expect("assume")).unwrap_err(),
        Error::Shape("pow_succ_inv needs an exponent of S(b)")
    );
}

/// And about powers at all.
#[test]
fn opening_something_that_is_not_a_power_at_a_successor_is_refused() {
    let same = refl(&lit(1)).expect("1 = 1");
    assert_eq!(
        pow_succ_inv(&same).unwrap_err(),
        Error::Shape("pow_succ_inv needs a power")
    );
}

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
}

/// `2 ^ 10 = 1024` at the numerals, stepped ten times through the rules.
#[test]
fn a_power_at_two_numerals_is_computed_by_the_rules() {
    // The exponent is the unary numeral the steps built, which is what `pow_succ`
    // states; the value is the literal the products computed.
    let t = pow_at(2, 10).expect("2 ^ 10");
    assert_eq!(t.concl(), &Prop::Pow(lit(2), unary(10), lit(1024)));
    assert!(t.hyps().is_empty());
    assert!(peano::show(t.concl()).ends_with("= 1024"));
}

/// `S(S(...S(0)))`, `n` times: what a power's exponent looks like after `n` steps.
fn unary(n: u32) -> Expr {
    let mut e = lit(0);
    for _ in 0..n {
        e = Expr::Succ(Box::new(e));
    }
    e
}

/// `a ^ 0 = 1` for any base, and the same theorem is what a site reads when the
/// exponent is zero.
#[test]
fn a_power_at_zero_is_one_for_every_base() {
    for base in [0u128, 1, 2, 7] {
        let t = pow_at(base, 0).expect("a ^ 0");
        assert_eq!(t.concl(), &Prop::Pow(lit(base), lit(0), lit(1)));
    }
}

/// A power that would leave `u128` is refused rather than wrapped.
#[test]
fn a_power_that_overflows_is_refused() {
    assert_eq!(
        pow_at(2, 200).unwrap_err(),
        Error::Numeral("pow_at: the value exceeds u128, refused")
    );
}
