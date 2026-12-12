//! A power is a function of its base and its exponent.
//!
//! `Pow(a, b, c)` says `a ^ b = c`, and the two inversion rules let a proof open
//! one. What they do not give for free is that `c` is the only value that fits:
//! that is a theorem here, by induction on the exponent, and it is the theorem a
//! cycle argument needs when it writes `2 ^ c` on one side and `3 ^ a` on the
//! other and has to know each side means one number.

use crate::at;
use crate::close;
use crate::kernel::*;
use crate::peano::{
    add_assoc_at, add_comm_at, add_succ_at, add_zero_at, chain, mul_assoc_at, mul_succ_at, mul_zero_at,
};

/// `Pow(a, S(0), a)`: the first power of a base is the base.
///
/// `pow_zero` gives `Pow(a, 0, 1)`, and `pow_succ` needs one more thing: the
/// product of the value so far with the base. That product is `1 * a`, which is
/// `a` by `mul_comm` and `mul_one`. No induction: the exponent is one numeral.
pub fn pow_identity(a: &Expr) -> Result<Thm, Error> {
    let one = Expr::lit(1);
    let zero = pow_zero(a)?; // Pow(a, 0, 1)
    let one_times_a = crate::peano::chain(&[
        crate::peano::mul_comm_at(&one, a)?, // 1 * a = a * 1
        crate::divmod::mul_one(a)?,           // a * 1 = a
    ])?;
    pow_succ(&zero, &one_times_a)
}

/// `forall b c c'. (Pow(a, b, c) -> (Pow(a, b, c') -> c = c'))`.
pub fn pow_unique(a: &Expr) -> Result<Thm, Error> {
    let b = Expr::var("b");
    let p = statement(a, &b);

    let base = {
        let at_zero = Prop::Pow(a.clone(), Expr::Lit(0), Expr::var("c"));
        let h1 = assume(at_zero.clone())?;
        let h2 = assume(Prop::Pow(a.clone(), Expr::Lit(0), Expr::var("__c")))?;
        let one = pow_zero_inv(&h1)?; // c = 1
        let one_again = sym(&pow_zero_inv(&h2)?)?; // 1 = __c
        let same = trans(&one, &one_again)?; // c = __c
        let t = imp_intro(&Prop::Pow(a.clone(), Expr::Lit(0), Expr::var("__c")), &same)?;
        let t = imp_intro(&at_zero, &t)?;
        all_intro("c", &all_intro("__c", &t)?)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let exponent = Expr::Succ(Box::new(b.clone()));
        let c = Expr::var("c");
        let other = Expr::var("__c");
        let first = Expr::var("__d1");
        let second = Expr::var("__d2");

        let h1 = assume(Prop::Pow(a.clone(), exponent.clone(), c.clone()))?;
        let h2 = assume(Prop::Pow(a.clone(), exponent.clone(), other.clone()))?;
        let opened1 = pow_succ_inv(&h1)?;
        let assumed1 = assumed_body(&opened1, "__d1")?;
        let branch1 = {
            let and1 = assume(assumed1.clone())?;
            let pow1 = and_elim_left(&and1)?; // Pow(a, b, __d1)
            let mul1 = and_elim_right(&and1)?; // __d1 * a = c

            let opened2 = pow_succ_inv(&h2)?;
            let assumed2 = assumed_body(&opened2, "__d2")?;
            let branch2 = {
                let and2 = assume(assumed2.clone())?;
                let pow2 = and_elim_left(&and2)?; // Pow(a, b, __d2)
                let mul2 = and_elim_right(&and2)?; // __d2 * a = __c

                // The induction hypothesis at the two exponents below.
                let ih1 = all_elim(&ih, &first)?;
                let ih2 = all_elim(&ih1, &second)?;
                let exponents_equal = imp_elim(&imp_elim(&ih2, &pow1)?, &pow2)?; // __d1 = __d2
                let products_equal = mul_congr(&exponents_equal, &refl(a)?)?; // __d1*a = __d2*a

                // c = __d1*a = __d2*a = __c
                let left = sym(&mul1)?;
                let same = trans(&trans(&left, &products_equal)?, &mul2)?; // c = __c
                exists_elim(&opened2, "__d2", &same)?
            };
            exists_elim(&opened1, "__d1", &branch2)?
        };

        let t = imp_intro(&Prop::Pow(a.clone(), exponent.clone(), other), &branch1)?;
        let t = imp_intro(&Prop::Pow(a.clone(), exponent.clone(), c), &t)?;
        all_intro("c", &all_intro("__c", &t)?)?
    };

    induction("b", &p, &base, &step)
}

/// The statement `forall c c'. (Pow(a, b, c) -> (Pow(a, b, c') -> c = c'))`.
fn statement(a: &Expr, b: &Expr) -> Prop {
    let c = Expr::var("c");
    let other = Expr::var("__c");
    Prop::All(
        "c".to_string(),
        Box::new(Prop::All(
            "__c".to_string(),
            Box::new(Prop::Imp(
                Box::new(Prop::Pow(a.clone(), b.clone(), c.clone())),
                Box::new(Prop::Imp(
                    Box::new(Prop::Pow(a.clone(), b.clone(), other.clone())),
                    Box::new(Prop::Eq(c, other)),
                )),
            )),
        )),
    )
}

/// What a branch of `exists_elim` assumes: the body of the existential at the
/// name the branch invents.
fn assumed_body(t: &Thm, fresh: &str) -> Result<Prop, Error> {
    match t.concl() {
        Prop::Exists(name, body) => subst(body, name, &Expr::var(fresh)),
        _ => Err(Error::Shape("pow: expected an existential")),
    }
}

/// `a ^ b = c` at concrete numerals, by stepping the exponent `b` times.
///
/// This is the shape a real site needs: `2 ^ c` with `c` written down. The
/// kernel checks every step through `pow_zero` and `pow_succ`, and the products
/// are `eval_lit`, so nothing here is arithmetic the checker did not do.
pub fn pow_at(a: u128, b: u128) -> Result<Thm, Error> {
    let mut value: u128 = 1;
    let mut t = pow_zero(&Expr::lit(a))?; // a ^ 0 = 1
    for _ in 0..b {
        let next = value
            .checked_mul(a)
            .ok_or(Error::Numeral("pow_at: the value exceeds u128, refused"))?;
        let product = eval_lit(Op::Mul, value, a)?; // value * a = next
        value = next;
        t = pow_succ(&t, &product)?;
    }
    Ok(t)
}

/// The theorems about powers that are stated at a base, in the order a reader
/// wants them.
///
/// `pow_unique` takes the base as an argument, so it has no statement with no
/// arguments and no report rebuilt it until the coverage gate found the gap.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    Ok(vec![
        ("pow_unique", pow_unique(&Expr::var("a"))?),
        ("pow_add_all", pow_add_all()?),
        ("mask_is_the_fields_top", crate::bits::mask_is_the_fields_top(8)?),
        ("shift_entry_is_a_bit", crate::bits::shift_entry_is_a_bit(9)?),
        (
            "two_positions_are_two_bits",
            crate::bits::two_positions_are_two_bits(1, 9)?,
        ),
    ])
}

/// `forall a p x. forall q y. Pow(a, p, x) -> Pow(a, q, y) -> Pow(a, p + q, x*y)`.
///
/// The exponents add and the values multiply. Induction on the second exponent:
/// at zero the value is one, so `x*1` is `x` and `p + 0` is `p`; at a successor
/// the power rule hands back `q` and `y'` with `y'*a = y`, the hypothesis gives
/// `x*y'`, and one more `pow_succ` multiplies by `a` on the right, which is
/// exactly `x*y` because multiplication associates.
///
/// The binders are `__`-prefixed because this lemma is applied at arbitrary
/// terms: a caller whose term is named `p` cannot be handed a theorem whose
/// binder is also `p`, since `subst` refuses that rather than renaming.
pub fn pow_add_all() -> Result<Thm, Error> {
    let (a, p_, x) = (Expr::var("__pa"), Expr::var("__pp"), Expr::var("__px"));
    let (q, y) = (Expr::var("__pq"), Expr::var("__py"));
    let hx = Prop::Pow(a.clone(), p_.clone(), x.clone());
    let at = |n: &Expr| {
        Prop::All(
            "__py".to_string(),
            Box::new(Prop::Imp(
                Box::new(hx.clone()),
                Box::new(Prop::Imp(
                    Box::new(Prop::Pow(a.clone(), n.clone(), y.clone())),
                    Box::new(Prop::Pow(
                        a.clone(),
                        p_.clone() + n.clone(),
                        x.clone() * y.clone(),
                    )),
                )),
            )),
        )
    };
    let p = at(&q);

    // q = 0: the value is one, so `x*1` is `x`, and `p + 0` is `p`.
    let base = {
        let h1 = assume(hx.clone())?;
        let h2 = assume(Prop::Pow(a.clone(), Expr::lit(0), y.clone()))?;
        let y_is_one = crate::kernel::pow_zero_inv(&h2)?; // y = 1
        let one = Expr::lit(1);
        let t = pow_congr(&sym(&add_zero_at(&p_)?)?, &h1)?; // Pow(a, p+0, x)
        let t = pow_congr(&sym(&crate::divmod::mul_one(&x)?)?, &t)?; // Pow(a, p+0, x*1)
        let t = pow_congr(&sym(&y_is_one)?, &t)?; // Pow(a, p+0, x*y)
        let t = imp_intro(&Prop::Pow(a.clone(), Expr::lit(0), y.clone()), &t)?;
        let t = imp_intro(&hx, &t)?;
        let _ = one;
        all_intro("__py", &t)?
    };

    // q = S(q): the power rule hands back the previous value, and one more
    // `pow_succ` puts the base back on the right.
    let step = {
        let ih = assume(p.clone())?;
        let sq = Expr::Succ(Box::new(q.clone()));
        let h1 = assume(hx.clone())?;
        let h2 = assume(Prop::Pow(a.clone(), sq.clone(), y.clone()))?;
        let d0 = Expr::var("d0");
        let body = {
            let both = assume(Prop::And(
                Box::new(Prop::Pow(a.clone(), q.clone(), d0.clone())),
                Box::new(Prop::Eq(d0.clone() * a.clone(), y.clone())),
            ))?;
            let older = crate::kernel::and_elim_left(&both)?; // Pow(a, q, d0)
            let product = crate::kernel::and_elim_right(&both)?; // d0*a = y
            let ih_at = all_elim(&ih, &d0)?; // the hypothesis at the value the rule handed back
            let at_d0 = imp_elim(&imp_elim(&ih_at, &h1)?, &older)?; // Pow(a, p+q, x*d0)
            let times_a = chain(&[
                mul_assoc_at(&x, &d0, &a)?,           // (x*d0)*a = x*(d0*a)
                mul_congr(&refl(&x)?, &product)?,     // x*(d0*a) = x*y
            ])?;
            let up = pow_succ(&at_d0, &times_a)?; // Pow(a, S(p+q), x*y)
            pow_congr(&sym(&add_succ_at(&p_, &q)?)?, &up)? // Pow(a, p+S(q), x*y)
        };
        // the existential is opened first, so that `h2` itself is in the
        // hypotheses the arrows below discharge
        let opened = crate::kernel::exists_elim(&crate::kernel::pow_succ_inv(&h2)?, "d0", &body)?;
        let t = imp_intro(&Prop::Pow(a.clone(), sq.clone(), y.clone()), &opened)?;
        let t = imp_intro(&hx, &t)?;
        all_intro("__py", &t)?
    };

    // `p` already binds `__py`, so the induction leaves it in place
    let t = induction("__pq", &p, &base, &step)?;
    close!(t, "__px", "__pp", "__pa")
}

/// `Pow(a, p, x)` and `Pow(a, q, y)`  |-  `Pow(a, p + q, x*y)`.
pub fn pow_add_at(a: &Expr, p: &Expr, x: &Expr, q: &Expr, y: &Expr) -> Result<Thm, Error> {
    at!(pow_add_all()?, a, p, x, q, y)
}

/// `forall a m b. forall n c. Pow(a, m, b) -> Pow(b, n, c) -> Pow(a, m*n, c)`.
///
/// `(a^m)^n = a^(m*n)`, stated as the composition of relations it has to be:
/// the kernel has no power term, so a power is `Pow(a, b, c)` and never a term
/// inside an equation.
///
/// Induction on the outer exponent. At zero the inner power is one and `m*0` is
/// zero. At a successor the power rule gives `Pow(b, n, d)` with `d*b = c`, the
/// hypothesis gives `a^(m*n) = d`, `pow_add` multiplies the exponents and the
/// values, and `m*n + m` is `m*S(n)`.
pub fn pow_associative() -> Result<Thm, Error> {
    let (a, m, b) = (Expr::var("a"), Expr::var("m"), Expr::var("b"));
    let (n, c) = (Expr::var("n"), Expr::var("c"));
    let outer = Prop::Pow(a.clone(), m.clone(), b.clone());
    let at = |e: &Expr| {
        Prop::All(
            "c".to_string(),
            Box::new(Prop::Imp(
                Box::new(outer.clone()),
                Box::new(Prop::Imp(
                    Box::new(Prop::Pow(b.clone(), e.clone(), c.clone())),
                    Box::new(Prop::Pow(
                        a.clone(),
                        m.clone() * e.clone(),
                        c.clone(),
                    )),
                )),
            )),
        )
    };
    let p = at(&n);

    let base = {
        let h1 = assume(outer.clone())?;
        let h2 = assume(Prop::Pow(b.clone(), Expr::lit(0), c.clone()))?;
        let c_is_one = crate::kernel::pow_zero_inv(&h2)?; // c = 1
        let t = pow_zero(&a)?; // Pow(a, 0, 1)
        let t = pow_congr(&sym(&mul_zero_at(&m)?)?, &t)?; // Pow(a, m*0, 1)
        let t = pow_congr(&sym(&c_is_one)?, &t)?; // Pow(a, m*0, c)
        // the outer power is not needed at zero, so it rides along in a
        // conjunction: `induction` wants the step to assume it, and the arrow
        // has to discharge something the premise carries.
        let t = crate::kernel::and_elim_right(&crate::kernel::and_intro(&h1, &t)?)?;
        let t = imp_intro(&Prop::Pow(b.clone(), Expr::lit(0), c.clone()), &t)?;
        let t = imp_intro(&outer, &t)?;
        all_intro("c", &t)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let sn = Expr::Succ(Box::new(n.clone()));
        let h1 = assume(outer.clone())?;
        let h2 = assume(Prop::Pow(b.clone(), sn.clone(), c.clone()))?;
        let d0 = Expr::var("d0");
        let body = {
            let both = assume(Prop::And(
                Box::new(Prop::Pow(b.clone(), n.clone(), d0.clone())),
                Box::new(Prop::Eq(d0.clone() * b.clone(), c.clone())),
            ))?;
            let older = crate::kernel::and_elim_left(&both)?; // Pow(b, n, d0)
            let product = crate::kernel::and_elim_right(&both)?; // d0*b = c
            let ih_at = all_elim(&ih, &d0)?;
            let inner = imp_elim(&imp_elim(&ih_at, &h1)?, &older)?; // Pow(a, m*n, d0)
            let summed = pow_add_at(&a, &(m.clone() * n.clone()), &d0, &m, &b)?;
            let summed = imp_elim(&imp_elim(&summed, &inner)?, &h1)?; // Pow(a, m*n+m, d0*b)
            let t = pow_congr(&product, &summed)?; // Pow(a, m*n+m, c)
            pow_congr(&sym(&mul_succ_at(&m, &n)?)?, &t)? // Pow(a, m*S(n), c)
        };
        let opened = crate::kernel::exists_elim(&crate::kernel::pow_succ_inv(&h2)?, "d0", &body)?;
        let t = imp_intro(&Prop::Pow(b.clone(), sn.clone(), c.clone()), &opened)?;
        let t = imp_intro(&outer, &t)?;
        all_intro("c", &t)?
    };

    // `p` already binds `c`, so the induction leaves it in place
    let t = induction("n", &p, &base, &step)?;
    let t = all_intro("b", &t)?;
    let t = all_intro("m", &t)?;
    all_intro("a", &t)
}

/// The statement of monotonicity at one witness: `m <= n` with `k` the amount by
/// which `n` passes `m`, and then the values compare the same way.
fn grows_at(a: &Expr, m: &Expr, n: &Expr, k: &Expr, b: &Expr, c: &Expr) -> Prop {
    Prop::Imp(
        Box::new(Prop::Le(m.clone(), n.clone(), k.clone())),
        Box::new(Prop::Imp(
            Box::new(Prop::Pow(a.clone(), m.clone(), b.clone())),
            Box::new(Prop::Imp(
                Box::new(Prop::Pow(a.clone(), n.clone(), c.clone())),
                Box::new(Prop::Exists(
                    "w".to_string(),
                    Box::new(Prop::Le(b.clone(), c.clone(), Expr::var("w"))),
                )),
            )),
        )),
    )
}

/// `forall n b c.` over the statement at one witness.
fn grows(k: &Expr, a: &Expr, m: &Expr) -> Prop {
    let (n, b, c) = (Expr::var("n"), Expr::var("b"), Expr::var("c"));
    Prop::All(
        "n".to_string(),
        Box::new(Prop::All(
            "b".to_string(),
            Box::new(Prop::All(
                "c".to_string(),
                Box::new(grows_at(a, m, &n, k, &b, &c)),
            )),
        )),
    )
}

/// `forall j m. forall k n b c. m <= n -> Pow(S(j), m, b) -> Pow(S(j), n, c) -> b <= c`.
///
/// A power of a base that is at least one grows with its exponent, and the base
/// has to be `S(j)`: at a zero base the statement is false, since `0^0` is one
/// and `0^1` is zero.
///
/// The inequality on the exponents carries its witness, so the induction is on
/// that witness - the amount by which `n` passes `m`. At zero the exponents are
/// equal, `pow_unique` makes the values equal, and zero witnesses the values'
/// inequality. At a successor the outer power is one step of `pow_succ` from a
/// power at `m + k`, the hypothesis gives `b + w0 = d` there, and
/// `d * S(j) = d*j + d` turns that into `b + (w0 + d*j) = c`.
pub fn pow_monotone() -> Result<Thm, Error> {
    let (j, m, k) = (Expr::var("j"), Expr::var("m"), Expr::var("k"));
    let (n, b, c, w) = (
        Expr::var("n"),
        Expr::var("b"),
        Expr::var("c"),
        Expr::var("w"),
    );
    let a = Expr::Succ(Box::new(j.clone()));
    let p = grows(&k, &a, &m);

    // k = 0: the exponents are equal, so the values are equal.
    let base = {
        let h_le = assume(Prop::Le(m.clone(), n.clone(), Expr::lit(0)))?;
        let h_small = assume(Prop::Pow(a.clone(), m.clone(), b.clone()))?;
        let h_big = assume(Prop::Pow(a.clone(), n.clone(), c.clone()))?;
        let m_is_n = chain(&[sym(&add_zero_at(&m)?)?, le_elim(&h_le)?])?; // m = n
        let h_big_at_m = pow_congr(&sym(&m_is_n)?, &h_big)?; // Pow(a, m, c)
        let unique = pow_unique(&a)?;
        let unique = at!(unique, &m, &b, &c)?;
        let b_is_c = imp_elim(&imp_elim(&unique, &h_small)?, &h_big_at_m)?;
        let zero_witnesses = chain(&[add_zero_at(&b)?, b_is_c])?; // b + 0 = c
        let le = le_intro(&b, &c, &Expr::lit(0), &zero_witnesses)?;
        let t = exists_intro(&Prop::Le(b.clone(), c.clone(), w.clone()), "w", &Expr::lit(0), &le)?;
        let t = imp_intro(&Prop::Pow(a.clone(), n.clone(), c.clone()), &t)?;
        let t = imp_intro(&Prop::Pow(a.clone(), m.clone(), b.clone()), &t)?;
        let t = imp_intro(&Prop::Le(m.clone(), n.clone(), Expr::lit(0)), &t)?;
        let t = all_intro("c", &t)?;
        let t = all_intro("b", &t)?;
        all_intro("n", &t)?
    };

    // k = S(k): one more `pow_succ` on the outer power, and the witness grows by
    // `d*j`.
    let step = {
        let ih = assume(p.clone())?;
        let sk = Expr::Succ(Box::new(k.clone()));
        let h_le = assume(Prop::Le(m.clone(), n.clone(), sk.clone()))?;
        let h_small = assume(Prop::Pow(a.clone(), m.clone(), b.clone()))?;
        let h_big = assume(Prop::Pow(a.clone(), n.clone(), c.clone()))?;
        let d0 = Expr::var("d0");
        let w0 = Expr::var("w0");

        // n is `S(m + k)`, so the power at `n` is one step above the power at
        // `m + k`.
        let succ_is_n = chain(&[sym(&add_succ_at(&m, &k)?)?, le_elim(&h_le)?])?;
        let h_big_shifted = pow_congr(&sym(&succ_is_n)?, &h_big)?; // Pow(a, S(m+k), c)

        let after_d0 = {
            let both = assume(Prop::And(
                Box::new(Prop::Pow(a.clone(), m.clone() + k.clone(), d0.clone())),
                Box::new(Prop::Eq(d0.clone() * a.clone(), c.clone())),
            ))?;
            let older = and_elim_left(&both)?; // Pow(a, m+k, d0)
            let product = and_elim_right(&both)?; // d0*a = c

            let ih_at = at!(ih, &(m.clone() + k.clone()), &b, &d0)?;
            let le_refl = le_intro(
                &m,
                &(m.clone() + k.clone()),
                &k,
                &refl(&(m.clone() + k.clone()))?,
            )?;
            let here = imp_elim(&imp_elim(&imp_elim(&ih_at, &le_refl)?, &h_small)?, &older)?;

            let after_w0 = {
                let h_w = assume(Prop::Le(b.clone(), d0.clone(), w0.clone()))?;
                let sum = le_elim(&h_w)?; // b + w0 = d
                let witness = w0.clone() + (d0.clone() * j.clone());
                let step = chain(&[
                    sym(&add_assoc_at(&b, &w0, &(d0.clone() * j.clone()))?)?, // b + (w0 + d*j) = (b+w0) + d*j
                    add_congr(&sum, &refl(&(d0.clone() * j.clone()))?)?, // = d + d*j
                    sym(&add_comm_at(&(d0.clone() * j.clone()), &d0)?)?, // = d*j + d
                    sym(&mul_succ_at(&d0, &j)?)?,                       // = d*S(j) = d*a
                    product,                                            // = c
                ])?;
                let le = le_intro(&b, &c, &witness, &step)?;
                exists_intro(&Prop::Le(b.clone(), c.clone(), w.clone()), "w", &witness, &le)?
            };
            exists_elim(&here, "w0", &after_w0)?
        };

        let opened = exists_elim(&pow_succ_inv(&h_big_shifted)?, "d0", &after_d0)?;
        let t = imp_intro(&Prop::Pow(a.clone(), n.clone(), c.clone()), &opened)?;
        let t = imp_intro(&Prop::Pow(a.clone(), m.clone(), b.clone()), &t)?;
        let t = imp_intro(&Prop::Le(m.clone(), n.clone(), sk.clone()), &t)?;
        let t = all_intro("c", &t)?;
        let t = all_intro("b", &t)?;
        all_intro("n", &t)?
    };

    let t = induction("k", &p, &base, &step)?;
    let t = all_intro("m", &t)?;
    all_intro("j", &t)
}

/// `forall a b. exists c. Pow(a, b, c)`: every power has a value.
///
/// `pow_unique` says there is at most one; this says there is at least one, and
/// together they say `a ^ b` is a number and not only a relation. Induction on
/// the exponent: `pow_zero` gives the value at zero, and the step multiplies the
/// value the hypothesis carries by the base, which is what `pow_succ` asks for.
pub fn pow_total() -> Result<Thm, Error> {
    let a = Expr::var("a");
    let b = Expr::var("b");
    let body = |n: &Expr| Prop::Pow(a.clone(), n.clone(), Expr::var("c"));
    let p = Prop::Exists("c".to_string(), Box::new(body(&b)));

    let base = {
        let t = pow_zero(&a)?; // Pow(a, 0, 1)
        exists_intro(&body(&Expr::lit(0)), "c", &Expr::lit(1), &t)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let inner = {
            let c = Expr::var("c");
            let hc = assume(body(&b))?;
            let value = c * a.clone();
            let up = pow_succ(&hc, &refl(&value)?)?; // Pow(a, S(b), c*a)
            let sb = Expr::Succ(Box::new(b.clone()));
            exists_intro(&body(&sb), "c", &value, &up)?
        };
        exists_elim(&ih, "c", &inner)?
    };

    let t = induction("b", &p, &base, &step)?;
    all_intro("a", &t)
}

// The declarations below use this: the import sits with them so that adding
// a cell moves no theorem down a line.
use crate::cells::{cell, test, theorem};

// ---------------------------------------------------------------------------
// The cells of the `pow` row: this is the module that defines the power relation.
//
// One `cell!` per column, in the order the matrix prints them. A pull request
// that proves something about `pow` edits this block and no other file, which
// is the point: the matrix was one tsv that every theorem pull request edited.
// `cargo xtask matrix --check` refuses a cell declared twice, a malformed one,
// and one the generated page does not carry.
// ---------------------------------------------------------------------------

cell! {
    row: "pow",
    column: "commutative",
    state: "refuted",
    evidence: [test("crates/burhan/tests/refutations.rs::a_power_is_not_commutative")],
    risk: "-",
    shape: "-",
    note: "false: 2^3 = 8 and 3^2 = 9; refutations.rs asserts the equation between them is refused",
}

cell! {
    row: "pow",
    column: "associative",
    state: "proved",
    evidence: [theorem("pow_associative", "pow.rs", 253, "03d2e913b83ef38b"), test("crates/burhan/tests/proofs.rs::a_power_of_a_power_multiplies_the_exponents")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "pow",
    column: "distributive-left",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "pow",
    column: "distributive-right",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "a relation does not distribute over an operation",
}

cell! {
    row: "pow",
    column: "identity",
    state: "proved",
    evidence: [theorem("pow_identity", "pow.rs", 21, "cda47cf032cbafeb"), test("crates/burhan/tests/proofs.rs::the_first_power_of_a_base_is_the_base")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "pow",
    column: "cancellation",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "cancellation presupposes a function; `Pow(a, b, c)` is a relation, so there is no `a^b` to cancel",
}

cell! {
    row: "pow",
    column: "monotone",
    state: "proved",
    evidence: [theorem("pow_monotone", "pow.rs", 369, "3f3d6296fc688ead"), test("crates/burhan/tests/proofs.rs::a_power_grows_with_its_exponent"), test("crates/burhan/tests/bounds.rs::h264_sps_the_frame_num_width_is_a_shift_a_u32_can_take"), test("crates/burhan/tests/bounds.rs::hevc_sps_the_sizes_are_shifts_a_usize_can_take")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "pow",
    column: "total",
    state: "proved",
    evidence: [theorem("pow_total", "pow.rs", 471, "f41b6cb6e62c7198"), test("crates/burhan/tests/proofs.rs::every_power_has_a_value"), test("crates/burhan/tests/pow.rs::a_power_that_overflows_is_refused")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "pow",
    column: "distinct",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "operation",
    note: "distinctness of exponents presupposes the function `a^b`; the relation gives a value, not a function",
}

cell! {
    row: "pow",
    column: "injective",
    state: "proved",
    evidence: [theorem("pow_unique", "pow.rs", 32, "9ed43bd406c3a18d"), test("crates/burhan/tests/pow.rs::a_power_is_a_function_of_its_base_and_exponent"), test("crates/burhan/tests/pow.rs::uniqueness_at_an_exponent_ties_two_values_together"), test("crates/burhan/tests/pow.rs::a_wrong_value_for_a_power_collapses_to_a_false_equation")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "pow",
    column: "transport",
    state: "proved",
    evidence: [theorem("pow_congr", "kernel.rs", 661, "ab1890e6debbc463"), test("crates/burhan/tests/pow_congr.rs::an_exponent_is_rewritten_across_an_equation"), test("crates/burhan/tests/pow_congr.rs::a_base_is_rewritten_across_an_equation"), test("crates/burhan/tests/pow_congr.rs::every_occurrence_is_rewritten")],
    risk: "-",
    shape: "-",
    note: "-",
}
