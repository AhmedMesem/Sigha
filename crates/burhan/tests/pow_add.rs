//! The exponent law: the power of a sum is the product of the powers.
//!
//! `Pow` writes its value down, so the law cannot say `a ^ (b + d)` on its own:
//! it takes the two powers it is given and builds the one at the sum. Nothing
//! here adds a rule. The proof is `pow_zero`, `pow_succ`, `pow_succ_inv`,
//! `pow_congr`, induction, and the arithmetic theorems `peano` already derives.

use burhan::kernel::*;
use burhan::peano;
use burhan::pow::{pow_add_all, pow_add_at, pow_at};

fn lit(n: u128) -> Expr {
    Expr::lit(n)
}

/// The law, written out as the proposition it must be. The names are the `__`
/// ones `pow_add_all` renames to, so that `pow_add_at` can be handed any term.
fn statement() -> Prop {
    let (a, b, d) = (Expr::var("__pa"), Expr::var("__pp"), Expr::var("__pq"));
    let (x, y) = (Expr::var("__px"), Expr::var("__py"));
    Prop::All(
        "__pa".to_string(),
        Box::new(Prop::All(
            "__pp".to_string(),
            Box::new(Prop::All(
                "__px".to_string(),
                Box::new(Prop::All(
                    "__pq".to_string(),
                    Box::new(Prop::All(
                        "__py".to_string(),
                        Box::new(Prop::Imp(
                            Box::new(Prop::Pow(a.clone(), b.clone(), x.clone())),
                            Box::new(Prop::Imp(
                                Box::new(Prop::Pow(a.clone(), d.clone(), y.clone())),
                                Box::new(Prop::Pow(
                                    a.clone(),
                                    b.clone() + d.clone(),
                                    x.clone() * y.clone(),
                                )),
                            )),
                        )),
                    )),
                )),
            )),
        )),
    )
}

/// `pow_at` writes the exponent as a tower of successors. Rewrite it to the
/// numeral it names, one successor at a time, through `pow_congr`.
fn exponent_to_numeral(t: &Thm, n: u128) -> Result<Thm, Error> {
    let mut t = t.clone();
    for k in 0..n {
        t = pow_congr(&succ_lit(k)?, &t)?;
    }
    Ok(t)
}

/// The law holds with nothing assumed: no axiom, no hypothesis, no premise
/// carried in from the caller.
#[test]
fn the_exponent_law_is_proved_with_nothing_assumed() {
    let t = pow_add_all().expect("the exponent law");
    assert_eq!(t.concl(), &statement());
    assert!(t.hyps().is_empty(), "the law must not carry a hypothesis");
}

/// `2 ^ 3 = 8` and `2 ^ 4 = 16` give `2 ^ 7 = 8 * 16`, and the numerals are
/// checked by the kernel on the way.
#[test]
fn two_powers_of_two_multiply_to_the_seventh() {
    let three = lit(3);
    let four = lit(4);
    let eight = exponent_to_numeral(&pow_at(2, 3).expect("2 ^ 3 = 8"), 3).expect("numeral exponent");
    let sixteen = exponent_to_numeral(&pow_at(2, 4).expect("2 ^ 4 = 16"), 4).expect("numeral exponent");
    assert_eq!(eight.concl(), &Prop::Pow(lit(2), three.clone(), lit(8)));
    assert_eq!(sixteen.concl(), &Prop::Pow(lit(2), four.clone(), lit(16)));

    let law = pow_add_at(&lit(2), &three, &lit(8), &four, &lit(16)).expect("the law at 2, 3, 4");
    let sum = imp_elim(&imp_elim(&law, &eight).expect("the first power"), &sixteen).expect("the second power");
    assert_eq!(sum.concl(), &Prop::Pow(lit(2), lit(3) + lit(4), lit(8) * lit(16)));
    assert!(sum.hyps().is_empty());

    // The exponent and the product are numerals the kernel computes.
    let exponent = pow_congr(&eval_lit(Op::Add, 3, 4).expect("3 + 4 = 7"), &sum).expect("add the exponents");
    let product = pow_congr(&eval_lit(Op::Mul, 8, 16).expect("8 * 16 = 128"), &exponent).expect("multiply the values");
    assert_eq!(product.concl(), &Prop::Pow(lit(2), lit(7), lit(128)));
    assert!(product.hyps().is_empty());
}

/// The law carries whatever it is given and invents nothing: hand it a power
/// that is false and the false premise comes back as a hypothesis, not as a
/// theorem about `2 ^ 3`.
#[test]
fn a_wrong_premise_comes_back_as_a_hypothesis() {
    let wrong = assume(Prop::Pow(lit(2), lit(3), lit(9))).expect("assume 2 ^ 3 = 9");
    let sixteen = exponent_to_numeral(&pow_at(2, 4).expect("2 ^ 4 = 16"), 4).expect("numeral exponent");

    let law = pow_add_at(&lit(2), &lit(3), &lit(9), &lit(4), &lit(16)).expect("the law at 2, 3, 4");
    let t = imp_elim(&imp_elim(&law, &wrong).expect("the first power"), &sixteen).expect("the second power");
    assert_eq!(t.concl(), &Prop::Pow(lit(2), lit(3) + lit(4), lit(9) * lit(16)));
    assert_eq!(t.hyps(), &[Prop::Pow(lit(2), lit(3), lit(9))]);
}

/// `mul_assoc` is what the step regroups with, and it is a theorem too.
#[test]
fn products_regroup_with_nothing_assumed() {
    let (x, y, z) = (Expr::var("x"), Expr::var("y"), Expr::var("z"));
    let t = peano::mul_assoc_at(&x, &y, &z).expect("(x*y)*z = x*(y*z)");
    assert_eq!(
        t.concl(),
        &Prop::Eq((x.clone() * y.clone()) * z.clone(), x * (y * z))
    );
    assert!(t.hyps().is_empty());
}
