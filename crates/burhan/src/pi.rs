//! The Π layer: sorts, dependent function types, and a checker over them.
//!
//! **Why a second layer and not four more rules in `kernel.rs`.** The kernel has
//! no types. `Prop` is a closed list of the shapes a statement can take, `Expr`
//! is a term over the naturals, and a rule rewrites one into another. A Pi is a
//! *type former*: it makes a type out of a type and a family of types. Written
//! into `Prop` it would give all 45 rules a case they never need, and it would
//! leave `Prop::All` and a `Prop::Pi` as two spellings of one thing. So the Pi
//! lives in this module, above the kernel, and the kernel is untouched: `Thm`
//! still has private fields, the rules are still 45, and the `trusted_lists` tests
//! at the bottom of `kernel.rs` still pin 24 + 20 + 1. A theorem is still made only by a rule. This layer
//! *reads* theorems; it never makes one.
//!
//! **What the layer has.**
//!
//! - [`Sort`]: `Prop` and `Type n` as one ladder, with the level rule written as
//!   arithmetic (`imax`) instead of a table of pairs.
//! - [`Term`]: `Pi`, `Lam`, `App`, the naturals (`Nat`, numerals, successor), and
//!   the two atoms that join it to the kernel - `Prop` (a proposition of the
//!   kernel, as a type of sort `Prop`) and `Proof` (a theorem, as a proof of its
//!   conclusion). Both atoms can only be built from a `Thm`, which only a rule
//!   can make, so neither can be forged.
//! - [`infer`] and [`check`]: one judgement each, in the bidirectional shape, so
//!   a lambda is checked against a Pi and everything else is inferred and
//!   compared. A lambda carries its domain, so `infer` answers for one too.
//! - [`def_eq`]: beta-normalisation, then alpha-equivalence. No delta and no
//!   iota, because there is no definition to unfold and no recursor to reduce.
//! - [`subst_term`]: capture-avoiding, renaming a binder to a fresh name when it
//!   would capture. The kernel's own `subst` refuses instead, and that stays
//!   right: there a person wrote the substitution, and a silent rename would hide
//!   their mistake. Here the substitution is what beta *is*, so a refusal is a
//!   beta-reduction that cannot happen.
//!
//! **The universe rule.** A sort is written as a level: `Prop` is 0 and `Type n`
//! is `n + 1`, so `Sort n : Sort (n + 1)` is one line. `Π (x : A). B` where
//! `A : Sort u` and `B : Sort v` has sort `Sort (imax u v)`, and `imax u 0 = 0`:
//! a Pi whose codomain is a proposition is a proposition whatever its domain is.
//! That single clause is what keeps `Prop` impredicative, and it is also what
//! makes `Π (n : Nat). p` a proposition, which is the shape every quantified
//! theorem in `peano` has.
//!
//! **What the layer does not have, and what the next phase is.** Inductive types
//! and their eliminators (`Nat` here is a primitive with no recursor);
//! termination and positivity checking (nothing recursive can be written at all:
//! `Term` has no fixpoint, so there is nothing to check yet); a global
//! environment of constants, `let`, and metavariables; `delta` and `iota` in
//! definitional equality, and proof irrelevance; and anything that turns a `Term`
//! back into a `Thm` - the layer can state a Pi over a kernel proposition and
//! apply it, and what comes back is a type, not a theorem.
//!
//! **Why the tests are at the bottom of this file and not in `tests/`.** The
//! matrix rule is that every test in `crates/burhan/tests` is the evidence of a
//! cell, and a cell is a property of an arithmetic operation (`Add`, `Mul`, `Le`,
//! `DivMod`, `Pow`, `Z`). A Pi is not one of those, so a `tests/pi.rs` would have
//! to invent a row whose columns say nothing. These are still `cargo test -p
//! burhan` tests: the suite runs them, and the count in the report is theirs.

use crate::kernel::{self, Error, Expr, Prop, Thm};
use crate::peano;

/// The most steps `normalize` takes before it refuses.
///
/// A well-typed term is expected to have a normal form - the calculus here is the
/// one Girard's result covers - but nothing in this module proves that, so the
/// budget refuses instead of hanging. A term that does *not* type-check can still
/// be handed to `def_eq`, and `(λ x. x x) (λ x. x x)` has no normal form at all.
const NORMALIZE_FUEL: u32 = 200_000;

/// A sort: `Prop`, or `Type n` for a universe level.
///
/// The two are one ladder. `Prop` sits at level 0, `Type 0` at level 1, `Type 1`
/// at level 2, and `Sort n : Sort (n + 1)` is the whole of what a sort says about
/// itself. Writing the level as a number is what makes the Pi rule one line
/// instead of a table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    /// The sort of propositions.
    Prop,
    /// The sort of types at level `n`: `Nat` and `Prop` are in `Type 0`, and
    /// `Type n` itself is in `Type (n + 1)`.
    Type(u32),
}

impl Sort {
    /// The level this sort sits at: `Prop` is 0, and `Type n` is `n + 1`.
    ///
    /// `u64` and not `u32` so that the level of the largest `Type` is a number
    /// like any other: `Type(u32::MAX)` sits at `u32::MAX + 1`, and a ladder that
    /// could not name it would overflow on the way to refusing it.
    pub fn level(self) -> u64 {
        match self {
            Sort::Prop => 0,
            Sort::Type(n) => u64::from(n) + 1,
        }
    }

    /// The sort at a level: level 0 is `Prop`, every level above it is the `Type`
    /// one below, and a level past `Type(u32::MAX)` has no sort.
    pub fn at(level: u64) -> Option<Sort> {
        if level == 0 {
            return Some(Sort::Prop);
        }
        // `try_from` and not `as`: a level past `u32::MAX + 1` has no `Type`, and
        // a cast would wrap it into one that does.
        u32::try_from(level - 1).ok().map(Sort::Type)
    }

    /// `Sort n : Sort (n + 1)`, or `None` above the largest level there is.
    ///
    /// A refused level rather than a wrapped one, for the same reason the kernel
    /// refuses a numeral sum that would overflow `u128`: a level that wrapped
    /// would put `Sort 0` above everything, which is the inconsistency the whole
    /// ladder exists to avoid.
    pub fn next(self) -> Option<Sort> {
        Sort::at(self.level() + 1)
    }
}

/// The shape of a term.
///
/// A [`Term`] can only be built by the functions below, and a `Node` is only ever
/// read, so the two atoms that stand for a kernel theorem - `Proof` and `All` -
/// cannot be built by hand.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Node {
    /// A variable: bound by an enclosing Π or λ, or bound in the context.
    Var(String),
    /// A sort, as a term.
    Sort(Sort),
    /// `Π (name : dom). cod`, the dependent function type.
    Pi(String, Box<Term>, Box<Term>),
    /// `λ (name : dom). body`, with the domain written down.
    Lam(String, Box<Term>, Box<Term>),
    /// `f a`.
    App(Box<Term>, Box<Term>),
    /// The type of the naturals.
    Nat,
    /// A numeral, of type `Nat`.
    Lit(u128),
    /// The successor of a natural, of type `Nat`.
    Succ(Box<Term>),
    /// A proposition of the kernel, as a type of sort `Prop`.
    Prop(Prop),
    /// A kernel theorem's conclusion, as a proof of it.
    Proof(Prop),
    /// A kernel `All` theorem, as a proof of `Π (x : Nat). Prop(body)`.
    All(String, Box<Prop>),
}

/// A term of the Π layer.
///
/// The field is private and the node is only readable. `Term::proof` and
/// `Term::all` are the only ways a proof atom gets in, and each takes a `Thm`,
/// which only a kernel rule can make: a `Proof` written by hand would be a proof
/// of whatever its author liked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Term(Node);

impl Term {
    /// A variable, bound by an enclosing Π or λ or in the context.
    pub fn var(name: &str) -> Term {
        Term(Node::Var(name.to_string()))
    }

    /// A sort, as a term.
    pub fn sort(s: Sort) -> Term {
        Term(Node::Sort(s))
    }

    /// `Π (name : dom). cod`.
    pub fn pi(name: &str, dom: Term, cod: Term) -> Term {
        Term(Node::Pi(name.to_string(), Box::new(dom), Box::new(cod)))
    }

    /// `λ (name : dom). body`.
    pub fn lam(name: &str, dom: Term, body: Term) -> Term {
        Term(Node::Lam(name.to_string(), Box::new(dom), Box::new(body)))
    }

    /// `f a`.
    pub fn app(f: Term, a: Term) -> Term {
        Term(Node::App(Box::new(f), Box::new(a)))
    }

    /// The type of the naturals.
    pub fn nat() -> Term {
        Term(Node::Nat)
    }

    /// A numeral, of type `Nat`.
    pub fn lit(n: u128) -> Term {
        Term(Node::Lit(n))
    }

    /// The successor of a natural.
    pub fn succ(t: Term) -> Term {
        Term(Node::Succ(Box::new(t)))
    }

    /// A proposition of the kernel, as a type of sort `Prop`.
    pub fn prop(p: Prop) -> Term {
        Term(Node::Prop(p))
    }

    /// A kernel theorem, as a proof of its conclusion.
    ///
    /// Refused when the theorem carries a hypothesis - its conclusion holds under
    /// that hypothesis and not on its own - and when the conclusion has a free
    /// variable, because then the theorem is about a variable and the atom would
    /// be a proof about every term at once. Both refusals are the whole of what
    /// keeps this atom honest: a `Proof` is closed, so a substitution never has to
    /// look inside one.
    pub fn proof(t: &Thm) -> Result<Term, Error> {
        if !t.hyps().is_empty() {
            return Err(Error::Shape(
                "proof: the theorem carries hypotheses, so it is not a proof of its conclusion alone",
            ));
        }
        if !peano::free_vars(t.concl()).is_empty() {
            return Err(Error::Shape(
                "proof: the theorem's conclusion has a free variable, so the proof is about a variable",
            ));
        }
        Ok(Term(Node::Proof(t.concl().clone())))
    }

    /// A kernel `All` theorem, as a proof of `Π (x : Nat). Prop(body)`.
    ///
    /// This is the bridge from the kernel's universal to the Pi: the kernel's
    /// quantifier is over the naturals and its statement is a `Prop`, so the
    /// theorem is exactly an inhabitant of that Pi. The body may mention the name
    /// the universal binds and nothing else, for the same reason `proof` refuses
    /// an open conclusion.
    pub fn all(t: &Thm) -> Result<Term, Error> {
        if !t.hyps().is_empty() {
            return Err(Error::Shape(
                "all: the theorem carries hypotheses, so its statement is conditional",
            ));
        }
        let (name, body) = match t.concl() {
            Prop::All(name, body) => (name, body),
            _ => return Err(Error::Shape("all: the theorem is not a universal")),
        };
        if peano::free_vars(body).iter().any(|v| v != name) {
            return Err(Error::Shape(
                "all: the body has a free variable other than the one it binds",
            ));
        }
        Ok(Term(Node::All(name.clone(), body.clone())))
    }

    /// The shape of this term.
    pub fn node(&self) -> &Node {
        &self.0
    }
}

/// The local variables a term is checked under, each with its type.
///
/// Shadowing is allowed and the latest binding of a name wins, the way a reader of
/// `Π (x : Nat). Π (x : Prop). ...` reads it.
#[derive(Clone, Default, Debug)]
pub struct Ctx {
    vars: Vec<(String, Term)>,
}

impl Ctx {
    /// The empty context.
    pub fn new() -> Ctx {
        Ctx::default()
    }

    /// This context with one more variable bound, shadowing an older binding of
    /// the same name.
    pub fn bind(&self, name: &str, ty: Term) -> Ctx {
        let mut next = self.clone();
        next.vars.push((name.to_string(), ty));
        next
    }

    /// The type of `name`, the latest binding first.
    pub fn lookup(&self, name: &str) -> Option<&Term> {
        self.vars
            .iter()
            .rev()
            .find(|(bound, _)| bound == name)
            .map(|(_, ty)| ty)
    }
}

/// `imax u v`: the level of a Pi whose domain and codomain sit at `u` and `v`.
///
/// A codomain in `Prop` (level 0) makes the Pi a proposition whatever the domain
/// is, and that clause is the whole of impredicativity. Every other pair is the
/// larger of the two.
fn imax(u: u64, v: u64) -> u64 {
    if v == 0 { 0 } else { u.max(v) }
}

/// The sort of `t`, or `msg` when `t` is not a type at all.
fn sort_of(ctx: &Ctx, t: &Term, msg: &'static str) -> Result<Sort, Error> {
    match infer(ctx, t)?.node() {
        Node::Sort(s) => Ok(*s),
        _ => Err(Error::Shape(msg)),
    }
}

/// The type of `t`, or the step that fails.
///
/// The three rules that make a type - a sort, a Pi, and the two atoms that carry a
/// kernel proposition - are the only places a sort is produced. A lambda is
/// inferred too, because it carries its domain: without the annotation there
/// would be nothing to infer it from.
pub fn infer(ctx: &Ctx, t: &Term) -> Result<Term, Error> {
    match t.node() {
        Node::Var(name) => ctx
            .lookup(name)
            .cloned()
            .ok_or(Error::Shape("infer: the variable is not bound in the context")),
        Node::Sort(s) => Ok(Term::sort(
            s.next()
                .ok_or(Error::Numeral("infer: no sort above the largest level"))?,
        )),
        Node::Nat => Ok(Term::sort(Sort::Type(0))),
        Node::Lit(..) => Ok(Term::nat()),
        Node::Succ(a) => {
            check(ctx, a, &Term::nat())?;
            Ok(Term::nat())
        }
        Node::Prop(..) => Ok(Term::sort(Sort::Prop)),
        Node::Proof(p) => Ok(Term::prop(p.clone())),
        Node::All(name, body) => Ok(Term::pi(name, Term::nat(), Term::prop((**body).clone()))),
        Node::Pi(name, dom, cod) => {
            let u = sort_of(ctx, dom, "infer: the domain of a Pi is not a type")?;
            let under = ctx.bind(name, (**dom).clone());
            let v = sort_of(&under, cod, "infer: the codomain of a Pi is not a type")?;
            let level = imax(u.level(), v.level());
            Ok(Term::sort(Sort::at(level).ok_or(Error::Numeral(
                "infer: the Pi's level is above the largest one",
            ))?))
        }
        Node::Lam(name, dom, body) => {
            sort_of(ctx, dom, "infer: the domain of a lambda is not a type")?;
            let under = ctx.bind(name, (**dom).clone());
            let ty = infer(&under, body)?;
            sort_of(&under, &ty, "infer: the body's type is not a type")?;
            Ok(Term::pi(name, (**dom).clone(), ty))
        }
        Node::App(f, a) => {
            let ft = normalize(&infer(ctx, f)?)?;
            let (name, dom, cod) = match ft.node() {
                Node::Pi(name, dom, cod) => (name, dom, cod),
                _ => return Err(Error::Shape("infer: the function's type is not a Pi")),
            };
            check(ctx, a, dom)?;
            subst_term(cod, name, a)
        }
    }
}

/// Does `t` have type `ty`?
///
/// A lambda is checked against a Pi, which is where the dependent part lives: the
/// codomain is read at the lambda's own binder before the body is checked.
/// Everything else is inferred and compared up to definitional equality.
pub fn check(ctx: &Ctx, t: &Term, ty: &Term) -> Result<(), Error> {
    if let Node::Lam(name, dom, body) = t.node() {
        let ty = normalize(ty)?;
        let (pname, pdom, pcod) = match ty.node() {
            Node::Pi(pname, pdom, pcod) => (pname, pdom, pcod),
            _ => return Err(Error::Shape("check: a lambda is checked against a Pi")),
        };
        if !def_eq(dom, pdom)? {
            return Err(Error::Mismatch(
                "check: the lambda's domain is not the Pi's domain",
            ));
        }
        // The Pi binds one name and the lambda binds another; the body is checked
        // against the codomain read at the lambda's binder.
        let cod = subst_term(pcod, pname, &Term::var(name))?;
        let under = ctx.bind(name, (**dom).clone());
        return check(&under, body, &cod);
    }
    let it = infer(ctx, t)?;
    if def_eq(&it, ty)? {
        Ok(())
    } else {
        Err(Error::Mismatch("check: the term's type is not the one required"))
    }
}

/// `t[name := with]`, renaming a binder to a fresh name when it would capture.
///
/// A binder that shadows the name stops the substitution, which is what makes the
/// result capture-free. When the term being substituted mentions the binder, the
/// binder is renamed first, to a name that occurs nowhere in either term, so the
/// rename itself cannot capture.
pub fn subst_term(t: &Term, name: &str, with: &Term) -> Result<Term, Error> {
    match t.node() {
        Node::Var(v) if v == name => Ok(with.clone()),
        Node::Var(..) | Node::Sort(..) | Node::Nat | Node::Lit(..) | Node::Proof(..) => {
            Ok(t.clone())
        }
        Node::Succ(a) => Ok(Term::succ(subst_term(a, name, with)?)),
        Node::App(f, a) => Ok(Term::app(
            subst_term(f, name, with)?,
            subst_term(a, name, with)?,
        )),
        Node::Prop(p) => Ok(Term::prop(kernel::subst(p, name, &expr_of(with)?)?)),
        Node::All(x, body) => {
            if x == name {
                return Ok(t.clone());
            }
            let inside = expr_of(with)?;
            if !occurs(with, x) {
                return Ok(Term(Node::All(
                    x.clone(),
                    Box::new(kernel::subst(body, name, &inside)?),
                )));
            }
            let fresh = fresh_name(x, &[with, t]);
            let renamed = kernel::subst(body, x, &Expr::var(&fresh))?;
            Ok(Term(Node::All(
                fresh,
                Box::new(kernel::subst(&renamed, name, &inside)?),
            )))
        }
        Node::Pi(x, dom, cod) => {
            let (binder, d, c) = subst_under(x, dom, cod, name, with)?;
            Ok(Term::pi(&binder, d, c))
        }
        Node::Lam(x, dom, body) => {
            let (binder, d, b) = subst_under(x, dom, body, name, with)?;
            Ok(Term::lam(&binder, d, b))
        }
    }
}

/// A Π or a λ under a substitution: the binder (renamed when it would capture),
/// the domain and the body. The domain sits outside the binder and is always
/// substituted; the body only when the binder is not the name being replaced.
///
/// The binder comes back out because a rename has to be written into the term
/// that is rebuilt around it. Returning only the two children renamed the body
/// and left the binder where it was, which is a capture: `(λ x. λ y. x) y`
/// normalised to `λ y. y`, and the free `y` became the bound one.
fn subst_under(
    binder: &str,
    dom: &Term,
    body: &Term,
    name: &str,
    with: &Term,
) -> Result<(String, Term, Term), Error> {
    if binder == name {
        return Ok((binder.to_string(), dom.clone(), body.clone()));
    }
    let dom = subst_term(dom, name, with)?;
    if !occurs(with, binder) {
        return Ok((binder.to_string(), dom, subst_term(body, name, with)?));
    }
    let fresh = fresh_name(binder, &[with, body]);
    let renamed = subst_term(body, binder, &Term::var(&fresh))?;
    Ok((fresh, dom, subst_term(&renamed, name, with)?))
}

/// Does `name` occur anywhere in `t`, free or bound?
///
/// Free is the question capture asks; free or bound is the question a *fresh* name
/// asks, and a fresh name has to answer the second one. One function answers both
/// because the conservative answer is the safe one for each: a binder renamed when
/// it did not need to be is still correct, a binder not renamed when it did is a
/// captured term.
fn occurs(t: &Term, name: &str) -> bool {
    match t.node() {
        Node::Var(v) => v == name,
        Node::Sort(_) | Node::Nat | Node::Lit(_) | Node::Proof(_) => false,
        Node::Succ(a) => occurs(a, name),
        Node::App(f, a) => occurs(f, name) || occurs(a, name),
        Node::Pi(x, dom, cod) => x == name || occurs(dom, name) || occurs(cod, name),
        Node::Lam(x, dom, body) => x == name || occurs(dom, name) || occurs(body, name),
        Node::Prop(p) => peano::free_vars(p).iter().any(|v| v == name),
        Node::All(x, body) => x == name || peano::free_vars(body).iter().any(|v| v == name),
    }
}

/// A name that occurs in none of `terms`, derived from `base` so that two runs on
/// the same input agree.
fn fresh_name(base: &str, terms: &[&Term]) -> String {
    let mut n = 0u32;
    loop {
        let candidate = format!("{base}#{n}");
        if !terms.iter().any(|t| occurs(t, &candidate)) {
            return candidate;
        }
        n += 1;
    }
}

/// The kernel term a Π-layer term stands for inside an embedded proposition.
///
/// Only the three shapes the kernel's `Expr` has are accepted. A lambda or a Pi
/// inside a proposition is not a natural-number term, so it is refused rather than
/// guessed at.
fn expr_of(t: &Term) -> Result<Expr, Error> {
    match t.node() {
        Node::Var(v) => Ok(Expr::var(v)),
        Node::Lit(n) => Ok(Expr::lit(*n)),
        Node::Succ(a) => Ok(Expr::Succ(Box::new(expr_of(a)?))),
        _ => Err(Error::Shape(
            "subst: only a variable, a numeral or a successor goes into an embedded proposition",
        )),
    }
}

/// `t` in beta-normal form, or a refusal when the budget runs out.
pub fn normalize(t: &Term) -> Result<Term, Error> {
    let mut fuel = NORMALIZE_FUEL;
    normalize_in(t, &mut fuel)
}

fn normalize_in(t: &Term, fuel: &mut u32) -> Result<Term, Error> {
    // The head of the term is walked in a loop and not by a recursive call on the
    // reduced term: a reduction that keeps its own shape - `(λ x. x x) (λ x. x x)`
    // is the smallest one - would otherwise spend a stack frame per step and
    // overflow long before the budget ran out. Measured on the tree this was
    // written on: the recursive version aborted the test binary with SIGABRT at
    // 200,000 steps of budget, and the loop refuses at the same budget.
    let mut current = t.clone();
    loop {
        spend(fuel)?;
        let next: Term = match current.node() {
            Node::App(f, a) => {
                let f = normalize_in(f, fuel)?;
                let a = normalize_in(a, fuel)?;
                match f.node() {
                    Node::Lam(name, _, body) => subst_term(body, name, &a)?,
                    _ => return Ok(Term::app(f, a)),
                }
            }
            Node::Pi(x, dom, cod) => {
                return Ok(Term::pi(
                    x,
                    normalize_in(dom, fuel)?,
                    normalize_in(cod, fuel)?,
                ))
            }
            Node::Lam(x, dom, body) => {
                return Ok(Term::lam(
                    x,
                    normalize_in(dom, fuel)?,
                    normalize_in(body, fuel)?,
                ))
            }
            Node::Succ(a) => return Ok(Term::succ(normalize_in(a, fuel)?)),
            Node::Var(..)
            | Node::Sort(..)
            | Node::Nat
            | Node::Lit(..)
            | Node::Prop(..)
            | Node::Proof(..)
            | Node::All(..) => return Ok(current.clone()),
        };
        current = next;
    }
}

fn spend(fuel: &mut u32) -> Result<(), Error> {
    if *fuel == 0 {
        return Err(Error::Shape(
            "normalize: the term did not reach a normal form in the step budget",
        ));
    }
    *fuel -= 1;
    Ok(())
}

/// Are `a` and `b` the same term up to definitional equality?
///
/// Beta-normalise both, then compare them up to the names of their binders. There
/// is no delta (no definition to unfold) and no iota (no recursor to reduce), so
/// this is the whole of the equality the checker uses.
pub fn def_eq(a: &Term, b: &Term) -> Result<bool, Error> {
    Ok(alpha_eq(&normalize(a)?, &normalize(b)?))
}

fn alpha_eq(a: &Term, b: &Term) -> bool {
    alpha(a, b, &mut Vec::new(), &mut Vec::new())
}

/// The de Bruijn distance from the top of a binder stack, so two stacks of
/// different heights still agree on which binder a variable refers to.
fn pos(stack: &[String], name: &str) -> Option<usize> {
    stack
        .iter()
        .rposition(|bound| bound == name)
        .map(|i| stack.len() - 1 - i)
}

fn alpha(a: &Term, b: &Term, sa: &mut Vec<String>, sb: &mut Vec<String>) -> bool {
    match (a.node(), b.node()) {
        (Node::Var(x), Node::Var(y)) => match (pos(sa, x), pos(sb, y)) {
            (Some(i), Some(j)) => i == j,
            (None, None) => x == y,
            _ => false,
        },
        (Node::Sort(s), Node::Sort(t)) => s == t,
        (Node::Nat, Node::Nat) => true,
        (Node::Lit(m), Node::Lit(n)) => m == n,
        (Node::Prop(p), Node::Prop(q)) => p == q,
        (Node::Proof(p), Node::Proof(q)) => p == q,
        (Node::All(x, p), Node::All(y, q)) => x == y && p == q,
        (Node::Succ(x), Node::Succ(y)) => alpha(x, y, sa, sb),
        (Node::App(f, x), Node::App(g, y)) => alpha(f, g, sa, sb) && alpha(x, y, sa, sb),
        (Node::Pi(x, d, c), Node::Pi(y, e, f)) | (Node::Lam(x, d, c), Node::Lam(y, e, f)) => {
            if !alpha(d, e, sa, sb) {
                return false;
            }
            sa.push(x.clone());
            sb.push(y.clone());
            let same = alpha(c, f, sa, sb);
            sa.pop();
            sb.pop();
            same
        }
        _ => false,
    }
}

/// A term as one line, for a failure message.
pub fn show(t: &Term) -> String {
    match t.node() {
        Node::Var(v) => v.clone(),
        Node::Sort(Sort::Prop) => "Prop".to_string(),
        Node::Sort(Sort::Type(n)) => format!("Type {n}"),
        Node::Pi(x, dom, cod) => format!("Π ({} : {}). {}", x, show(dom), show(cod)),
        Node::Lam(x, dom, body) => format!("λ ({} : {}). {}", x, show(dom), show(body)),
        Node::App(f, a) => format!("({} {})", show(f), show(a)),
        Node::Nat => "Nat".to_string(),
        Node::Lit(n) => format!("{n}"),
        Node::Succ(a) => format!("S({})", show(a)),
        Node::Prop(p) => format!("Prop({})", peano::show(p)),
        Node::Proof(p) => format!("Proof({})", peano::show(p)),
        Node::All(x, body) => format!("All({}, {})", x, peano::show(body)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::assume;

    fn empty() -> Ctx {
        Ctx::new()
    }

    fn eq(a: Expr, b: Expr) -> Term {
        Term::prop(Prop::Eq(a, b))
    }

    /// `Π (A : Type 0). Π (x : A). A`
    fn id_ty() -> Term {
        Term::pi(
            "A",
            Term::sort(Sort::Type(0)),
            Term::pi("x", Term::var("A"), Term::var("A")),
        )
    }

    /// `λ (A : Type 0). λ (x : A). x`
    fn id() -> Term {
        Term::lam(
            "A",
            Term::sort(Sort::Type(0)),
            Term::lam("x", Term::var("A"), Term::var("x")),
        )
    }

    #[test]
    fn prop_is_a_type_at_level_zero() {
        assert_eq!(
            infer(&empty(), &Term::sort(Sort::Prop)).unwrap(),
            Term::sort(Sort::Type(0))
        );
    }

    #[test]
    fn nat_is_a_type_at_level_zero() {
        assert_eq!(
            infer(&empty(), &Term::nat()).unwrap(),
            Term::sort(Sort::Type(0))
        );
    }

    #[test]
    fn a_numeral_is_a_natural() {
        assert_eq!(infer(&empty(), &Term::lit(7)).unwrap(), Term::nat());
    }

    #[test]
    fn a_pi_over_the_naturals_is_a_type() {
        let ty = Term::pi("n", Term::nat(), Term::nat());
        assert_eq!(infer(&empty(), &ty).unwrap(), Term::sort(Sort::Type(0)));
    }

    #[test]
    fn a_pi_into_prop_is_a_prop_whatever_its_domain() {
        // The impredicative clause: the codomain is a proposition, so the Pi is
        // one, and the domain's level does not lift it.
        let over_nat = Term::pi(
            "n",
            Term::nat(),
            eq(Expr::var("n") + Expr::lit(0), Expr::var("n")),
        );
        assert_eq!(infer(&empty(), &over_nat).unwrap(), Term::sort(Sort::Prop));
        let over_type = Term::pi("A", Term::sort(Sort::Type(0)), Term::prop(Prop::False));
        assert_eq!(infer(&empty(), &over_type).unwrap(), Term::sort(Sort::Prop));
    }

    #[test]
    fn a_pi_over_a_type_is_one_level_higher() {
        // `Π (A : Type 0). A` quantifies over every small type, so it is not
        // itself small: it sits at `Type 1`.
        let ty = Term::pi("A", Term::sort(Sort::Type(0)), Term::var("A"));
        assert_eq!(infer(&empty(), &ty).unwrap(), Term::sort(Sort::Type(1)));
        assert_eq!(infer(&empty(), &id_ty()).unwrap(), Term::sort(Sort::Type(1)));
    }

    #[test]
    fn the_polymorphic_identity_checks() {
        check(&empty(), &id(), &id_ty()).unwrap();
    }

    #[test]
    fn applying_the_identity_returns_the_argument() {
        let applied = Term::app(Term::app(id(), Term::nat()), Term::lit(5));
        assert_eq!(infer(&empty(), &applied).unwrap(), Term::nat());
        check(&empty(), &applied, &Term::nat()).unwrap();
    }

    #[test]
    fn a_lambda_has_an_inferred_pi_type() {
        let lam = Term::lam("n", Term::nat(), Term::lit(0));
        assert_eq!(
            infer(&empty(), &lam).unwrap(),
            Term::pi("n", Term::nat(), Term::nat())
        );
    }

    #[test]
    fn beta_reduces_an_application() {
        let redex = Term::app(
            Term::lam("n", Term::nat(), Term::succ(Term::var("n"))),
            Term::lit(3),
        );
        assert_eq!(normalize(&redex).unwrap(), Term::succ(Term::lit(3)));
    }

    #[test]
    fn beta_renames_a_binder_it_would_capture() {
        // (λ x. λ y. x) y  becomes  λ y#0. y, not λ y. y.
        let redex = Term::app(
            Term::lam(
                "x",
                Term::nat(),
                Term::lam("y", Term::nat(), Term::var("x")),
            ),
            Term::var("y"),
        );
        let normal = normalize(&redex).unwrap();
        assert_eq!(normal, Term::lam("y#0", Term::nat(), Term::var("y")));
    }

    #[test]
    fn definitional_equality_sees_through_binders() {
        let a = Term::pi("n", Term::nat(), Term::var("n"));
        let b = Term::pi("m", Term::nat(), Term::var("m"));
        assert!(def_eq(&a, &b).unwrap());
        let c = Term::pi("m", Term::nat(), Term::var("k"));
        assert!(!def_eq(&a, &c).unwrap());
    }

    #[test]
    fn a_kernel_universal_inhabits_a_pi() {
        let all = Term::all(&peano::add_zero().unwrap()).unwrap();
        let m = Expr::var("__m");
        assert_eq!(
            infer(&empty(), &all).unwrap(),
            Term::pi(
                "__m",
                Term::nat(),
                Term::prop(Prop::Eq(m.clone() + Expr::lit(0), m)),
            )
        );
    }

    #[test]
    fn applying_a_kernel_universal_instantiates_its_statement() {
        let all = Term::all(&peano::add_zero().unwrap()).unwrap();
        let applied = Term::app(all, Term::lit(3));
        assert_eq!(
            infer(&empty(), &applied).unwrap(),
            eq(Expr::lit(3) + Expr::lit(0), Expr::lit(3))
        );
    }

    #[test]
    fn a_kernel_theorem_is_a_proof_of_its_conclusion() {
        let t = peano::add_zero_at(&Expr::lit(3)).unwrap();
        let p = Term::proof(&t).unwrap();
        assert_eq!(infer(&empty(), &p).unwrap(), Term::prop(t.concl().clone()));
    }

    #[test]
    fn a_theorem_under_a_hypothesis_is_not_a_proof_atom() {
        let t = assume(Prop::False).unwrap();
        assert!(Term::proof(&t).is_err());
        assert!(Term::all(&t).is_err());
    }

    #[test]
    fn a_theorem_about_a_variable_is_not_a_proof_atom() {
        let t = peano::add_zero_at(&Expr::var("x")).unwrap();
        assert!(Term::proof(&t).is_err());
    }

    #[test]
    fn a_theorem_that_is_not_a_universal_is_not_an_all_atom() {
        let t = peano::add_zero_at(&Expr::lit(0)).unwrap();
        assert!(Term::all(&t).is_err());
    }

    #[test]
    fn prop_is_not_in_prop() {
        // The ladder is what stops this: `Prop`'s type is `Type 0`, and `Type 0`
        // is not `Prop`.
        assert!(check(&empty(), &Term::sort(Sort::Prop), &Term::sort(Sort::Prop)).is_err());
        assert!(check(&empty(), &Term::nat(), &Term::sort(Sort::Prop)).is_err());
    }

    #[test]
    fn a_pi_whose_domain_is_not_a_type_is_refused() {
        let bad = Term::pi("x", Term::lit(0), Term::nat());
        assert!(infer(&empty(), &bad).is_err());
    }

    #[test]
    fn a_pi_whose_codomain_is_not_a_type_is_refused() {
        let bad = Term::pi("x", Term::nat(), Term::lit(0));
        assert!(infer(&empty(), &bad).is_err());
    }

    #[test]
    fn applying_something_that_is_not_a_function_is_refused() {
        assert!(infer(&empty(), &Term::app(Term::lit(0), Term::lit(1))).is_err());
    }

    #[test]
    fn applying_a_function_to_the_wrong_type_is_refused() {
        let lam = Term::lam("n", Term::nat(), Term::var("n"));
        assert!(infer(&empty(), &Term::app(lam, Term::sort(Sort::Prop))).is_err());
    }

    #[test]
    fn a_lambda_whose_body_has_the_wrong_type_is_refused() {
        let lam = Term::lam("n", Term::nat(), Term::sort(Sort::Prop));
        assert!(check(&empty(), &lam, &Term::pi("n", Term::nat(), Term::nat())).is_err());
    }

    #[test]
    fn a_lambda_whose_domain_is_not_the_pis_domain_is_refused() {
        let lam = Term::lam("n", Term::nat(), Term::var("n"));
        let ty = Term::pi("n", Term::prop(Prop::False), Term::prop(Prop::False));
        assert!(check(&empty(), &lam, &ty).is_err());
    }

    #[test]
    fn a_lambda_is_checked_against_a_pi_and_nothing_else() {
        let lam = Term::lam("n", Term::nat(), Term::var("n"));
        assert!(check(&empty(), &lam, &Term::nat()).is_err());
    }

    #[test]
    fn a_free_variable_has_no_type() {
        assert!(infer(&empty(), &Term::var("x")).is_err());
    }

    #[test]
    fn a_shadowed_name_is_read_at_its_latest_binding() {
        let ctx = empty()
            .bind("x", Term::nat())
            .bind("x", Term::sort(Sort::Prop));
        assert_eq!(
            infer(&ctx, &Term::var("x")).unwrap(),
            Term::sort(Sort::Prop)
        );
    }

    #[test]
    fn substituting_a_function_into_a_proposition_is_refused() {
        let p = eq(Expr::var("n"), Expr::lit(0));
        let lam = Term::lam("z", Term::nat(), Term::var("z"));
        assert!(subst_term(&p, "n", &lam).is_err());
    }

    #[test]
    fn a_term_with_no_normal_form_is_refused_rather_than_run() {
        let delta = || Term::lam("x", Term::nat(), Term::app(Term::var("x"), Term::var("x")));
        let omega = Term::app(delta(), delta());
        assert!(normalize(&omega).is_err());
    }

    #[test]
    fn the_level_above_the_largest_one_is_refused() {
        assert!(infer(&empty(), &Term::sort(Sort::Type(u32::MAX))).is_err());
        assert!(Sort::at(u64::from(u32::MAX) + 2).is_none());
    }

    #[test]
    fn imax_makes_a_prop_codomain_a_prop() {
        assert_eq!(imax(0, 0), 0);
        assert_eq!(imax(3, 0), 0);
        assert_eq!(imax(0, 2), 2);
        assert_eq!(imax(2, 3), 3);
    }
}
