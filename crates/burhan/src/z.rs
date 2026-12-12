//! Integers as pairs of naturals.
//!
//! `a - b` is the pair `(a, b)`, and two pairs are the same integer exactly when
//! `a + d = c + b`. The kernel owns that meaning (`Prop::ZEq` with `z_intro` and
//! `z_elim`); this module is the arithmetic on top of it, and every step here is
//! a lemma the kernel already proves.
//!
//! What is here: reflexivity, symmetry, addition of two integers, and
//! transitivity - so two integer equalities compose. `z_trans` is what
//! cancellation was proved for: `x + d = y + d  |-  x = y` is an induction
//! whose statement is an implication, the kernel can state one (`Prop::Imp`,
//! `imp_intro`, `imp_elim`), and `peano::add_cancel` proves it. The rest of the
//! composition is `+`'s own laws: associativity and commutativity carry
//! `(a + f) + d` and `(e + b) + d` out of the two premises, and cancellation
//! drops the `d`.

use crate::kernel::{
    Error,
    Expr,
    Prop,
    Thm,
    add_congr,
    assume,
    imp_elim,
    imp_intro,
    lit_ne,
    refl,
    sym,
    z_elim,
    z_intro,
    zero_add_ax,
};
use crate::peano;

/// The four terms of an integer equality.
fn parts(t: &Thm) -> Result<(Expr, Expr, Expr, Expr), Error> {
    match t.concl() {
        Prop::ZEq(a, b, c, d) => Ok((a.clone(), b.clone(), c.clone(), d.clone())),
        _ => Err(Error::Shape("expected an equality of two integers")),
    }
}

/// `ZEq(a, b, a, b)`: a pair is the integer it is.
pub fn z_refl(a: &Expr, b: &Expr) -> Result<Thm, Error> {
    let eq = refl(&(a.clone() + b.clone()))?; // a + b = a + b
    z_intro(a, b, a, b, &eq)
}

/// `ZEq(a, b, c, d)  |-  ZEq(c, d, a, b)`: the same integer equality, reversed.
pub fn z_sym(t: &Thm) -> Result<Thm, Error> {
    let (a, b, c, d) = parts(t)?;
    let eq = z_elim(t)?; // a + d = c + b
    let eq = sym(&eq)?; // c + b = a + d
    z_intro(&c, &d, &a, &b, &eq)
}

/// `ZEq(a + c, b + d, c + a, d + b)`: the sum of two integers does not depend on
/// the order they are written in.
///
/// An integer is the pair `(x, y)` for `x - y`, and the sum of two of them is
/// the pair whose sides are added: `(a, b) + (c, d) = (a + c, b + d)`. Writing
/// the same sum the other way round is `(c + a, d + b)`, and the two pairs are
/// the same integer because both sides of `z_intro`'s equation are the same
/// natural number: `+` commutes twice, once inside each sum.
pub fn z_add_comm(a: &Expr, b: &Expr, c: &Expr, d: &Expr) -> Result<Thm, Error> {
    let (ac, bd) = (a.clone() + c.clone(), b.clone() + d.clone());
    let eq = peano::chain(&[
        add_congr(&refl(&ac)?, &peano::add_comm_at(d, b)?)?, // (a+c)+(d+b) = (a+c)+(b+d)
        add_congr(&peano::add_comm_at(a, c)?, &refl(&bd)?)?, //              = (c+a)+(b+d)
    ])?;
    z_intro(&ac, &bd, &(c.clone() + a.clone()), &(d.clone() + b.clone()), &eq)
}

/// `ZEq((a+c)+e, (b+d)+f, a+(c+e), b+(d+f))`: adding three integers does not
/// depend on how the sum is bracketed.
///
/// The two bracketings are the same integer because both sides of `z_intro`'s
/// equation are the same natural number: `(a+c)+e` and `a+(c+e)` are equal by
/// associativity, and so are `(b+d)+f` and `b+(d+f)`. The chain carries the left
/// side up to `a + (c + (e + ...))`, where the only thing left to do is `+`'s
/// own associativity on each coordinate.
pub fn z_add_assoc(a: &Expr, b: &Expr, c: &Expr, d: &Expr, e: &Expr, f: &Expr) -> Result<Thm, Error> {
    let (ac, bd) = (a.clone() + c.clone(), b.clone() + d.clone());
    let (ace, bdf) = (ac.clone() + e.clone(), bd.clone() + f.clone());
    let (c_e, d_f) = (c.clone() + e.clone(), d.clone() + f.clone());
    let (b_df, bd_f) = (b.clone() + d_f.clone(), bd.clone() + f.clone());
    let inner = e.clone() + b_df.clone(); // e + (b + (d + f))
    let steps = [
        // ((a+c)+e) + (b+(d+f)) = (a+c) + (e + (b+(d+f)))
        peano::add_assoc_at(&ac, e, &b_df)?,
        // (a+c) + (...) = a + (c + (...))
        peano::add_assoc_at(a, &c.clone(), &inner)?,
        // inside: e + (b+(d+f)) = e + ((b+d)+f)
        add_congr(
            &refl(a)?,
            &add_congr(
                &refl(&c.clone())?,
                &add_congr(&refl(&e.clone())?, &sym(&peano::add_assoc_at(&b.clone(), &d.clone(), &f.clone())?)?)?,
            )?,
        )?,
        // a + (c + (e + Y)) = a + ((c+e) + Y)
        add_congr(&refl(a)?, &sym(&peano::add_assoc_at(&c.clone(), &e.clone(), &bd_f)?)?)?,
        // a + ((c+e) + Y) = (a+(c+e)) + Y
        sym(&peano::add_assoc_at(a, &c_e, &bd_f)?)?,
    ];
    let eq = peano::chain(&steps)?;
    z_intro(&ace, &bdf, &(a.clone() + c_e), &(b.clone() + d_f), &eq)
}

/// `ZEq(a+c, b+d, e+c, f+d)  |-  ZEq(a, b, e, f)`: an integer cancels out of a
/// sum.
///
/// The hypothesis is `(a+c) + (f+d) = (e+c) + (b+d)`, and `add4_at` interchanges
/// each side into the shape `(a+f) + (c+d)`, which is the shape `add_cancel_at`
/// needs. Dropping the `c+d` leaves `a + f = e + b`, which is `ZEq(a, b, e, f)`.
pub fn z_cancel_right(
    a: &Expr,
    b: &Expr,
    c: &Expr,
    d: &Expr,
    e: &Expr,
    f: &Expr,
) -> Result<Thm, Error> {
    let (ac, bd) = (a.clone() + c.clone(), b.clone() + d.clone());
    let (ec, fd) = (e.clone() + c.clone(), f.clone() + d.clone());
    let hyp = Prop::ZEq(ac, bd, ec, fd);
    let h = assume(hyp.clone())?;
    let eq = z_elim(&h)?; // (a+c)+(f+d) = (e+c)+(b+d)
    let left = peano::add4_at(a, c, f, d)?; // (a+c)+(f+d) = (a+f)+(c+d)
    let right = peano::add4_at(e, c, b, d)?; // (e+c)+(b+d) = (e+b)+(c+d)
    let to = peano::chain(&[sym(&left)?, eq, right])?; // (a+f)+(c+d) = (e+b)+(c+d)
    let (af, eb, cd) = (a.clone() + f.clone(), e.clone() + b.clone(), c.clone() + d.clone());
    let cancel = peano::add_cancel_at(&af, &eb, &cd)?;
    let wanted = imp_elim(&cancel, &to)?; // a + f = e + b
    let z = z_intro(a, b, e, f, &wanted)?;
    imp_intro(&hyp, &z)
}

/// `ZEq(a, 0, c, 0)  |-  a = c`: writing a natural as an integer loses nothing.
///
/// The integer `n` is the pair `(n, 0)`, so `ZEq(a, 0, c, 0)` is
/// `a + 0 = c + 0`, and `+`'s own zero clause gives `a = c` from it. No axiom and
/// no induction.
pub fn z_injective(a: &Expr, c: &Expr) -> Result<Thm, Error> {
    let zero = Expr::lit(0);
    let hyp = Prop::ZEq(a.clone(), zero.clone(), c.clone(), zero.clone());
    let h = assume(hyp.clone())?;
    let eq = z_elim(&h)?; // a + 0 = c + 0
    let left = peano::add_zero_at(a)?; // a + 0 = a
    let right = peano::add_zero_at(c)?; // c + 0 = c
    let to = peano::chain(&[sym(&left)?, eq, right])?; // a = c
    imp_intro(&hyp, &to)
}

/// `ZEq(1, 2, 0, 0)  |-  False`: the integer `1 - 2` is not the integer `0 - 0`.
///
/// The two integers differ in what `ZEq` says they mean: `1 + 0 = 0 + 2`. `+`'s
/// zero clause gives `1 = 2` from that, and `lit_ne` refuses it, so the pair
/// `(1, 2)` is not the integer `(0, 0)`. No axiom beyond the two the kernel
/// already lists, and no induction.
pub fn z_distinct() -> Result<Thm, Error> {
    let (one, two, zero) = (Expr::lit(1), Expr::lit(2), Expr::lit(0));
    let hyp = Prop::ZEq(one.clone(), two.clone(), zero.clone(), zero.clone());
    let h = assume(hyp.clone())?;
    let eq = z_elim(&h)?; // 1 + 0 = 0 + 2
    let left = peano::add_zero_at(&one)?; // 1 + 0 = 1
    let right = zero_add_ax(&two)?; // 0 + 2 = 2
    let same = peano::chain(&[sym(&left)?, eq, right])?; // 1 = 2
    let no = lit_ne(&same)?; // False
    imp_intro(&hyp, &no)
}

/// `ZEq(a, b, c, d)` and `ZEq(e, f, g, h)` give
/// `ZEq(a + e, b + f, c + g, d + h)`: the sum of two differences is the
/// difference of the sums.
///
/// The two eliminations give `a + d = c + b` and `e + h = g + f`, `add_congr`
/// adds them, and `peano::add4_at` interchanges each side back into the shape
/// `z_intro` wants.
pub fn z_add_congr(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, b, c, d) = parts(t1)?;
    let (e, f, g, h) = parts(t2)?;
    let left = z_elim(t1)?; // a + d = c + b
    let right = z_elim(t2)?; // e + h = g + f
    let eq = peano::chain(&[
        peano::add4_at(&a, &e, &d, &h)?,             // (a+e)+(d+h) = (a+d)+(e+h)
        add_congr(&left, &right)?,                   //             = (c+b)+(g+f)
        sym(&peano::add4_at(&c, &g, &b, &f)?)?,      //             = (c+g)+(b+f)
    ])?;
    z_intro(&(a + e), &(b + f), &(c + g), &(d + h), &eq)
}

/// `ZEq(a, b, c, d)` and `ZEq(c, d, e, f)` give `ZEq(a, b, e, f)`: the
/// composition of two integer equalities.
///
/// The two eliminations give `a + d = c + b` and `c + f = e + d`. Adding `f` to
/// the first and `b` to the second puts both sides in the shape `_ + d`, which
/// is what `add_cancel_at` needs: `(a + f) + d = (e + b) + d` gives
/// `a + f = e + b`, which is `ZEq(a, b, e, f)`.
///
/// The middle integers have to be the same pair on both sides. Two equalities
/// that do not meet say nothing about each other, and composing them anyway
/// would be the same defect as `trans` accepting two equations whose middle
/// terms differ.
pub fn z_trans(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, b, c, d) = parts(t1)?; // ZEq(a, b, c, d)
    let (a2, b2, e, f) = parts(t2)?; // ZEq(a2, b2, e, f)
    if c != a2 || d != b2 {
        return Err(Error::Mismatch("z_trans: the middle integers differ"));
    }

    let left = z_elim(t1)?; // a + d = c + b
    let right = z_elim(t2)?; // c + f = e + d

    let steps = [
        peano::add_assoc_at(&a, &f, &d)?, // (a+f)+d = a+(f+d)
        add_congr(&refl(&a)?, &peano::add_comm_at(&f, &d)?)?, // a+(f+d) = a+(d+f)
        sym(&peano::add_assoc_at(&a, &d, &f)?)?, // a+(d+f) = (a+d)+f
        add_congr(&left, &refl(&f)?)?, // (a+d)+f = (c+b)+f
        peano::add_assoc_at(&c, &b, &f)?, // (c+b)+f = c+(b+f)
        add_congr(&refl(&c)?, &peano::add_comm_at(&b, &f)?)?, // c+(b+f) = c+(f+b)
        sym(&peano::add_assoc_at(&c, &f, &b)?)?, // c+(f+b) = (c+f)+b
        add_congr(&right, &refl(&b)?)?, // (c+f)+b = (e+d)+b
        peano::add_assoc_at(&e, &d, &b)?, // (e+d)+b = e+(d+b)
        add_congr(&refl(&e)?, &peano::add_comm_at(&d, &b)?)?, // e+(d+b) = e+(b+d)
        sym(&peano::add_assoc_at(&e, &b, &d)?)?, // e+(b+d) = (e+b)+d
    ];
    let with_d = peano::chain(&steps)?; // (a+f)+d = (e+b)+d

    let cancel = peano::add_cancel_at(&(a.clone() + f.clone()), &(e.clone() + b.clone()), &d)?;
    let eq = imp_elim(&cancel, &with_d)?; // a + f = e + b
    z_intro(&a, &b, &e, &f, &eq)
}

/// The theorems about integers, in the order a reader wants them.
///
/// Every one of these takes a theorem and gives one back, so none of them has a
/// statement of its own. That is why they were in the tree and in no report
/// until the coverage gate looked for them: the gate could only see theorems
/// with no arguments, and a theorem that is a step in another proof has
/// arguments by construction. The instances below are the closed shape of each
/// one - the variables it is stated at, and the premises it needs assumed - so
/// the report rebuilds them like everything else.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    let (a, b, c, d) = (
        Expr::var("a"),
        Expr::var("b"),
        Expr::var("c"),
        Expr::var("d"),
    );
    let (e, f) = (Expr::var("e"), Expr::var("f"));
    let (g, h) = (Expr::var("g"), Expr::var("h"));
    let first = assume(Prop::ZEq(a.clone(), b.clone(), c.clone(), d.clone()))?;
    let second = assume(Prop::ZEq(c.clone(), d.clone(), e.clone(), f.clone()))?;
    let other = assume(Prop::ZEq(e.clone(), f.clone(), g.clone(), h.clone()))?;
    Ok(vec![
        ("z_refl", z_refl(&a, &b)?),
        ("z_sym", z_sym(&first)?),
        ("z_add_congr", z_add_congr(&first, &other)?),
        ("z_trans", z_trans(&first, &second)?),
        ("z_distinct", z_distinct()?),
    ])
}

// The declarations below use this: the import sits with them so that adding
// a cell moves no theorem down a line.
use crate::cells::{cell, test, theorem};

// ---------------------------------------------------------------------------
// The cells of the `z` row: this is the module that defines the integers.
//
// One `cell!` per column, in the order the matrix prints them. A pull request
// that proves something about `z` edits this block and no other file, which
// is the point: the matrix was one tsv that every theorem pull request edited.
// `cargo xtask matrix --check` refuses a cell declared twice, a malformed one,
// and one the generated page does not carry.
// ---------------------------------------------------------------------------

cell! {
    row: "z",
    column: "commutative",
    state: "proved",
    evidence: [theorem("z_add_comm", "z.rs", 65, "f760f7506c2a2b63"), test("crates/burhan/tests/proofs.rs::integer_addition_does_not_depend_on_the_order")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "associative",
    state: "proved",
    evidence: [theorem("z_add_assoc", "z.rs", 82, "c2b4192286bcf8fb"), test("crates/burhan/tests/proofs.rs::integer_addition_does_not_depend_on_the_bracketing")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "distributive-left",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "z",
    column: "distributive-right",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "z",
    column: "identity",
    state: "proved",
    evidence: [theorem("z_refl", "z.rs", 44, "9f1b859492be1eb0")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "cancellation",
    state: "proved",
    evidence: [theorem("z_cancel_right", "z.rs", 116, "d1b9fc0322db5da3"), test("crates/burhan/tests/proofs.rs::an_integer_cancels_out_of_a_sum")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "monotone",
    state: "proved",
    evidence: [theorem("z_le_add", "zorder.rs", 191, "3cfb7cd1d12885d4"), theorem("z_le_scale", "zorder.rs", 231, "7b90c12c10c22d79"), test("crates/burhan/tests/proofs.rs::the_integer_order_survives_addition")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "total",
    state: "proved",
    evidence: [theorem("z_le_total", "zorder.rs", 270, "365342f8fc03db28"), test("crates/burhan/tests/proofs.rs::the_integer_order_is_total")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "distinct",
    state: "proved",
    evidence: [theorem("z_distinct", "z.rs", 161, "d9dde8494ffee8ab"), test("crates/burhan/tests/proofs.rs::two_different_integers_are_different")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "injective",
    state: "proved",
    evidence: [theorem("z_injective", "z.rs", 144, "0c53d29e9c1721ba"), test("crates/burhan/tests/proofs.rs::writing_a_natural_as_an_integer_loses_nothing")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "z",
    column: "transport",
    state: "proved",
    evidence: [theorem("z_trans", "z.rs", 205, "4da6c9a8247241cf"), theorem("z_sym", "z.rs", 50, "35620a13bc9e1dd2"), test("crates/burhan/tests/integers.rs::two_integer_equalities_compose"), test("crates/burhan/tests/integers.rs::symmetry_is_reversible")],
    risk: "-",
    shape: "-",
    note: "-",
}
