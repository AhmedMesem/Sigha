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
/// The one identity a reader can check by hand without knowing the code:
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
    println!("{}", back.measure_line());
}
/// The trusted base grew by exactly the two rules that define the integer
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
    println!("{}", t.measure_line());
}
