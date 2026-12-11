//! A power is a function of its base and its exponent.
//!
//! `Pow(a, b, c)` says `a ^ b = c`, and the two inversion rules let a proof open
//! one. What they do not give for free is that `c` is the only value that fits:
//! that is a theorem here, by induction on the exponent, and it is the theorem a
//! cycle argument needs when it writes `2 ^ c` on one side and `3 ^ a` on the
//! other and has to know each side means one number.

use crate::kernel::*;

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
