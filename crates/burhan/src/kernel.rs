//! The kernel: 45 rules, in three lists.
//!
//! - **Arithmetic axioms (24).** The four equations that define `+` and `*`,
//!   the successor's three, `succ_ne_zero` and `lit_ne`, the four that write a
//!   power as `a ^ b = c` and open it again, and the four signs
//!   whose meaning is an equation: `<=` as `a + k = b`, division with its
//!   remainder, the ceiling, and equality of integer pairs. Not one of them
//!   says a fact about `+`, `*` or `<=`; each is the meaning of a sign. They
//!   are listed as strings in `peano::TRUSTED`.
//! - **Logic rules (20).** `assume`, `refl`, `sym`, `trans`, `add_congr`,
//!   `mul_congr`, `all_elim`, `all_intro`, `induction`, the arrow's two,
//!   `imp_intro` and `imp_elim`, the disjunction's three, the conjunction's
//!   three, `false_elim`, and the existential's two, `exists_intro` and
//!   `exists_elim`. These are the rules a proof is built *with* rather than
//!   facts it is built *about*. Nine of them live only here; the other eleven
//!   are also listed in `peano::TRUSTED`, because a caller asks for them by
//!   name.
//! - **Numeral computation (1).** `eval_lit`, which computes a numeral sum or
//!   product and refuses to overflow.
//!
//! 24 + 20 + 1 = 45. The `trusted_lists` tests at the bottom of this file pin the
//! three numbers, the total, and the names: they read this file's own source, so a
//! `pub fn` that builds a theorem and is not in one of the three lists fails them,
//! and a name in a list that has no `pub fn` fails them too. They are unit tests in
//! `src/` and not a file in `tests/` because the claims matrix refuses a test in
//! `tests/` that is not a cell's evidence. `peano::TRUSTED` is not the whole list
//! and never was: it names 35 of the 45.

use std::ops::{Add, Mul};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    Var(String),
    Lit(u128),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    /// The successor of a term.
    Succ(Box<Expr>),
    /// `f(a, b)`: a definition applied to its arguments.
    ///
    /// No rule of this module has a case for this shape, and none needs one: a
    /// definition is notation, not an axiom, so `defs::Defs::expand` rewrites
    /// every application to the body it names before a rule sees the term. The
    /// check that this actually happened is in `mk`: a theorem may not mention
    /// a definition name, so an unexpanded definition cannot reach a proof.
    App(String, Vec<Expr>),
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
    /// `Le(a, b, k)` is the proposition `a + k = b`, with the witness written
    /// down. That is the definition of `<=` on the naturals: `a <= b` exactly
    /// when some `k` makes `a + k = b`. There is no rule that assumes an
    /// inequality; `le_intro`/`le_elim` only read the equation behind it.
    Le(Expr, Expr, Expr),
    /// `DivMod(a, k, q, r, w)` is `a = q*k + r` together with `r + w = k`:
    /// division with its quotient, its remainder and the room left over, all
    /// written down. Nothing is assumed about them; `divmod_intro` checks both
    /// equations and the two eliminations give them back.
    DivMod(Expr, Expr, Expr, Expr, Expr),
    /// `Ceil(a, k, c, e, u, d)` is `a <= c*k` and `c*k <= a + e` with `e + 1 = k`:
    /// the least multiple of `k` that covers `a`, written as two inequalities.
    /// `u` and `d` are the witnesses the two inequalities carry.
    Ceil(Expr, Expr, Expr, Expr, Expr, Expr),
    /// `ZEq(a, b, c, d)` is `a + d = c + b`: the integer `a - b` is the integer
    /// `c - d`.
    ///
    /// The equation is the whole meaning, and `z_intro`/`z_elim` are its two
    /// directions, so this says nothing about integers that the naturals do not
    /// already prove. The pair is display: a theorem about two pairs states the
    /// equation between naturals that makes them the same integer, and `z_elim`
    /// hands that equation back.
    ZEq(Expr, Expr, Expr, Expr),
    /// `Imp(p, q)`: `p` implies `q`.
    ///
    /// The arrow is a proposition, not a side context. `induction` substitutes
    /// into the statement it inducts over, so a statement with a hypothesis
    /// inside it has to be a `Prop` or the rule cannot quantify over it.
    /// `imp_intro` and `imp_elim` are its two directions, and neither invents
    /// anything: the hypothesis discharged is one the premise carries, and the
    /// antecedent applied to is the one the arrow names.
    Imp(Box<Prop>, Box<Prop>),
    /// `Or(p, q)`: `p` or `q`.
    ///
    /// A disjunction says one of the two holds and does not say which, which is
    /// why it has two introductions and one elimination that needs both
    /// branches. That elimination is the whole of what a case split is:
    /// `or_intro_left` and `or_intro_right` are the two ways in, `or_elim` is
    /// the way out, and the way out cannot be derived from the ways in.
    Or(Box<Prop>, Box<Prop>),
    /// `And(p, q)`: `p` and `q`.
    ///
    /// A conjunction says both hold, so it takes two proofs to state and gives
    /// either half back. `and_intro` carries both, `and_elim_left` and
    /// `and_elim_right` name the half they return; none of them guesses.
    And(Box<Prop>, Box<Prop>),
    /// `False`: the proposition with no proof.
    ///
    /// Nothing constructs one except a hypothesis and the rules that refute
    /// something (`succ_ne_zero`). `false_elim` is the way out: from `False`,
    /// any proposition at all, which is the only thing `False` is for.
    False,
    /// `Pow(a, b, c)` is `a ^ b = c`.
    ///
    /// There is no `^` in a term, so this shape is the only way to say a power.
    /// `pow_zero` and `pow_succ` build one; `pow_zero_inv` and `pow_succ_inv`
    /// open one, and the second opens it to an existential because the exponent
    /// below the successor is not a term the rule can name.
    Pow(Expr, Expr, Expr),
    /// `All(x, p)` binds `x` in `p`. A binder that shadows a name being
    /// substituted is refused, never renamed.
    All(String, Box<Prop>),
    /// `Exists(x, p)` binds `x` in `p`: some term for `x` makes `p` true, and
    /// which term it is stays inside the proof.
    ///
    /// `exists_intro` takes the witness, so the rule that states an existential
    /// is the one that knows it. `exists_elim` opens one by assuming the body at
    /// a variable of its own, and refuses when that variable escapes into the
    /// goal or into another hypothesis: the eigenvariable condition is the whole
    /// of what keeps the elimination from pretending it knows the witness.
    Exists(String, Box<Prop>),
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
pub struct Thm { hyps: Vec<Prop>, concl: Prop, steps: usize }
impl Thm {
    pub fn hyps(&self) -> &[Prop] { &self.hyps }
    pub fn concl(&self) -> &Prop { &self.concl }
    /// The rule applications that built this theorem, counted where they happen:
    /// a hypothesis is one, and every rule is one more than the premises it was
    /// given. A theorem that got cheaper to build says so here.
    pub fn steps(&self) -> usize { self.steps }
    /// The nodes in the conclusion, so a statement that grew is a number and not
    /// a diff nobody reads.
    pub fn goal_size(&self) -> usize { prop_size(&self.concl) }
    /// The one line every proof test prints. `cargo xtask test-measurements`
    /// reads it and `gates/test-measurements.tsv` holds what it read.
    pub fn measure_line(&self) -> String {
        format!(
            "assumptions={} goal_size={} kernel_steps={}",
            self.hyps.len(),
            self.goal_size(),
            self.steps
        )
    }
}

/// Every node of a statement, counted the same way for every test.
fn prop_size(p: &Prop) -> usize {
    1 + match p {
        Prop::Eq(a, b) => expr_size(a) + expr_size(b),
        Prop::Le(a, b, k) => expr_size(a) + expr_size(b) + expr_size(k),
        Prop::DivMod(a, k, q, r, w) => {
            expr_size(a) + expr_size(k) + expr_size(q) + expr_size(r) + expr_size(w)
        }
        Prop::Ceil(a, k, c, e, u, d) => {
            expr_size(a) + expr_size(k) + expr_size(c) + expr_size(e) + expr_size(u) + expr_size(d)
        }
        Prop::ZEq(a, b, c, d) => expr_size(a) + expr_size(b) + expr_size(c) + expr_size(d),
        Prop::Pow(a, b, c) => expr_size(a) + expr_size(b) + expr_size(c),
        Prop::Imp(a, b) | Prop::Or(a, b) | Prop::And(a, b) => prop_size(a) + prop_size(b),
        Prop::All(_, a) | Prop::Exists(_, a) => prop_size(a),
        Prop::False => 0,
    }
}

fn expr_size(e: &Expr) -> usize {
    1 + match e {
        Expr::Var(_) | Expr::Lit(_) | Expr::App(_, _) => 0,
        Expr::Succ(a) => expr_size(a),
        Expr::Add(a, b) | Expr::Mul(a, b) => expr_size(a) + expr_size(b),
    }
}
/// Does the term still name a definition? Every term the kernel holds must be
/// `App`-free: `defs` unfolds before a term gets here, and a name the kernel has
/// not unfolded is a name whose meaning it has not checked.
fn names_definition(e: &Expr) -> bool {
    match e {
        Expr::Var(_) | Expr::Lit(_) => false,
        Expr::Succ(a) => names_definition(a),
        Expr::Add(a, c) | Expr::Mul(a, c) => names_definition(a) || names_definition(c),
        // a name is a name whether or not it has arguments
        Expr::App(_, _) => true,
    }
}
fn names_definition_in(p: &Prop) -> bool {
    match p {
        Prop::Eq(a, c) => names_definition(a) || names_definition(c),
        Prop::Le(a, c, k) => [a, c, k].iter().any(|e| names_definition(e)),
        Prop::DivMod(a, k, q, r, w) => [a, k, q, r, w].iter().any(|e| names_definition(e)),
        Prop::Ceil(a, k, c, e, u, d) => [a, k, c, e, u, d].iter().any(|v| names_definition(v)),
        Prop::ZEq(a, b, c, d) => [a, b, c, d].iter().any(|e| names_definition(e)),
        Prop::Imp(p, q) => names_definition_in(p) || names_definition_in(q),
        Prop::Or(p, q) => names_definition_in(p) || names_definition_in(q),
        Prop::And(p, q) => names_definition_in(p) || names_definition_in(q),
        Prop::False => false,
        Prop::All(_, body) => names_definition_in(body),
        Prop::Exists(_, body) => names_definition_in(body),
        Prop::Pow(a, b, c) => [a, b, c].iter().any(|e| names_definition(e)),
    }
}
/// The one place a theorem is made, and the one place a definition name is kept
/// out of one.
fn check(hyps: &[Prop], concl: &Prop) -> Result<(), Error> {
    if hyps.iter().any(names_definition_in) || names_definition_in(concl) {
        return Err(Error::Shape(
            "a theorem may not name a definition: unfold it with defs::Defs::expand first",
        ));
    }
    Ok(())
}

/// The one way a rule builds a theorem: the hypotheses are the union of the
/// premises' hypotheses, minus anything discharged here. A rule chooses its
/// conclusion; it never assembles a hypothesis list of its own.
fn conclude(premises: &[&Thm], discharged: &[Prop], concl: Prop) -> Result<Thm, Error> {
    let mut hyps: Vec<Prop> = Vec::new();
    for t in premises {
        for h in &t.hyps {
            if discharged.contains(h) || hyps.contains(h) {
                continue;
            }
            hyps.push(h.clone());
        }
    }
    check(&hyps, &concl)?;
    let steps = 1 + premises.iter().map(|t| t.steps).sum::<usize>();
    Ok(Thm { hyps, concl, steps })
}

/// `p |- p`: the one place a hypothesis enters a theorem.
fn hypothesis(p: Prop) -> Result<Thm, Error> {
    check(std::slice::from_ref(&p), &p)?;
    Ok(Thm {
        hyps: vec![p.clone()],
        concl: p,
        steps: 1,
    })
}
fn b(e: &Expr) -> Box<Expr> { Box::new(e.clone()) }

pub fn assume(p: Prop) -> Result<Thm, Error> { hypothesis(p) }
pub fn refl(e: &Expr) -> Result<Thm, Error> { conclude(&[], &[], Prop::Eq(e.clone(), e.clone())) }
pub fn sym(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(a, c) => conclude(&[t], &[], Prop::Eq(c.clone(), a.clone())),
        _ => Err(Error::Shape("sym needs an equation")),
    }
}
pub fn trans(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    let (a, m1) = match &t1.concl {
        Prop::Eq(a, m) => (a, m),
        _ => return Err(Error::Shape("trans needs two equations")),
    };
    let (m2, c) = match &t2.concl {
        Prop::Eq(m, c) => (m, c),
        _ => return Err(Error::Shape("trans needs two equations")),
    };
    if m1 != m2 { return Err(Error::Mismatch("trans: the middle terms differ")); }
    conclude(&[t1, t2], &[], Prop::Eq(a.clone(), c.clone()))
}
pub fn add_congr(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    match (&t1.concl, &t2.concl) {
        (Prop::Eq(a, b1), Prop::Eq(c, d)) => conclude(&[t1, t2], &[], Prop::Eq(Expr::Add(b(a), b(c)), Expr::Add(b(b1), b(d)))),
        _ => Err(Error::Shape("add_congr needs two equations")),
    }
}
pub fn mul_congr(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    match (&t1.concl, &t2.concl) {
        (Prop::Eq(a, b1), Prop::Eq(c, d)) => conclude(&[t1, t2], &[], Prop::Eq(Expr::Mul(b(a), b(c)), Expr::Mul(b(b1), b(d)))),
        _ => Err(Error::Shape("mul_congr needs two equations")),
    }
}
/// `a + k = b  |-  a <= b`, with `k` the witness the inequality is read with.
pub fn le_intro(a: &Expr, b: &Expr, k: &Expr, proof: &Thm) -> Result<Thm, Error> {
    let want = Prop::Eq(a.clone() + k.clone(), b.clone());
    if *proof.concl() != want {
        return Err(Error::Mismatch("le_intro: the proof is not a + k = b"));
    }
    conclude(&[proof], &[], Prop::Le(a.clone(), b.clone(), k.clone()))
}

/// `a <= b  |-  a + k = b`, the equation behind the inequality.
pub fn le_elim(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Le(a, b, k) => conclude(&[t], &[], Prop::Eq(a.clone() + k.clone(), b.clone())),
        _ => Err(Error::Shape("le_elim needs a <= b")),
    }
}

/// `a = q*k + r` and `r + w = k`  |-  `a = q*k + r` with remainder `r` and
/// room `w` under the divisor `k`.
pub fn divmod_intro(
    a: &Expr,
    k: &Expr,
    q: &Expr,
    r: &Expr,
    w: &Expr,
    eq: &Thm,
    lt: &Thm,
) -> Result<Thm, Error> {
    let want = Prop::Eq(a.clone(), (q.clone() * k.clone()) + r.clone());
    if *eq.concl() != want {
        return Err(Error::Mismatch("divmod_intro: the equation is not a = q*k + r"));
    }
    let want_lt = Prop::Eq(Expr::Succ(b(r)) + w.clone(), k.clone());
    if *lt.concl() != want_lt {
        return Err(Error::Mismatch("divmod_intro: the remainder does not fit under the divisor"));
    }
    conclude(
        &[eq, lt],
        &[],
        Prop::DivMod(a.clone(), k.clone(), q.clone(), r.clone(), w.clone()),
    )
}

/// `a <= c*k`, `c*k <= a + e` and `e + 1 = k`  |-  `Ceil(a, k, c, e)`.
///
/// The three premises are the whole meaning: `c*k` covers `a`, it is within
/// `e` of not doing so, and `e` is one less than the divisor. Nothing about
/// `+`, `*` or `<=` is assumed beyond them.
pub fn ceil_intro(a: &Expr, k: &Expr, c: &Expr, e: &Expr, up: &Thm, down: &Thm, ek: &Thm) -> Result<Thm, Error> {
    let ck = c.clone() * k.clone();
    let ae = a.clone() + e.clone();
    // Both sides of both inequalities are checked, and the witnesses are the
    // ones the premises proved: a witness the rule invents is a witness nothing
    // stands behind, and `le_elim` would hand back the equation it makes up.
    let u = match up.concl() {
        Prop::Le(l, r, w) if l == a && r == &ck => w.clone(),
        _ => return Err(Error::Mismatch("ceil_intro: the first premise is not a <= c*k")),
    };
    let d = match down.concl() {
        Prop::Le(l, r, w) if l == &ck && r == &ae => w.clone(),
        _ => return Err(Error::Mismatch("ceil_intro: the second premise is not c*k <= a + e")),
    };
    if *ek.concl() != Prop::Eq(Expr::Succ(b(e)), k.clone()) {
        return Err(Error::Mismatch("ceil_intro: e is not one less than the divisor"));
    }
    conclude(
        &[up, down, ek],
        &[],
        Prop::Ceil(a.clone(), k.clone(), c.clone(), e.clone(), u, d),
    )
}

/// `a <= c*k`: the multiple covers the dividend.
pub fn ceil_up(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Ceil(a, k, c, _, u, _) => conclude(&[t], &[], Prop::Le(a.clone(), c.clone() * k.clone(), u.clone())),
        _ => Err(Error::Shape("ceil_up needs a ceiling")),
    }
}

/// `c*k <= a + e`: the multiple is not one whole `k` too large.
pub fn ceil_down(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Ceil(a, k, c, e, _, d) => conclude(&[t], &[], Prop::Le(c.clone() * k.clone(), a.clone() + e.clone(), d.clone())),
        _ => Err(Error::Shape("ceil_down needs a ceiling")),
    }
}

/// `a = q*k + r` from a division with remainder.
pub fn divmod_eq(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::DivMod(a, k, q, r, _) => {
            conclude(&[t], &[], Prop::Eq(a.clone(), (q.clone() * k.clone()) + r.clone()))
        }
        _ => Err(Error::Shape("divmod_eq needs a division with remainder")),
    }
}

/// `r + w = k`, the remainder and the room it leaves, from a division.
pub fn divmod_lt(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::DivMod(_, k, _, r, w) => {
            conclude(&[t], &[], Prop::Eq(Expr::Succ(b(r)) + w.clone(), k.clone()))
        }
        _ => Err(Error::Shape("divmod_lt needs a division with remainder")),
    }
}

/// `a + d = c + b  |-  ZEq(a, b, c, d)`: the integer `a - b` is `c - d`.
pub fn z_intro(a: &Expr, b: &Expr, c: &Expr, d: &Expr, proof: &Thm) -> Result<Thm, Error> {
    let want = Prop::Eq(a.clone() + d.clone(), c.clone() + b.clone());
    if *proof.concl() != want {
        return Err(Error::Mismatch("z_intro: the proof is not a + d = c + b"));
    }
    conclude(
        &[proof],
        &[],
        Prop::ZEq(a.clone(), b.clone(), c.clone(), d.clone()),
    )
}

/// `ZEq(a, b, c, d)  |-  a + d = c + b`: the equation behind the integer equality.
pub fn z_elim(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::ZEq(a, b, c, d) => {
            conclude(&[t], &[], Prop::Eq(a.clone() + d.clone(), c.clone() + b.clone()))
        }
        _ => Err(Error::Shape("z_elim needs an equality of two integers")),
    }
}

/// `q` under the hypothesis `p`  |-  `p -> q`, and `p` is no longer a
/// hypothesis of the result.
///
/// The hypothesis has to be one the premise carries: discharging a proposition
/// nothing assumed would give `p -> q` for any `p` at all, which is the arrow
/// equivalent of a witness the rule invents.
pub fn imp_intro(p: &Prop, t: &Thm) -> Result<Thm, Error> {
    if !t.hyps.contains(p) {
        return Err(Error::Mismatch(
            "imp_intro: the premise does not carry the hypothesis it discharges",
        ));
    }
    conclude(
        &[t],
        std::slice::from_ref(p),
        Prop::Imp(Box::new(p.clone()), Box::new(t.concl.clone())),
    )
}

/// `p -> q` and a proof of `p`  |-  `q`.
///
/// The proof has to be of the proposition the arrow names: an arrow is applied
/// to its antecedent, not to whatever theorem is nearest.
pub fn imp_elim(t: &Thm, s: &Thm) -> Result<Thm, Error> {
    let (p, q) = match &t.concl {
        Prop::Imp(p, q) => (p, q),
        _ => return Err(Error::Shape("imp_elim needs an implication")),
    };
    if s.concl != **p {
        return Err(Error::Mismatch(
            "imp_elim: the antecedent is not the proposition proved",
        ));
    }
    conclude(&[t, s], &[], (**q).clone())
}

/// `p`  |-  `p or q`.
///
/// Either side states the disjunction, and neither has to say which side is
/// true, because a disjunction does not say that.
pub fn or_intro_left(t: &Thm, q: &Prop) -> Result<Thm, Error> {
    conclude(&[t], &[], Prop::Or(Box::new(t.concl.clone()), Box::new(q.clone())))
}

/// `q`  |-  `p or q`.
pub fn or_intro_right(p: &Prop, t: &Thm) -> Result<Thm, Error> {
    conclude(&[t], &[], Prop::Or(Box::new(p.clone()), Box::new(t.concl.clone())))
}

/// `p or q`, `p -> r`, `q -> r`  |-  `r`: the case split.
///
/// The two branches have to start from the two disjuncts and end at the same
/// proposition. Anything else is not a split: a branch that starts from some
/// other proposition was not reached by assuming either side, and two branches
/// that end somewhere different prove nothing that can be written down outside
/// the split.
pub fn or_elim(t: &Thm, left: &Thm, right: &Thm) -> Result<Thm, Error> {
    let (p, q) = match &t.concl {
        Prop::Or(p, q) => (p, q),
        _ => return Err(Error::Shape("or_elim needs a disjunction")),
    };
    let (left_from, left_to) = match &left.concl {
        Prop::Imp(a, c) => (a, c),
        _ => return Err(Error::Shape("or_elim needs an implication on the left branch")),
    };
    let (right_from, right_to) = match &right.concl {
        Prop::Imp(a, c) => (a, c),
        _ => return Err(Error::Shape("or_elim needs an implication on the right branch")),
    };
    if **left_from != **p {
        return Err(Error::Mismatch(
            "or_elim: the left branch does not start from the left disjunct",
        ));
    }
    if **right_from != **q {
        return Err(Error::Mismatch(
            "or_elim: the right branch does not start from the right disjunct",
        ));
    }
    if left_to != right_to {
        return Err(Error::Mismatch(
            "or_elim: the branches prove different propositions",
        ));
    }
    conclude(&[t, left, right], &[], (**left_to).clone())
}

/// `p`, `q`  |-  `p and q`.
///
/// Both proofs are carried and neither is dropped: a conjunction is as strong
/// as its two halves together, so it takes both to make one.
pub fn and_intro(t1: &Thm, t2: &Thm) -> Result<Thm, Error> {
    conclude(
        &[t1, t2],
        &[],
        Prop::And(Box::new(t1.concl.clone()), Box::new(t2.concl.clone())),
    )
}

/// `p and q`  |-  `p`.
pub fn and_elim_left(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::And(p, _) => conclude(&[t], &[], (**p).clone()),
        _ => Err(Error::Shape("and_elim_left needs a conjunction")),
    }
}

/// `p and q`  |-  `q`.
pub fn and_elim_right(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::And(_, q) => conclude(&[t], &[], (**q).clone()),
        _ => Err(Error::Shape("and_elim_right needs a conjunction")),
    }
}

/// `False`  |-  `p`: ex falso, for any `p` at all.
///
/// This is the only way out of `False`, and it invents nothing: the theorem it
/// returns carries every hypothesis the proof of `False` carried, so a caller
/// gets a conditional fact, not a free one.
pub fn false_elim(t: &Thm, p: &Prop) -> Result<Thm, Error> {
    match &t.concl {
        Prop::False => conclude(&[t], &[], p.clone()),
        _ => Err(Error::Shape("false_elim needs a proof of False")),
    }
}

/// `S(a) = 0`  |-  `False`: zero is not a successor.
///
/// This is a Peano axiom, and it is the one the arithmetic list was missing. The
/// seventeen rules could add, multiply, cancel, divide and take ceilings, and not
/// one of them could refute `S(a) = 0`, so `False` was unreachable and a negation
/// was statable and unprovable.
pub fn succ_ne_zero(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(Expr::Succ(_), Expr::Lit(0)) => conclude(&[t], &[], Prop::False),
        _ => Err(Error::Shape("succ_ne_zero needs S(a) = 0"))
    }
}

/// `p[x := t]`  |-  `exists x. p`, with `t` the witness.
///
/// The premise has to be the body at the witness: a theorem about something else
/// is not a witness for this existential, and the rule that states an existential
/// is the one that knows which term made it true.
pub fn exists_intro(p: &Prop, name: &str, witness: &Expr, t: &Thm) -> Result<Thm, Error> {
    let expected = subst(p, name, witness)?;
    if *t.concl() != expected {
        return Err(Error::Mismatch(
            "exists_intro: the premise is not the body at the witness",
        ));
    }
    conclude(&[t], &[], Prop::Exists(name.to_string(), Box::new(p.clone())))
}

/// `exists x. p` and a proof of `q` under `p[x := fresh]`  |-  `q`.
///
/// `fresh` has to be fresh: if it occurs in `q` the conclusion would be about the
/// invented variable rather than about the existential, and if it occurs in
/// another hypothesis the branch was not working under the existential alone.
/// Both refusals are what make the elimination sound, and both are checked.
pub fn exists_elim(t: &Thm, fresh: &str, branch: &Thm) -> Result<Thm, Error> {
    let (name, body) = match t.concl() {
        Prop::Exists(name, body) => (name, body),
        _ => return Err(Error::Shape("exists_elim needs an existential")),
    };
    let assumed = subst(body, name, &Expr::var(fresh))?;
    if !branch.hyps().contains(&assumed) {
        return Err(Error::Mismatch(
            "exists_elim: the branch does not assume the body at the fresh name",
        ));
    }
    if mentions(branch.concl(), fresh) {
        return Err(Error::Mismatch("exists_elim: the fresh name occurs in the goal"));
    }
    let rest: Vec<Prop> = branch.hyps().iter().filter(|h| **h != assumed).cloned().collect();
    if rest.iter().any(|h| mentions(h, fresh)) {
        return Err(Error::Mismatch(
            "exists_elim: the fresh name occurs in another hypothesis",
        ));
    }
    conclude(&[t, branch], &[assumed], branch.concl().clone())
}

/// `Lit m = Lit n`  |-  `False`, for two different numerals.
///
/// The numerals are the kernel's own constants, so two different ones are
/// different, and this is the rule that says so. It is arithmetic, not logic:
/// `succ_ne_zero` refutes `S(a) = 0` and cannot refute `1 = 2`, because `Lit 1`
/// is not syntactically `S(_)`.
///
/// The refusal when the two numerals are equal is the whole of its soundness.
/// `Lit m = Lit m` is true, so concluding `False` from it would make the kernel
/// inconsistent.
pub fn lit_ne(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(Expr::Lit(m), Expr::Lit(n)) => {
            if m == n {
                return Err(Error::Mismatch(
                    "lit_ne: the two numerals are equal, so there is nothing to refute",
                ));
            }
            conclude(&[t], &[], Prop::False)
        }
        _ => Err(Error::Shape("lit_ne needs an equation between two numerals")),
    }
}

/// `Pow(a, 0, 1)`.
pub fn pow_zero(a: &Expr) -> Result<Thm, Error> {
    conclude(&[], &[], Prop::Pow(a.clone(), Expr::Lit(0), Expr::Lit(1)))
}

/// `Pow(a, b, c)` and `c * a = d`  |-  `Pow(a, S(b), d)`.
pub fn pow_succ(p: &Thm, m: &Thm) -> Result<Thm, Error> {
    let (a, b, c) = match p.concl() {
        Prop::Pow(a, b, c) => (a, b, c),
        _ => return Err(Error::Shape("pow_succ needs a power")),
    };
    let d = match m.concl() {
        Prop::Eq(lhs, d) => {
            if *lhs != c.clone() * a.clone() {
                return Err(Error::Mismatch("pow_succ: the product is not c * a"));
            }
            d
        }
        _ => return Err(Error::Shape("pow_succ needs the product as an equation")),
    };
    conclude(
        &[p, m],
        &[],
        Prop::Pow(a.clone(), Expr::Succ(Box::new(b.clone())), d.clone()),
    )
}

/// `Pow(a, 0, c)`  |-  `c = 1`.
pub fn pow_zero_inv(p: &Thm) -> Result<Thm, Error> {
    match p.concl() {
        Prop::Pow(_, b, c) => {
            if *b != Expr::Lit(0) {
                return Err(Error::Shape("pow_zero_inv needs an exponent of 0"));
            }
            conclude(&[p], &[], Prop::Eq(c.clone(), Expr::Lit(1)))
        }
        _ => Err(Error::Shape("pow_zero_inv needs a power")),
    }
}

/// `Pow(a, S(b), c)`  |-  `exists d. Pow(a, b, d) and d * a = c`.
pub fn pow_succ_inv(p: &Thm) -> Result<Thm, Error> {
    match p.concl() {
        Prop::Pow(a, b, c) => match b {
            Expr::Succ(inner) => {
                let d = Expr::var("__d");
                let body = Prop::And(
                    Box::new(Prop::Pow(a.clone(), (**inner).clone(), d.clone())),
                    Box::new(Prop::Eq(d.clone() * a.clone(), c.clone())),
                );
                conclude(
                    &[p],
                    &[],
                    Prop::Exists("__d".to_string(), Box::new(body)),
                )
            }
            _ => Err(Error::Shape("pow_succ_inv needs an exponent of S(b)")),
        },
        _ => Err(Error::Shape("pow_succ_inv needs a power")),
    }
}

/// `a = a'` and `Pow(a, b, c)`  |-  `Pow(a', b, c)`, with every occurrence of
/// `a` rewritten, and the same for the exponent and the value.
///
/// A power is a relation, so nothing else in the kernel carries a theorem from
/// one term to a term equal to it. Without this, no exponent law can be stated:
/// `b + 0` is not `b` as a term even though `add_zero` proves they are equal.
///
/// It refuses an equation whose left side does not occur in the power, because
/// rewriting nothing and handing the theorem back would look like it had done
/// something.///
/// A rule rather than a theorem, and the measurement is short: the only rules
/// whose conclusion is a `Pow` are `pow_zero` and `pow_succ`, and both build it
/// from the terms they are given. So at `Pow(a, 0, c)` with `Pow(a, 0, 1)` and
/// `c = 1` in hand there is nothing to apply, and the base case of every
/// exponent law would be unreachable. That is the whole reason this is trusted
/// and not derived.
pub fn pow_congr(eq: &Thm, p: &Thm) -> Result<Thm, Error> {
    let (from, to) = match eq.concl() {
        Prop::Eq(from, to) => (from, to),
        _ => return Err(Error::Shape("pow_congr needs an equation to rewrite with")),
    };
    let (a, b, c) = match p.concl() {
        Prop::Pow(a, b, c) => (a, b, c),
        _ => return Err(Error::Shape("pow_congr needs a power")),
    };
    let (na, nb, nc) = (rewrite(a, from, to), rewrite(b, from, to), rewrite(c, from, to));
    if na == *a && nb == *b && nc == *c {
        return Err(Error::Mismatch(
            "pow_congr: the equation's left side does not occur in the power",
        ));
    }
    conclude(&[eq, p], &[], Prop::Pow(na, nb, nc))
}

/// Every occurrence of the term `from` replaced by `to`, structurally.
fn rewrite(e: &Expr, from: &Expr, to: &Expr) -> Expr {
    if e == from {
        return to.clone();
    }
    match e {
        Expr::Var(_) | Expr::Lit(_) => e.clone(),
        Expr::Succ(a) => Expr::Succ(Box::new(rewrite(a, from, to))),
        Expr::Add(a, c) => rewrite(a, from, to) + rewrite(c, from, to),
        Expr::Mul(a, c) => rewrite(a, from, to) * rewrite(c, from, to),
        Expr::App(name, args) => Expr::App(
            name.clone(),
            args.iter().map(|a| rewrite(a, from, to)).collect(),
        ),
    }
}

#[derive(Clone, Copy)]
pub enum Op { Add, Mul }
/// Numeral computation: Lit(a) op Lit(c) = Lit(r), r computed here with checked arithmetic.
pub fn eval_lit(op: Op, a: u128, c: u128) -> Result<Thm, Error> {
    let r = match op { Op::Add => a.checked_add(c), Op::Mul => a.checked_mul(c) }
        .ok_or(Error::Numeral("numeral exceeds u128, refused"))?;
    let lhs = match op { Op::Add => Expr::Lit(a) + Expr::Lit(c), Op::Mul => Expr::Lit(a) * Expr::Lit(c) };
    conclude(&[], &[], Prop::Eq(lhs, Expr::Lit(r)))
}
/// `0 * n = 0`.
pub fn zero_mul_ax(n: &Expr) -> Result<Thm, Error> {
    conclude(&[], &[], Prop::Eq(Expr::Lit(0) * n.clone(), Expr::Lit(0)))
}

/// `S(m) * n = n + m * n`.
pub fn succ_mul_ax(m: &Expr, n: &Expr) -> Result<Thm, Error> {
    conclude(&[], &[], Prop::Eq(Expr::Succ(b(m)) * n.clone(), n.clone() + (m.clone() * n.clone())))
}

// --- Peano rules -----------------------------------------------------------
// Addition is defined by its two equations on the right argument, and
// `succ_congr`/`succ_lit` say what a successor is. Everything else said about
// `+` is a theorem in the `peano` module; `peano::report` prints what is still
// trusted.

/// `S(a) = S(c)` from `a = c`.
pub fn succ_congr(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(a, c) => conclude(&[t], &[], Prop::Eq(Expr::Succ(b(a)), Expr::Succ(b(c)))),
        _ => Err(Error::Shape("succ_congr needs an equation")),
    }
}

/// `S(a) = S(c)  |-  a = c`: the successor separates what it makes.
///
/// This is a property of the constructor, not a fact about `+`, `*` or `<=`:
/// `succ_congr` already says `S` keeps equality, and a constructor that kept
/// equality without separating it would not be a constructor. It belongs with
/// `succ_congr` and `succ_lit` for the same reason.
///
/// TODO(induction): when structural induction over the inductive definition of
/// the naturals lands, `succ_inj` becomes a theorem and leaves `TRUSTED`.
pub fn succ_inj(t: &Thm) -> Result<Thm, Error> {
    match &t.concl {
        Prop::Eq(Expr::Succ(a), Expr::Succ(c)) => {
            conclude(&[t], &[], Prop::Eq((**a).clone(), (**c).clone()))
        }
        _ => Err(Error::Shape("succ_inj needs S(a) = S(c)")),
    }
}

/// `S(Lit n) = Lit (n + 1)`: the numeral reading of a successor.
pub fn succ_lit(n: u128) -> Result<Thm, Error> {
    sigha_base::law!(limits, unclassified);
    let next = n.checked_add(1).ok_or(Error::Numeral("successor of u128::MAX, refused"))?;
    conclude(&[], &[], Prop::Eq(Expr::Succ(b(&Expr::Lit(n))), Expr::Lit(next)))
}

/// `0 + n = n`.
pub fn zero_add_ax(n: &Expr) -> Result<Thm, Error> {
    conclude(&[], &[], Prop::Eq(Expr::Lit(0) + n.clone(), n.clone()))
}

/// `S(m) + n = S(m + n)`.
pub fn succ_add_ax(m: &Expr, n: &Expr) -> Result<Thm, Error> {
    conclude(&[], &[], Prop::Eq(Expr::Succ(b(m)) + n.clone(), Expr::Succ(b(&(m.clone() + n.clone())))))
}

// --- Quantifiers -----------------------------------------------------------

/// Does the free variable `name` occur in `p`?
pub fn mentions(p: &Prop, name: &str) -> bool {
    match p {
        Prop::Eq(a, c) => mentions_expr(a, name) || mentions_expr(c, name),
        Prop::Le(a, c, k) => {
            mentions_expr(a, name) || mentions_expr(c, name) || mentions_expr(k, name)
        }
        Prop::DivMod(a, k, q, r, w) => [a, k, q, r, w].iter().any(|e| mentions_expr(e, name)),
        Prop::Ceil(a, k, c, e, u, d) => [a, k, c, e, u, d].iter().any(|v| mentions_expr(v, name)),
        Prop::ZEq(a, b, c, d) => [a, b, c, d].iter().any(|e| mentions_expr(e, name)),
        Prop::Imp(p, q) => mentions(p, name) || mentions(q, name),
        Prop::Or(p, q) => mentions(p, name) || mentions(q, name),
        Prop::And(p, q) => mentions(p, name) || mentions(q, name),
        Prop::False => false,
        Prop::All(x, body) => x != name && mentions(body, name),
        Prop::Exists(x, body) => x != name && mentions(body, name),
        Prop::Pow(a, b, c) => {
            mentions_expr(a, name) || mentions_expr(b, name) || mentions_expr(c, name)
        }
    }
}
fn mentions_expr(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Var(v) => v == name,
        Expr::Lit(_) => false,
        Expr::Succ(a) => mentions_expr(a, name),
        Expr::Add(a, c) | Expr::Mul(a, c) => mentions_expr(a, name) || mentions_expr(c, name),
        // a definition name is not a variable: only the arguments can mention one
        Expr::App(_, args) => args.iter().any(|a| mentions_expr(a, name)),
    }
}

/// Substitute inside a term. Total: `Expr` has no binders, so nothing can be
/// captured here. (`Prop::All` is where capture is possible, and `subst` is the
/// one that refuses it.)
pub(crate) fn subst_expr(e: &Expr, name: &str, with: &Expr) -> Expr {
    match e {
        Expr::Var(v) if v == name => with.clone(),
        Expr::Var(_) | Expr::Lit(_) => e.clone(),
        Expr::Succ(a) => Expr::Succ(b(&subst_expr(a, name, with))),
        Expr::Add(a, c) => Expr::Add(b(&subst_expr(a, name, with)), b(&subst_expr(c, name, with))),
        Expr::Mul(a, c) => Expr::Mul(b(&subst_expr(a, name, with)), b(&subst_expr(c, name, with))),
        Expr::App(f, args) => Expr::App(
            f.clone(),
            args.iter().map(|a| subst_expr(a, name, with)).collect(),
        ),
    }
}

/// Substitute `with` for the free variable `name`. Refuses rather than renames:
/// a binder that would capture, or that shadows the variable being replaced,
/// is an error the caller sees.
pub fn subst(p: &Prop, name: &str, with: &Expr) -> Result<Prop, Error> {
    match p {
        Prop::Eq(a, c) => Ok(Prop::Eq(subst_expr(a, name, with), subst_expr(c, name, with))),
        Prop::Le(a, c, k) => Ok(Prop::Le(
            subst_expr(a, name, with),
            subst_expr(c, name, with),
            subst_expr(k, name, with),
        )),
        Prop::DivMod(a, k, q, r, w) => Ok(Prop::DivMod(
            subst_expr(a, name, with),
            subst_expr(k, name, with),
            subst_expr(q, name, with),
            subst_expr(r, name, with),
            subst_expr(w, name, with),
        )),
        Prop::Ceil(a, k, c, e, u, d) => Ok(Prop::Ceil(
            subst_expr(a, name, with),
            subst_expr(k, name, with),
            subst_expr(c, name, with),
            subst_expr(e, name, with),
            subst_expr(u, name, with),
            subst_expr(d, name, with),
        )),
        Prop::ZEq(a, b, c, d) => Ok(Prop::ZEq(
            subst_expr(a, name, with),
            subst_expr(b, name, with),
            subst_expr(c, name, with),
            subst_expr(d, name, with),
        )),
        Prop::Imp(p, q) => Ok(Prop::Imp(
            Box::new(subst(p, name, with)?),
            Box::new(subst(q, name, with)?),
        )),
        Prop::Or(p, q) => Ok(Prop::Or(
            Box::new(subst(p, name, with)?),
            Box::new(subst(q, name, with)?),
        )),
        Prop::And(p, q) => Ok(Prop::And(
            Box::new(subst(p, name, with)?),
            Box::new(subst(q, name, with)?),
        )),
        Prop::False => Ok(Prop::False),
        Prop::All(x, body) => {
            if x == name {
                return Err(Error::Shape("subst: the binder shadows the variable being replaced"));
            }
            if mentions_expr(with, x) {
                return Err(Error::Shape("subst: the term would be captured by a binder"));
            }
            Ok(Prop::All(x.clone(), Box::new(subst(body, name, with)?)))
        }
        Prop::Exists(x, body) => {
            if x == name {
                return Err(Error::Shape("subst: the binder shadows the variable being replaced"));
            }
            if mentions_expr(with, x) {
                return Err(Error::Shape("subst: the term would be captured by a binder"));
            }
            Ok(Prop::Exists(x.clone(), Box::new(subst(body, name, with)?)))
        }
        Prop::Pow(a, b, c) => Ok(Prop::Pow(
            subst_expr(a, name, with),
            subst_expr(b, name, with),
            subst_expr(c, name, with),
        )),
    }
}

/// `|- p[x := s]` from `|- All(x, p)`.
pub fn all_elim(t: &Thm, s: &Expr) -> Result<Thm, Error> {
    match &t.concl {
        Prop::All(x, body) => conclude(&[t], &[], subst(body, x, s)?),
        _ => Err(Error::Shape("all_elim needs a universally quantified theorem")),
    }
}

/// `|- All(x, p)` from `|- p`, provided `x` is free in no hypothesis.
pub fn all_intro(name: &str, t: &Thm) -> Result<Thm, Error> {
    if t.hyps.iter().any(|h| mentions(h, name)) {
        return Err(Error::Shape("all_intro: the variable is free in a hypothesis"));
    }
    conclude(&[t], &[], Prop::All(name.to_string(), Box::new(t.concl.clone())))
}

// --- Induction -------------------------------------------------------------

/// Induction on the natural `var` for the proposition `p`.
///
/// `base` must prove `p` at zero, `step` must assume `p` and prove it at the
/// successor. Nothing in either premise may depend on `var` apart from that
/// assumption, which is what makes the conclusion hold for every natural.
///
/// The step has to carry `p` in its hypotheses: a step that never touches what it
/// is allowed to assume is refused here. That refusal is deliberate, because a
/// step that ignores its hypothesis is usually a step that assumed the wrong
/// thing. It also means a step whose hypothesis does not apply cannot be written
/// the obvious way - the usual case is a step that ends in `False`, where
/// `succ_ne_zero` has already closed the goal and nothing is left to assume.
/// The way to write that step is to apply the hypothesis to the premise the case
/// cannot supply, taken from the same `False`, and use its conclusion as the
/// goal. The worked example is the arithmetic lemma `forall k j. k + j = 0 ->
/// k = 0`, where the step's sum is a successor and cannot be zero. When the step
/// genuinely needs nothing from `p`, the hypothesis goes in through a
/// conjunction: `and_intro(assume p, goal)` carries it and `and_elim_right` hands
/// the goal back with `p` still assumed. Do not loosen the check instead: a kernel
/// that accepts a step which assumed nothing is a kernel that accepts a proof
/// which proved nothing.
///
/// The second shape that runs into the same checks is a statement quantified over
/// a variable other than the one being inducted on. A mutual induction cannot be
/// written here at all: `all_intro` refuses a hypothesis that mentions the
/// variable it binds, and the step may not carry a hypothesis mentioning the
/// induction variable, so the step for one variable can never use the hypothesis
/// for the other. The way through is to keep the other variable inside the
/// proposition as an `Exists` and open it with `exists_elim` in the step, so the
/// induction variable is the only free name in the statement. `¬(a is even ∧ a is
/// odd)` is the worked example: the two witnesses are existentially quantified
/// inside the proposition, and the step opens them rather than inducting again.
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
    conclude(
        &[base, step],
        std::slice::from_ref(p),
        Prop::All(var.to_string(), Box::new(p.clone())),
    )
}

#[cfg(test)]
mod trusted_lists {
    //! The 45 rules, pinned by name.
    //!
    //! The module comment above says 24 arithmetic axioms + 20 logic rules + 1
    //! numeral computation = 45, and `peano::TRUSTED` names 35 of them. A count in
    //! a comment moves when nobody is looking, so this reads `kernel.rs`'s own
    //! source: every name below is a `pub fn` in the file, and every `pub fn` in
    //! the file that builds a theorem is a name below. A rule added without being
    //! declared fails these tests, and a declared name that lost its function
    //! fails them too.
    //!
    //! It is a unit test in `src/` and not a file in `tests/` because the claims
    //! matrix refuses a test in `tests/` that is not a cell's evidence, and this
    //! one is about the trusted base rather than about an arithmetic property of a
    //! row and a column.

    /// The 24 arithmetic axioms: the two equations that define `+`, the two that
    /// define `*`, the successor's four, the power lane's five, `<=`, division and
    /// the ceiling, and equality of integer pairs.
    const ARITHMETIC: &[&str] = &[
        "zero_add_ax",
        "succ_add_ax",
        "zero_mul_ax",
        "succ_mul_ax",
        "succ_congr",
        "succ_lit",
        "succ_inj",
        "succ_ne_zero",
        "lit_ne",
        "pow_zero",
        "pow_succ",
        "pow_zero_inv",
        "pow_succ_inv",
        "pow_congr",
        "le_intro",
        "le_elim",
        "divmod_intro",
        "divmod_eq",
        "divmod_lt",
        "ceil_intro",
        "ceil_up",
        "ceil_down",
        "z_intro",
        "z_elim",
    ];

    /// The 20 logic rules: what a proof is built *with* rather than facts it is
    /// built about.
    const LOGIC: &[&str] = &[
        "assume",
        "refl",
        "sym",
        "trans",
        "add_congr",
        "mul_congr",
        "all_elim",
        "all_intro",
        "induction",
        "imp_intro",
        "imp_elim",
        "or_intro_left",
        "or_intro_right",
        "or_elim",
        "and_intro",
        "and_elim_left",
        "and_elim_right",
        "false_elim",
        "exists_intro",
        "exists_elim",
    ];

    /// The one numeral computation.
    const NUMERAL: &[&str] = &["eval_lit"];

    /// The public functions in `kernel.rs` that are not rules, each with why.
    ///
    /// Two of them build nothing at all: `mentions` reads a term and answers a
    /// question about it, and `subst` rewrites a proposition and returns a
    /// proposition. `subst_expr` is the term half of `subst`, and it is
    /// `pub(crate)` and not `pub`. The rest are methods on `Expr` and on `Thm` -
    /// two constructors of a term and five readers of a theorem - and a reader
    /// cannot make a theorem.
    const NOT_RULES: &[(&str, &str)] = &[
        ("mentions", "reads a term and answers a question; it builds no theorem"),
        (
            "subst",
            "rewrites a proposition and returns a proposition, not a theorem",
        ),
        (
            "subst_expr",
            "the term half of `subst`: `pub(crate)`, and it returns a term",
        ),
        ("var", "a method on `Expr`: it builds a term, not a theorem"),
        ("lit", "a method on `Expr`: it builds a term, not a theorem"),
        ("hyps", "a method on `Thm`: it reads the hypotheses"),
        ("concl", "a method on `Thm`: it reads the conclusion"),
        ("steps", "a method on `Thm`: it reads the step count"),
        ("goal_size", "a method on `Thm`: it reads the size of the conclusion"),
        ("measure_line", "a method on `Thm`: it renders the measurement"),
    ];

    /// Four rules are named in `peano::TRUSTED` without the suffix their function
    /// carries, so the pair is written down here instead of guessed.
    const TRUSTED_SPELLING: &[(&str, &str)] = &[
        ("zero_add", "zero_add_ax"),
        ("succ_add", "succ_add_ax"),
        ("zero_mul", "zero_mul_ax"),
        ("succ_mul", "succ_mul_ax"),
    ];

    /// One public function found in `kernel.rs`.
    struct Public {
        name: String,
        /// The line that declares it is indented, so it is a method in an `impl`.
        method: bool,
        /// The `pub` carried a path - `pub(crate)`, `pub(super)`, `pub(in ...)` -
        /// so it is not reachable from outside the crate.
        restricted: bool,
    }

    /// Every public function in `kernel.rs`, read from the file itself.
    ///
    /// Every form of `pub` is accepted, and so is any indentation: a rule written
    /// inside a module is still a rule, and a scan that only looked for `pub fn `
    /// at the first column saw 47 of the 55 public functions here and reported a
    /// pin that could not fail. `pub const fn`, `pub unsafe fn` and `pub async fn`
    /// are read as well, so a rule written that way is not invisible either.
    fn public_fns() -> Vec<Public> {
        let source = include_str!("kernel.rs");
        let mut out = Vec::new();
        for line in source.lines() {
            let trimmed = line.trim_start();
            let Some(rest) = trimmed.strip_prefix("pub") else {
                continue;
            };
            let (rest, restricted) = if rest.starts_with('(') {
                match rest.find(')') {
                    Some(end) => (&rest[end + 1..], true),
                    None => continue,
                }
            } else {
                (rest, false)
            };
            let mut rest = rest.trim_start();
            for qualifier in ["const ", "unsafe ", "async ", "extern "] {
                if let Some(after) = rest.strip_prefix(qualifier) {
                    rest = after.trim_start();
                }
            }
            let Some(rest) = rest.strip_prefix("fn ") else {
                continue;
            };
            if let Some((name, _)) = rest.split_once('(') {
                out.push(Public {
                    name: name.trim().to_string(),
                    method: line.starts_with(' ') || line.starts_with('\t'),
                    restricted,
                });
            }
        }
        out
    }

    #[test]
    fn the_three_lists_are_the_numbers_they_claim() {
        assert_eq!(ARITHMETIC.len(), 24, "the arithmetic axioms are 24");
        assert_eq!(LOGIC.len(), 20, "the logic rules are 20");
        assert_eq!(NUMERAL.len(), 1, "the numeral computations are 1");
        assert_eq!(
            ARITHMETIC.len() + LOGIC.len() + NUMERAL.len(),
            45,
            "24 + 20 + 1 = 45"
        );
    }

    /// The three lists as one: the 45 names.
    fn declared() -> Vec<&'static str> {
        ARITHMETIC
            .iter()
            .chain(LOGIC.iter())
            .chain(NUMERAL.iter())
            .copied()
            .collect()
    }

    #[test]
    fn every_declared_rule_is_a_public_function_in_kernel_rs() {
        let fns = public_fns();
        let mut missing: Vec<&str> = Vec::new();
        for name in declared() {
            if !fns.iter().any(|f| f.name == name) {
                missing.push(name);
            }
        }
        assert!(
            missing.is_empty(),
            "declared as a rule and not a public function in kernel.rs: {missing:?}"
        );
    }

    #[test]
    fn no_public_function_in_kernel_rs_is_left_undeclared() {
        let declared = declared();
        let not_rules: Vec<&str> = NOT_RULES.iter().map(|(name, _)| *name).collect();
        let mut undeclared: Vec<String> = Vec::new();
        for found in public_fns() {
            if declared.contains(&found.name.as_str()) || not_rules.contains(&found.name.as_str()) {
                continue;
            }
            undeclared.push(format!(
                "{} ({}pub fn{})",
                found.name,
                if found.restricted { "crate-" } else { "" },
                if found.method { ", a method" } else { "" }
            ));
        }
        assert!(
            undeclared.is_empty(),
            "public functions in kernel.rs that are neither a declared rule nor one of \
             the non-rules with a reason: {undeclared:?}"
        );
    }

    /// The scan reads every form of `pub`, and this is the test that says so.
    ///
    /// The pin before this one looked for `pub fn ` at the first column and found
    /// 47 of the 55 public functions in the file: seven methods and one
    /// `pub(crate)` were invisible, and a rule written in either shape would have
    /// left the pin green. The four counts below are the whole file: 45 rules,
    /// two free functions that build nothing, one `pub(crate)` helper, and seven
    /// methods. A public function that moves between those groups, or a new one
    /// that lands in none of them, changes a number here.
    #[test]
    fn the_scan_sees_every_form_of_public_function() {
        let fns = public_fns();
        let declared = declared();
        let not_rules: Vec<&str> = NOT_RULES.iter().map(|(name, _)| *name).collect();
        let rules = fns.iter().filter(|f| declared.contains(&f.name.as_str())).count();
        let helpers = fns
            .iter()
            .filter(|f| !declared.contains(&f.name.as_str()) && !f.method && !f.restricted)
            .count();
        let crate_only = fns
            .iter()
            .filter(|f| !declared.contains(&f.name.as_str()) && !f.method && f.restricted)
            .count();
        let methods = fns.iter().filter(|f| f.method).count();
        assert_eq!(fns.len(), 55, "public functions in kernel.rs");
        assert_eq!(rules, 45, "of them are the rules");
        assert_eq!(helpers, 2, "free functions that build nothing: mentions and subst");
        assert_eq!(crate_only, 1, "a `pub(crate)` helper: subst_expr");
        assert_eq!(methods, 7, "methods on `Expr` and `Thm`");
        assert_eq!(rules + helpers + crate_only + methods, fns.len());
        assert!(
            fns.iter().any(|f| f.name == "subst_expr" && f.restricted),
            "the scan does not see a `pub(crate)` function"
        );
        assert!(
            fns.iter().any(|f| f.name == "concl" && f.method),
            "the scan does not see an indented `pub fn`"
        );
        let _ = not_rules;
    }

    #[test]
    fn the_trusted_list_names_thirty_five_of_the_forty_five() {
        let entries = crate::peano::TRUSTED;
        assert_eq!(entries.len(), 35, "TRUSTED names 35 rules");
        let mut arithmetic = 0usize;
        let mut logic = 0usize;
        for entry in entries {
            let name = entry
                .split_once(':')
                .map(|(name, _)| name.trim())
                .unwrap_or_else(|| panic!("a TRUSTED entry with no name: `{entry}`"));
            let function = TRUSTED_SPELLING
                .iter()
                .find(|(short, _)| *short == name)
                .map(|(_, long)| *long)
                .unwrap_or(name);
            if ARITHMETIC.contains(&function) {
                arithmetic += 1;
            } else if LOGIC.contains(&function) {
                logic += 1;
            } else {
                panic!("`{name}` is in TRUSTED and is not one of the 45 rules");
            }
        }
        assert_eq!(arithmetic, 24, "TRUSTED names the 24 arithmetic axioms");
        assert_eq!(logic, 11, "TRUSTED names 11 of the 20 logic rules");
    }
}
