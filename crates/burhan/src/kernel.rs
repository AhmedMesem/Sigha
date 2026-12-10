use std::ops::{Add, Mul};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    Var(String),
    Lit(u128),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    /// The successor of a term.
    Succ(Box<Expr>),
}
impl Expr {
    pub fn var(n: &str) -> Expr { Expr::Var(n.to_string()) }
    pub fn lit(n: u128) -> Expr { Expr::Lit(n) }
}
impl Add for Expr { type Output = Expr; fn add(self, o: Expr) -> Expr { Expr::Add(Box::new(self), Box::new(o)) } }
impl Mul for Expr { type Output = Expr; fn mul(self, o: Expr) -> Expr { Expr::Mul(Box::new(self), Box::new(o)) } }

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Prop {
    Eq(Expr, Expr),
    Le(Expr, Expr),
    /// `All(x, p)` binds `x` in `p`. A binder that shadows a name being
    /// substituted is refused, never renamed.
    All(String, Box<Prop>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// A rule was applied to premises that do not have the shape it needs.
    Shape(&'static str),
    /// The middle terms of a transitivity step differ.
    Mismatch(&'static str),
    /// A numeral computation was claimed wrongly or would overflow u128.
    Numeral(&'static str),
}

/// hyps |- concl. Fields are private: only this module can build one.
#[derive(Clone, Debug)]
pub struct Thm { hyps: Vec<Prop>, concl: Prop }
impl Thm {
    pub fn hyps(&self) -> &[Prop] { &self.hyps }
    pub fn concl(&self) -> &Prop { &self.concl }
}
fn merge(a: &[Prop], b: &[Prop]) -> Vec<Prop> {
    let mut v = a.to_vec();
    for p in b { if !v.contains(p) { v.push(p.clone()); } }
    v
}
fn mk(hyps: Vec<Prop>, concl: Prop) -> Thm { Thm { hyps, concl } }
fn b(e: &Expr) -> Box<Expr> { Box::new(e.clone()) }

pub fn assume(p: Prop) -> Thm { mk(vec![p.clone()], p) }
pub fn refl(e: &Expr) -> Thm { mk(vec![], Prop::Eq(e.clone(), e.clone())) }
pub fn sym(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(a, c) => Ok(mk(t.hyps.clone(), Prop::Eq(c.clone(), a.clone()))),
        _ => Err(Error::Shape("sym needs an equation")),
    }
}
pub fn trans(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    use Prop::*;
    let (a, m1, strict_le1) = match &t1.concl {
        Eq(a, m) => (a, m, false),
        Le(a, m) => (a, m, true),
        _ => return Err(Error::Shape("trans needs an equation or an inequality")),
    };
    let (m2, c, strict_le2) = match &t2.concl {
        Eq(m, c) => (m, c, false),
        Le(m, c) => (m, c, true),
        _ => return Err(Error::Shape("trans needs an equation or an inequality")),
    };
    if m1 != m2 { return Err(Error::Mismatch("trans: the middle terms differ")); }
    let concl = if strict_le1 || strict_le2 { Le(a.clone(), c.clone()) } else { Eq(a.clone(), c.clone()) };
    Ok(mk(merge(&t1.hyps, &t2.hyps), concl))
}
pub fn add_congr(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    match (&t1.concl, &t2.concl) {
        (Prop::Eq(a, b1), Prop::Eq(c, d)) => Ok(mk(merge(&t1.hyps, &t2.hyps),
            Prop::Eq(Expr::Add(b(a), b(c)), Expr::Add(b(b1), b(d))))),
        _ => Err(Error::Shape("add_congr needs two equations")),
    }
}
pub fn mul_congr(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    match (&t1.concl, &t2.concl) {
        (Prop::Eq(a, b1), Prop::Eq(c, d)) => Ok(mk(merge(&t1.hyps, &t2.hyps),
            Prop::Eq(Expr::Mul(b(a), b(c)), Expr::Mul(b(b1), b(d))))),
        _ => Err(Error::Shape("mul_congr needs two equations")),
    }
}
pub fn le_of_eq(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(a, c) => Ok(mk(t.hyps.clone(), Prop::Le(a.clone(), c.clone()))),
        _ => Err(Error::Shape("le_of_eq needs an equation")),
    }
}
/// a <= b  |-  a + c <= b + c
pub fn add_le_right(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Le(a, bb) => Ok(mk(t.hyps.clone(), Prop::Le(Expr::Add(b(a), b(c)), Expr::Add(b(bb), b(c))))),
        _ => Err(Error::Shape("add_le_right needs an inequality")),
    }
}
/// a <= b  |-  c * a <= c * b   (valid over naturals)
pub fn mul_le_left(t: &Thm, c: &Expr) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Le(a, bb) => Ok(mk(t.hyps.clone(), Prop::Le(Expr::Mul(b(c), b(a)), Expr::Mul(b(c), b(bb))))),
        _ => Err(Error::Shape("mul_le_left needs an inequality")),
    }
}
/// Numeral fact: Lit(a) <= Lit(c) when it is true.
pub fn lit_le(a: u128, c: u128) -> Result<Thm, Error> {
    if a <= c { Ok(mk(vec![], Prop::Le(Expr::Lit(a), Expr::Lit(c)))) } else { Err(Error::Numeral("lit_le: false")) }
}
#[derive(Clone, Copy)]
pub enum Op { Add, Mul }
/// Numeral computation: Lit(a) op Lit(c) = Lit(r), r computed here with checked arithmetic.
pub fn eval_lit(op: Op, a: u128, c: u128) -> Result<Thm, Error> {
    let r = match op { Op::Add => a.checked_add(c), Op::Mul => a.checked_mul(c) }
        .ok_or(Error::Numeral("numeral exceeds u128, refused"))?;
    let lhs = match op { Op::Add => Expr::Lit(a) + Expr::Lit(c), Op::Mul => Expr::Lit(a) * Expr::Lit(c) };
    Ok(mk(vec![], Prop::Eq(lhs, Expr::Lit(r))))
}
pub fn zero_le(e: &Expr) -> Thm { mk(vec![], Prop::Le(Expr::Lit(0), e.clone())) }
// Ring axioms, instantiated.
pub fn mul_comm(a: &Expr, c: &Expr) -> Thm { mk(vec![], Prop::Eq(a.clone() * c.clone(), c.clone() * a.clone())) }
pub fn distrib(a: &Expr, c: &Expr, d: &Expr) -> Thm {
    mk(vec![], Prop::Eq(a.clone() * (c.clone() + d.clone()), a.clone() * c.clone() + a.clone() * d.clone()))
}

// --- Peano rules -----------------------------------------------------------
// Addition is defined by its two equations on the right argument, and
// `succ_congr`/`succ_lit` say what a successor is. Everything else said about
// `+` is a theorem in the `peano` module; `peano::report` prints what is still
// trusted.

/// `S(a) = S(c)` from `a = c`.
pub fn succ_congr(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(a, c) => Ok(mk(t.hyps.clone(), Prop::Eq(Expr::Succ(b(a)), Expr::Succ(b(c))))),
        _ => Err(Error::Shape("succ_congr needs an equation")),
    }
}

/// `S(Lit n) = Lit (n + 1)`: the numeral reading of a successor.
pub fn succ_lit(n: u128) -> Result<Thm, Error> {
    let next = n.checked_add(1).ok_or(Error::Numeral("successor of u128::MAX, refused"))?;
    Ok(mk(vec![], Prop::Eq(Expr::Succ(b(&Expr::Lit(n))), Expr::Lit(next))))
}

/// `0 + n = n`.
pub fn zero_add_ax(n: &Expr) -> Thm {
    mk(vec![], Prop::Eq(Expr::Lit(0) + n.clone(), n.clone()))
}

/// `S(m) + n = S(m + n)`.
pub fn succ_add_ax(m: &Expr, n: &Expr) -> Thm {
    mk(vec![], Prop::Eq(Expr::Succ(b(m)) + n.clone(), Expr::Succ(b(&(m.clone() + n.clone())))))
}

// --- Quantifiers -----------------------------------------------------------

/// Does the free variable `name` occur in `p`?
pub fn mentions(p: &Prop, name: &str) -> bool {
    match p {
        Prop::Eq(a, c) | Prop::Le(a, c) => mentions_expr(a, name) || mentions_expr(c, name),
        Prop::All(x, body) => x != name && mentions(body, name),
    }
}
fn mentions_expr(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Var(v) => v == name,
        Expr::Lit(_) => false,
        Expr::Succ(a) => mentions_expr(a, name),
        Expr::Add(a, c) | Expr::Mul(a, c) => mentions_expr(a, name) || mentions_expr(c, name),
    }
}

fn subst_expr(e: &Expr, name: &str, with: &Expr) -> Expr {
    match e {
        Expr::Var(v) if v == name => with.clone(),
        Expr::Var(_) | Expr::Lit(_) => e.clone(),
        Expr::Succ(a) => Expr::Succ(b(&subst_expr(a, name, with))),
        Expr::Add(a, c) => Expr::Add(b(&subst_expr(a, name, with)), b(&subst_expr(c, name, with))),
        Expr::Mul(a, c) => Expr::Mul(b(&subst_expr(a, name, with)), b(&subst_expr(c, name, with))),
    }
}

/// Substitute `with` for the free variable `name`. Refuses rather than renames:
/// a binder that would capture, or that shadows the variable being replaced,
/// is an error the caller sees.
pub fn subst(p: &Prop, name: &str, with: &Expr) -> Result<Prop, Error> {
    match p {
        Prop::Eq(a, c) => Ok(Prop::Eq(subst_expr(a, name, with), subst_expr(c, name, with))),
        Prop::Le(a, c) => Ok(Prop::Le(subst_expr(a, name, with), subst_expr(c, name, with))),
        Prop::All(x, body) => {
            if x == name {
                return Err(Error::Shape("subst: the binder shadows the variable being replaced"));
            }
            if mentions_expr(with, x) {
                return Err(Error::Shape("subst: the term would be captured by a binder"));
            }
            Ok(Prop::All(x.clone(), Box::new(subst(body, name, with)?)))
        }
    }
}

/// `|- p[x := s]` from `|- All(x, p)`.
pub fn all_elim(t: &Thm, s: &Expr) -> Result<Thm, Error> {
    match &t.concl {
        Prop::All(x, body) => Ok(mk(t.hyps.clone(), subst(body, x, s)?)),
        _ => Err(Error::Shape("all_elim needs a universally quantified theorem")),
    }
}

/// `|- All(x, p)` from `|- p`, provided `x` is free in no hypothesis.
pub fn all_intro(name: &str, t: &Thm) -> Result<Thm, Error> {
    if t.hyps.iter().any(|h| mentions(h, name)) {
        return Err(Error::Shape("all_intro: the variable is free in a hypothesis"));
    }
    Ok(mk(t.hyps.clone(), Prop::All(name.to_string(), Box::new(t.concl.clone()))))
}

// --- Induction -------------------------------------------------------------

/// Induction on the natural `var` for the proposition `p`.
///
/// `base` must prove `p` at zero, `step` must assume `p` and prove it at the
/// successor. Nothing in either premise may depend on `var` apart from that
/// assumption, which is what makes the conclusion hold for every natural.
pub fn induction(var: &str, p: &Prop, base: &Thm, step: &Thm) -> Result<Thm, Error> {
    let at_zero = subst(p, var, &Expr::Lit(0))?;
    if base.concl != at_zero {
        return Err(Error::Mismatch("induction: the base is not p at zero"));
    }
    let at_succ = subst(p, var, &Expr::Succ(b(&Expr::var(var))))?;
    if step.concl != at_succ {
        return Err(Error::Mismatch("induction: the step is not p at the successor"));
    }
    if !step.hyps.contains(p) {
        return Err(Error::Shape("induction: the step does not assume p"));
    }
    if base.hyps.iter().any(|h| mentions(h, var)) {
        return Err(Error::Shape("induction: the base depends on the induction variable"));
    }
    if step.hyps.iter().any(|h| h != p && mentions(h, var)) {
        return Err(Error::Shape("induction: the step depends on the induction variable"));
    }
    let mut hyps = base.hyps.clone();
    for h in &step.hyps {
        if h != p && !hyps.contains(h) {
            hyps.push(h.clone());
        }
    }
    Ok(mk(hyps, Prop::All(var.to_string(), Box::new(p.clone()))))
}
