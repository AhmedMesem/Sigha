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
