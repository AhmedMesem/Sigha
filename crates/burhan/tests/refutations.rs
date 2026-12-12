//! The two cells the matrix calls `unwritten` because their property is false,
//! with the counterexample asserted rather than noted.
//!
//! A row that says "false" and names no test is a claim, not a finding: nothing
//! in the tree would notice if the refusal stopped being a refusal. These two
//! tests are the finding.

use burhan::kernel::{self, Expr, Prop, Thm};
use burhan::order;
use burhan::pow;

/// `<=` is not commutative: `0 <= 1` holds, and `1 <= 0` is refused.
#[test]
fn le_is_not_commutative() {
    let holds = order::lit_le(0, 1).expect("zero is at most one");
    match holds.concl() {
        Prop::Le(a, c, _) => {
            assert_eq!(a, &Expr::lit(0), "the smaller side");
            assert_eq!(c, &Expr::lit(1), "the larger side");
        }
        other => panic!("not a `<=`: {other:?}"),
    }
    let refused = order::lit_le(1, 0);
    assert!(
        refused.is_err(),
        "one is not at most zero, and the kernel has to refuse it rather than widen"
    );
    println!("{}", holds.measure_line());
}

/// A power is not commutative: `2^3` is eight and `3^2` is nine, and the
/// equation between them is refuted by the numerals themselves.
#[test]
fn a_power_is_not_commutative() -> Result<(), kernel::Error> {
    let two_cubed = pow::pow_at(2, 3)?;
    let three_squared = pow::pow_at(3, 2)?;
    let eight = match two_cubed.concl() {
        Prop::Pow(base, _exp, value) => {
            assert_eq!(base, &Expr::lit(2), "the base of two cubed");
            match value {
                Expr::Lit(n) => *n,
                other => panic!("not a numeral: {other:?}"),
            }
        }
        other => panic!("not a power: {other:?}"),
    };
    let nine = match three_squared.concl() {
        Prop::Pow(_, _, Expr::Lit(n)) => *n,
        other => panic!("not a power: {other:?}"),
    };
    assert_eq!(eight, 8, "two cubed");
    assert_eq!(nine, 9, "three squared");

    // The counterexample, as a theorem: `8 = 9` is false.
    let assumed: Thm = kernel::assume(Prop::Eq(Expr::lit(eight), Expr::lit(nine)))?;
    let no = kernel::lit_ne(&assumed)?;
    assert!(
        matches!(no.concl(), Prop::False),
        "eight is not nine, and the numerals say so: {:?}",
        no.concl()
    );
    println!("{}", two_cubed.measure_line());
    Ok(())
}
