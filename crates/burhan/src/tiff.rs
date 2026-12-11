//! The arithmetic a TIFF strip is sized by.
//!
//! A strip's byte count is `ceil(width * samples * bits / 8) * rows`, and the
//! field that holds it is a 32-bit one. The harness rows for TIFF state that
//! computation, so it is a claim here rather than a comment: a ceiling by eight
//! exists for every input, and a count under a stated bound below the field's
//! maximum is carried by the field whole.
//!
//! The second half is `machine::prove_len_is_exact`, which already proves it at
//! any width. What is new is the first: the ceiling, because that is where the
//! reader does arithmetic the kernel had no lemma for.

use crate::kernel::*;
use crate::peano::*;
use crate::total::zero_or_succ_all;

/// The divisor, written the way `divmod_total` states it: `S(7)`.
///
/// `succ_lit` is the equation between this and the numeral eight; it is not
/// applied here because rewriting a divisor inside a `DivMod` would need a
/// congruence rule the kernel does not have.
fn divisor() -> Expr {
    Expr::Succ(Box::new(Expr::lit(7)))
}

fn zero() -> Expr {
    Expr::lit(0)
}

fn seven() -> Expr {
    Expr::lit(7)
}

/// `Ceil(n, S(7), c, 7, u, d)` for the ceiling `c`, from the division the caller
/// already holds.
///
/// The case where the remainder is zero: the quotient is already the multiple.
///
/// `n = q*k` then, so `n + 0 = q*k` and `q*k + 7 = n + 7`, and the slack is the
/// whole seven the divisor allows.
fn zero_remainder_ceiling(
    n: &Expr,
    k: &Expr,
    q: &Expr,
    r: &Expr,
    hdm: &Thm,
) -> Result<Thm, Error> {
    let hr = assume(Prop::Eq(r.clone(), zero()))?;
    let qk = q.clone() * k.clone();
    // n = q*k, because the remainder is zero.
    let n_is_qk = chain(&[
        divmod_eq(hdm)?,                    // n = q*k + r
        add_congr(&refl(&qk)?, &hr)?,       // = q*k + 0
        add_zero_at(&qk)?,                  // = q*k
    ])?;
    // n + 0 = q*k, so the multiple covers the count.
    let up = le_intro(n, &qk, &zero(), &chain(&[add_zero_at(n)?, n_is_qk.clone()])?)?;
    // q*k + 7 = n + 7, so the multiple is inside the slack.
    let down = le_intro(
        &qk,
        &(n.clone() + seven()),
        &seven(),
        &add_congr(&sym(&n_is_qk)?, &refl(&seven())?)?,
    )?;
    // The gap is one less than the divisor, and the divisor is `S(7)`: the
    // equation the rule asks for is `S(7) = S(7)`, which is `refl`.
    let ek = refl(&Expr::Succ(Box::new(seven())))?;
    let ceil = ceil_intro(n, k, q, &seven(), &up, &down, &ek)?;
    let over_d = Prop::Ceil(n.clone(), k.clone(), q.clone(), seven(), zero(), Expr::var("d"));
    let t = exists_intro(&over_d, "d", &seven(), &ceil)?;
    let over_u = Prop::Exists(
        "d".to_string(),
        Box::new(Prop::Ceil(n.clone(), k.clone(), q.clone(), seven(), Expr::var("u"), Expr::var("d"))),
    );
    let t = exists_intro(&over_u, "u", &zero(), &t)?;
    let over_c = Prop::Exists(
        "u".to_string(),
        Box::new(Prop::Exists(
            "d".to_string(),
            Box::new(Prop::Ceil(n.clone(), k.clone(), Expr::var("c"), seven(), Expr::var("u"), Expr::var("d"))),
        )),
    );
    let t = exists_intro(&over_c, "c", q, &t)?;
    imp_intro(&Prop::Eq(r.clone(), zero()), &t)
}

/// The case where the remainder is a successor: the quotient takes one more.
///
/// `r = S(j)`, so `n = q*k + S(j)` and `S(j) + w = 7`. The ceiling is `S(q)`,
/// it covers `n` by the room `S(w)` it has left, and the slack it leaves is `j`.
fn successor_remainder_ceiling(
    n: &Expr,
    k: &Expr,
    q: &Expr,
    r: &Expr,
    w: &Expr,
    hdm: &Thm,
    some_remainder: &Thm,
) -> Result<Thm, Error> {
    let j = Expr::var("j");
    let sj = Expr::Succ(Box::new(j.clone()));
    let sw = Expr::Succ(Box::new(w.clone()));
    let qk = q.clone() * k.clone();
    let sq = Expr::Succ(Box::new(q.clone()));

    let hj = assume(Prop::Eq(r.clone(), sj.clone()))?;
    // n = q*k + S(j)
    let n_is = chain(&[
        divmod_eq(hdm)?,                 // n = q*k + r
        add_congr(&refl(&qk)?, &hj)?,    // = q*k + S(j)
    ])?;
    // S(j) + w = 7: the division leaves that much room under S(7).
    let lt = divmod_lt(hdm)?;            // S(r) + w = k
    let sr_is_ssj = succ_congr(&hj)?;    // S(r) = S(S(j))
    let s_sj_w = chain(&[
        sym(&add_congr(&sr_is_ssj, &refl(w)?)?)?, // S(S(j)) + w = S(r) + w
        lt,                                        // = k
    ])?;
    // `succ_inj` reads `S(a) = S(c)`, so the sum is moved inside the successor
    // first: `S(S(j)) + w` is `S(S(j) + w)` by the axiom.
    let inside_succ = chain(&[
        sym(&succ_add_ax(&sj, w)?)?,      // S(S(j) + w) = S(S(j)) + w
        s_sj_w,                            // = S(7)
    ])?;
    let j_w_is_seven = succ_inj(&inside_succ)?; // S(j) + w = 7
    // S(j) + w = S(6), so j + w = 6 and S(w) + j = 7.
    let sj_w_is_s6 = chain(&[j_w_is_seven.clone(), sym(&succ_lit(6)?)?])?; // S(j) + w = S(6)
    let inside_succ2 = chain(&[
        sym(&succ_add_ax(&j, w)?)?,       // S(j + w) = S(j) + w
        sj_w_is_s6,                        // = S(6)
    ])?;
    let j_w_is_six = succ_inj(&inside_succ2)?; // j + w = 6
    let sw_j_is_seven = chain(&[
        add_comm_at(&sw, &j)?,                    // S(w) + j = j + S(w)
        add_succ_at(&j, w)?,                     // = S(j + w)
        succ_congr(&j_w_is_six)?,                 // = S(6)
        succ_lit(6)?,                             // = 7
    ])?;
    // n + S(w) = S(q)*k
    let up = chain(&[
        add_congr(&n_is, &refl(&sw)?)?,                 // n + S(w) = (q*k + S(j)) + S(w)
        add_succ_at(&(qk.clone() + sj.clone()), w)?,    // = S((q*k + S(j)) + w)
        succ_congr(&chain(&[
            add_assoc_at(&qk, &sj, w)?,                 // (q*k + S(j)) + w = q*k + (S(j) + w)
            add_congr(&refl(&qk)?, &j_w_is_seven)?,     // = q*k + 7
        ])?)?,                                          // S(...) = S(q*k + 7)
        sym(&add_succ_at(&qk, &seven())?)?,             // = q*k + S(7), and S(7) is k
        add_comm_at(&qk, k)?,                          // = k + q*k
        sym(&succ_mul_ax(q, k)?)?,                      // = S(q)*k
    ])?;
    let up = le_intro(n, &(sq.clone() * k.clone()), &sw, &up)?;
    // S(q)*k + j = n + 7, so the multiple is inside the slack.
    let covered = le_elim(&up)?;                                       // n + S(w) = S(q)*k
    let down = chain(&[
        add_congr(&sym(&covered)?, &refl(&j)?)?,                        // S(q)*k + j = (n + S(w)) + j
        add_assoc_at(n, &sw, &j)?,                                     // = n + (S(w) + j)
        add_congr(&refl(n)?, &sw_j_is_seven)?,                         // = n + 7
    ])?;
    let down = le_intro(&(sq.clone() * k.clone()), &(n.clone() + seven()), &j, &down)?;
    let ek = refl(&Expr::Succ(Box::new(seven())))?;
    let ceil = ceil_intro(n, k, &sq, &seven(), &up, &down, &ek)?;
    let over_d = Prop::Ceil(n.clone(), k.clone(), sq.clone(), seven(), sw.clone(), Expr::var("d"));
    let t = exists_intro(&over_d, "d", &j, &ceil)?;
    let over_u = Prop::Exists(
        "d".to_string(),
        Box::new(Prop::Ceil(n.clone(), k.clone(), sq.clone(), seven(), Expr::var("u"), Expr::var("d"))),
    );
    let t = exists_intro(&over_u, "u", &sw, &t)?;
    let over_c = Prop::Exists(
        "u".to_string(),
        Box::new(Prop::Exists(
            "d".to_string(),
            Box::new(Prop::Ceil(n.clone(), k.clone(), Expr::var("c"), seven(), Expr::var("u"), Expr::var("d"))),
        )),
    );
    let t = exists_intro(&over_c, "c", &sq, &t)?;
    // The branch keeps the assumption outstanding: `exists_elim` is the rule
    // that discharges it, so wrapping it in `imp_intro` first hides it.
    exists_elim(some_remainder, "j", &t)
}

/// `forall n. exists c u d. Ceil(n, S(7), c, 7, u, d)`: the ceiling by eight
/// exists for every count of bits.
pub fn ceil_by_eight_exists() -> Result<Thm, Error> {
    let n = Expr::var("n");
    let k = divisor();
    let (q, r, w) = (Expr::var("q"), Expr::var("r"), Expr::var("w"));

    let hdm = assume(Prop::DivMod(n.clone(), k.clone(), q.clone(), r.clone(), w.clone()))?;

    // The remainder decides the ceiling: zero keeps the quotient, a successor
    // takes one more.
    let split = all_elim(&zero_or_succ_all()?, &r)?;
    let zero_case = zero_remainder_ceiling(&n, &k, &q, &r, &hdm)?;
    let some_prop = Prop::Exists(
        "j".to_string(),
        Box::new(Prop::Eq(r.clone(), Expr::Succ(Box::new(Expr::var("j"))))),
    );
    let some_remainder = assume(some_prop.clone())?;
    let succ_case = successor_remainder_ceiling(&n, &k, &q, &r, &w, &hdm, &some_remainder)?;
    // `or_elim` wants each branch as an implication from its own disjunct.
    let succ_case = imp_intro(&some_prop, &succ_case)?;
    let both = or_elim(&split, &zero_case, &succ_case)?;
    // The division is a hypothesis, the way every lemma in `divmod` takes it:
    // the caller already holds one, and this says what its ceiling is.
    let t = imp_intro(&Prop::DivMod(n.clone(), k.clone(), q.clone(), r.clone(), w.clone()), &both)?;
    let t = all_intro("w", &t)?;
    let t = all_intro("r", &t)?;
    let t = all_intro("q", &t)?;
    all_intro("n", &t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole claim, run through the kernel: for every count of bits, and
    /// for every division of it by eight, a ceiling exists and the theorem is
    /// closed.
    #[test]
    fn every_count_of_bits_has_a_ceiling_by_eight() -> Result<(), Error> {
        let t = ceil_by_eight_exists()?;
        assert_eq!(t.hyps().len(), 0, "the claim is closed");
        // `forall n. forall q r w. DivMod(n, S(7), q, r, w) -> exists c u d. Ceil(...)`
        let mut p = t.concl();
        for want in ["n", "q", "r", "w"] {
            match p {
                Prop::All(name, body) => {
                    assert_eq!(name, want, "the binders come out in the order the claim states");
                    p = body;
                }
                other => panic!("the claim stops being quantified at {want}: {other:?}"),
            }
        }
        match p {
            Prop::Imp(ante, goal) => {
                assert!(
                    matches!(**ante, Prop::DivMod(_, _, _, _, _)),
                    "the hypothesis is the division the caller holds"
                );
                assert!(matches!(**goal, Prop::Exists(_, _)), "the ceiling is existential");
            }
            other => panic!("the claim is not conditional on a division: {other:?}"),
        }
        Ok(())
    }

    /// The zero-remainder case, on a division the kernel checks: `0 = 0*8 + 0`
    /// with `S(0) + 7 = 8`, so the ceiling of zero bits is zero bytes.
    #[test]
    fn a_count_with_no_remainder_is_its_own_ceiling() -> Result<(), Error> {
        let k = divisor();
        let n = zero();
        let q = zero();
        let r = zero();
        let eq = chain(&[
            sym(&zero_mul_ax(&k)?)?,
            sym(&add_zero_at(&(zero() * k.clone()))?)?,
        ])?;
        let lt = chain(&[
            succ_add_ax(&zero(), &seven())?,
            succ_congr(&zero_add_ax(&seven())?)?,
        ])?;
        let hdm = divmod_intro(&n, &k, &q, &r, &seven(), &eq, &lt)?;
        let t = zero_remainder_ceiling(&n, &k, &q, &r, &hdm)?;
        assert_eq!(t.hyps().len(), 0, "the case discharges its hypothesis");
        match t.concl() {
            Prop::Imp(ante, _) => assert_eq!(
                **ante,
                Prop::Eq(zero(), zero()),
                "the case is stated about a zero remainder"
            ),
            other => panic!("the case is not an implication: {other:?}"),
        }
        Ok(())
    }
}
