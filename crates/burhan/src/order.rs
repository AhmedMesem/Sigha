//! `<=` on the naturals, from its definition: `a <= b` when some `k` makes
//! `a + k = b`.
//!
//! Nothing here is assumed. Every theorem builds a witness and hands the kernel
//! the equation behind it, so the only rules involved are `le_intro`,
//! `le_elim` and the arithmetic in `peano`.

use crate::at;
use crate::kernel::*;
use crate::peano::*;

fn split(t: &Thm) -> Result<(Expr, Expr, Expr), Error> {
    match t.concl() {
        Prop::Le(a, b, k) => Ok((a.clone(), b.clone(), k.clone())),
        _ => Err(Error::Shape("expected an inequality")),
    }
}

/// `a <= a`, witness zero.
pub fn le_refl(a: &Expr) -> Result<Thm, Error> {
    let z = Expr::lit(0);
    le_intro(a, a, &z, &all_elim(&add_zero()?, a)?)
}

/// `0 <= n`, witness `n`.
pub fn zero_le(n: &Expr) -> Result<Thm, Error> {
    le_intro(&Expr::lit(0), n, n, &zero_add_ax(n)?)
}

/// `Lit a <= Lit c` when it is true, witness `c - a`.
pub fn lit_le(a: u128, c: u128) -> Result<Thm, Error> {
    if a > c {
        return Err(Error::Numeral("lit_le: the left numeral is larger"));
    }
    let k = c - a;
    let eq = eval_lit(Op::Add, a, k)?;
    le_intro(&Expr::lit(a), &Expr::lit(c), &Expr::lit(k), &eq)
}

/// `a = c  |-  a <= c`, witness zero.
pub fn le_of_eq(t: &Thm) -> Result<Thm, Error> {
    let (a, c) = match t.concl() {
        Prop::Eq(a, c) => (a, c),
        _ => return Err(Error::Shape("le_of_eq needs an equation")),
    };
    let z = Expr::lit(0);
    let step = chain(&[
        add_congr(t, &refl(&z)?)?,          // a + 0 = c + 0
        all_elim(&add_zero()?, c)?,        // c + 0 = c
    ])?;
    le_intro(a, c, &z, &step)
}

/// `a <= b  |-  a + c <= b + c`, same witness.
pub fn add_le_right(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    let (a, b, k) = split(t)?;
    let step = chain(&[
        add_assoc_at(&a, c, &k)?,                    // (a + c) + k = a + (c + k)
        add_congr(&refl(&a)?, &add_comm_at(c, &k)?)?, // a + (c + k) = a + (k + c)
        sym(&add_assoc_at(&a, &k, c)?)?,             // a + (k + c) = (a + k) + c
        add_congr(&le_elim(t)?, &refl(c)?)?,          // (a + k) + c = b + c
    ])?;
    le_intro(&(a.clone() + c.clone()), &(b.clone() + c.clone()), &k, &step)
}

/// `a <= b  |-  c * a <= c * b`, witness `c * k`. Valid over the naturals
/// because `c * (a + k) = c*a + c*k`.
pub fn mul_le_left(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    let (a, b, k) = split(t)?;
    let ck = c.clone() * k.clone();
    let step = chain(&[
        sym(&distrib_at(c, &a, &k)?)?,           // c*a + c*k = c * (a + k)
        mul_congr(&refl(c)?, &le_elim(t)?)?,      // c * (a + k) = c * b
    ])?;
    le_intro(&(c.clone() * a.clone()), &(c.clone() * b.clone()), &ck, &step)
}

/// `a <= b` and `b = b'`  |-  `a <= b'`, same witness.
pub fn le_congr_right(t: &Thm, eq: &Thm) -> Result<Thm, Error> {
    let (a, _, k) = split(t)?;
    let step = chain(&[le_elim(t)?, eq.clone()])?;
    let b2 = match eq.concl() {
        Prop::Eq(_, c) => c.clone(),
        _ => return Err(Error::Shape("le_congr_right needs an equation")),
    };
    le_intro(&a, &b2, &k, &step)
}

/// `a = a'` and `a <= b`  |-  `a' <= b`, same witness.
pub fn le_congr_left(eq: &Thm, t: &Thm) -> Result<Thm, Error> {
    let (a, b, k) = split(t)?;
    let a2 = match eq.concl() {
        Prop::Eq(l, _) => l.clone(),
        _ => return Err(Error::Shape("le_congr_left needs an equation")),
    };
    let step = chain(&[
        add_congr(eq, &refl(&k)?)?,               // a' + k = a + k
        le_elim(t)?,                             // a + k = b
    ])?;
    let _ = a;
    le_intro(&a2, &b, &k, &step)
}

/// `a <= b` and `b <= c`  |-  `a <= c`, witnesses added.
pub fn le_trans(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, _, k1) = split(t1)?;
    let (_, c, k2) = split(t2)?;
    let sum = k1.clone() + k2.clone();
    let step = chain(&[
        sym(&add_assoc_at(&a, &k1, &k2)?)?,      // a + (k1 + k2) = (a + k1) + k2
        add_congr(&le_elim(t1)?, &refl(&k2)?)?,   // (a + k1) + k2 = b + k2
        le_elim(t2)?,                            // b + k2 = c
    ])?;
    le_intro(&a, &c, &sum, &step)
}

/// `a <= b` and `b <= a`  |-  `a = b`, the two inequalities handed in.
///
/// The closed form of the same claim is `le_antisym`, which takes nothing and
/// states the two implications itself; this is the form a caller uses when it
/// already holds both `Le` theorems.
///
/// Both witnesses are in hand, so nothing is chosen: `a + k = b` and
/// `b + j = a` give `(a + k) + j = a`, and `add_assoc` turns the left side into
/// `a + (k + j)`. That is `a + 0`, so `add_cancel` gives `k + j = 0`, and
/// `zero_sum` says a sum is zero only when both are. With `k = 0` the first
/// equation reads `a + 0 = b`.
pub fn le_antisym_of(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, b, k) = split(t1)?;
    let (b_again, a_again, j) = split(t2)?;
    if a != a_again || b != b_again {
        return Err(Error::Mismatch(
            "le_antisym_of: the two inequalities are not a <= b and b <= a",
        ));
    }
    let zero = Expr::lit(0);
    let e1 = le_elim(t1)?; // a + k = b
    let e2 = le_elim(t2)?; // b + j = a

    let down = chain(&[
        add_congr(&e1, &refl(&j)?)?, // (a+k) + j = b + j
        e2,                          // b + j = a
    ])?; // (a+k) + j = a
    let sum_is_a = chain(&[sym(&add_assoc_at(&a, &k, &j)?)?, down])?; // a + (k+j) = a

    // `add_cancel` cancels the term on the right, so both sides move the sum
    // behind the added term before it can be used.
    let kj = k.clone() + j.clone();
    let on_the_right = chain(&[
        sym(&add_comm_at(&a, &kj)?)?, // (k+j) + a = a + (k+j)
        sum_is_a,                     // a + (k+j) = a
        sym(&add_zero_at(&a)?)?,      // a = a + 0
        add_comm_at(&a, &zero)?,      // a + 0 = 0 + a
    ])?; // (k+j) + a = 0 + a
    let kj_is_zero = imp_elim(&add_cancel_at(&kj, &zero, &a)?, &on_the_right)?; // k+j = 0
    let k_is_zero = imp_elim(&zero_sum_at(&k, &j)?, &kj_is_zero)?; // k = 0

    let with_zero = add_congr(&refl(&a)?, &k_is_zero)?; // a+k = a+0
    let a_plus_zero = chain(&[sym(&with_zero)?, e1])?; // a+0 = a+k = b
    chain(&[sym(&add_zero_at(&a)?)?, a_plus_zero]) // a = a+0 = b
}

/// The theorems about `<=`, in the order a reader wants them.
/// `a + c <= b + c  |-  a <= b`: the same term can be cancelled on the right.
///
/// The hypothesis says `(a+c) + j = b + c` for some `j`, and the conclusion is
/// `a <= b` with the same `j`. Getting there is `+`'s own laws and nothing else:
/// `(a+c) + j` is `(a+j) + c`, so the hypothesis is `(a+j) + c = b + c`, and
/// `add_cancel_at` drops the `c` from both sides.
pub fn le_cancel_right(a: &Expr, b: &Expr, c: &Expr, j: &Expr) -> Result<Thm, Error> {
    let hyp = Prop::Le(a.clone() + c.clone(), b.clone() + c.clone(), j.clone());
    let h = assume(hyp.clone())?;
    let with_j = le_elim(&h)?; // (a+c) + j = b + c
    let to_c = chain(&[
        add_assoc_at(a, c, j)?,                        // (a+c)+j = a+(c+j)
        add_congr(&refl(a)?, &add_comm_at(c, j)?)?,    //         = a+(j+c)
        sym(&add_assoc_at(a, j, c)?)?,                 //         = (a+j)+c
    ])?;
    let with_c = trans(&sym(&to_c)?, &with_j)?; // (a+j) + c = b + c
    let cancel = add_cancel_at(&(a.clone() + j.clone()), b, c)?;
    let eq = imp_elim(&cancel, &with_c)?; // a + j = b
    let le = le_intro(a, b, j, &eq)?;
    imp_intro(&hyp, &le)
}

pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    let (x, y, z) = (Expr::var("x"), Expr::var("y"), Expr::var("z"));
    let (k1, k2) = (Expr::var("k1"), Expr::var("k2"));
    let h1 = assume(Prop::Le(x.clone(), y.clone(), k1))?;
    let h2 = assume(Prop::Le(y.clone(), z.clone(), k2))?;
    Ok(vec![
        ("le_refl", le_refl(&x)?),
        ("zero_le", zero_le(&y)?),
        ("lit_le", lit_le(7, 9)?),
        ("le_of_eq", le_of_eq(&refl(&x)?)?),
        ("add_le_right", add_le_right(&h1, &Expr::lit(1))?),
        ("mul_le_left", mul_le_left(&h1, &Expr::lit(2))?),
        ("le_trans", le_trans(&h1, &h2)?),
        // rewriting the left side of an inequality: a cell claims it proved, and
        // no report rebuilt it until the coverage gate looked for it
        ("le_congr_left", le_congr_left(&refl(&x)?, &h1)?),
        ("le_congr_right", le_congr_right(&h1, &refl(&y)?)?),
        ("le_cancel_right", le_cancel_right(&x, &y, &z, &Expr::var("k1"))?),
        ("le_antisym", le_antisym()?),
        (
            "le_antisym_at",
            le_antisym_at(&Expr::lit(1), &Expr::lit(1), &Expr::lit(0), &Expr::lit(0))?,
        ),
        (
            "le_antisym_of",
            le_antisym_of(
                &h1,
                &assume(Prop::Le(y.clone(), x.clone(), Expr::var("k1")))?,
            )?,
        ),
    ])
}

// The declarations below use this: the import sits with them so that adding
// a cell moves no theorem down a line.
use crate::cells::{cell, test, theorem};

// ---------------------------------------------------------------------------
// The cells of the `le` row: this is the module that defines `<=`.
//
// One `cell!` per column, in the order the matrix prints them. A pull request
// that proves something about `le` edits this block and no other file, which
// is the point: the matrix was one tsv that every theorem pull request edited.
// `cargo xtask matrix --check` refuses a cell declared twice, a malformed one,
// and one the generated page does not carry.
// ---------------------------------------------------------------------------

cell! {
    row: "le",
    column: "commutative",
    state: "refuted",
    evidence: [test("crates/burhan/tests/refutations.rs::le_is_not_commutative")],
    risk: "-",
    shape: "-",
    note: "false: 0 <= 1 holds by lit_le (order.rs:32) and 1 <= 0 is refused; refutations.rs asserts the refusal",
}

cell! {
    row: "le",
    column: "associative",
    state: "undefined",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "`<=` is a relation, not an operation: there is nothing to associate",
}

cell! {
    row: "le",
    column: "distributive-left",
    state: "undefined",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "le",
    column: "distributive-right",
    state: "undefined",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "le",
    column: "identity",
    state: "proved",
    evidence: [theorem("le_refl", "order.rs", 19, "a633e52830ff63c2"), theorem("zero_le", "order.rs", 25, "9d7fa65acecf5a9d")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "cancellation",
    state: "proved",
    evidence: [theorem("le_cancel_right", "order.rs", 123, "7e8f40f3e2d1343f"), test("crates/burhan/tests/proofs.rs::a_term_cancels_on_the_right_of_an_inequality")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "monotone",
    state: "proved",
    evidence: [theorem("le_trans", "order.rs", 104, "70fac73972266d89")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "total",
    state: "proved",
    evidence: [theorem("le_total", "total.rs", 119, "9e98d6732d4d19e2"), test("crates/burhan/tests/total.rs::every_two_naturals_are_comparable")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "distinct",
    state: "proved",
    evidence: [theorem("le_antisym", "order.rs", 306, "da299fc9be39b585"), test("crates/burhan/src/order.rs::two_numbers_each_at_most_the_other_are_the_same")],
    risk: "-",
    shape: "-",
    note: "two numbers each at most the other are equal: `add_cancel_at` on `(k + j) + a = 0 + a` gives `k + j = 0`, and `peano::zero_sum_all` gives `k = 0`. That theorem is still `pending` in this matrix: the cell is proved and it leans on one theorem with no cell, named here rather than smoothed over",
}

cell! {
    row: "le",
    column: "injective",
    state: "undefined",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "injectivity is a property of a function; `Le(a, b, k)` is a relation with a witness",
}

cell! {
    row: "le",
    column: "transport",
    state: "proved",
    evidence: [theorem("le_congr_left", "order.rs", 89, "a36be31478f134fb"), theorem("le_congr_right", "order.rs", 78, "4f2425d2bff2241f")],
    risk: "-",
    shape: "-",
    note: "-",
}

/// `Le(a, b, k)` and `Le(b, a, j)` give `a = b`: two numbers that are each at
/// most the other are the same number.
///
/// The two witnesses give `a + k = b` and `b + j = a`, so `(a + k) + j = a`,
/// which associativity turns into `a + (k + j) = a`. That equation and `a + 0 =
/// a` say `(k + j) + a = 0 + a`, and cancellation drops the `a`: `k + j = 0`.
/// A sum that is zero leaves nothing on either side, so `k = 0`, and `a + k = b`
/// with `k = 0` is `a = b`.
///
/// The binders are `__`-prefixed for the reason `pow_add_all` states: a caller
/// whose term is named `k` cannot be handed a theorem whose binder is also `k`,
/// because the substitution refuses the capture rather than renaming.
///
/// The last step is `peano::zero_sum_all`, which the matrix still lists as
/// `pending`: this theorem is proved, and it leans on one theorem that has no
/// cell yet. That is written down here rather than smoothed over.
pub fn le_antisym() -> Result<Thm, Error> {
    let (a, b) = (Expr::var("__a"), Expr::var("__b"));
    let (k, j) = (Expr::var("__k"), Expr::var("__j"));
    let zero = Expr::lit(0);

    let hk = assume(Prop::Le(a.clone(), b.clone(), k.clone()))?;
    let hj = assume(Prop::Le(b.clone(), a.clone(), j.clone()))?;
    let ab = le_elim(&hk)?; // a + k = b
    let ba = le_elim(&hj)?; // b + j = a

    let sum = k.clone() + j.clone();
    let widened = add_congr(&ab, &refl(&j)?)?; // (a + k) + j = b + j
    let to_a = chain(&[widened, ba])?; // (a + k) + j = a
    let assoc = add_assoc_at(&a, &k, &j)?; // (a + k) + j = a + (k + j)
    let left = chain(&[sym(&assoc)?, to_a])?; // a + (k + j) = a
    let zero_a = zero_add_ax(&a)?; // 0 + a = a
    let same = chain(&[add_comm_at(&sum, &a)?, left, sym(&zero_a)?])?; // (k + j) + a = 0 + a
    let kj_zero = imp_elim(&add_cancel_at(&sum, &zero, &a)?, &same)?; // k + j = 0

    let k_zero = imp_elim(&all_elim(&all_elim(&zero_sum_all()?, &j)?, &k)?, &kj_zero)?; // k = 0

    let congr = add_congr(&refl(&a)?, &k_zero)?; // a + k = a + 0
    let a_zero_is_b = chain(&[sym(&congr)?, ab])?; // a + 0 = b
    let a_is_b = chain(&[sym(&add_zero_at(&a)?)?, a_zero_is_b])?; // a = b

    let t = imp_intro(&Prop::Le(b.clone(), a.clone(), j.clone()), &a_is_b)?;
    let t = imp_intro(&Prop::Le(a.clone(), b.clone(), k.clone()), &t)?;
    let t = all_intro("__j", &t)?;
    let t = all_intro("__k", &t)?;
    let t = all_intro("__b", &t)?;
    all_intro("__a", &t)
}

/// `Le(a, b, k)` and `Le(b, a, j)` at the terms the caller has.
pub fn le_antisym_at(a: &Expr, b: &Expr, k: &Expr, j: &Expr) -> Result<Thm, Error> {
    at!(le_antisym()?, a, b, k, j)
}

#[cfg(test)]
mod antisym_tests {
    use super::*;

    /// Two numbers each at most the other are the same number, and the claim
    /// comes out closed: no hypothesis survives, so the two `Le`s are
    /// discharged.
    #[test]
    fn two_numbers_each_at_most_the_other_are_the_same() -> Result<(), Error> {
        let (a, b) = (Expr::var("a"), Expr::var("b"));
        let (k, j) = (Expr::var("k"), Expr::var("j"));
        let t = le_antisym_at(&a, &b, &k, &j)?;
        assert_eq!(t.hyps().len(), 0, "both inequalities are discharged");
        match t.concl() {
            Prop::Imp(_, inner) => match &**inner {
                Prop::Imp(_, body) => assert_eq!(**body, Prop::Eq(a.clone(), b.clone())),
                other => panic!("the second premise is not an implication: {other:?}"),
            },
            other => panic!("the claim is not an implication: {other:?}"),
        }
        Ok(())
    }

    /// At numerals: `1 <= 1` and `1 <= 1` give `1 = 1`, and the kernel checks
    /// the equation rather than taking the shape on trust.
    #[test]
    fn the_numerals_agree() -> Result<(), Error> {
        let one = Expr::lit(1);
        let zero = Expr::lit(0);
        let t = le_antisym_at(&one, &one, &zero, &zero)?;
        assert_eq!(t.hyps().len(), 0, "closed");
        Ok(())
    }
}
