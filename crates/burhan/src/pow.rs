//! A power is a function of its base and its exponent.
//!
//! `Pow(a, b, c)` says `a ^ b = c`, and the two inversion rules let a proof open
//! one. What they do not give for free is that `c` is the only value that fits:
//! that is a theorem here, by induction on the exponent, and it is the theorem a
//! cycle argument needs when it writes `2 ^ c` on one side and `3 ^ a` on the
//! other and has to know each side means one number.

use crate::kernel::*;
use crate::peano::chain;
use crate::peano;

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

/// `forall a b d x y. (Pow(a, b, x) -> (Pow(a, d, y) -> Pow(a, b + d, x * y)))`.
///
/// The value of a power is written down, not computed, so the law cannot say
/// `a ^ (b + d)` on its own: it takes the two powers it is given and builds the
/// one at the sum. That is the shape a cycle argument needs, where `2 ^ c` and
/// `3 ^ a` are each written down and the exponents are added.
///
/// Induction on `b`. At zero the power at hand is `a ^ 0 = x`, so `x = 1` and
/// `x * y = y`, and the exponent `0 + d` is `d`: two rewrites and the power that
/// was given at `d` is the one asked for. At the successor the power at `S(b)`
/// opens to `a ^ b = __v` with `__v * a = x`, the hypothesis at `b` gives
/// `a ^ (b + d) = __v * y`, and one `pow_succ` step multiplies by `a` again.
/// `mul_assoc` and `mul_comm` are what turn `(__v * y) * a` back into `x * y`.
fn pow_add_proof() -> Result<Thm, Error> {
    let (a, b, d) = (Expr::var("a"), Expr::var("b"), Expr::var("d"));
    let (x, y) = (Expr::var("x"), Expr::var("y"));
    let p = add_statement(&a, &b, &d);

    let base = {
        let h1 = assume(Prop::Pow(a.clone(), Expr::lit(0), x.clone()))?;
        let h2 = assume(Prop::Pow(a.clone(), d.clone(), y.clone()))?;
        let x_is_one = pow_zero_inv(&h1)?; // x = 1
        let one_times_y = chain(&[
            mul_congr(&sym(&succ_lit(0)?)?, &refl(&y)?)?, // 1*y = S(0)*y
            succ_mul_ax(&Expr::lit(0), &y)?, // S(0)*y = y + 0*y
            add_congr(&refl(&y)?, &zero_mul_ax(&y)?)?, // y + 0*y = y + 0
            peano::add_zero_at(&y)?, // y + 0 = y
        ])?; // 1*y = y
        let x_times_y = chain(&[mul_congr(&x_is_one, &refl(&y)?)?, one_times_y])?; // x*y = y
        let power = pow_congr(&sym(&x_times_y)?, &h2)?; // Pow(a, d, x*y)
        let power = pow_congr(&sym(&zero_add_ax(&d)?)?, &power)?; // Pow(a, 0+d, x*y)
        let t = imp_intro(&Prop::Pow(a.clone(), d.clone(), y.clone()), &power)?;
        let t = imp_intro(&Prop::Pow(a.clone(), Expr::lit(0), x.clone()), &t)?;
        all_intro("x", &t)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let sb = Expr::Succ(Box::new(b.clone()));
        let v = Expr::var("__v");
        let h1 = assume(Prop::Pow(a.clone(), sb.clone(), x.clone()))?;
        let h2 = assume(Prop::Pow(a.clone(), d.clone(), y.clone()))?;
        let opened = pow_succ_inv(&h1)?; // exists __d. Pow(a, b, __d) and __d*a = x
        let assumed = assumed_body(&opened, "__v")?;
        let branch = {
            let and = assume(assumed.clone())?;
            let below = and_elim_left(&and)?; // Pow(a, b, __v)
            let product = and_elim_right(&and)?; // __v * a = x
            let ih_at_v = all_elim(&ih, &v)?;
            let ih_at_below = imp_elim(&ih_at_v, &below)?;
            let sum = imp_elim(&ih_at_below, &h2)?; // Pow(a, b+d, __v*y)
            let regroup = chain(&[
                peano::mul_assoc_at(&v, &y, &a)?, // (__v*y)*a = __v*(y*a)
                mul_congr(&refl(&v)?, &peano::mul_comm_at(&y, &a)?)?, // __v*(y*a) = __v*(a*y)
                sym(&peano::mul_assoc_at(&v, &a, &y)?)?, // __v*(a*y) = (__v*a)*y
                mul_congr(&product, &refl(&y)?)?, // (__v*a)*y = x*y
            ])?; // (__v*y)*a = x*y
            let stepped = pow_succ(&sum, &regroup)?; // Pow(a, S(b+d), x*y)
            pow_congr(&sym(&succ_add_ax(&b, &d)?)?, &stepped)? // Pow(a, S(b)+d, x*y)
        };
        let t = exists_elim(&opened, "__v", &branch)?;
        let t = imp_intro(&Prop::Pow(a.clone(), d.clone(), y.clone()), &t)?;
        let t = imp_intro(&Prop::Pow(a.clone(), sb.clone(), x.clone()), &t)?;
        all_intro("x", &t)?
    };

    induction("b", &p, &base, &step) // forall b. forall x. ...
}

/// The law, closed: `forall a b d x y. (Pow(a,b,x) -> (Pow(a,d,y) -> Pow(a,b+d,x*y)))`.
///
/// The proof above leaves `a`, `b`, `d`, `x` and `y` free, and a free name in
/// this kernel is a binder waiting to happen: `pow_add_at` would refuse a term
/// that shares a name with one of them. So each free name is renamed to a `__`
/// name and bound, the way `peano::add_assoc_all` does it.
fn pow_add_all() -> Result<Thm, Error> {
    let t = pow_add_proof()?; // forall b. forall x. ...
    let t = all_elim(&t, &Expr::var("__b"))?; // forall x. ...
    let t = all_intro("a", &t)?;
    let t = all_elim(&t, &Expr::var("__a"))?;
    let t = all_intro("d", &t)?;
    let t = all_elim(&t, &Expr::var("__d"))?;
    let t = all_intro("y", &t)?;
    let t = all_elim(&t, &Expr::var("__y"))?; // forall x. ...
    let t = all_elim(&t, &Expr::var("__x"))?; // the statement itself
    let t = all_intro("__y", &t)?;
    let t = all_intro("__x", &t)?;
    let t = all_intro("__d", &t)?;
    let t = all_intro("__b", &t)?;
    all_intro("__a", &t)
}

/// `forall a b d x y. (Pow(a,b,x) -> (Pow(a,d,y) -> Pow(a,b+d,x*y)))`.
pub fn pow_add() -> Result<Thm, Error> {
    pow_add_all()
}

/// The law at the five terms the caller needs: `a`, `b`, `d`, and the two
/// values `x` and `y` the powers are written with.
pub fn pow_add_at(a: &Expr, b: &Expr, d: &Expr, x: &Expr, y: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&pow_add()?, a)?;
    let t = all_elim(&t, b)?;
    let t = all_elim(&t, d)?;
    let t = all_elim(&t, x)?;
    all_elim(&t, y)
}

/// The statement `forall x. (Pow(a, b, x) -> (Pow(a, d, y) -> Pow(a, b+d, x*y))`,
/// with `y` free: the hypothesis is used at the value the induction hands back,
/// so only `x` is bound, and `all_elim` can reach it.
fn add_statement(a: &Expr, b: &Expr, d: &Expr) -> Prop {
    let (x, y) = (Expr::var("x"), Expr::var("y"));
    Prop::All(
        "x".to_string(),
        Box::new(Prop::Imp(
            Box::new(Prop::Pow(a.clone(), b.clone(), x.clone())),
            Box::new(Prop::Imp(
                Box::new(Prop::Pow(a.clone(), d.clone(), y.clone())),
                Box::new(Prop::Pow(a.clone(), b.clone() + d.clone(), x * y)),
            )),
        )),
    )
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
