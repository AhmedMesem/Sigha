//! A power is a function of its base and its exponent.
//!
//! `Pow(a, b, c)` says `a ^ b = c`, and the two inversion rules let a proof open
//! one. What they do not give for free is that `c` is the only value that fits:
//! that is a theorem here, by induction on the exponent, and it is the theorem a
//! cycle argument needs when it writes `2 ^ c` on one side and `3 ^ a` on the
//! other and has to know each side means one number.

use crate::kernel::*;
use crate::peano::{add_succ_at, add_zero_at, chain, mul_assoc_at, mul_succ_at, mul_zero_at};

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
    let t = all_intro("__px", &t)?;
    let t = all_intro("__pp", &t)?;
    all_intro("__pa", &t)
}

/// `Pow(a, p, x)` and `Pow(a, q, y)`  |-  `Pow(a, p + q, x*y)`.
pub fn pow_add_at(a: &Expr, p: &Expr, x: &Expr, q: &Expr, y: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&pow_add_all()?, a)?;
    let t = all_elim(&t, p)?;
    let t = all_elim(&t, x)?;
    let t = all_elim(&t, q)?;
    all_elim(&t, y)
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
