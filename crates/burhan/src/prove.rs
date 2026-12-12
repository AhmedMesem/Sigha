//! The prover: a goal in, a kernel-checked proof out, no proof steps written by
//! hand.
//!
//! The goal arrives as source (`theorem name (a b : Nat) : a + b = b + a := by
//! auto`), is lowered to the kernel's own `Prop`, and is then attacked by
//! rewriting: every library fact is a theorem the kernel already proves, read as
//! `lhs = rhs` at fresh variables, and a step replaces a subterm that matches
//! `lhs` with `rhs` - or the other way round - carrying the proof of that one
//! step with it. A chain of steps from the left side to the right side is closed
//! with `trans`, and the result is a `Thm`: the prover cannot claim a goal it did
//! not prove, because the only thing it can hand back is a value the kernel
//! built.
//!
//! Nothing here is trusted. Every rule is either a theorem of `peano` or an
//! axiom the kernel already names, every substitution is the kernel's own
//! `all_elim`, and every rewrite is lifted from a subterm to the whole term by
//! `add_congr`, `mul_congr` or `succ_congr`. The search is bounded twice - by
//! depth and by a budget of expansions - so a goal it cannot reach is answered
//! `unsolved` instead of searched forever.
//!
//! What it does not do: no induction, no case analysis, no arithmetic on
//! numerals beyond what the rewrite rules fire on, and no goals that are not an
//! equation. `tests/prover.rs` states the corpus and the count, and
//! `tests/prover.rs::the_corpus_is_solved` fails the day the count moves down.

use std::sync::OnceLock;

use crate::kernel::{self, Error, Expr, Prop, Thm};
use crate::pi;
use crate::source::{self, Declaration, DeclarationKind, Diagnostic, Tactic, Term};

/// One rewrite rule: a theorem the kernel proves, read as `lhs = rhs` at fresh
/// variables, together with the function that builds it at any terms.
///
/// The two sides are not written here by hand. They are read off the theorem the
/// builder returns at `__r0 .. __rk`, so a pattern cannot disagree with the
/// theorem it stands for - the failure mode the statements matrix was written
/// for.
#[derive(Clone)]
pub struct Rule {
    pub name: &'static str,
    pub vars: Vec<String>,
    pub lhs: Expr,
    pub rhs: Expr,
    build: fn(&[Expr]) -> Result<Thm, Error>,
}

struct RuleDef {
    name: &'static str,
    arity: usize,
    build: fn(&[Expr]) -> Result<Thm, Error>,
}

fn add_comm(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::add_comm_at(&args[0], &args[1])
}
fn add_assoc(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::add_assoc_at(&args[0], &args[1], &args[2])
}
fn add4(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::add4_at(&args[0], &args[1], &args[2], &args[3])
}
fn add_zero(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::add_zero_at(&args[0])
}
fn zero_add(args: &[Expr]) -> Result<Thm, Error> {
    kernel::zero_add_ax(&args[0])
}
fn mul_comm(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::mul_comm_at(&args[0], &args[1])
}
fn mul_assoc(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::mul_assoc_at(&args[0], &args[1], &args[2])
}
fn mul_zero(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::mul_zero_at(&args[0])
}
fn zero_mul(args: &[Expr]) -> Result<Thm, Error> {
    kernel::zero_mul_ax(&args[0])
}
fn add_succ(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::add_succ_at(&args[0], &args[1])
}
fn mul_succ(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::mul_succ_at(&args[0], &args[1])
}
fn succ_mul(args: &[Expr]) -> Result<Thm, Error> {
    kernel::succ_mul_ax(&args[0], &args[1])
}
fn distrib(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::distrib_at(&args[0], &args[1], &args[2])
}
fn distrib_right(args: &[Expr]) -> Result<Thm, Error> {
    crate::peano::mul_distrib_right(&args[0], &args[1], &args[2])
}

/// The rules the prover rewrites with: the arithmetic laws of `peano`, in the
/// form that takes the terms the pattern matched. `add_succ` and `mul_succ` are
/// here because a numeral only meets the recursive equations once it is read as a
/// successor, which `numeral_steps` does.
const RULE_DEFS: &[RuleDef] = &[
    RuleDef { name: "add_comm", arity: 2, build: add_comm },
    RuleDef { name: "add_assoc", arity: 3, build: add_assoc },
    RuleDef { name: "add4", arity: 4, build: add4 },
    RuleDef { name: "add_zero", arity: 1, build: add_zero },
    RuleDef { name: "zero_add", arity: 1, build: zero_add },
    RuleDef { name: "mul_comm", arity: 2, build: mul_comm },
    RuleDef { name: "mul_assoc", arity: 3, build: mul_assoc },
    RuleDef { name: "mul_zero", arity: 1, build: mul_zero },
    RuleDef { name: "zero_mul", arity: 1, build: zero_mul },
    RuleDef { name: "add_succ", arity: 2, build: add_succ },
    RuleDef { name: "mul_succ", arity: 2, build: mul_succ },
    RuleDef { name: "succ_mul", arity: 2, build: succ_mul },
    RuleDef { name: "distrib", arity: 3, build: distrib },
    RuleDef { name: "distrib_right", arity: 3, build: distrib_right },
];

fn build_library() -> Vec<Rule> {
    RULE_DEFS
        .iter()
        .map(|definition| {
            let vars: Vec<String> = (0..definition.arity).map(|i| format!("__r{i}")).collect();
            let arguments: Vec<Expr> = vars.iter().map(|name| Expr::var(name)).collect();
            let sample = (definition.build)(&arguments)
                .expect("every rule builds at its own fresh variables");
            let (lhs, rhs) = match sample.concl() {
                Prop::Eq(lhs, rhs) => (lhs.clone(), rhs.clone()),
                other => panic!(
                    "rule `{}` is not an equation: {}",
                    definition.name,
                    crate::peano::show(other)
                ),
            };
            Rule { name: definition.name, vars, lhs, rhs, build: definition.build }
        })
        .collect()
}

/// The library, built once: fourteen arithmetic laws the kernel already proves.
pub fn library() -> &'static [Rule] {
    static LIBRARY: OnceLock<Vec<Rule>> = OnceLock::new();
    LIBRARY.get_or_init(build_library)
}

/// Which side of a term a path goes into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Left,
    Right,
}

/// A match of a pattern against a term: the term each pattern variable stands
/// for, in the order the variables were declared.
fn match_pattern(
    pattern: &Expr,
    subject: &Expr,
    vars: &[String],
    bound: &mut Vec<Option<Expr>>,
) -> bool {
    if let Expr::Var(name) = pattern {
        if let Some(index) = vars.iter().position(|v| v == name) {
            return match &bound[index] {
                Some(existing) => existing == subject,
                None => {
                    bound[index] = Some(subject.clone());
                    true
                }
            };
        }
    }
    match (pattern, subject) {
        (Expr::Var(a), Expr::Var(b)) => a == b,
        (Expr::Lit(a), Expr::Lit(b)) => a == b,
        (Expr::Succ(a), Expr::Succ(b)) => match_pattern(a, b, vars, bound),
        (Expr::Add(a, b), Expr::Add(c, d)) | (Expr::Mul(a, b), Expr::Mul(c, d)) => {
            match_pattern(a, c, vars, bound) && match_pattern(b, d, vars, bound)
        }
        _ => false,
    }
}

/// Every subterm, root first, as a path from the root.
fn positions(term: &Expr) -> Vec<Vec<Dir>> {
    let mut out = vec![Vec::new()];
    match term {
        Expr::Var(_) | Expr::Lit(_) | Expr::App(_, _) => {}
        Expr::Succ(a) => {
            for mut path in positions(a) {
                path.insert(0, Dir::Left);
                out.push(path);
            }
        }
        Expr::Add(a, b) | Expr::Mul(a, b) => {
            for mut path in positions(a) {
                path.insert(0, Dir::Left);
                out.push(path);
            }
            for mut path in positions(b) {
                path.insert(0, Dir::Right);
                out.push(path);
            }
        }
    }
    out
}

fn subterm<'a>(term: &'a Expr, path: &[Dir]) -> Option<&'a Expr> {
    let mut current = term;
    for step in path {
        current = match (current, step) {
            (Expr::Add(a, _), Dir::Left) | (Expr::Mul(a, _), Dir::Left) => a,
            (Expr::Add(_, b), Dir::Right) | (Expr::Mul(_, b), Dir::Right) => b,
            (Expr::Succ(a), Dir::Left) => a,
            _ => return None,
        };
    }
    Some(current)
}

fn replace(term: &Expr, path: &[Dir], with: &Expr) -> Option<Expr> {
    if path.is_empty() {
        return Some(with.clone());
    }
    match (term, path[0]) {
        (Expr::Add(a, b), Dir::Left) => {
            Some(Expr::Add(Box::new(replace(a, &path[1..], with)?), b.clone()))
        }
        (Expr::Add(a, b), Dir::Right) => {
            Some(Expr::Add(a.clone(), Box::new(replace(b, &path[1..], with)?)))
        }
        (Expr::Mul(a, b), Dir::Left) => {
            Some(Expr::Mul(Box::new(replace(a, &path[1..], with)?), b.clone()))
        }
        (Expr::Mul(a, b), Dir::Right) => {
            Some(Expr::Mul(a.clone(), Box::new(replace(b, &path[1..], with)?)))
        }
        (Expr::Succ(a), Dir::Left) => {
            Some(Expr::Succ(Box::new(replace(a, &path[1..], with)?)))
        }
        _ => { sigha_base::law!(catchall); None }
    }
}

/// Lift a proof about one subterm to a proof about the whole term.
///
/// `hole` proves `subterm = new_subterm`; the result proves `term = term` with
/// that one subterm replaced, and it is built only from the congruence rules, so
/// nothing in it is assumed.
fn lift(term: &Expr, path: &[Dir], hole: &Thm) -> Result<Thm, Error> {
    if path.is_empty() {
        return Ok(hole.clone());
    }
    match (term, path[0]) {
        (Expr::Add(a, b), Dir::Left) => {
            let inner = lift(a, &path[1..], hole)?;
            kernel::add_congr(&inner, &kernel::refl(b)?)
        }
        (Expr::Add(a, b), Dir::Right) => {
            let inner = lift(b, &path[1..], hole)?;
            kernel::add_congr(&kernel::refl(a)?, &inner)
        }
        (Expr::Mul(a, b), Dir::Left) => {
            let inner = lift(a, &path[1..], hole)?;
            kernel::mul_congr(&inner, &kernel::refl(b)?)
        }
        (Expr::Mul(a, b), Dir::Right) => {
            let inner = lift(b, &path[1..], hole)?;
            kernel::mul_congr(&kernel::refl(a)?, &inner)
        }
        (Expr::Succ(a), Dir::Left) => {
            let inner = lift(a, &path[1..], hole)?;
            kernel::succ_congr(&inner)
        }
        _ => Err(Error::Shape("lift: the path does not go into this term")),
    }
}

/// One rewrite step: the term after it, and the theorem that says the step is
/// the one the kernel checked.
struct Step {
    next: Expr,
    proof: Thm,
    /// Which law made it, or `None` for one of the numeral steps. The name is
    /// what `simplify` uses to pick the steps that only ever reduce, and
    /// `reversed` says whether the law was read backwards: `add_succ` forwards
    /// reduces `x + S(y)` and backwards grows it, so the name alone would let a
    /// loop into `simplify`.
    rule: Option<&'static str>,
    reversed: bool,
}

/// The steps that read a numeral rather than match a theorem.
///
/// `kernel::succ_lit` says `S(Lit n) = Lit (n + 1)` and `kernel::eval_lit`
/// computes `Lit a + Lit b`; both take numbers and not terms, so they cannot be a
/// `Rule` whose pattern is read off a theorem at fresh variables. They are here,
/// and they are still the kernel's own rules: every proof below is a `Thm`.
///
/// Without them a source `2` is a `Lit 2` and never a successor, so no recursive
/// equation fires on it and `a * 2 = a + a` has no proof at all.
fn numeral_steps(term: &Expr) -> Vec<Step> {
    let mut out = Vec::new();
    for path in positions(term) {
        let Some(subject) = subterm(term, &path) else { continue };
        let built: Option<(Expr, Thm, Option<&'static str>, bool)> = match subject {
            // Lit (n + 1) = S(Lit n): the numeral read as a successor, so the
            // recursive equations have something to fire on.
            Expr::Lit(n) if *n > 0 => kernel::succ_lit(n - 1)
                .and_then(|t| kernel::sym(&t))
                .ok()
                .map(|t| (Expr::Succ(Box::new(Expr::Lit(n - 1))), t, None, false)),
            // S(Lit n) = Lit (n + 1): the other direction, for a goal that says 3.
            Expr::Succ(inner) => match inner.as_ref() {
                Expr::Lit(n) => kernel::succ_lit(*n).ok().map(|t| {
                    let next = match t.concl() {
                        Prop::Eq(_, to) => to.clone(),
                        _ => Expr::Lit(*n),
                    };
                    (next, t, Some("succ_lit"), false)
                }),
                _ => { sigha_base::law!(catchall); None }
            },
            // Lit a + Lit b = Lit (a + b), and the same for *.
            Expr::Add(a, b) => match (a.as_ref(), b.as_ref()) {
                (Expr::Lit(x), Expr::Lit(y)) => kernel::eval_lit(kernel::Op::Add, *x, *y).ok().map(|t| {
                    let next = match t.concl() {
                        Prop::Eq(_, to) => to.clone(),
                        _ => Expr::Lit(0),
                    };
                    (next, t, None, false)
                }),
                _ => { sigha_base::law!(catchall); None }
            },
            Expr::Mul(a, b) => match (a.as_ref(), b.as_ref()) {
                (Expr::Lit(x), Expr::Lit(y)) => kernel::eval_lit(kernel::Op::Mul, *x, *y).ok().map(|t| {
                    let next = match t.concl() {
                        Prop::Eq(_, to) => to.clone(),
                        _ => Expr::Lit(0),
                    };
                    (next, t, None, false)
                }),
                _ => { sigha_base::law!(catchall); None }
            },
            _ => { sigha_base::law!(catchall); None }
        };
        let Some((next, proof, rule, reversed)) = built else { continue };
        let Some(next) = replace(term, &path, &next) else { continue };
        let Ok(proof) = lift(term, &path, &proof) else { continue };
        out.push(Step { next, proof, rule, reversed });
    }
    out
}

/// Every single rewrite of `term`, at every subterm, with every rule, in both
/// directions.
fn rewrites(term: &Expr, assumed: &[Prop]) -> Vec<Step> {
    let mut out = Vec::new();
    for path in positions(term) {
        let Some(subject) = subterm(term, &path) else { continue };
        for rule in library() {
            for reversed in [false, true] {
                let pattern = if reversed { &rule.rhs } else { &rule.lhs };
                let mut bound: Vec<Option<Expr>> = vec![None; rule.vars.len()];
                if !match_pattern(pattern, subject, &rule.vars, &mut bound) {
                    continue;
                }
                let Some(arguments) = bound.into_iter().collect::<Option<Vec<Expr>>>() else {
                    continue;
                };
                let Ok(theorem) = (rule.build)(&arguments) else { continue };
                let Ok(theorem) = (if reversed { kernel::sym(&theorem) } else { Ok(theorem) })
                else {
                    continue;
                };
                let Some(next) = replace(term, &path, match theorem.concl() {
                    Prop::Eq(_, to) => to,
                    _ => continue,
                }) else {
                    continue;
                };
                let Ok(proof) = lift(term, &path, &theorem) else { continue };
                out.push(Step { next, proof, rule: Some(rule.name), reversed });
            }
        }
    }
    out.extend(numeral_steps(term));
    out.extend(hypothesis_steps(term, assumed));
    out
}

/// The steps a goal may take because it assumed something.
///
/// An induction hypothesis is an equation, and an equation is a rewrite rule: the
/// hypothesis `p` is assumed with `kernel::assume` and its two sides are matched
/// as concrete terms, with no pattern variables, because the hypothesis is one
/// equation and not a family of them. A hypothesis that is not an equation
/// contributes nothing - there is no step it licenses.
fn hypothesis_steps(term: &Expr, assumed: &[Prop]) -> Vec<Step> {
    let mut out = Vec::new();
    for hypothesis in assumed {
        let Prop::Eq(left, right) = hypothesis else { continue };
        let Ok(theorem) = kernel::assume(hypothesis.clone()) else { continue };
        let Ok(theorem) = kernel::sym(&theorem) else { continue };
        for path in positions(term) {
            let Some(subject) = subterm(term, &path) else { continue };
            for (from, to, proof) in [
                (left, right, kernel::assume(hypothesis.clone())),
                (right, left, Ok(theorem.clone())),
            ] {
                if subject != from {
                    continue;
                }
                let Ok(proof) = proof else { continue };
                let Some(next) = replace(term, &path, to) else { continue };
                let Ok(proof) = lift(term, &path, &proof) else { continue };
                out.push(Step { next, proof, rule: Some("hypothesis"), reversed: false });
            }
        }
    }
    out
}

/// A key that makes two terms the same node in the search's visited set.
fn key(term: &Expr) -> String {
    match term {
        Expr::Var(name) => format!("v{name}"),
        Expr::Lit(n) => format!("#{n}"),
        Expr::Succ(a) => format!("S({})", key(a)),
        Expr::Add(a, b) => format!("+({},{})", key(a), key(b)),
        Expr::Mul(a, b) => format!("*({},{})", key(a), key(b)),
        Expr::App(name, args) => {
            let mut out = format!("a{name}(");
            for arg in args {
                out.push_str(&key(arg));
                out.push(',');
            }
            out.push(')');
            out
        }
    }
}

/// How hard the prover may look.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The longest chain of rewrites it will try.
    pub depth: usize,
    /// How many states it will expand in total, across every depth.
    pub budget: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { depth: 4, budget: 3_000 }
    }
}

/// A proof the kernel built, with what it cost.
#[derive(Clone, Debug)]
pub struct Proof {
    pub theorem: Thm,
    pub steps: usize,
}

/// The laws that only ever make a term smaller or plainer. A numeral read as a
/// successor is the one step that grows a term, and it is here because it is what
/// lets the recursive equations fire at all.
fn reducing(step: &Step) -> bool {
    if step.reversed {
        return false;
    }
    matches!(
        step.rule,
        None | Some("add_zero")
            | Some("zero_add")
            | Some("mul_zero")
            | Some("zero_mul")
            | Some("add_succ")
            | Some("mul_succ")
            | Some("succ_mul")
            | Some("distrib")
            | Some("distrib_right")
    )
}

/// Apply the reducing steps until nothing changes, carrying the proof.
///
/// This is not a heuristic: each step is a law, so the term it reaches is equal to
/// the term it started from and the chain is a proof. What it buys is that the
/// search starts from a term whose numerals have already been read as successors,
/// which is the six rewrites `a * 2` needs before any law applies to it.
fn simplify(term: &Expr, assumed: &[Prop], cap: usize) -> Result<(Expr, Thm, usize), Error> {
    let mut current = term.clone();
    let mut proof = kernel::refl(term)?;
    let mut steps = 0usize;
    while steps < cap {
        if matches!(current, Expr::Lit(_)) {
            break;
        }
        let Some(step) = rewrites(&current, assumed).into_iter().find(reducing) else { break };
        proof = kernel::trans(&proof, &step.proof)?;
        current = step.next;
        steps += 1;
    }
    Ok((current, proof, steps))
}

/// `Lit n` written as a tower of successors, which is the shape `pow_succ` builds.
fn successors(n: u128) -> Expr {
    let mut out = Expr::Lit(0);
    for _ in 0..n {
        out = Expr::Succ(Box::new(out));
    }
    out
}

/// Prove `Pow(base, exponent, value)` by computing the power forward.
///
/// A power is a relation and not a term, so there is nothing to rewrite: the way
/// to a proof is `pow_zero` for the first value and one `pow_succ` per step, with
/// each step's product normalised by `simplify` (which carries its own proof). The
/// exponent has to be a numeral, because a numeral is the only exponent whose
/// tower of successors is finite; anything else is `None`.
fn prove_power(
    base: &Expr,
    exponent: &Expr,
    value: &Expr,
    limits: Limits,
) -> Result<Option<Thm>, Error> {
    let Some(count) = numeral_value(exponent) else { return Ok(None) };
    let mut power = kernel::pow_zero(base)?;
    let mut current = Expr::Lit(1);
    for _ in 0..count {
        let (product, proof, _) = simplify(&(current.clone() * base.clone()), &[], 64)?;
        let step = kernel::pow_succ(&power, &proof)?;
        power = step;
        current = product;
    }
    // The exponent `pow_succ` built is a tower of successors; the goal may write
    // the same number as a numeral. They are equal, and `pow_congr` carries the
    // power across the equation.
    let built = successors(count);
    if key(&built) != key(exponent) {
        let Some(equation) = prove(&Prop::Eq(built, exponent.clone()), limits)? else {
            return Ok(None);
        };
        power = kernel::pow_congr(&equation.theorem, &power)?;
    }
    if key(&current) == key(value) {
        return Ok(Some(power));
    }
    // The computed value and the stated one differ as terms; they only have to be
    // equal, and `pow_congr` carries a power across an equation.
    let equation = match prove(&Prop::Eq(current.clone(), value.clone()), limits)? {
        Some(proof) => proof.theorem,
        None => return Ok(None),
    };
    Ok(Some(kernel::pow_congr(&equation, &power)?))
}

fn count_successors(term: &Expr) -> usize {
    numeral_value(term).map_or(0, |n| n as usize)
}

/// The number a term is, if it is a numeral written any of the ways a numeral can
/// be written.
fn numeral_value(term: &Expr) -> Option<u128> {
    match term {
        Expr::Lit(n) => Some(*n),
        Expr::Succ(inner) => numeral_value(inner).map(|n| n + 1),
        _ => { sigha_base::law!(catchall); None }
    }
}

/// The polynomial normal form of a term, or `None` when the term is outside the
/// fragment this decides: `+` and `*` over variables, with no numeral and no
/// successor.
///
/// The restriction is the soundness argument, not a convenience. Inside the
/// fragment the two sides of an equation are equal exactly when their normal forms
/// are, so two different normal forms refute the goal. A numeral would break that:
/// `2 * a` and `a + a` are equal in the naturals and have different normal forms
/// here, because a coefficient is not a monomial.
fn polynomial(term: &Expr) -> Option<Expr> {
    let mut monomials = monomials(term)?;
    monomials.sort_by_key(|m| key(&build_product(m)));
    let mut out: Option<Expr> = None;
    for monomial in &monomials {
        let product = build_product(monomial);
        out = Some(match out {
            None => product,
            Some(acc) => acc + product,
        });
    }
    Some(out.unwrap_or(Expr::Lit(0)))
}

fn monomials(term: &Expr) -> Option<Vec<Vec<Expr>>> {
    match term {
        Expr::Var(name) => Some(vec![vec![Expr::var(name)]]),
        Expr::Add(a, b) => {
            let mut out = monomials(a)?;
            out.extend(monomials(b)?);
            Some(out)
        }
        Expr::Mul(a, b) => {
            let left = monomials(a)?;
            let right = monomials(b)?;
            let mut out = Vec::new();
            for x in &left {
                for y in &right {
                    let mut product: Vec<Expr> = x.clone();
                    product.extend(y.iter().cloned());
                    product.sort_by_key(key);
                    out.push(product);
                }
            }
            Some(out)
        }
        _ => { sigha_base::law!(catchall); None }
    }
}

fn build_product(factors: &[Expr]) -> Expr {
    let mut out: Option<Expr> = None;
    for factor in factors {
        out = Some(match out {
            None => factor.clone(),
            Some(acc) => acc * factor.clone(),
        });
    }
    out.unwrap_or(Expr::Lit(1))
}

/// A right-nested sum of a list: `s1 + (s2 + (s3 + ...))`.
fn nest(list: &[Expr]) -> Option<Expr> {
    let mut out: Option<Expr> = None;
    for term in list.iter().rev() {
        out = Some(match out {
            None => term.clone(),
            Some(acc) => term.clone() + acc,
        });
    }
    out
}


/// `sum(a) + sum(b) = sum(a ++ b)`, by associativity, one element of `a` at a time.
fn append(left: &[Expr], right: &[Expr]) -> Result<Thm, Error> {
    match left {
        [] => {
            let whole = nest(right).ok_or(Error::Shape("append: an empty sum"))?;
            kernel::refl(&whole)
        }
        [first, rest @ ..] => {
            let whole_list: Vec<Expr> = left.iter().chain(right.iter()).cloned().collect();
            let whole = nest(&whole_list).ok_or(Error::Shape("append: an empty sum"))?;
            if rest.is_empty() {
                return kernel::refl(&whole);
            }
            let tail_sum = nest(rest).ok_or(Error::Shape("append: an empty tail"))?;
            let right_sum = nest(right).ok_or(Error::Shape("append: an empty sum"))?;
            let inner = append(rest, right)?;
            let moved = kernel::add_congr(&kernel::refl(first)?, &inner)?;
            // (first + tail) + right = first + (tail + right): associativity
            // forwards, because the left side is the sum of the two sums.
            let assoc = crate::peano::add_assoc_at(first, &tail_sum, &right_sum)?;
            kernel::trans(&kernel::trans(&assoc, &moved)?, &kernel::refl(&whole)?)
        }
    }
}

/// `x + (y + rest) = y + (x + rest)`: two adjacent summands exchanged.
fn swap(x: &Expr, y: &Expr, rest: &Expr) -> Result<Thm, Error> {
    let assoc = kernel::sym(&crate::peano::add_assoc_at(x, y, rest)?)?; // x+(y+rest) = (x+y)+rest
    let commuted = kernel::add_congr(&crate::peano::add_comm_at(x, y)?, &kernel::refl(rest)?)?;
    let reassoc = crate::peano::add_assoc_at(y, x, rest)?;
    kernel::trans(&kernel::trans(&assoc, &commuted)?, &reassoc)
}

/// Sort a list of summands by exchanging adjacent ones until they are in order,
/// carrying the proof of every exchange.
///
/// `start` proves `term = nest(list)`; the result is the sorted list and a proof
/// of `term = nest(sorted)`. The comparison is the term's own key, so the order
/// is total and the sort terminates; every exchange is `add_assoc` and
/// `add_comm` read through congruence, so the proof is a kernel term and not a
/// decision.
fn sort_list(list: &[Expr], start: Thm) -> Result<(Vec<Expr>, Thm), Error> {
    let mut current = list.to_vec();
    let mut theorem = start;
    let mut swapped = true;
    while swapped {
        swapped = false;
        for index in 0..current.len().saturating_sub(1) {
            if key(&current[index]) <= key(&current[index + 1]) {
                continue;
            }
            // The subterm that holds the two neighbours is `x + (y + tail)` when
            // something follows them and plain `x + y` when nothing does.
            let after: Vec<Expr> = current[index + 2..].to_vec();
            let exchange = if after.is_empty() {
                crate::peano::add_comm_at(&current[index], &current[index + 1])?
            } else {
                let tail = nest(&after).ok_or(Error::Shape("sort_list: an empty tail"))?;
                swap(&current[index], &current[index + 1], &tail)?
            };
            let mut path = Vec::new();
            for _ in 0..index {
                path.push(Dir::Right);
            }
            let whole = nest(&current).ok_or(Error::Shape("sort_list: an empty sum"))?;
            let lifted = lift(&whole, &path, &exchange)?;
            theorem = kernel::trans(&theorem, &lifted)?;
            current.swap(index, index + 1);
            swapped = true;
        }
    }
    Ok((current, theorem))
}

/// The product of a monomial: `[a, b, c]` reads as `a * (b * c)`.
fn nest_mul(list: &[Expr]) -> Option<Expr> {
    let mut out: Option<Expr> = None;
    for term in list.iter().rev() {
        out = Some(match out {
            None => term.clone(),
            Some(acc) => term.clone() * acc,
        });
    }
    out
}

/// The terms of a polynomial, one monomial product per entry.
fn mono_terms(monomials: &[Vec<Expr>]) -> Result<Vec<Expr>, Error> {
    monomials
        .iter()
        .map(|mono| nest_mul(mono).ok_or(Error::Shape("poly: an empty monomial")))
        .collect()
}

/// The sum of a polynomial: its monomial products, added right to left.
fn poly_sum(monomials: &[Vec<Expr>]) -> Result<Expr, Error> {
    nest(&mono_terms(monomials)?).ok_or(Error::Shape("poly: an empty polynomial"))
}

/// `nest_mul(left) * nest_mul(right) = nest_mul(left ++ right)`: `append` with
/// `mul_assoc` in place of `add_assoc`.
fn mul_append(left: &[Expr], right: &[Expr]) -> Result<Thm, Error> {
    match left {
        [] => {
            let whole = nest_mul(right).ok_or(Error::Shape("mul_append: an empty product"))?;
            kernel::refl(&whole)
        }
        [first, rest @ ..] => {
            let whole_list: Vec<Expr> = left.iter().chain(right.iter()).cloned().collect();
            let whole =
                nest_mul(&whole_list).ok_or(Error::Shape("mul_append: an empty product"))?;
            if rest.is_empty() {
                return kernel::refl(&whole);
            }
            let tail = nest_mul(rest).ok_or(Error::Shape("mul_append: an empty tail"))?;
            let right_product =
                nest_mul(right).ok_or(Error::Shape("mul_append: an empty product"))?;
            let inner = mul_append(rest, right)?;
            let moved = kernel::mul_congr(&kernel::refl(first)?, &inner)?;
            // `(first * tail) * right = first * (tail * right)`, forwards.
            let assoc = crate::peano::mul_assoc_at(first, &tail, &right_product)?;
            kernel::trans(&kernel::trans(&assoc, &moved)?, &kernel::refl(&whole)?)
        }
    }
}

/// `x * (y * rest) = y * (x * rest)`: two adjacent factors exchanged.
fn mul_swap(x: &Expr, y: &Expr, rest: &Expr) -> Result<Thm, Error> {
    let assoc = kernel::sym(&crate::peano::mul_assoc_at(x, y, rest)?)?;
    let commuted = kernel::mul_congr(&crate::peano::mul_comm_at(x, y)?, &kernel::refl(rest)?)?;
    let reassoc = crate::peano::mul_assoc_at(y, x, rest)?;
    kernel::trans(&kernel::trans(&assoc, &commuted)?, &reassoc)
}

/// Sort the factors of one monomial, the same exchange sort `sort_list` runs,
/// with `mul_comm` and `mul_assoc` as the two steps.
fn sort_factors(list: &[Expr], start: Thm) -> Result<(Vec<Expr>, Thm), Error> {
    let mut current = list.to_vec();
    let mut theorem = start;
    let mut swapped = true;
    while swapped {
        swapped = false;
        for index in 0..current.len().saturating_sub(1) {
            if key(&current[index]) <= key(&current[index + 1]) {
                continue;
            }
            let after: Vec<Expr> = current[index + 2..].to_vec();
            let exchange = if after.is_empty() {
                crate::peano::mul_comm_at(&current[index], &current[index + 1])?
            } else {
                let tail = nest_mul(&after).ok_or(Error::Shape("sort_factors: an empty tail"))?;
                mul_swap(&current[index], &current[index + 1], &tail)?
            };
            let mut path = Vec::new();
            for _ in 0..index {
                path.push(Dir::Right);
            }
            let whole = nest_mul(&current).ok_or(Error::Shape("sort_factors: an empty product"))?;
            let lifted = lift(&whole, &path, &exchange)?;
            theorem = kernel::trans(&theorem, &lifted)?;
            current.swap(index, index + 1);
            swapped = true;
        }
    }
    Ok((current, theorem))
}

/// One monomial times one monomial: the factors joined and sorted, and the proof
/// that the product is that one.
fn mono_mul(left: &[Expr], right: &[Expr]) -> Result<(Vec<Expr>, Thm), Error> {
    let joined: Vec<Expr> = left.iter().chain(right.iter()).cloned().collect();
    let product = nest_mul(&joined).ok_or(Error::Shape("mono_mul: an empty product"))?;
    let appended = mul_append(left, right)?;
    sort_factors(&joined, kernel::trans(&appended, &kernel::refl(&product)?)?)
}

/// How many monomials the expansion may produce before it gives up and leaves
/// the goal to the search. Measured, not chosen for looks: `(a+b+c)*(a+b+c)` is
/// nine monomials and closes, and a bound keeps a large product from spending
/// the whole budget on a proof nobody asked for.
const POLY_LIMIT: usize = 64;

/// One monomial times every monomial of a polynomial: `head * poly_sum(qs)`.
fn expand_row(
    factors: &[Expr],
    right: &[Vec<Expr>],
) -> Result<(Vec<Vec<Expr>>, Thm), Error> {
    let head = nest_mul(factors).ok_or(Error::Shape("expand_row: an empty product"))?;
    let first = &right[0];
    let (monomial, first_proof) = mono_mul(factors, first)?;
    if right.len() == 1 {
        return Ok((vec![monomial], first_proof));
    }
    let (rest, rest_proof) = expand_row(factors, &right[1..])?;
    let first_sum = nest_mul(first).ok_or(Error::Shape("expand_row: an empty product"))?;
    let rest_sum = poly_sum(&right[1..])?;
    // `head * (first + rest) = head * first + head * rest`.
    let split = crate::peano::distrib_at(&head, &first_sum, &rest_sum)?;
    let joined = kernel::add_congr(&first_proof, &rest_proof)?;
    let mut monomials = vec![monomial.clone()];
    monomials.extend(rest.iter().cloned());
    let app = append(&vec![nest_mul(&monomial).ok_or(Error::Shape("expand_row: an empty monomial"))?], &mono_terms(&rest)?)?;
    Ok((monomials, kernel::trans(&kernel::trans(&split, &joined)?, &app)?))
}

/// Every monomial of the left polynomial times every monomial of the right one.
fn expand_mul(
    left: &[Vec<Expr>],
    right: &[Vec<Expr>],
) -> Result<(Vec<Vec<Expr>>, Thm), Error> {
    let (row, row_proof) = expand_row(&left[0], right)?;
    if left.len() == 1 {
        return Ok((row, row_proof));
    }
    let (rest, rest_proof) = expand_mul(&left[1..], right)?;
    let first_sum = nest_mul(&left[0]).ok_or(Error::Shape("expand_mul: an empty product"))?;
    let rest_sum = poly_sum(&left[1..])?;
    let right_sum = poly_sum(right)?;
    // `(first + rest) * right = first * right + rest * right`.
    let split = crate::peano::mul_distrib_right(&right_sum, &first_sum, &rest_sum)?;
    let joined = kernel::add_congr(&row_proof, &rest_proof)?;
    let mut monomials = row.clone();
    monomials.extend(rest.iter().cloned());
    let app = append(&mono_terms(&row)?, &mono_terms(&rest)?)?;
    Ok((monomials, kernel::trans(&kernel::trans(&split, &joined)?, &app)?))
}

/// Write a term as a polynomial: its monomials, and the proof that the term is
/// their sum.
///
/// A sum adds the two monomial lists, a product multiplies them out with the
/// distributive law, and every other term is one monomial of one factor. Each
/// monomial keeps its factors sorted, so two polynomials that are the same up to
/// the order of their monomials have the same `key` once the lists are sorted.
fn expand(term: &Expr) -> Result<(Vec<Vec<Expr>>, Thm), Error> {
    match term {
        Expr::Add(a, b) => {
            let (left, left_proof) = expand(a)?;
            let (right, right_proof) = expand(b)?;
            let mut monomials = left.clone();
            monomials.extend(right.iter().cloned());
            if monomials.len() > POLY_LIMIT {
                return Err(Error::Shape("expand: too many monomials"));
            }
            let merged = poly_sum(&monomials)?;
            let joined = kernel::add_congr(&left_proof, &right_proof)?;
            if *joined.concl() == Prop::Eq(term.clone(), merged) {
                return Ok((monomials, joined));
            }
            let app = append(&mono_terms(&left)?, &mono_terms(&right)?)?;
            Ok((monomials, kernel::trans(&joined, &app)?))
        }
        Expr::Mul(a, b) => {
            let (left, left_proof) = expand(a)?;
            let (right, right_proof) = expand(b)?;
            if left.len() * right.len() > POLY_LIMIT {
                return Err(Error::Shape("expand: too many monomials"));
            }
            let (monomials, product) = expand_mul(&left, &right)?;
            let merged = poly_sum(&monomials)?;
            let joined = kernel::mul_congr(&left_proof, &right_proof)?;
            if *joined.concl() == Prop::Eq(term.clone(), merged) {
                return Ok((monomials, joined));
            }
            Ok((monomials, kernel::trans(&joined, &product)?))
        }
        _ => {
            sigha_base::law!(catchall);
            Ok((vec![vec![term.clone()]], kernel::refl(term)?))
        }
    }
}

/// `left = right` when both sides have the same polynomial normal form.
///
/// The order on the integers is written as `<=` between two sums, so a proof
/// about it has to move summands around; this is the lemma that does it, and it
/// is the same normal form the prover closes a goal with, not a second one.
pub(crate) fn sum_equal(left: &Expr, right: &Expr) -> Result<Thm, Error> {
    let (left_list, left_proof) = normalise(left)?;
    let (right_list, right_proof) = normalise(right)?;
    let left_term = nest(&left_list).ok_or(Error::Shape("sum_equal: an empty sum"))?;
    let right_term = nest(&right_list).ok_or(Error::Shape("sum_equal: an empty sum"))?;
    if key(&left_term) != key(&right_term) {
        return Err(Error::Mismatch(
            "sum_equal: the two sides have different normal forms",
        ));
    }
    kernel::trans(&left_proof, &kernel::sym(&right_proof)?)
}

/// The polynomial normal form of a term: its monomials in order, and the proof
/// that the term equals their sum.
fn normalise(term: &Expr) -> Result<(Vec<Expr>, Thm), Error> {
    let (monomials, start) = expand(term)?;
    sort_list(&mono_terms(&monomials)?, start)
}

/// Prove `goal` if a chain of rewrites reaches its right side from its left one.
///
/// `Ok(None)` means the search ended without a proof: either the goal is not an
/// equation, or no chain was found inside the bounds. It never means "probably
/// true".
///
/// The search runs from both ends at once and stops where the two meet. One
/// direction alone reaches `a * 2 = a + a` in six rewrites - a numeral is only a
/// successor after `numeral_steps` reads it, so the chain is longer than the
/// statement looks - and a breadth-first search to depth six is 3000 states wide.
/// Meeting in the middle is the same six rewrites at half the width.
pub fn prove(goal: &Prop, limits: Limits) -> Result<Option<Proof>, Error> {
    prove_with(goal, &[], limits)
}

/// `prove`, with equations a goal is allowed to assume as rewrite rules.
///
/// The assumptions are not axioms: each one enters the proof through
/// `kernel::assume`, so the theorem the search builds carries it as a hypothesis
/// and the caller has to discharge it - which is exactly what `imp_intro` and
/// `kernel::induction` do.
pub fn prove_with(
    goal: &Prop,
    assumed: &[Prop],
    limits: Limits,
) -> Result<Option<Proof>, Error> {
    let mut binders = Vec::new();
    let mut body = goal;
    while let Prop::All(name, inner) = body {
        binders.push(name.clone());
        body = inner;
    }
    // `p -> q`: assume `p` and prove `q` with it, then discharge it. An equation
    // among the assumptions is a rewrite rule; anything else is assumed and
    // unused, and `imp_intro` refuses a premise that does not carry it - so a
    // hypothesis the proof did not need is not silently dropped.
    if let Prop::Imp(antecedent, consequent) = body {
        let assumed: Vec<Prop> = vec![(**antecedent).clone()];
        let Some(inner) = prove_with(consequent, &assumed, limits)? else {
            return Ok(None);
        };
        let mut theorem = match kernel::imp_intro(antecedent, &inner.theorem) {
            Ok(theorem) => theorem,
            Err(_) => return Ok(None),
        };
        for name in binders.iter().rev() {
            theorem = kernel::all_intro(name, &theorem)?;
        }
        if theorem.concl() != goal {
            return Err(Error::Mismatch(
                "prove: the implication proof does not conclude the goal it was given",
            ));
        }
        return Ok(Some(Proof { theorem, steps: inner.steps }));
    }
    if let Prop::Pow(base, exponent, value) = body {
        let Some(theorem) = prove_power(base, exponent, value, limits)? else {
            return Ok(None);
        };
        let mut theorem = theorem;
        for name in binders.iter().rev() {
            theorem = kernel::all_intro(name, &theorem)?;
        }
        if theorem.concl() != goal {
            return Err(Error::Mismatch(
                "prove: the power proof does not conclude the goal it was given",
            ));
        }
        return Ok(Some(Proof { theorem, steps: count_successors(exponent) }));
    }
    let (lhs, rhs) = match body {
        Prop::Eq(lhs, rhs) => (lhs.clone(), rhs.clone()),
        _ => return Ok(None),
    };
    // Two different normal forms refute the goal, so the search never runs: a
    // false identity costs a normal form and not a budget.
    // Only when nothing is assumed: a hypothesis can make two different normal
    // forms equal - `a + b = c -> b + a = c` is one - so the decision is only a
    // refutation for a closed goal.
    if assumed.is_empty() && refuted(body) {
        return Ok(None);
    }
    // Both sides in normal form, and the two normal forms compared. A sum in
    // whatever order, a product of sums multiplied out, a monomial's factors in
    // whatever order: all of it lands on one canonical term, so two goals that
    // are the same identity have the same normal form and the proof is the two
    // normalising proofs joined at the middle. This is where a permutation of ten
    // summands is closed without searching.
    if assumed.is_empty() {
        if let (Ok((left, left_proof)), Ok((right, right_proof))) =
            (normalise(&lhs), normalise(&rhs))
        {
            if let (Some(left_term), Some(right_term)) = (nest(&left), nest(&right)) {
                if key(&left_term) == key(&right_term) {
                    let mut theorem = kernel::trans(&left_proof, &kernel::sym(&right_proof)?)?;
                    for name in binders.iter().rev() {
                        theorem = kernel::all_intro(name, &theorem)?;
                    }
                    if theorem.concl() != goal {
                        return Err(Error::Mismatch(
                            "prove: the normal forms do not conclude the goal they were given",
                        ));
                    }
                    return Ok(Some(Proof { theorem, steps: 0 }));
                }
            }
        }
    }
    let (lhs_plain, lhs_proof, lhs_steps) = simplify(&lhs, assumed, 64)?;
    let (rhs_plain, rhs_proof, rhs_steps) = simplify(&rhs, assumed, 64)?;
    let Some((middle, middle_steps)) = meet_in_the_middle(&lhs_plain, &rhs_plain, assumed, limits)? else {
        return Ok(None);
    };
    let mut theorem = kernel::trans(&lhs_proof, &middle)?;
    theorem = kernel::trans(&theorem, &kernel::sym(&rhs_proof)?)?;
    for name in binders.iter().rev() {
        theorem = kernel::all_intro(name, &theorem)?;
    }
    if theorem.concl() != goal {
        return Err(Error::Mismatch(
            "prove: the proof does not conclude the goal it was given",
        ));
    }
    Ok(Some(Proof { theorem, steps: lhs_steps + middle_steps + rhs_steps }))
}

/// One side of the search: every term it reached, and the proof that the term it
/// started from is equal to it.
struct Frontier {
    terms: std::collections::HashMap<String, (Expr, Thm)>,
    queue: Vec<String>,
}

impl Frontier {
    fn start(term: &Expr) -> Result<Frontier, Error> {
        let mut terms = std::collections::HashMap::new();
        terms.insert(key(term), (term.clone(), kernel::refl(term)?));
        Ok(Frontier { terms, queue: vec![key(term)] })
    }
}

/// Rewrite from both ends until the two sides reach the same term.
fn meet_in_the_middle(
    lhs: &Expr,
    rhs: &Expr,
    assumed: &[Prop],
    limits: Limits,
) -> Result<Option<(Thm, usize)>, Error> {
    let mut left = Frontier::start(lhs)?;
    let mut right = Frontier::start(rhs)?;
    if left.terms.contains_key(&key(rhs)) {
        let proof = left.terms.remove(&key(rhs)).map(|(_, t)| t).unwrap_or(kernel::refl(lhs)?);
        return Ok(Some((proof, 0)));
    }
    let mut budget = limits.budget;
    for _ in 0..limits.depth {
        for side in [0u8, 1u8] {
            let (near, far) = if side == 0 {
                (&mut left, &right)
            } else {
                (&mut right, &left)
            };
            let mut next: Vec<String> = Vec::new();
            for queued in std::mem::take(&mut near.queue) {
                let Some((term, proof)) = near.terms.get(&queued).cloned() else { continue };
                if budget == 0 {
                    return Ok(None);
                }
                budget -= 1;
                for step in rewrites(&term, assumed) {
                    let step_key = key(&step.next);
                    if near.terms.contains_key(&step_key) {
                        continue;
                    }
                    let joined = kernel::trans(&proof, &step.proof)?;
                    // The two sides meet here: one proof runs from the left term
                    // to this one, the other from the right term to it.
                    if let Some((_, from_right)) = far.terms.get(&step_key) {
                        let back = kernel::sym(from_right)?;
                        let mut theorem = kernel::trans(&joined, &back)?;
                        if side == 1 {
                            theorem = kernel::sym(&theorem)?;
                        }
                        return Ok(Some((theorem, 1)));
                    }
                    near.terms.insert(step_key.clone(), (step.next, joined));
                    next.push(step_key);
                }
            }
            near.queue = next;
        }
    }
    Ok(None)
}

/// The statement of a declaration as a type of the Pi layer: one Pi per binder,
/// the kernel's proposition at the end.
///
/// This is the elaboration the prover did not have: until now a goal was a kernel
/// `Prop` and nothing else, so the Pi layer could not be asked about it. Now the
/// statement has a type - `Pi (a : Nat). Pi (b : Nat). Prop(a + b = b + a)` - and
/// `pi::infer` types it.
pub fn pi_statement(declaration: &Declaration) -> Result<pi::Term, Diagnostic> {
    Ok(to_pi_type(&statement_of(declaration)?))
}

fn to_pi_type(prop: &Prop) -> pi::Term {
    match prop {
        Prop::All(name, body) => pi::Term::pi(name, pi::Term::nat(), to_pi_type(body)),
        other => pi::Term::prop(other.clone()),
    }
}

/// The prover's answer as a term of the Pi layer.
///
/// The kernel's `All` is the Pi over the naturals at `Prop`, so a closed universal
/// the prover proved is exactly an inhabitant of `Π (x : Nat). Prop(body)`. That
/// is the one place the two layers meet, and it is the kernel's theorem that is
/// read - not a second proof written in a second language. A goal that is not a
/// universal, or a proof that carries a hypothesis, is refused by `pi::Term::all`
/// itself rather than by a check here.
pub fn as_pi(proof: &Proof) -> Result<pi::Term, Error> {
    pi::Term::all(&proof.theorem)
}

/// Prove a goal by induction on one of the variables it binds.
///
/// The kernel's `induction` wants three things: the proposition with the variable
/// free, a base at zero, and a step at the successor that carries the proposition
/// as a hypothesis. The base and the step are both goals, so the search closes
/// them - the step with the proposition itself available as a rewrite rule, which
/// is what makes an induction hypothesis usable rather than decorative.
///
/// The step is allowed to ignore its hypothesis, and the kernel refuses a step
/// that assumed nothing. The way through is the one the kernel's own doc names: a
/// step that needs nothing from `p` carries it inside a conjunction
/// (`and_intro` of the assumption and the goal) and takes the goal back out with
/// `and_elim_right`, so `p` is still a hypothesis of the step.
///
/// `Ok(None)` when no variable works: the goal may not be an equation, or a case
/// may be out of the search's reach.
pub fn prove_by_induction(goal: &Prop, limits: Limits) -> Result<Option<Proof>, Error> {
    let mut binders = Vec::new();
    let mut body = goal;
    while let Prop::All(name, inner) = body {
        binders.push(name.clone());
        body = inner;
    }
    if !matches!(body, Prop::Eq(_, _)) {
        return Ok(None);
    }
    for variable in &binders {
        if !kernel::mentions(body, variable) {
            continue;
        }
        let at_zero = kernel::subst(body, variable, &Expr::Lit(0))?;
        let Some(base) = prove(&at_zero, limits)? else { continue };
        let at_successor =
            kernel::subst(body, variable, &Expr::Succ(Box::new(Expr::var(variable))))?;
        let Some(step) = prove_with(&at_successor, std::slice::from_ref(body), limits)? else {
            continue;
        };
        let mut step = step.theorem;
        if !step.hyps().contains(body) {
            let assumed = kernel::assume(body.clone())?;
            step = kernel::and_elim_right(&kernel::and_intro(&assumed, &step)?)?;
        }
        let mut theorem = match kernel::induction(variable, body, &base.theorem, &step) {
            Ok(theorem) => theorem,
            Err(_) => continue,
        };
        for name in binders.iter().rev() {
            if name == variable {
                continue;
            }
            theorem = kernel::all_intro(name, &theorem)?;
        }
        if theorem.concl() != goal {
            continue;
        }
        return Ok(Some(Proof { theorem, steps: base.steps + 1 }));
    }
    Ok(None)
}

/// Is this equation refuted by the polynomial decision?
///
/// The two sides are equal exactly when their normal forms are, inside the
/// fragment `polynomial` accepts, so two different normal forms are a refutation
/// and not a failure to find a proof. Nothing else is decided here.
fn refuted(body: &Prop) -> bool {
    let Prop::Eq(lhs, rhs) = body else { return false };
    match (polynomial(lhs), polynomial(rhs)) {
        (Some(left), Some(right)) => key(&left) != key(&right),
        _ => false,
    }
}

/// Everything the prover knows, in the order it tries it: the search, then
/// induction on a variable.
pub fn prove_goal(goal: &Prop, limits: Limits) -> Result<Option<Proof>, Error> {
    if let Some(proof) = prove(goal, limits)? {
        return Ok(Some(proof));
    }
    // A refuted goal is answered, not retried: induction would search the same
    // false statement at every variable it binds.
    let mut body = goal;
    while let Prop::All(_, inner) = body {
        body = inner;
    }
    if refuted(body) {
        return Ok(None);
    }
    prove_by_induction(goal, limits)
}

/// What the prover did with one declaration of a source file.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub name: String,
    pub statement: Prop,
    pub proof: Option<Proof>,
}

impl Outcome {
    pub fn solved(&self) -> bool {
        self.proof.is_some()
    }
}

/// A source term in a proposition position, lowered to a kernel proposition.
fn to_prop(term: &Term) -> Result<Prop, String> {
    match term {
        // `a ^ b = c` is the kernel's `Pow(a, b, c)`: a power is a relation and
        // not a term, so this is the one place a `Pow` may appear.
        Term::Eq(left, right) => match left.as_ref() {
            Term::Pow(base, exponent) => Ok(Prop::Pow(
                to_expr(base)?,
                to_expr(exponent)?,
                to_expr(right)?,
            )),
            _ => { sigha_base::law!(catchall); Ok(Prop::Eq(to_expr(left)?, to_expr(right)?)) }
        },
        Term::Arrow(left, right) => Ok(Prop::Imp(
            Box::new(to_prop(left)?),
            Box::new(to_prop(right)?),
        )),
        Term::And(left, right) => Ok(Prop::And(
            Box::new(to_prop(left)?),
            Box::new(to_prop(right)?),
        )),
        Term::Ident(name) if name == "False" => Ok(Prop::False),
        Term::Ident(name) => Err(format!(
            "`{name}` is a name, and this kernel has no propositional atoms: \
             a proposition is an equation, a connective, or a quantifier"
        )),
        other => Err(format!("`{}` is not a proposition", show_term(other))),
    }
}

/// A source term in an arithmetic position, lowered to a kernel term.
fn to_expr(term: &Term) -> Result<Expr, String> {
    match term {
        Term::NatLit(value) => Ok(Expr::Lit(*value)),
        Term::Ident(name) => Ok(Expr::var(name)),
        Term::Add(left, right) => Ok(to_expr(left)? + to_expr(right)?),
        Term::Mul(left, right) => Ok(to_expr(left)? * to_expr(right)?),
        Term::Succ(inner) => Ok(Expr::Succ(Box::new(to_expr(inner)?))),
        other => Err(format!("`{}` is not a natural-number term", show_term(other))),
    }
}

fn show_term(term: &Term) -> String {
    match term {
        Term::NatLit(value) => value.to_string(),
        Term::Ident(name) => name.clone(),
        Term::Add(left, right) => format!("({} + {})", show_term(left), show_term(right)),
        Term::Mul(left, right) => format!("({} * {})", show_term(left), show_term(right)),
        Term::Pow(left, right) => format!("({} ^ {})", show_term(left), show_term(right)),
        Term::Succ(inner) => format!("S({})", show_term(inner)),
        Term::Eq(left, right) => format!("({} = {})", show_term(left), show_term(right)),
        Term::Arrow(left, right) => format!("({} -> {})", show_term(left), show_term(right)),
        Term::And(left, right) => format!("({} /\\ {})", show_term(left), show_term(right)),
    }
}

/// The statement a declaration makes, with its binders closed over it.
pub fn statement_of(declaration: &Declaration) -> Result<Prop, Diagnostic> {
    let type_expr = declaration.type_expr.as_ref().ok_or_else(|| Diagnostic {
        span: declaration.span,
        message: "a theorem needs a statement after `:`".to_string(),
    })?;
    let mut prop = to_prop(type_expr).map_err(|message| Diagnostic {
        span: declaration.span,
        message,
    })?;
    for binder in declaration.binders.iter().rev() {
        for name in binder.names.iter().rev() {
            prop = Prop::All(name.clone(), Box::new(prop));
        }
    }
    Ok(prop)
}

/// Prove every `:= by auto` declaration in a source file.
///
/// A declaration with a proof script is refused rather than skipped: this build
/// proves goals, it does not replay proof scripts, and a file that half-runs
/// would be a file whose result means nothing.
pub fn check_source(text: &str, limits: Limits) -> Result<Vec<Outcome>, Diagnostic> {
    let module = source::parse(text)?;
    let mut outcomes = Vec::new();
    for declaration in &module.declarations {
        if declaration.kind == DeclarationKind::Definition {
            return Err(Diagnostic {
                span: declaration.span,
                message: "definitions are not proved by this build".to_string(),
            });
        }
        match &declaration.proof {
            source::Proof::Tactics(tactics)
                if tactics.len() == 1 && tactics.first() == Some(&Tactic::Auto) => {}
            _ => {
                return Err(Diagnostic {
                    span: declaration.span,
                    message: "this build proves `:= by auto` and nothing else".to_string(),
                })
            }
        }
        let statement = statement_of(declaration)?;
        let proof = prove_goal(&statement, limits).map_err(|error| Diagnostic {
            span: declaration.span,
            message: format!("the kernel refused a search step: {error:?}"),
        })?;
        let name = declaration
            .name
            .clone()
            .unwrap_or_else(|| format!("example at line {}", declaration.span.line));
        outcomes.push(Outcome { name, statement, proof });
    }
    Ok(outcomes)
}

/// The prover's tests: goals in, kernel-checked proofs out.
///
/// Every goal here is written the way a person writes one - `theorem name (a b :
/// Nat) : a + b = b + a := by auto` - and the prover has to find the proof
/// itself. Nothing here builds a `Thm`, names a rule, or writes a step: the only
/// thing asserted about a solved goal is that the kernel's own value concludes
/// exactly the statement that was written down.
///
/// Two counts are pinned. `SOLVED` is how many goals the prover closes unaided,
/// and it is the number that has to go up; `three_terms` pins how many rewrite
/// steps one of them takes, so a prover that got slower says so here.
///
/// These live here rather than in `tests/` because the crate's matrix gate asks
/// every test in `crates/burhan/tests` to be the evidence of a matrix cell, and no
/// cell is about the prover.
#[cfg(test)]
mod tests {
    use super::*;

    /// The goals, in source, exactly as a user would write them.
///
/// The declarations start at column 1 because the parser ends a `by` script on a
/// line that begins a new declaration in the first column: an indented `theorem`
/// is read as another tactic. That is the parser's rule, not this file's choice.
    const CORPUS: &str = r#"burhan 1

theorem add_comm_goal (a b : Nat) : a + b = b + a := by auto
theorem add_assoc_goal (a b c : Nat) : (a + b) + c = a + (b + c) := by auto
theorem add_zero_goal (a : Nat) : a + 0 = a := by auto
theorem zero_add_goal (a : Nat) : 0 + a = a := by auto
theorem mul_comm_goal (a b : Nat) : a * b = b * a := by auto
theorem mul_assoc_goal (a b c : Nat) : (a * b) * c = a * (b * c) := by auto
theorem mul_zero_goal (a : Nat) : a * 0 = 0 := by auto
theorem zero_mul_goal (a : Nat) : 0 * a = 0 := by auto
theorem distrib_goal (a b c : Nat) : a * (b + c) = a * b + a * c := by auto
theorem distrib_right_goal (a b c : Nat) : (a + b) * c = a * c + b * c := by auto
theorem three_terms (a b c : Nat) : a + b + c = c + b + a := by auto
theorem add4_goal (a b c d : Nat) : (a + b) + (c + d) = (a + c) + (b + d) := by auto
theorem ground_add : 2 + 3 = 5 := by auto
theorem ground_mul : 2 * 3 = 6 := by auto
theorem plus_two (a : Nat) : a + 2 = 2 + a := by auto
theorem times_two (a : Nat) : a * 2 = a + a := by auto
theorem two_times (a : Nat) : 2 * a = a + a := by auto
theorem times_three (a : Nat) : a * 3 = a + a + a := by auto
theorem two_distrib (a b : Nat) : (a + b) * 2 = a * 2 + b * 2 := by auto
theorem square (a b : Nat) : (a + b) * (a + b) = a * a + a * b + b * a + b * b := by auto
theorem swap4 (a b c d : Nat) : a + (b + c) + d = d + (c + b) + a := by auto
theorem square_pow (a : Nat) : a ^ 2 = a * a := by auto
theorem cube_pow (a : Nat) : a ^ 3 = a * a * a := by auto
theorem one_pow (a : Nat) : a ^ 1 = a := by auto
theorem zero_pow (a : Nat) : a ^ 0 = 1 := by auto
theorem sum_square (a b : Nat) : (a + b) ^ 2 = (a + b) * (a + b) := by auto
theorem succ_shift (a : Nat) : a + S(0) = S(a) := by auto
theorem mixed_deep (a b : Nat) : (a + b) * (a + b) + 0 = a * a + a * b + b * a + b * b := by auto
theorem with_hypothesis (a b : Nat) : a = b -> a + 0 = b + 0 := by auto
theorem comm_under_hypothesis (a b c : Nat) : a + b = c -> b + a = c := by auto
theorem reorder5 (a b c d e : Nat) : a + (b + (c + (d + e))) = e + (d + (c + (b + a))) := by auto
theorem reorder6 (a b c d e f : Nat) : a + (b + (c + (d + (e + f)))) = f + (e + (d + (c + (b + a)))) := by auto
theorem reorder8 (a b c d e f g h : Nat) : a + (b + (c + (d + (e + (f + (g + h)))))) = h + (g + (f + (e + (d + (c + (b + a)))))) := by auto
theorem reorder10 (a b c d e f g h i j : Nat) : a + (b + (c + (d + (e + (f + (g + (h + (i + j)))))))) = j + (i + (h + (g + (f + (e + (d + (c + (b + a)))))))) := by auto
theorem square3 (a b c : Nat) : (a + b + c) * (a + b + c) = a * a + a * b + a * c + b * a + b * b + b * c + c * a + c * b + c * c := by auto
theorem square3_reordered (a b c : Nat) : (a + b + c) * (a + b + c) = c * c + b * b + a * a + c * b + b * c + a * c + c * a + b * a + a * b := by auto
theorem square4 (a b c d : Nat) : (a + b + c + d) * (a + b + c + d) = a * a + a * b + a * c + a * d + b * a + b * b + b * c + b * d + c * a + c * b + c * c + c * d + d * a + d * b + d * c + d * d := by auto
theorem dist3_right (a b c d : Nat) : (a + b + c) * d = a * d + b * d + c * d := by auto
theorem dist3_left (a b c d : Nat) : d * (a + b + c) = d * a + d * b + d * c := by auto
theorem quad_reordered (a b c d : Nat) : (b + a) * (d + c) = a * c + b * d + a * d + b * c := by auto
theorem sum_under_succ (a b c : Nat) : S(a + b + c) = S(c + a + b) := by auto
"#;

    /// How many goals of `CORPUS` the prover closes on its own. The number only
    /// goes up: a change that loses one is a change that has to explain itself.
    const SOLVED: usize = 41;

    #[test]
    fn every_proof_is_a_term_of_the_pi_layer() {
        // The prover targets one type layer and not a second copy of it: each
        // proof it returns is read by `pi::Term::all` as a Pi over the naturals,
        // and the Pi layer's own checker types it.
        let outcomes = check_source(CORPUS, Limits::default()).expect("the corpus parses");
        let mut checked = 0usize;
        for outcome in &outcomes {
            let Some(proof) = &outcome.proof else { continue };
            // A goal with binders is a universal and reads as a Pi; a goal with
            // none (`2 * 3 = 6`) is a closed theorem and reads as a proof of its
            // own statement. Both are the Pi layer's atoms over the same kernel
            // value, and neither is a second proof.
            let term = match proof.theorem.concl() {
                Prop::All(_, _) => as_pi(proof).expect("a closed universal is a Pi term"),
                _ => pi::Term::proof(&proof.theorem).expect("a closed theorem is a proof"),
            };
            pi::infer(&pi::Ctx::new(), &term).expect("the Pi layer types the proof");
            checked += 1;
        }
        assert_eq!(checked, SOLVED, "every solved goal reaches the Pi layer");
    }

    #[test]
    fn applying_a_proved_goal_reaches_a_kernel_statement() {
        // `Π (a : Nat). Prop(0 + a = a)` applied to `3` has type `Prop(0 + 3 = 3)`:
        // the Pi's elimination arrives at a proposition the kernel states.
        let text = "burhan 1\n\ntheorem zero_add_goal (a : Nat) : 0 + a = a := by auto\n";
        let outcomes = check_source(text, Limits::default()).expect("the file parses");
        let proof = outcomes[0].proof.as_ref().expect("it is proved");
        let term = as_pi(proof).expect("it is a Pi term");
        let applied = pi::Term::app(term, pi::Term::lit(3));
        let ty = pi::infer(&pi::Ctx::new(), &applied).expect("the application types");
        let expected = pi::Term::prop(Prop::Eq(
            Expr::Lit(0) + Expr::Lit(3),
            Expr::Lit(3),
        ));
        assert!(
            pi::def_eq(&ty, &expected).expect("both are terms"),
            "the result type is the kernel statement at 3: {}",
            pi::show(&ty)
        );
    }

    #[test]
    fn the_corpus_is_solved() {
        let outcomes =
            check_source(CORPUS, Limits::default()).expect("the corpus is a source file");
        assert_eq!(outcomes.len(), SOLVED, "every declaration in the corpus is a goal");
        let solved: Vec<&str> = outcomes
            .iter()
            .filter(|outcome| outcome.solved())
            .map(|outcome| outcome.name.as_str())
            .collect();
        assert_eq!(
            solved.len(),
            SOLVED,
            "solved {solved:?} of {} goals",
            outcomes.len()
        );
        for outcome in &outcomes {
            let proof = outcome.proof.as_ref().expect("this goal is in SOLVED");
            assert_eq!(
                proof.theorem.concl(),
                &outcome.statement,
                "the proof of `{}` has to conclude the statement that was written",
                outcome.name
            );
        }
    }

    #[test]
    fn the_chain_lengths_are_pinned() {
        // Two numbers that say what the prover costs, one per shape of work:
        //
        // - `a + b + c = c + b + a` is no rewrite at all: both sides are put in
        //   normal form and the two normal forms are the same term, so the search
        //   never runs.
        // - `a * 2 = a + a` is six, because a numeral is not a successor until
        //   `numeral_steps` reads it, and each read is a rewrite of its own.
        //
        // A change that moves either number is a change to the search, and this is
        // where it shows up.
        let outcomes = check_source(CORPUS, Limits::default()).expect("the corpus parses");
        let steps = |name: &str| {
            outcomes
                .iter()
                .find(|outcome| outcome.name == name)
                .and_then(|outcome| outcome.proof.as_ref())
                .map(|proof| proof.steps)
                .unwrap_or(0)
        };
        assert_eq!(
            steps("three_terms"),
            0,
            "the normal forms are equal, so the search is never entered"
        );
        assert_eq!(steps("times_two"), 6, "a numeral read as a successor, twice");
    }

    #[test]
    fn a_power_goal_lowers_to_the_kernel_relation() {
        // `a ^ 2 = a * a` is not an equation between terms: a power is a relation,
        // so it lowers to `Pow(a, 2, a * a)`. The search does not reason about
        // powers yet, so the honest answer is unsolved - and this test is where
        // the syntax and the lowering are held while that is still true.
        let text = "burhan 1\n\ntheorem square_pow (a : Nat) : a ^ 2 = a * a := by auto\n";
        let outcomes = check_source(text, Limits::default()).expect("the file parses");
        assert_eq!(outcomes.len(), 1);
        let body = match &outcomes[0].statement {
            Prop::All(_, inner) => inner.as_ref(),
            other => other,
        };
        match body {
            Prop::Pow(_, Expr::Lit(2), _) => {}
            other => panic!("expected Pow(a, 2, a * a), got {}", crate::peano::show(other)),
        }
        assert!(outcomes[0].solved(), "a power goal is computed forward now");
    }

    #[test]
    fn a_statement_elaborates_to_a_pi_type() {
        // The elaboration the prover was missing: the goal is not only a kernel
        // `Prop`, it is a type of the Pi layer, one Pi per binder.
        let text = "burhan 1\n\ntheorem add_comm_goal (a b : Nat) : a + b = b + a := by auto\n";
        let module = crate::source::parse(text).expect("the file parses");
        let declaration = &module.declarations[0];
        let ty = pi_statement(declaration).expect("the statement elaborates");
        let expected = pi::Term::pi(
            "a",
            pi::Term::nat(),
            pi::Term::pi(
                "b",
                pi::Term::nat(),
                pi::Term::prop(Prop::Eq(
                    Expr::var("a") + Expr::var("b"),
                    Expr::var("b") + Expr::var("a"),
                )),
            ),
        );
        assert!(pi::def_eq(&ty, &expected).expect("both are terms"));
        let inferred = pi::infer(&pi::Ctx::new(), &ty).expect("the type of a type");
        // A Pi whose codomain is a proposition is itself a proposition: the
        // statement lives in `Prop`, which is what makes it a thing to prove.
        assert!(
            pi::def_eq(&inferred, &pi::Term::sort(pi::Sort::Prop)).expect("both are terms"),
            "the statement is a proposition: {}",
            pi::show(&inferred)
        );
    }

    #[test]
    fn a_proof_checks_against_the_pi_type_the_layer_can_read() {
        // `pi::Term::all` reads one leading universal as one Pi, so the proof of a
        // two-binder goal inhabits `Pi (a : Nat). Prop(All b. ...)` and not the
        // nested Pi above. That is the atom's shape, not a gap in the prover: the
        // prover's answer is checked here, against the type the layer states.
        let text = "burhan 1\n\ntheorem add_comm_goal (a b : Nat) : a + b = b + a := by auto\n";
        let outcomes = check_source(text, Limits::default()).expect("the file parses");
        let proof = outcomes[0].proof.as_ref().expect("it is proved");
        let term = as_pi(proof).expect("a closed universal is a Pi term");
        let ty = pi::infer(&pi::Ctx::new(), &term).expect("the Pi layer types the proof");
        pi::check(&pi::Ctx::new(), &term, &ty).expect("the proof inhabits its own type");
        match ty.node() {
            pi::Node::Pi(name, _, body) => {
                assert_eq!(name, "a");
                assert!(matches!(body.node(), pi::Node::Prop(_)), "one Pi, then the kernel prop");
            }
            other => panic!("expected a Pi, got {other:?}"),
        }
    }

    #[test]
    fn a_false_identity_is_refuted_and_not_searched() {
        // Two different polynomial normal forms are a refutation inside the
        // fragment, so `a + b = a` never reaches the search: measured, the goal
        // went from 1.7 s of budget to 1 ms of arithmetic.
        let false_goal = Prop::All(
            "a".to_string(),
            Box::new(Prop::All(
                "b".to_string(),
                Box::new(Prop::Eq(Expr::var("a") + Expr::var("b"), Expr::var("a"))),
            )),
        );
        let mut body = &false_goal;
        while let Prop::All(_, inner) = body {
            body = inner;
        }
        assert!(refuted(body), "the two normal forms differ");
        assert!(prove_goal(&false_goal, Limits::default())
            .expect("the prover answers")
            .is_none());
    }

    #[test]
    fn a_true_identity_is_not_refuted() {
        // The same decision must not touch a goal it cannot decide: `a + b = b + a`
        // has one normal form, and `2 * a = a + a` is outside the fragment because
        // a coefficient is not a monomial - so it is left to the search.
        let commute = Prop::Eq(Expr::var("a") + Expr::var("b"), Expr::var("b") + Expr::var("a"));
        assert!(!refuted(&commute), "the normal forms are the same");
        let coefficients = Prop::Eq(
            Expr::Lit(2) * Expr::var("a"),
            Expr::var("a") + Expr::var("a"),
        );
        assert!(!refuted(&coefficients), "a numeral is outside the fragment");
    }

    #[test]
    fn induction_closes_a_goal_through_the_kernel_rule() {
        // `forall a. a + 0 = a` is in the library, so the search alone closes it.
        // This asks the induction path directly, which is the one that will carry
        // the goals the search cannot reach: a base at zero, a step at the
        // successor, and `kernel::induction` between them.
        let statement = Prop::All(
            "a".to_string(),
            Box::new(Prop::Eq(Expr::var("a") + Expr::Lit(0), Expr::var("a"))),
        );
        let proof = prove_by_induction(&statement, Limits::default())
            .expect("the induction path answers")
            .expect("it closes the goal");
        assert_eq!(proof.theorem.concl(), &statement);
        assert_eq!(proof.theorem.hyps().len(), 0, "nothing is assumed at the end");
    }

    #[test]
    fn induction_refuses_a_goal_that_is_not_a_law() {
        let statement = Prop::All(
            "a".to_string(),
            Box::new(Prop::Eq(Expr::var("a") + Expr::var("b"), Expr::var("a"))),
        );
        let limits = Limits { depth: 2, budget: 200 };
        assert!(prove_by_induction(&statement, limits)
            .expect("the induction path answers")
            .is_none());
    }

    #[test]
    fn a_goal_that_is_not_a_law_is_not_proved() {
        // `a + b = a` is false for every `b` that is not zero, so the only honest
        // answer is unsolved. The search is bounded, so this is an answer rather than
        // a search that never returns.
        let text = "burhan 1\n\ntheorem not_a_law (a b : Nat) : a + b = a := by auto\n";
        let limits = Limits { depth: 3, budget: 500 };
        let outcomes = check_source(text, limits).expect("the file parses");
        assert_eq!(outcomes.len(), 1);
        assert!(!outcomes[0].solved(), "a false goal was reported as proved");
    }

    #[test]
    fn a_goal_outside_the_fragment_is_not_proved() {
        // An implication between equations is a proposition the rewriter has no rule
        // for. It is refused, not guessed: the prover only proves equations.
        let text = "burhan 1\n\ntheorem identity_arrow (a : Nat) : a + 0 = a -> a + 0 = a := by auto\n";
        let outcomes = check_source(text, Limits::default()).expect("the file parses");
        assert!(!outcomes[0].solved(), "a non-equation was reported as proved");
    }

    #[test]
    fn a_proposition_variable_is_refused_by_name() {
        // The kernel has no propositional atoms: its propositions are equations, the
        // connectives, and the quantified forms. So `(p : Prop) : p /\ q -> q /\ p`
        // cannot even be stated, and the error says which name it could not lower
        // rather than failing somewhere later.
        let text = "burhan 1\n\ntheorem swap (p q : Prop) : p /\\ q -> q /\\ p := by auto\n";
        let error = check_source(text, Limits::default()).expect_err("it is not statable");
        assert!(
            error.message.contains('p'),
            "the diagnostic names the term it could not lower: {}",
            error.message
        );
    }

    #[test]
    fn the_library_is_fourteen_laws_and_their_patterns_are_read_off_the_theorems() {
        // The patterns are not written in this file: each one is the conclusion of the
        // theorem its builder returns at fresh variables, so a pattern cannot say
        // something the kernel does not prove.
        let library = library();
        assert_eq!(library.len(), 14, "the rules the prover rewrites with");
        for rule in library {
            assert!(
                !rule.vars.is_empty(),
                "rule `{}` matches nothing without a variable",
                rule.name
            );
            assert_ne!(rule.lhs, rule.rhs, "rule `{}` rewrites nothing", rule.name);
        }
    }

    #[test]
    fn one_solved_goal_is_measured() {
        // The crate's one measurement line, read off a proof the prover found: the
        // hypotheses it carries, the nodes of the statement, and the kernel rule
        // applications that built it. `cargo xtask test-measurements` holds these
        // three numbers to `gates/test-measurements.tsv`.
        let outcomes = check_source(CORPUS, Limits::default()).expect("the corpus parses");
        let three_terms = outcomes
            .iter()
            .find(|outcome| outcome.name == "three_terms")
            .expect("three_terms is in the corpus");
        let proof = three_terms.proof.as_ref().expect("three_terms is solved");
        println!("{}", proof.theorem.measure_line());
        assert_eq!(proof.theorem.hyps().len(), 0);
    }
}
