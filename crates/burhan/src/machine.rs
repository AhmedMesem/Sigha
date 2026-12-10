//! Binding a theorem about unbounded naturals to what a u64 machine does.
//!
//! One source, two readings: a function written once over `Arith` is run at u64
//! (the real code) and at `Expr` (the term the kernel reasons about).
use crate::kernel::*;
use crate::order;
use std::collections::HashMap;

pub const MAX: u128 = u64::MAX as u128;

pub trait Arith: std::ops::Add<Output = Self> + std::ops::Mul<Output = Self> + Sized {
    fn lit(n: u64) -> Self;
}
impl Arith for u64 { fn lit(n: u64) -> u64 { n } }
impl Arith for Expr { fn lit(n: u64) -> Expr { Expr::Lit(n as u128) } }

/// The function under proof, written once.
pub fn double_plus_one<T: Arith>(x: T) -> T { T::lit(2) * x + T::lit(1) }

/// Unbounded evaluation (the meaning the kernel proves things about).
pub fn eval_math(e: &Expr, env: &HashMap<String, u128>) -> Option<u128> {
    Some(match e {
        Expr::Var(v) => *env.get(v)?,
        Expr::Lit(n) => *n,
        Expr::Add(a, b) => eval_math(a, env)?.checked_add(eval_math(b, env)?)?,
        Expr::Mul(a, b) => eval_math(a, env)?.checked_mul(eval_math(b, env)?)?,
        Expr::Succ(a) => eval_math(a, env)?.checked_add(1)?,
    })
}
/// u64 evaluation: None as soon as any node leaves u64 (what debug Rust panics on).
pub fn eval_u64(e: &Expr, env: &HashMap<String, u64>) -> Option<u64> {
    match e {
        Expr::Var(v) => env.get(v).copied(),
        Expr::Lit(n) => u64::try_from(*n).ok(),
        Expr::Add(a, b) => eval_u64(a, env)?.checked_add(eval_u64(b, env)?),
        Expr::Mul(a, b) => eval_u64(a, env)?.checked_mul(eval_u64(b, env)?),
        Expr::Succ(a) => eval_u64(a, env)?.checked_add(1),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CertError {
    /// No theorem supplied for this node.
    Missing(Expr),
    /// Theorem is not `node <= u64::MAX`.
    WrongClaim(Expr),
    /// Theorem rests on a hypothesis the stated precondition does not contain.
    ExtraHyp(Expr),
    /// A literal does not fit in u64.
    BadLit(u128),
}

/// Proof that, whenever `pre` holds, no node of `expr` leaves u64.
#[derive(Debug)]
pub struct Certificate { pub expr: Expr, pub pre: Vec<Prop>, pub nodes_checked: usize }

pub fn certify_no_overflow(expr: &Expr, pre: &[Prop], proofs: &[Thm]) -> Result<Certificate, CertError> {
    let mut n = 0;
    walk(expr, pre, proofs, &mut n)?;
    Ok(Certificate { expr: expr.clone(), pre: pre.to_vec(), nodes_checked: n })
}
fn walk(e: &Expr, pre: &[Prop], proofs: &[Thm], n: &mut usize) -> Result<(), CertError> {
    match e {
        Expr::Var(_) => Ok(()),
        Expr::Lit(v) => if *v <= MAX { Ok(()) } else { Err(CertError::BadLit(*v)) },
        Expr::Succ(a) => {
            walk(a, pre, proofs, n)?;
            let t = proofs.iter().find(|t| matches!(t.concl(), Prop::Le(l, _, _) if l == e))
                .ok_or_else(|| CertError::Missing(e.clone()))?;
            if !matches!(t.concl(), Prop::Le(_, Expr::Lit(m), _) if *m == MAX) {
                return Err(CertError::WrongClaim(e.clone()));
            }
            if t.hyps().iter().any(|h| !pre.contains(h)) { return Err(CertError::ExtraHyp(e.clone())); }
            *n += 1;
            Ok(())
        }
        Expr::Add(a, c) | Expr::Mul(a, c) => {
            walk(a, pre, proofs, n)?;
            walk(c, pre, proofs, n)?;
            let t = proofs.iter().find(|t| matches!(t.concl(), Prop::Le(l, _, _) if l == e))
                .ok_or_else(|| CertError::Missing(e.clone()))?;
            if !matches!(t.concl(), Prop::Le(_, Expr::Lit(m), _) if *m == MAX) {
                return Err(CertError::WrongClaim(e.clone()));
            }
            if t.hyps().iter().any(|h| !pre.contains(h)) { return Err(CertError::ExtraHyp(e.clone())); }
            *n += 1;
            Ok(())
        }
    }
}

/// Build the proof for `2*x+1` under `x <= bound`. Every step is a kernel rule.
///
/// The precondition carries the witness: `x + k = bound` for some `k` the
/// caller never sees, which is what `x <= bound` means.
pub fn prove_double_plus_one(bound: u128) -> Result<(Vec<Prop>, Vec<Thm>, Expr), Error> {
    let x = Expr::var("x");
    let (two, one) = (Expr::lit(2), Expr::lit(1));
    let k = Expr::var("k");
    let hyp = Prop::Le(x.clone(), Expr::lit(bound), k.clone());
    let h = assume(hyp.clone());
    // 2*x <= 2*bound, with the numeral 2*bound written down
    let s1 = order::mul_le_left(&h, &two)?; // 2*x <= 2*bound
    let s1 = order::le_congr_right(&s1, &eval_lit(Op::Mul, 2, bound)?)?; // right side is Lit(2b)
    // node 1: 2*x <= MAX
    let n1 = order::le_trans(&s1, &order::lit_le(2 * bound, MAX)?)?;
    // node 2: 2*x + 1 <= MAX
    let s2 = order::add_le_right(&s1, &one)?; // 2*x + 1 <= Lit(2b) + 1
    let s2 = order::le_congr_right(&s2, &eval_lit(Op::Add, 2 * bound, 1)?)?;
    let n2 = order::le_trans(&s2, &order::lit_le(2 * bound + 1, MAX)?)?;
    Ok((vec![hyp], vec![n1, n2], two * x + one))
}
