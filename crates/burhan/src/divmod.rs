//! Division with remainder, from `divmod_intro`: the quotient, the remainder
//! and the room the remainder leaves under the divisor are all written down and
//! checked. Nothing here computes a division; every theorem takes the division
//! as a hypothesis and says what follows from it.

use crate::kernel::*;
use crate::order::*;
use crate::peano::*;
use crate::total::zero_or_succ_all;

fn parts(t: &Thm) -> Result<(Expr, Expr, Expr, Expr, Expr), Error> {
    match t.concl() {
        Prop::DivMod(a, k, q, r, w) => Ok((a.clone(), k.clone(), q.clone(), r.clone(), w.clone())),
        _ => Err(Error::Shape("expected a division with remainder")),
    }
}

/// `a <= a + b`, witness `b`.
pub fn le_add_right(a: &Expr, c: &Expr) -> Result<Thm, Error> {
    let sum = a.clone() + c.clone();
    le_intro(a, &sum, c, &refl(&sum)?)
}

/// `a <= b  |-  c + a <= c + b`, same witness.
pub fn add_le_left(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    let (a, b, k) = match t.concl() {
        Prop::Le(a, b, k) => (a.clone(), b.clone(), k.clone()),
        _ => return Err(Error::Shape("add_le_left needs an inequality")),
    };
    let step = chain(&[
        add_assoc_at(c, &a, &k)?,                  // (c + a) + k = c + (a + k)
        add_congr(&refl(c)?, &le_elim(t)?)?,        // c + (a + k) = c + b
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

/// `DivMod(a, k, q, r, w)` and `a' = a`  |-  `DivMod(a', k, q, r, w)`.
///
/// The transport this row had none of: every other shape has one (`trans`,
/// `le_congr_*`, `z_trans`, `pow_congr`), and this is the dividend's. Nothing
/// is assumed beyond the two equations the division already carries: its own
/// `a = q*k + r` read at `a'`, and the room `S(r) + w = k` it recorded.
pub fn divmod_congr_left(eq: &Thm, t: &Thm) -> Result<Thm, Error> {
    let (a, k, q, r, w) = parts(t)?;
    let a2 = match eq.concl() {
        Prop::Eq(l, r) if *r == a => l.clone(),
        _ => {
            return Err(Error::Shape(
                "divmod_congr_left needs a' = a, the dividend it rewrites",
            ))
        }
    };
    let step = chain(&[eq.clone(), divmod_eq(t)?])?; // a' = a = q*k + r
    divmod_intro(&a2, &k, &q, &r, &w, &step, &divmod_lt(t)?)
}

/// `DivMod(a, k, q, r, w)` and `k = k'`  |-  `DivMod(a, k', q, r, w)`.
///
/// The divisor's transport, and it is not the dividend's: the divisor appears in
/// both equations the division carries, so the product `q*k` and the room under
/// it are rewritten, not the dividend.
pub fn divmod_congr_divisor(eq: &Thm, t: &Thm) -> Result<Thm, Error> {
    let (a, k, q, r, w) = parts(t)?;
    let k2 = match eq.concl() {
        Prop::Eq(l, r) if *l == k => r.clone(),
        _ => {
            return Err(Error::Shape(
                "divmod_congr_divisor needs k = k', the divisor it rewrites",
            ))
        }
    };
    let product = mul_congr(&refl(&q)?, eq)?; // q*k = q*k'
    let step = chain(&[
        divmod_eq(t)?,                     // a = q*k + r
        add_congr(&product, &refl(&r)?)?,  // q*k + r = q*k' + r
    ])?;
    let lt = chain(&[divmod_lt(t)?, eq.clone()])?; // S(r) + w = k'
    divmod_intro(&a, &k2, &q, &r, &w, &step, &lt)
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
        sym(&succ_add_ax(&r, &w)?)?,  // S(r + w) = S(r) + w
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

/// `pictures * (w*h + 2*(qw + rw)*(qh + rh)) <= budget`  |-
/// `pictures * (w*h) <= budget`, where `DivMod(w, 2, qw, rw, _)` and
/// `DivMod(h, 2, qh, rh, _)` are the two divisions the caller holds.
///
/// This is the shape of a decoder's guard. `qw + rw` is `ceil(w/2)` exactly,
/// with no case split: `w = 2*qw + rw` and `rw` is zero or one, so
/// `(w + rw) / 2 = qw + rw`. The guard measures a whole yuv420p picture as
/// `w*h + 2*ceil(w/2)*ceil(h/2)`, so a budget that holds every picture holds
/// every picture's luma plane too, which is the part an allocation is sized
/// from.
// Eight premises are the lemma's hypotheses; a struct would only rename them at the one
// call site that names the law, and the law table reads better with them in the signature.
#[allow(clippy::too_many_arguments)]
pub fn luma_fits_budget(
    w: &Expr,
    h: &Expr,
    qw: &Expr,
    rw: &Expr,
    qh: &Expr,
    rh: &Expr,
    pictures: &Expr,
    guard: &Thm,
) -> Result<Thm, Error> {
    let luma = w.clone() * h.clone();
    let chroma = Expr::lit(2) * ((qw.clone() + rw.clone()) * (qh.clone() + rh.clone()));
    let inside = le_add_right(&luma, &chroma)?; // luma <= luma + chroma
    let scaled = mul_le_left(&inside, pictures)?; // pictures*luma <= pictures*whole
    le_trans(&scaled, guard)
}

/// `x * 1 = x`.
pub fn mul_one(x: &Expr) -> Result<Thm, Error> {
    let zero = Expr::lit(0);
    chain(&[
        mul_comm_at(x, &Expr::lit(1))?,             // x*1 = 1*x
        mul_congr(&sym(&succ_lit(0)?)?, &refl(x)?)?, // 1*x = S(0)*x
        succ_mul_ax(&zero, x)?,                      // S(0)*x = x + 0*x
        add_congr(&refl(x)?, &zero_mul_ax(x)?)?,      // x + 0*x = x + 0
        all_elim(&add_zero()?, x)?,                 // x + 0 = x
    ])
}

/// `a <= b  |-  a * c <= b * c`, the same witness on the other side.
pub fn mul_le_right(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    let (a, b, _) = match t.concl() {
        Prop::Le(a, b, k) => (a.clone(), b.clone(), k.clone()),
        _ => return Err(Error::Shape("mul_le_right needs an inequality")),
    };
    let step = le_congr_left(&mul_comm_at(&a, c)?, &mul_le_left(t, c)?)?; // a*c <= c*b
    le_congr_right(&step, &mul_comm_at(c, &b)?) // c*b = b*c
}

/// `1 <= pictures` and `pictures * per <= budget`  |-  `per <= budget`.
///
/// One picture's allocation is inside the budget the whole stream is allowed,
/// so every plane `Frame::new` allocates is itself under the budget.
pub fn picture_fits_budget(
    per: &Expr,
    one_le_pictures: &Thm,
    guard: &Thm,
) -> Result<Thm, Error> {
    let pictures = match one_le_pictures.concl() {
        Prop::Le(_, b, _) => b.clone(),
        _ => return Err(Error::Shape("picture_fits_budget needs 1 <= pictures")),
    };
    let scaled = mul_le_left(one_le_pictures, per)?; // per*1 <= per*pictures
    let inside = le_congr_left(&sym(&mul_one(per)?)?, &scaled)?; // per <= per*pictures
    let same = le_congr_right(&inside, &mul_comm_at(per, &pictures)?)?; // per <= pictures*per
    le_trans(&same, guard)
}

/// `forall a. DivMod(a, S(0), a, 0, 0)`: dividing by one keeps the number.
///
/// `a = a*1 + 0`, and `S(0) + 0 = S(0)`, so the quotient is `a`, the remainder
/// is zero and nothing is left under the divisor. Both equations are the
/// kernel's own; nothing here is assumed.
pub fn divmod_identity() -> Result<Thm, Error> {
    let a = Expr::var("a");
    let one = Expr::Succ(Box::new(Expr::lit(0)));
    let zero = Expr::lit(0);
    let a_times_one = a.clone() * one.clone();
    // `mul_one` states `a * 1` with the numeral `1`, and the divisor here is
    // `S(0)`; `succ_lit` is what moves one to the other.
    let eq = chain(&[
        sym(&mul_one(&a)?)?,                                          // a = a*1
        mul_congr(&refl(&a)?, &sym(&succ_lit(0)?)?)?,                 // a*1 = a*S(0)
        sym(&add_zero_at(&a_times_one)?)?,                            // a*S(0) = a*S(0) + 0
    ])?;
    let lt = all_elim(&add_zero()?, &Expr::Succ(Box::new(zero.clone())))?; // S(0) + 0 = S(0)
    let t = divmod_intro(&a, &one, &a, &zero, &zero, &eq, &lt)?;
    all_intro("a", &t)
}

/// `exists q r w. DivMod(a, k, q, r, w)`, the statement a total division makes.
fn total_at(a: &Expr, k: &Expr) -> Prop {
    let dm = Prop::DivMod(a.clone(), k.clone(), Expr::var("q"), Expr::var("r"), Expr::var("w"));
    Prop::Exists(
        "w".to_string(),
        Box::new(Prop::Exists(
            "r".to_string(),
            Box::new(Prop::Exists("q".to_string(), Box::new(dm))),
        )),
    )
}

/// Wrap a division into the three existentials that state it, with the
/// witnesses the caller actually proved.
fn wrap(a: &Expr, k: &Expr, q: &Expr, r: &Expr, w: &Expr, dm: &Thm) -> Result<Thm, Error> {
    let over_q = Prop::DivMod(a.clone(), k.clone(), Expr::var("q"), r.clone(), w.clone());
    let t = exists_intro(&over_q, "q", q, dm)?;
    // abstracts `r`, so `r` is a variable here; the witness for `w` stays concrete
    let over_r = Prop::Exists(
        "q".to_string(),
        Box::new(Prop::DivMod(
            a.clone(),
            k.clone(),
            Expr::var("q"),
            Expr::var("r"),
            w.clone(),
        )),
    );
    let t = exists_intro(&over_r, "r", r, &t)?;
    // the outer existential abstracts `w`, so it is built with `w` as a
    // variable: built from the witness it would leave the witness in the body.
    let over_w = Prop::Exists(
        "r".to_string(),
        Box::new(Prop::Exists(
            "q".to_string(),
            Box::new(Prop::DivMod(
                a.clone(),
                k.clone(),
                Expr::var("q"),
                Expr::var("r"),
                Expr::var("w"),
            )),
        )),
    );
    exists_intro(&over_w, "w", w, &t)
}

/// `S(0) + m = S(m)`: one, plus the room a division by `S(m)` starts with.
fn one_plus(m: &Expr) -> Result<Thm, Error> {
    chain(&[
        succ_add_ax(&Expr::lit(0), m)?,   // S(0) + m = S(0 + m)
        succ_congr(&zero_add_ax(m)?)?,    // S(0 + m) = S(m)
    ])
}

/// `forall m. forall a. exists q r w. DivMod(a, S(m), q, r, w)`.
///
/// `m` is bound after the induction, so it comes out outermost; the order is
/// the kernel's, not a choice made here.
///
/// Induction on the dividend, with the divisor `S(m)` fixed and never zero.
/// The step opens the hypothesis as `a = q0*S(m) + r0` with `S(r0) + w0 = S(m)`
/// and cases `w0` apart: if the room is zero the remainder is the last one
/// under the divisor and the quotient goes up by one; if the room is a
/// successor the remainder takes one step and the room loses one. Both cases
/// are the kernel's own equations, so nothing about division is assumed.
pub fn divmod_total() -> Result<Thm, Error> {
    let a = Expr::var("a");
    let m = Expr::var("m");
    let k = Expr::Succ(Box::new(m.clone()));
    let zero = Expr::lit(0);
    let p = total_at(&a, &k);

    // a = 0: quotient 0, remainder 0, and the whole divisor is room.
    let base = {
        let eq = chain(&[
            sym(&zero_mul_ax(&k)?)?,                         // 0 = 0*k
            sym(&add_zero_at(&(zero.clone() * k.clone()))?)?, // 0*k = 0*k + 0
        ])?;
        let dm = divmod_intro(&zero, &k, &zero, &zero, &m, &eq, &one_plus(&m)?)?;
        wrap(&zero, &k, &zero, &zero, &m, &dm)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let sa = Expr::Succ(Box::new(a.clone()));
        let goal = total_at(&sa, &k);
        let (q0, r0, w0) = (Expr::var("q0"), Expr::var("r0"), Expr::var("w0"));
        let sr0 = Expr::Succ(Box::new(r0.clone()));
        let qk = q0.clone() * k.clone();

        // the hypothesis, opened one existential at a time
        let over_w = Prop::Exists(
            "r".to_string(),
            Box::new(Prop::Exists(
                "q".to_string(),
                Box::new(Prop::DivMod(a.clone(), k.clone(), Expr::var("q"), Expr::var("r"), w0.clone())),
            )),
        );
        let over_r = Prop::Exists(
            "q".to_string(),
            Box::new(Prop::DivMod(a.clone(), k.clone(), Expr::var("q"), r0.clone(), w0.clone())),
        );

        let inner = {
            let hq = assume(Prop::DivMod(a.clone(), k.clone(), q0.clone(), r0.clone(), w0.clone()))?;
            // S(a) = q0*k + S(r0), one successor further than the hypothesis
            let forward = chain(&[
                succ_congr(&divmod_eq(&hq)?)?,   // S(a) = S(q0*k + r0)
                sym(&add_succ_at(&qk, &r0)?)?,   // S(q0*k + r0) = q0*k + S(r0)
            ])?;

            let split = all_elim(&zero_or_succ_all()?, &w0)?;
            let no_room = Prop::Eq(w0.clone(), zero.clone());
            let some_room = Prop::Exists(
                "j".to_string(),
                Box::new(Prop::Eq(w0.clone(), Expr::Succ(Box::new(Expr::var("j"))))),
            );

            // the room is zero: the remainder is the last one, so the quotient
            // goes up by one and the remainder starts again at zero.
            let zero_case = {
                let hz = assume(no_room.clone())?;
                let sr0_is_k = chain(&[
                    sym(&add_zero_at(&sr0)?)?,                  // S(r0) = S(r0) + 0
                    sym(&add_congr(&refl(&sr0)?, &hz)?)?,       // S(r0) + 0 = S(r0) + w0
                    divmod_lt(&hq)?,                            // S(r0) + w0 = k
                ])?;
                let sq0 = Expr::Succ(Box::new(q0.clone()));
                let eq = chain(&[
                    succ_congr(&divmod_eq(&hq)?)?,                    // S(a) = S(q0*k + r0)
                    sym(&add_succ_at(&qk, &r0)?)?,                    // = q0*k + S(r0)
                    add_congr(&refl(&qk)?, &sr0_is_k)?,               // = q0*k + k
                    add_comm_at(&qk, &k)?,                            // = k + q0*k
                    sym(&succ_mul_ax(&q0, &k)?)?,                     // = S(q0)*k
                    sym(&add_zero_at(&(sq0.clone() * k.clone()))?)?,   // = S(q0)*k + 0
                ])?;
                let dm = divmod_intro(&sa, &k, &sq0, &zero, &m, &eq, &one_plus(&m)?)?;
                imp_intro(&no_room, &wrap(&sa, &k, &sq0, &zero, &m, &dm)?)?
            };

            // the room is a successor: the remainder takes one step and the
            // room loses one, so the quotient stays.
            let succ_case = {
                let hj_exists = assume(some_room.clone())?;
                let j = Expr::var("j");
                let branch = {
                    let hj = assume(Prop::Eq(w0.clone(), Expr::Succ(Box::new(j.clone()))))?;
                    let sr0_sj = chain(&[
                        sym(&add_congr(&refl(&sr0)?, &hj)?)?, // S(r0) + S(j) = S(r0) + w0
                        divmod_lt(&hq)?,                      // S(r0) + w0 = k
                    ])?;
                    let lt = chain(&[
                        succ_add_ax(&sr0, &j)?,        // S(S(r0)) + j = S(S(r0) + j)
                        sym(&add_succ_at(&sr0, &j)?)?, // S(S(r0) + j) = S(r0) + S(j)
                        sr0_sj,                        // = k
                    ])?;
                    let dm = divmod_intro(&sa, &k, &q0, &sr0, &j, &forward, &lt)?;
                    wrap(&sa, &k, &q0, &sr0, &j, &dm)?
                };
                let done = exists_elim(&hj_exists, "j", &branch)?;
                imp_intro(&some_room, &done)?
            };

            or_elim(&split, &zero_case, &succ_case)?
        };

        // each existential is opened by assuming the proposition it states and
        // eliminating at a fresh name, innermost first, so that the assumption
        // the next elimination has to discharge is the one it made.
        let after_q = {
            let hq = assume(over_r.clone())?;
            exists_elim(&hq, "q0", &inner)?
        };
        let after_r = {
            let hr = assume(over_w.clone())?;
            exists_elim(&hr, "r0", &after_q)?
        };
        let t = exists_elim(&ih, "w0", &after_r)?;
        debug_assert_eq!(*t.concl(), goal, "the step proves the goal it was asked for");
        t
    };

    let t = induction("a", &p, &base, &step)?;
    all_intro("m", &t)
}

/// The theorems about division, in the order a reader wants them.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    // `divmod_identity` is first: it is the one division every caller can name.
    let (a, q, r, w) = (
        Expr::var("a"),
        Expr::var("q"),
        Expr::var("r"),
        Expr::var("w"),
    );
    let two = Expr::lit(2);
    let dm = assume(Prop::DivMod(a.clone(), two.clone(), q.clone(), r.clone(), w.clone()))?;
    let kd = Expr::var("kd");
    let dm_any = assume(Prop::DivMod(
        a.clone(),
        kd.clone(),
        q.clone(),
        r.clone(),
        w.clone(),
    ))?;
    let x = Expr::var("x");
    let y = Expr::var("y");
    let k = Expr::var("k");
    let h = assume(Prop::Le(x.clone(), y.clone(), k))?;
    let (dw, dh, rw, rh) = (
        Expr::var("w"),
        Expr::var("h"),
        Expr::var("rw"),
        Expr::var("rh"),
    );
    let pictures = Expr::var("pictures");
    let budget = Expr::var("budget");
    let (qw, qh) = (Expr::var("qw"), Expr::var("qh"));
    let whole = (dw.clone() * dh.clone())
        + (Expr::lit(2) * ((qw.clone() + rw.clone()) * (qh.clone() + rh.clone())));
    let guard = assume(Prop::Le(pictures.clone() * whole, budget.clone(), Expr::var("rest")))?;
    let per = Expr::lit(384) * (Expr::var("A") * Expr::var("B"));
    let one_le = assume(Prop::Le(Expr::lit(1), pictures.clone(), Expr::var("kp")))?;
    let budget_guard = assume(Prop::Le(
        pictures.clone() * per.clone(),
        budget,
        Expr::var("kp2"),
    ))?;
    let (w16, a16) = (Expr::var("w"), Expr::var("A"));
    let (u16, d16) = (Expr::var("u"), Expr::var("d"));
    let h16 = assume(Prop::Ceil(
        w16.clone(),
        Expr::lit(16),
        a16.clone(),
        Expr::lit(15),
        u16,
        d16,
    ))?;
    let (ca, cc) = (Expr::var("a"), Expr::var("c"));
    let (u2, d2) = (Expr::var("u2"), Expr::var("d2"));
    let h2 = assume(Prop::Ceil(
        ca.clone(),
        Expr::lit(2),
        cc.clone(),
        Expr::lit(1),
        u2,
        d2,
    ))?;
    Ok(vec![
        ("divmod_identity", divmod_identity()?),
        ("divmod_total", divmod_total()?),
        ("le_add_right", le_add_right(&x, &Expr::var("c"))?),
        ("aligned16_stride", ceil_up(&h16)?),
        ("aligned16_least", ceil_down(&h16)?),
        ("ceil_two_costs_one", ceil_down(&h2)?),
        ("ceil_two_covers", ceil_up(&h2)?),
        ("mul_one", mul_one(&x)?),
        ("mul_le_right", mul_le_right(&h, &Expr::var("c"))?),
        (
            "picture_fits_budget",
            picture_fits_budget(&per, &one_le, &budget_guard)?,
        ),
        (
            "luma_fits_budget",
            luma_fits_budget(&dw, &dh, &qw, &rw, &qh, &rh, &pictures, &guard)?,
        ),
        ("add_le_left", add_le_left(&h, &Expr::var("c"))?),
        ("remainder_le_divisor", remainder_le_divisor(&dm_any)?),
        ("quotient_le_dividend", quotient_le_dividend(&dm)?),
        ("remainder_under_two", remainder_under_two(&dm)?),
        ("remainder_le_one", remainder_le_one(&dm)?),
        ("ceil_costs_one", ceil_costs_one(&dm)?),
        (
            "ceil_by_eight_exists",
            crate::tiff::ceil_by_eight_exists()?,
        ),
    ])
}

// The declarations below use this: the import sits with them so that adding
// a cell moves no theorem down a line.
use crate::cells::{cell, test, theorem};

// ---------------------------------------------------------------------------
// The cells of the `divmod` row: this is the module that defines division with remainder.
//
// One `cell!` per column, in the order the matrix prints them. A pull request
// that proves something about `divmod` edits this block and no other file, which
// is the point: the matrix was one tsv that every theorem pull request edited.
// `cargo xtask matrix --check` refuses a cell declared twice, a malformed one,
// and one the generated page does not carry.
// ---------------------------------------------------------------------------

cell! {
    row: "divmod",
    column: "commutative",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "`DivMod(a, k, q, r, w)` is a 5-ary relation whose two naturals have different roles, dividend and divisor; swapping them is a different division, not the same law",
}

cell! {
    row: "divmod",
    column: "associative",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "there is no nested division to associate: the relation fixes one divisor",
}

cell! {
    row: "divmod",
    column: "distributive-left",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "divmod",
    column: "distributive-right",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "divmod",
    column: "identity",
    state: "proved",
    evidence: [theorem("divmod_identity", "divmod.rs", 172, "8a961b7832fdd3d8"), test("crates/burhan/tests/proofs.rs::dividing_by_one_keeps_the_number"), test("crates/burhan/tests/bounds.rs::dpb_the_long_term_index_is_carried_whole_by_the_i32_it_is_stored_in")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "divmod",
    column: "cancellation",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "cancellation presupposes a function from (a, k) to a quotient; `DivMod` is a relation, so there is no `a/k` to cancel on",
}

cell! {
    row: "divmod",
    column: "monotone",
    state: "proved",
    evidence: [theorem("remainder_le_divisor", "divmod.rs", 39, "4af8bc7218e8d5bd"), theorem("quotient_le_dividend", "divmod.rs", 47, "748a1b2c4c5b2864")],
    risk: "-",
    shape: "-",
    note: "two monotonicities: the remainder against the divisor, the quotient against the dividend",
}

cell! {
    row: "divmod",
    column: "total",
    state: "proved",
    evidence: [theorem("divmod_total", "divmod.rs", 255, "6f29cd57bb0edd47"), test("crates/burhan/tests/proofs.rs::division_is_total")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "divmod",
    column: "distinct",
    state: "proved",
    evidence: [theorem("remainder_under_two", "divmod.rs", 56, "91a4d631c7e397aa")],
    risk: "-",
    shape: "-",
    note: "the divisor is the literal 2; there is no lemma for a general divisor",
}

cell! {
    row: "divmod",
    column: "injective",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "same: injectivity presupposes the function the relation does not give",
}

cell! {
    row: "divmod",
    column: "transport",
    state: "proved",
    evidence: [theorem("divmod_congr_left", "divmod.rs", 60, "f8e667ea199ea080"), theorem("divmod_congr_divisor", "divmod.rs", 79, "65a37006459a9548"), test("crates/burhan/tests/proofs.rs::a_dividend_that_changed_by_an_equation_keeps_its_division")],
    risk: "-",
    shape: "-",
    note: "the dividend's transport and the divisor's, both derived from `divmod_intro` and the two equations a division carries; `Ceil` still has none, and it cannot have one from a `Ceil` theorem alone because the theorem does not carry the `S(e) = k` premise `ceil_intro` checks",
}
