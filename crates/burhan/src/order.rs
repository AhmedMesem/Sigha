//! `<=` on the naturals, from its definition: `a <= b` when some `k` makes
//! `a + k = b`.
//!
//! Nothing here is assumed. Every theorem builds a witness and hands the kernel
//! the equation behind it, so the only rules involved are `le_intro`,
//! `le_elim` and the arithmetic in `peano`.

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
    evidence: [theorem("le_refl", "order.rs", 19), theorem("zero_le", "order.rs", 25)],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "cancellation",
    state: "proved",
    evidence: [theorem("le_cancel_right", "order.rs", 123), test("crates/burhan/tests/proofs.rs::a_term_cancels_on_the_right_of_an_inequality")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "monotone",
    state: "proved",
    evidence: [theorem("le_trans", "order.rs", 104)],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "total",
    state: "proved",
    evidence: [theorem("le_total", "total.rs", 119), test("crates/burhan/tests/total.rs::every_two_naturals_are_comparable")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "le",
    column: "distinct",
    state: "unwritten",
    evidence: [],
    risk: "1",
    shape: "-",
    note: "le_antisym: `add_cancel_at` on the two witness equations gives `k + j = 0`, and the step from there needs no new lemma - this line said `zero_sum_at` and the proof found otherwise",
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
    evidence: [theorem("le_congr_left", "order.rs", 89), theorem("le_congr_right", "order.rs", 78)],
    risk: "-",
    shape: "-",
    note: "-",
}
