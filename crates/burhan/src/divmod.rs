//! Division with remainder, from `divmod_intro`: the quotient, the remainder
//! and the room the remainder leaves under the divisor are all written down and
//! checked. Nothing here computes a division; every theorem takes the division
//! as a hypothesis and says what follows from it.

use crate::kernel::*;
use crate::order::*;
use crate::peano::*;

fn parts(t: &Thm) -> Result<(Expr, Expr, Expr, Expr, Expr), Error> {
    match t.concl() {
        Prop::DivMod(a, k, q, r, w) => Ok((a.clone(), k.clone(), q.clone(), r.clone(), w.clone())),
        _ => Err(Error::Shape("expected a division with remainder")),
    }
}

/// `a <= a + b`, witness `b`.
pub fn le_add_right(a: &Expr, c: &Expr) -> Result<Thm, Error> {
    let sum = a.clone() + c.clone();
    le_intro(a, &sum, c, &refl(&sum))
}

/// `a <= b  |-  c + a <= c + b`, same witness.
pub fn add_le_left(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    let (a, b, k) = match t.concl() {
        Prop::Le(a, b, k) => (a.clone(), b.clone(), k.clone()),
        _ => return Err(Error::Shape("add_le_left needs an inequality")),
    };
    let step = chain(&[
        add_assoc_at(c, &a, &k)?,                  // (c + a) + k = c + (a + k)
        add_congr(&refl(c), &le_elim(t)?)?,        // c + (a + k) = c + b
    ])?;
    le_intro(&(c.clone() + a), &(c.clone() + b), &k, &step)
}

/// `a = q*k + r`  |-  `Succ(r) <= k`, the remainder under its divisor, witness
/// the room `w` the division recorded.
pub fn remainder_le_divisor(t: &Thm) -> Result<Thm, Error> {
    let (_, k, _, r, w) = parts(t)?;
    let sr = Expr::Succ(Box::new(r));
    le_intro(&sr, &k, &w, &divmod_lt(t)?)
}

/// `a = q*k + r`  |-  `q*k <= a`: the quotient times the divisor never passes
/// the dividend.
pub fn quotient_le_dividend(t: &Thm) -> Result<Thm, Error> {
    let (_, k, q, r, _) = parts(t)?;
    let qk = q * k;
    let step = le_add_right(&qk, &r)?; // q*k <= q*k + r
    le_congr_right(&step, &sym(&divmod_eq(t)?)?) // q*k + r = a
}

/// `w = q*2 + r`  |-  `r <= 1`: a remainder under two is zero or one, so the
/// room left by a division by two is `1 - r`.
pub fn remainder_under_two(t: &Thm) -> Result<Thm, Error> {
    let (_, k, _, r, w) = parts(t)?;
    if k != Expr::lit(2) {
        return Err(Error::Mismatch("remainder_under_two: the divisor is not two"));
    }
    let sr = Expr::Succ(Box::new(r));
    le_intro(&sr, &Expr::lit(2), &w, &divmod_lt(t)?)
}

/// `w = q*2 + r`  |-  `r <= 1`, witness the room the division recorded.
///
/// `S(r) + w = 2` and `2 = S(1)` give `S(r + w) = S(1)`, and `succ_inj` (the
/// one datatype rule in `TRUSTED`) separates the successors to `r + w = 1`.
pub fn remainder_le_one(t: &Thm) -> Result<Thm, Error> {
    let (_, k, _, r, w) = parts(t)?;
    if k != Expr::lit(2) {
        return Err(Error::Mismatch("remainder_le_one: the divisor is not two"));
    }
    let one = Expr::lit(1);
    let srw = Expr::Succ(Box::new(r.clone() + w.clone()));
    let step = chain(&[
        sym(&succ_add_ax(&r, &w))?,  // S(r + w) = S(r) + w
        divmod_lt(t)?,               // S(r) + w = 2
        sym(&succ_lit(1)?)?,         // 2 = S(1)
    ])?;
    let eq = succ_inj(&step)?;       // r + w = 1
    let _ = srw;
    le_intro(&r, &one, &w, &eq)
}

/// `w = q*2 + r`  |-  `w + r <= w + 1`: a ceiling division by two costs the
/// dividend at most one more unit, which is what `2 * ceil(w/2) <= w + 1` says.
/// The `ceil` is never a function here: `r` is the remainder the division
/// already recorded, so `w + r` *is* `2 * ceil(w/2)` and the bound is `r <= 1`.
pub fn ceil_costs_one(t: &Thm) -> Result<Thm, Error> {
    let (a, _, _, _, _) = parts(t)?;
    let r_le_one = remainder_le_one(t)?; // r <= 1
    add_le_left(&r_le_one, &a)           // w + r <= w + 1
}

/// The theorems about division, in the order a reader wants them.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    let (a, q, r, w) = (
        Expr::var("a"),
        Expr::var("q"),
        Expr::var("r"),
        Expr::var("w"),
    );
    let two = Expr::lit(2);
    let dm = assume(Prop::DivMod(a.clone(), two.clone(), q.clone(), r.clone(), w.clone()));
    let kd = Expr::var("kd");
    let dm_any = assume(Prop::DivMod(
        a.clone(),
        kd.clone(),
        q.clone(),
        r.clone(),
        w.clone(),
    ));
    let x = Expr::var("x");
    let y = Expr::var("y");
    let k = Expr::var("k");
    let h = assume(Prop::Le(x.clone(), y.clone(), k));
    Ok(vec![
        ("le_add_right", le_add_right(&x, &Expr::var("c"))?),
        ("add_le_left", add_le_left(&h, &Expr::var("c"))?),
        ("remainder_le_divisor", remainder_le_divisor(&dm_any)?),
        ("quotient_le_dividend", quotient_le_dividend(&dm)?),
        ("remainder_under_two", remainder_under_two(&dm)?),
        ("remainder_le_one", remainder_le_one(&dm)?),
        ("ceil_costs_one", ceil_costs_one(&dm)?),
    ])
}
