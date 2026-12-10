//! What Peano arithmetic gives burhan, and what is still taken on trust.
//!
//! `TRUSTED` is the whole list. Everything else about `+` is a theorem built
//! here from the kernel's rules, and `report()` rebuilds those theorems on
//! every call, so printing it is also checking them.

use crate::kernel::*;

/// The rules a caller may take without proof. Addition appears only as its two
/// defining equations; commutativity and associativity are not here.
pub const TRUSTED: &[&str] = &[
    "zero_add:    0 + n = n",
    "succ_add:    S(m) + n = S(m + n)",
    "succ_congr:  a = c  |-  S(a) = S(c)",
    "succ_lit:    S(Lit n) = Lit (n + 1)",
    "zero_le:     0 <= e",
    "mul_comm:    a * c = c * a",
    "distrib:     a * (c + d) = a*c + a*d",
];

/// `x + 0 = x`, for every natural `x`.
pub fn add_zero() -> Result<Thm, Error> {
    let x = Expr::var("x");
    let p = Prop::Eq(x.clone() + Expr::lit(0), x.clone());
    let base = zero_add_ax(&Expr::lit(0));
    let step = {
        let ih = assume(p.clone()); // x + 0 = x
        let s1 = succ_add_ax(&x, &Expr::lit(0)); // S(x) + 0 = S(x + 0)
        let s2 = succ_congr(&ih)?; // S(x + 0) = S(x)
        trans(&s1, &s2)?
    };
    induction("x", &p, &base, &step)
}

/// `m + S(n) = S(m + n)`, for every `m`, `n`: the defining equation read on
/// the left argument instead of the right.
pub fn add_succ() -> Result<Thm, Error> {
    let (m, n) = (Expr::var("m"), Expr::var("n"));
    let sn = Expr::Succ(Box::new(n.clone()));
    let p = Prop::Eq(m.clone() + sn.clone(), Expr::Succ(Box::new(m.clone() + n.clone())));
    let base = {
        let a1 = zero_add_ax(&sn); // 0 + S(n) = S(n)
        let a2 = succ_congr(&zero_add_ax(&n))?; // S(0 + n) = S(n)
        trans(&a1, &sym(&a2)?)? // 0 + S(n) = S(0 + n)
    };
    let step = {
        let ih = assume(p.clone()); // m + S(n) = S(m + n)
        let s1 = succ_add_ax(&m, &sn); // S(m) + S(n) = S(m + S(n))
        let s2 = succ_congr(&ih)?; // S(m + S(n)) = S(S(m + n))
        let s3 = succ_congr(&succ_add_ax(&m, &n))?; // S(S(m) + n) = S(S(m + n))
        let s4 = sym(&s3)?; // S(S(m + n)) = S(S(m) + n)
        trans(&trans(&s1, &s2)?, &s4)?
    };
    induction("m", &p, &base, &step)
}

/// `n + m = m + n`, for every `n`, `m`. Induct on `n` with `m` held fixed.
pub fn add_comm() -> Result<Thm, Error> {
    let (n, m) = (Expr::var("n"), Expr::var("m"));
    let p = Prop::Eq(n.clone() + m.clone(), m.clone() + n.clone());
    let base = {
        let a1 = zero_add_ax(&m); // 0 + m = m
        let a2 = all_elim(&add_zero()?, &m)?; // m + 0 = m
        trans(&a1, &sym(&a2)?)? // 0 + m = m + 0
    };
    let step = {
        let ih = assume(p.clone()); // n + m = m + n
        let s1 = succ_add_ax(&n, &m); // S(n) + m = S(n + m)
        let s2 = succ_congr(&ih)?; // S(n + m) = S(m + n)
        let s3 = all_elim(&add_succ()?, &m)?; // m + S(n) = S(m + n)
        let s4 = sym(&s3)?; // S(m + n) = m + S(n)
        trans(&trans(&s1, &s2)?, &s4)?
    };
    induction("n", &p, &base, &step)
}

/// `(n + m) + k = n + (m + k)`, for every `n`, `m`, `k`.
pub fn add_assoc() -> Result<Thm, Error> {
    let (n, m, k) = (Expr::var("n"), Expr::var("m"), Expr::var("k"));
    let p = Prop::Eq(
        (n.clone() + m.clone()) + k.clone(),
        n.clone() + (m.clone() + k.clone()),
    );
    let base = {
        let a1 = add_congr(&zero_add_ax(&m), &refl(&k))?; // (0 + m) + k = m + k
        let a2 = zero_add_ax(&(m.clone() + k.clone())); // 0 + (m + k) = m + k
        trans(&a1, &sym(&a2)?)? // (0 + m) + k = 0 + (m + k)
    };
    let step = {
        let ih = assume(p.clone()); // (n + m) + k = n + (m + k)
        let s1 = add_congr(&succ_add_ax(&n, &m), &refl(&k))?; // (S(n) + m) + k = S(n + m) + k
        let s2 = succ_add_ax(&(n.clone() + m.clone()), &k); // S(n + m) + k = S((n + m) + k)
        let s3 = succ_congr(&ih)?; // S((n + m) + k) = S(n + (m + k))
        let s4 = succ_add_ax(&n, &(m.clone() + k.clone())); // S(n) + (m + k) = S(n + (m + k))
        let s5 = sym(&s4)?; // S(n + (m + k)) = S(n) + (m + k)
        trans(&trans(&trans(&s1, &s2)?, &s3)?, &s5)?
    };
    induction("n", &p, &base, &step)
}

/// The theorems, in the order a reader wants them.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    Ok(vec![
        ("add_zero", add_zero()?),
        ("add_succ", add_succ()?),
        ("add_comm", add_comm()?),
        ("add_assoc", add_assoc()?),
    ])
}

/// A term or proposition as one line of text.
pub fn show(p: &Prop) -> String {
    match p {
        Prop::Eq(a, c) => format!("{} = {}", se(a), se(c)),
        Prop::Le(a, c) => format!("{} <= {}", se(a), se(c)),
        Prop::All(x, body) => format!("forall {}. {}", x, show(body)),
    }
}
fn se(e: &Expr) -> String {
    match e {
        Expr::Var(v) => v.clone(),
        Expr::Lit(n) => n.to_string(),
        Expr::Succ(a) => format!("S({})", se(a)),
        Expr::Add(a, c) => format!("({} + {})", se(a), se(c)),
        Expr::Mul(a, c) => format!("({} * {})", se(a), se(c)),
    }
}

/// The trusted list and the derived theorems, each rebuilt through the kernel.
pub fn report() -> Result<String, Error> {
    let mut out = String::new();
    out.push_str(&format!("trusted ({}):\n", TRUSTED.len()));
    for t in TRUSTED {
        out.push_str(&format!("  {}\n", t));
    }
    let derived = derived()?;
    out.push_str(&format!("derived ({}):\n", derived.len()));
    for (name, t) in &derived {
        out.push_str(&format!("  {}: {}\n", name, show(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    !! {} open hypotheses\n", t.hyps().len()));
        }
    }
    Ok(out)
}
