use std::ops::{Add, Mul};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    Var(String),
    Lit(u128),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}
impl Expr {
    pub fn var(n: &str) -> Expr { Expr::Var(n.to_string()) }
    pub fn lit(n: u128) -> Expr { Expr::Lit(n) }
}
impl Add for Expr { type Output = Expr; fn add(self, o: Expr) -> Expr { Expr::Add(Box::new(self), Box::new(o)) } }
impl Mul for Expr { type Output = Expr; fn mul(self, o: Expr) -> Expr { Expr::Mul(Box::new(self), Box::new(o)) } }

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Prop { Eq(Expr, Expr), Le(Expr, Expr) }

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
    let (a, m1, strict_le1) = match &t1.concl { Eq(a, m) => (a, m, false), Le(a, m) => (a, m, true) };
    let (m2, c, strict_le2) = match &t2.concl { Eq(m, c) => (m, c, false), Le(m, c) => (m, c, true) };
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
pub fn add_comm(a: &Expr, c: &Expr) -> Thm { mk(vec![], Prop::Eq(a.clone() + c.clone(), c.clone() + a.clone())) }
pub fn mul_comm(a: &Expr, c: &Expr) -> Thm { mk(vec![], Prop::Eq(a.clone() * c.clone(), c.clone() * a.clone())) }
pub fn add_assoc(a: &Expr, c: &Expr, d: &Expr) -> Thm {
    mk(vec![], Prop::Eq((a.clone() + c.clone()) + d.clone(), a.clone() + (c.clone() + d.clone())))
}
pub fn distrib(a: &Expr, c: &Expr, d: &Expr) -> Thm {
    mk(vec![], Prop::Eq(a.clone() * (c.clone() + d.clone()), a.clone() * c.clone() + a.clone() * d.clone()))
}
