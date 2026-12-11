//! Binding a theorem about unbounded naturals to what a u64 machine does.
//!
//! One source, two readings: a function written once over `Arith` is run at u64
//! (the real code) and at `Expr` (the term the kernel reasons about).
use crate::kernel::*;
use crate::order;
use crate::peano;
use std::collections::HashMap;

pub const MAX: u128 = u64::MAX as u128;

pub trait Arith: std::ops::Add<Output = Self> + std::ops::Mul<Output = Self> + Sized {
    fn lit(n: u64) -> Self;
}
impl Arith for u64 { fn lit(n: u64) -> u64 { n } }
impl Arith for Expr { fn lit(n: u64) -> Expr { Expr::Lit(n as u128) } }

/// The function under proof, written once.
pub fn double_plus_one<T: Arith>(x: T) -> T { T::lit(2) * x + T::lit(1) }

/// The multiplication `sigha_limits::rgba_bytes` performs, written once and
/// run at u64 (the real function's arithmetic) and at `Expr` (the term the
/// kernel proves things about).
pub fn rgba_bytes<T: Arith>(w: T, h: T) -> T { w * h * T::lit(4) }

/// The multiplication `sigha_limits::render_rgb_bytes` performs, written once.
pub fn render_rgb_bytes<T: Arith>(w: T, h: T) -> T { w * h * T::lit(3) }

/// Unbounded evaluation (the meaning the kernel proves things about).
pub fn eval_math(e: &Expr, env: &HashMap<String, u128>) -> Option<u128> {
    Some(match e {
        Expr::Var(v) => *env.get(v)?,
        Expr::Lit(n) => *n,
        Expr::Add(a, b) => eval_math(a, env)?.checked_add(eval_math(b, env)?)?,
        Expr::Mul(a, b) => eval_math(a, env)?.checked_mul(eval_math(b, env)?)?,
        Expr::Succ(a) => eval_math(a, env)?.checked_add(1)?,
        // a name has no value until it is unfolded, and unfolding is not this
        // function's business: the term to evaluate is the expanded one.
        Expr::App(_, _) => return None,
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
        Expr::App(_, _) => None,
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
    /// The term still names a definition: expand it before certifying.
    Named(Expr),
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
        Expr::App(_, _) => Err(CertError::Named(e.clone())),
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
    let h = assume(hyp.clone())?;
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

/// The proof that `w * h * per_pixel` cannot leave u64, under the precondition
/// the tree actually establishes for that raster.
///
/// `util::check_pixels` refuses a picture whose pixel count is over
/// `sigha_limits::MAX_PIXELS`, and `pdf_raster` refuses a page whose RGB render
/// is over `sigha_limits::MAX_RENDER_BYTES`, so on the path that allocates the
/// product is under `budget`. That is the third hypothesis. The first two are
/// the type: `w` and `h` are `u32`, so each is at most 4_294_967_295.
///
/// The `w*h` node needs no budget at all: the largest product the type allows
/// is 18_446_744_065_119_617_025, which is 8_589_934_590 below u64::MAX.
fn prove_raster_bytes(per_pixel: u128, budget: u128) -> Result<(Vec<Prop>, Vec<Thm>, Expr), Error> {
    let (w, h) = (Expr::var("w"), Expr::var("h"));
    let (kw, kh, kb) = (Expr::var("kw"), Expr::var("kh"), Expr::var("kb"));
    let u32max = u32::MAX as u128; // 4_294_967_295
    let product = Expr::Mul(Box::new(w.clone() * h.clone()), Box::new(Expr::lit(per_pixel)));
    let pre = vec![
        Prop::Le(w.clone(), Expr::lit(u32max), kw),
        Prop::Le(h.clone(), Expr::lit(u32max), kh),
        Prop::Le(product.clone(), Expr::lit(budget), kb),
    ];
    let (hw, hh) = (assume(pre[0].clone())?, assume(pre[1].clone())?);
    let cap = Expr::lit(u32max);

    // node 1: w * h <= u32::MAX * u32::MAX <= u64::MAX, no budget needed
    let a1 = order::le_congr_left(&peano::mul_comm_at(&w, &h)?, &order::mul_le_left(&hw, &h)?)?; // w*h <= h*W
    let a2 = order::le_congr_left(&peano::mul_comm_at(&h, &cap)?, &order::mul_le_left(&hh, &cap)?)?; // h*W <= W*H
    let a3 = order::le_trans(&a1, &a2)?; // w*h <= W*H
    let a4 = order::le_congr_right(&a3, &eval_lit(Op::Mul, u32max, u32max)?)?; // right side is the numeral
    let n1 = order::le_trans(&a4, &order::lit_le(u32max * u32max, MAX)?)?;

    // node 2: (w*h)*per_pixel <= budget <= u64::MAX, by the budget the gate enforces
    let n2 = order::le_trans(&assume(pre[2].clone())?, &order::lit_le(budget, MAX)?)?;

    Ok((pre, vec![n1, n2], product))
}

/// `sigha_limits::rgba_bytes`: the RGBA8 byte count of a `w` x `h` raster.
pub fn prove_rgba_bytes() -> Result<(Vec<Prop>, Vec<Thm>, Expr), Error> {
    prove_raster_bytes(4, (sigha_limits::MAX_PIXELS * 4) as u128)
}

/// `sigha_limits::render_rgb_bytes`: the RGB8 byte count of a `w` x `h` page
/// render.
pub fn prove_render_rgb_bytes() -> Result<(Vec<Prop>, Vec<Thm>, Expr), Error> {
    prove_raster_bytes(3, sigha_limits::MAX_RENDER_BYTES as u128)
}
