//! What Peano arithmetic gives burhan, and what is still taken on trust.
//!
//! The kernel's rules are three lists, described at the top of `kernel.rs`: 24
//! arithmetic axioms, 20 logic rules and 1 numeral computation, 45 in all. The
//! three numbers are pinned by the `trusted_lists` tests at the bottom of
//! `kernel.rs`, and the `TRUSTED` count by the `const` assertion beside it: a
//! change in the kernel breaks those pins, not this paragraph, which is why the
//! paragraph says where they are measured.
//! `TRUSTED` below names 35 of the 45: the twenty-four arithmetic axioms, the
//! arrow's two directions, the disjunction's three, the conjunction's three,
//! `false_elim` and the existential's two - which is eleven of the twenty logic
//! rules. So it is not the whole list: the nine structural rules (`assume`,
//! `refl`, `sym`, `trans`, `add_congr`, `mul_congr`, `all_elim`, `all_intro`,
//! `induction`) and `eval_lit` are trusted as well and live only in the kernel.
//! `report()` rebuilds every theorem below through the kernel on each call, so
//! printing it is also checking it.
//!
//! The binder names starting with `__` are internal. `subst` refuses a term
//! that would be captured, so a lemma applied to a term mentioning `m` cannot
//! carry a binder called `m`; the lemmas used at arbitrary terms bind `__m`.

use crate::at;
use crate::kernel::*;

/// The arithmetic axioms and the eleven logic rules a caller asks for by name,
/// as strings: 35 of the kernel's 45 rules. Not one of them says
/// what `+`, `*` or `<=` *is*: the four equations define `+` and `*`,
/// `succ_congr`/`succ_lit` say what a successor is, and `le_intro`/`le_elim`
/// define `<=` as `a + k = b` with the witness written down. Everything else
/// about them is a theorem. The other ten trusted rules - the nine structural
/// logic rules and `eval_lit` - are in `kernel.rs` and are not listed here.
pub const TRUSTED: &[&str] = &[
    "zero_add:    0 + n = n   (the first clause of +: addition recurses on its left argument)",
    "succ_add:    S(m) + n = S(m + n)   (the second clause of +)",
    "zero_mul:    0 * n = 0   (the first clause of *)",
    "succ_mul:    S(m) * n = n + m * n   (the second clause of *, with the addend first because the recursion is on the left)",
    "succ_congr:  a = c  |-  S(a) = S(c)   (a term former respects equality: without it a numeral could not be substituted)",
    "succ_lit:    S(Lit n) = Lit (n + 1)   (a numeral is the constructor iterated, so the successor of a numeral is the next numeral)",
    "succ_inj:    S(a) = S(c)  |-  a = c   (a property of the constructor, not a fact about +, *, <=; becomes a theorem when structural induction lands)",
    "succ_ne_zero: S(a) = 0  |-  False   (zero is not a successor: the Peano axiom the arithmetic list was missing)",
    "lit_ne:       Lit m = Lit n, m /= n  |-  False   (two different numerals are different: the second arithmetic axiom the list was missing)",
    "le_intro:    a + k = b  |-  a <= b   (k is the witness; <= is the existence of that k, so this is that equation read one way)",
    "le_elim:     a <= b  |-  a + k = b   (the same equation read the other way)",
    "divmod_intro: a = q*k + r, r + w = k  |-  a = q*k + r with remainder r   (division with remainder is exactly those two equations)",
    "divmod_eq:    a = q*k + r  |-  a = q*k + r   (the first half of that pair of equations)",
    "divmod_lt:    a = q*k + r  |-  r + w = k   (the second half: the remainder leaves room for w)",
    "ceil_intro:   a <= c*k, c*k <= a + e, e + 1 = k  |-  Ceil(a, k, c, e)   (the ceiling is the least multiple that covers a, and those are its three clauses)",
    "ceil_up:      Ceil(a, k, c, e)  |-  a <= c*k   (the first clause, read back)",
    "ceil_down:    Ceil(a, k, c, e)  |-  c*k <= a + e   (the second clause, read back)",
    "z_intro:      a + d = c + b  |-  ZEq(a, b, c, d)   (the integer a - b is c - d: the equation is the meaning)",
    "z_elim:       ZEq(a, b, c, d)  |-  a + d = c + b   (the equation is the whole meaning of integer equality, read back)",
    "imp_intro:    q under the hypothesis p  |-  p -> q   (the arrow is a proposition, because induction substitutes into the statement it inducts over)",
    "imp_elim:     p -> q and a proof of p  |-  q   (modus ponens: the elimination rule for the arrow)",
    "or_intro_left:  p  |-  p or q   (the left way into a disjunction)",
    "or_intro_right: q  |-  p or q   (the right way in)",
    "or_elim:      p or q, p -> r, q -> r  |-  r   (the case split: both branches start from a disjunct and end at the same proposition)",
    "and_intro:    p and q  |-  p and q   (both halves carried)",
    "and_elim_left:  p and q  |-  p   (a conjunction gives either half back)",
    "and_elim_right: p and q  |-  q   (the other half)",
    "false_elim:   False  |-  p   (ex falso, for any p)",
    "exists_intro: p[x := t]  |-  exists x. p   (t is the witness, and the rule that states it is the one that knows it)",
    "exists_elim:  exists x. p and q under p[x := fresh]  |-  q   (the eigenvariable rule: fresh occurs in neither q nor another hypothesis, and that condition is the whole of what keeps the elimination from naming the witness)",
    "pow_zero:     Pow(a, 0, 1)   (the base clause of the power relation: a^0 = 1 is where the recursion starts, so it is stated and not proved)",
    "pow_succ:     Pow(a, b, c) and c * a = d  |-  Pow(a, S(b), d)   (the step clause: the next power is the last one times the base, and the product is a premise because the kernel does not compute)",
    "pow_zero_inv: Pow(a, 0, c)  |-  c = 1   (the base clause read backwards: a power at exponent zero has one value, and the kernel states that instead of deriving it)",
    "pow_succ_inv: Pow(a, S(b), c)  |-  exists d. Pow(a, b, d) and d * a = c   (the step clause read backwards: the predecessor's power exists and multiplies to this one)",
    "pow_congr:    a = a' and Pow(a, b, c)  |-  Pow(a', b, c)   (every occurrence rewritten; a power is a relation, so nothing else carries a theorem across an equation)",
];

/// The count the list above holds, pinned at compile time: adding an axiom
/// fails `cargo check -p burhan` until the number is raised in the same
/// commit, with the reason written down. The count walks one way only. What
/// the 35 is made of is the module doc above and the doc comment on `TRUSTED`.
///
/// A `const` assertion, outside a test module, so a plain `cargo check` is the
/// gate and `cargo test --all-targets` is not.
const _: () = assert!(TRUSTED.len() == 35);

/// Transitivity over a run of steps, so a proof reads as its rewrite chain.
pub(crate) fn chain(steps: &[Thm]) -> Result<Thm, Error> {
    let mut it = steps.iter();
    let mut acc = it.next().ok_or(Error::Shape("chain needs a step"))?.clone();
    for t in it {
        acc = trans(&acc, t)?;
    }
    Ok(acc)
}

/// `forall __x. forall __y. __x + __y = __y + __x`, built so that the two
/// arguments can be any terms at all.
fn add_comm_all() -> Result<Thm, Error> {
    let t = all_elim(&add_comm()?, &Expr::var("__y"))?; // __y + m = m + __y
    let t = all_intro("m", &t)?; // forall m. __y + m = m + __y
    let t = all_elim(&t, &Expr::var("__x"))?; // __y + __x = __x + __y
    let t = sym(&t)?; // __x + __y = __y + __x
    let t = all_intro("__y", &t)?;
    all_intro("__x", &t)
}

/// `forall __x. forall __y. forall __z. (__x + __y) + __z = __x + (__y + __z)`.
fn add_assoc_all() -> Result<Thm, Error> {
    let t = all_intro("k", &add_assoc()?)?; // forall k. (n + m) + k = n + (m + k)
    let t = all_elim(&t, &Expr::var("__z"))?; // (n + m) + __z = n + (m + __z)
    let t = all_intro("m", &t)?; // forall m. ...
    // The same instantiation twice: the binder `m`, then the binder `n`.
    let t = at!(t, &Expr::var("__y"), &Expr::var("__x"))?;
    let t = all_intro("__z", &t)?;
    let t = all_intro("__y", &t)?;
    all_intro("__x", &t)
}

/// `x + y = y + x` for any two terms.
pub fn add_comm_at(x: &Expr, y: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&add_comm_all()?, x)?;
    all_elim(&t, y)
}

/// `(x + y) + z = x + (y + z)` for any three terms.
pub fn add_assoc_at(x: &Expr, y: &Expr, z: &Expr) -> Result<Thm, Error> {
    let t = at!(add_assoc_all()?, x, y)?;
    all_elim(&t, z)
}

/// `(a + b) + (c + d) = (a + c) + (b + d)` for any four terms: the two sums of
/// two sums can be interchanged.
///
/// The integer sum needs this and nothing else: `(a - b) + (c - d)` is
/// `(a + c) - (b + d)` by definition of the pair, and the proof that the pair
/// sum respects the equivalence is this lemma applied to the two equations.
pub fn add4_at(a: &Expr, b: &Expr, c: &Expr, d: &Expr) -> Result<Thm, Error> {
    let cd = c.clone() + d.clone();
    let cb = c.clone() + b.clone();
    let ac = a.clone() + c.clone();
    chain(&[
        add_assoc_at(a, b, &cd)?,                                  // (a+b)+(c+d) = a+(b+(c+d))
        add_congr(&refl(a)?, &sym(&add_assoc_at(b, c, d)?)?)?,     //             = a+((b+c)+d)
        add_congr(&refl(a)?, &add_congr(&add_comm_at(b, c)?, &refl(d)?)?)?, // = a+((c+b)+d)
        sym(&add_assoc_at(a, &cb, d)?)?,                           //             = (a+(c+b))+d
        add_congr(&sym(&add_assoc_at(a, c, b)?)?, &refl(d)?)?,      //             = ((a+c)+b)+d
        add_assoc_at(&ac, b, d)?,                                  //             = (a+c)+(b+d)
    ])
}

/// `forall __x. forall __y. __x + S(__y) = S(__x + __y)`.
fn add_succ_all() -> Result<Thm, Error> {
    let t = all_intro("n", &add_succ()?)?; // forall n. forall __m. __m + S(n) = S(__m + n)
    // The same instantiation twice: the binder `__m`, then the binder `__x`.
    let t = at!(t, &Expr::var("__y"), &Expr::var("__x"))?;
    let t = all_intro("__y", &t)?;
    all_intro("__x", &t)
}

/// `x + S(y) = S(x + y)` for any two terms.
pub fn add_succ_at(x: &Expr, y: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&add_succ_all()?, x)?;
    all_elim(&t, y)
}

/// `forall __x. forall __y. __x * __y = __y * __x`.
fn mul_comm_all() -> Result<Thm, Error> {
    let t = all_elim(&mul_comm()?, &Expr::var("__y"))?; // __y * m = m * __y
    let t = all_intro("m", &t)?; // forall m. __y * m = m * __y
    let t = all_elim(&t, &Expr::var("__x"))?; // __y * __x = __x * __y
    let t = sym(&t)?; // __x * __y = __y * __x
    let t = all_intro("__y", &t)?;
    all_intro("__x", &t)
}

/// `x * y = y * x` for any two terms.
pub fn mul_comm_at(x: &Expr, y: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&mul_comm_all()?, x)?;
    all_elim(&t, y)
}

/// `forall __x. forall __y. forall __z. __x * (__y + __z) = __x*__y + __x*__z`.
fn distrib_all() -> Result<Thm, Error> {
    let t = all_elim(&distrib()?, &Expr::var("__x"))?; // __x * (c + d) = __x*c + __x*d
    let t = all_intro("c", &t)?; // forall c. ...
    let t = all_elim(&t, &Expr::var("__y"))?; // __x * (__y + d) = __x*__y + __x*d
    let t = all_intro("d", &t)?; // forall d. ...
    let t = all_elim(&t, &Expr::var("__z"))?; // __x * (__y + __z) = __x*__y + __x*__z
    let t = all_intro("__z", &t)?;
    let t = all_intro("__y", &t)?;
    all_intro("__x", &t)
}

/// `x * (y + z) = x*y + x*z` for any three terms.
pub fn distrib_at(x: &Expr, y: &Expr, z: &Expr) -> Result<Thm, Error> {
    let t = at!(distrib_all()?, x, y)?;
    all_elim(&t, z)
}

/// `x * 0 = 0`, for every term.
pub fn mul_zero_at(x: &Expr) -> Result<Thm, Error> {
    all_elim(&mul_zero()?, x)
}

/// `x * S(y) = x * y + x`, for every pair of terms.
///
/// The orientation is the rule's, not a choice: `mul_succ` puts the product on
/// the right of the sum, so a caller who needs `x + x * y` - the shape
/// `add_congr` and `add_assoc_at` usually want on the left - must follow this
/// with `add_comm_at(x * y, x)`. `mul_assoc` below pays that once, in the step,
/// and an earlier attempt at that step did not and was refused.
///
/// That shape is the rule's, not the kernel's preference. The fix for wanting
/// it the other way round is a wrapper at the call site; restating `mul_succ`
/// with the product on the left would be a change to the trusted base made to
/// avoid one commutation.
///
/// `mul_succ` also binds only the left factor, so the right one is bound here
/// and eliminated again. A wrapper on an existing theorem, not a new lemma.
pub fn mul_succ_at(x: &Expr, y: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&mul_succ()?, x)?; // x * S(n) = x * n + x
    let t = all_intro("n", &t)?; // forall n. x * S(n) = x * n + x
    all_elim(&t, y)
}

/// `x + 0 = x`, for every natural `x`.
pub fn add_zero() -> Result<Thm, Error> {
    let m = Expr::var("__m");
    let p = Prop::Eq(m.clone() + Expr::lit(0), m.clone());
    let base = zero_add_ax(&Expr::lit(0))?;
    let step = {
        let ih = assume(p.clone())?; // __m + 0 = __m
        let s1 = succ_add_ax(&m, &Expr::lit(0))?; // S(__m) + 0 = S(__m + 0)
        let s2 = succ_congr(&ih)?; // S(__m + 0) = S(__m)
        chain(&[s1, s2])?
    };
    induction("__m", &p, &base, &step)
}

/// `x + 0 = x`, for the term the caller needs.
pub fn add_zero_at(x: &Expr) -> Result<Thm, Error> {
    all_elim(&add_zero()?, x)
}

/// `m + S(n) = S(m + n)`: the defining equation of addition read on the left
/// argument instead of the right.
pub fn add_succ() -> Result<Thm, Error> {
    let (m, n) = (Expr::var("__m"), Expr::var("n"));
    let sn = Expr::Succ(Box::new(n.clone()));
    let p = Prop::Eq(m.clone() + sn.clone(), Expr::Succ(Box::new(m.clone() + n.clone())));
    let base = {
        let a1 = zero_add_ax(&sn)?; // 0 + S(n) = S(n)
        let a2 = succ_congr(&zero_add_ax(&n)?)?; // S(0 + n) = S(n)
        chain(&[a1, sym(&a2)?])? // 0 + S(n) = S(0 + n)
    };
    let step = {
        let ih = assume(p.clone())?; // __m + S(n) = S(__m + n)
        let s1 = succ_add_ax(&m, &sn)?; // S(__m) + S(n) = S(__m + S(n))
        let s2 = succ_congr(&ih)?; // S(__m + S(n)) = S(S(__m + n))
        let s3 = succ_congr(&succ_add_ax(&m, &n)?)?; // S(S(__m) + n) = S(S(__m + n))
        let s4 = sym(&s3)?; // S(S(__m + n)) = S(S(__m) + n)
        chain(&[s1, s2, s4])?
    };
    induction("__m", &p, &base, &step)
}

/// `n + m = m + n`, for every `n`, `m`. Induct on `n`, hold `m` fixed.
pub fn add_comm() -> Result<Thm, Error> {
    let (n, m) = (Expr::var("n"), Expr::var("m"));
    let p = Prop::Eq(n.clone() + m.clone(), m.clone() + n.clone());
    let base = {
        let a1 = zero_add_ax(&m)?; // 0 + m = m
        let a2 = all_elim(&add_zero()?, &m)?; // m + 0 = m
        chain(&[a1, sym(&a2)?])? // 0 + m = m + 0
    };
    let step = {
        let ih = assume(p.clone())?; // n + m = m + n
        let s1 = succ_add_ax(&n, &m)?; // S(n) + m = S(n + m)
        let s2 = succ_congr(&ih)?; // S(n + m) = S(m + n)
        let s3 = all_elim(&add_succ()?, &m)?; // m + S(n) = S(m + n)
        let s4 = sym(&s3)?; // S(m + n) = m + S(n)
        chain(&[s1, s2, s4])?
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
        let a1 = add_congr(&zero_add_ax(&m)?, &refl(&k)?)?; // (0 + m) + k = m + k
        let a2 = zero_add_ax(&(m.clone() + k.clone()))?; // 0 + (m + k) = m + k
        chain(&[a1, sym(&a2)?])? // (0 + m) + k = 0 + (m + k)
    };
    let step = {
        let ih = assume(p.clone())?; // (n + m) + k = n + (m + k)
        let s1 = add_congr(&succ_add_ax(&n, &m)?, &refl(&k)?)?; // (S(n) + m) + k = S(n + m) + k
        let s2 = succ_add_ax(&(n.clone() + m.clone()), &k)?; // S(n + m) + k = S((n + m) + k)
        let s3 = succ_congr(&ih)?; // S((n + m) + k) = S(n + (m + k))
        let s4 = sym(&succ_add_ax(&n, &(m.clone() + k.clone()))?)?; // S(n + (m + k)) = S(n) + (m + k)
        chain(&[s1, s2, s3, s4])?
    };
    induction("n", &p, &base, &step)
}

/// `m * 0 = 0`, for every `m`.
pub fn mul_zero() -> Result<Thm, Error> {
    let m = Expr::var("__m");
    let p = Prop::Eq(m.clone() * Expr::lit(0), Expr::lit(0));
    let base = zero_mul_ax(&Expr::lit(0))?; // 0 * 0 = 0
    let step = {
        let ih = assume(p.clone())?; // __m * 0 = 0
        let s1 = succ_mul_ax(&m, &Expr::lit(0))?; // S(__m) * 0 = 0 + __m * 0
        let s2 = add_congr(&refl(&Expr::lit(0))?, &ih)?; // 0 + __m * 0 = 0 + 0
        let s3 = zero_add_ax(&Expr::lit(0))?; // 0 + 0 = 0
        chain(&[s1, s2, s3])?
    };
    induction("__m", &p, &base, &step)
}

/// `m * S(n) = m * n + m`, for every `m`, `n`.
pub fn mul_succ() -> Result<Thm, Error> {
    let (m, n) = (Expr::var("__m"), Expr::var("n"));
    let sn = Expr::Succ(Box::new(n.clone()));
    let p = Prop::Eq(m.clone() * sn.clone(), (m.clone() * n.clone()) + m.clone());
    let base = {
        let a1 = zero_mul_ax(&sn)?; // 0 * S(n) = 0
        let a2 = add_congr(&zero_mul_ax(&n)?, &refl(&Expr::lit(0))?)?; // 0 * n + 0 = 0 + 0
        let a3 = zero_add_ax(&Expr::lit(0))?; // 0 + 0 = 0
        chain(&[a1, sym(&chain(&[a2, a3])?)?])? // 0 * S(n) = 0 * n + 0
    };
    let step = {
        let ih = assume(p.clone())?; // __m * S(n) = __m * n + __m
        let sm = Expr::Succ(Box::new(m.clone()));
        let nm = m.clone() * n.clone();
        let s1 = succ_mul_ax(&m, &sn)?; // S(__m) * S(n) = S(n) + __m * S(n)
        let s2 = add_congr(&refl(&sn)?, &ih)?; // S(n) + __m * S(n) = S(n) + (__m*n + __m)
        let s3 = succ_add_ax(&n, &(nm.clone() + m.clone()))?; // S(n) + (__m*n + __m) = S(n + (__m*n + __m))
        let s4 = { let t = add_assoc_at(&n, &nm, &m)?; succ_congr(&sym(&t)?)? }; // = S((n + __m*n) + __m)
        let s5 = { let t = add_succ_at(&(n.clone() + nm.clone()), &m)?; sym(&t)? }; // = (n + __m*n) + S(__m)
        let s6 = { let t = add_congr(&succ_mul_ax(&m, &n)?, &refl(&sm)?)?; sym(&t)? }; // = S(__m)*n + S(__m)
        chain(&[s1, s2, s3, s4, s5, s6])?
    };
    induction("__m", &p, &base, &step)
}

/// `n * m = m * n`, for every `n`, `m`.
pub fn mul_comm() -> Result<Thm, Error> {
    let (n, m) = (Expr::var("n"), Expr::var("m"));
    let p = Prop::Eq(n.clone() * m.clone(), m.clone() * n.clone());
    let base = {
        let a1 = zero_mul_ax(&m)?; // 0 * m = 0
        let a2 = all_elim(&mul_zero()?, &m)?; // m * 0 = 0
        chain(&[a1, sym(&a2)?])? // 0 * m = m * 0
    };
    let step = {
        let ih = assume(p.clone())?; // n * m = m * n
        let s1 = succ_mul_ax(&n, &m)?; // S(n) * m = m + n * m
        let s2 = add_congr(&refl(&m)?, &ih)?; // m + n * m = m + m * n
        let s3 = sym(&add_comm_at(&(m.clone() * n.clone()), &m)?)?; // m + m * n = m * n + m
        let s4 = sym(&all_elim(&mul_succ()?, &m)?)?; // m * n + m = m * S(n)
        chain(&[s1, s2, s3, s4])?
    };
    induction("n", &p, &base, &step)
}

/// `(a * b) * c = a * (b * c)`, for every `a`, `b`, `c`.
///
/// The fourth law of the semiring, and the first theorem here that needs
/// distributivity and induction in the same step. The induction is on the right
/// factor; both sides of the step are carried to `a * b + a * (b * c)`, so the
/// step closes because the two sides meet rather than because a rewrite turns
/// one into the other.
pub fn mul_assoc() -> Result<Thm, Error> {
    let (a, b, c) = (Expr::var("a"), Expr::var("b"), Expr::var("c"));
    let ab = a.clone() * b.clone();
    let bc = b.clone() * c.clone();
    let p = Prop::Eq(ab.clone() * c.clone(), a.clone() * bc.clone());
    let base = {
        let left = mul_zero_at(&ab)?; // (a * b) * 0 = 0
        let right = {
            let t1 = mul_congr(&refl(&a)?, &mul_zero_at(&b)?)?; // a * (b * 0) = a * 0
            let t2 = mul_zero_at(&a)?; // a * 0 = 0
            chain(&[t1, t2])? // a * (b * 0) = 0
        };
        chain(&[left, sym(&right)?])? // (a * b) * 0 = a * (b * 0)
    };
    let step = {
        let ih = assume(p.clone())?; // (a * b) * c = a * (b * c)
        let s1 = mul_succ_at(&ab, &c)?; // (a * b) * S(c) = (a * b) * c + a * b
        let s2 = add_congr(&ih, &refl(&ab)?)?; // = a * (b * c) + a * b
        let s3 = add_comm_at(&(a.clone() * bc.clone()), &ab)?; // = a * b + a * (b * c)
        let right = {
            let t1 = mul_congr(&refl(&a)?, &mul_succ_at(&b, &c)?)?; // a * (b * S(c)) = a * (b * c + b)
            let t2 = distrib_at(&a, &bc, &b)?; // a * (b * c + b) = a * (b * c) + a * b
            let t3 = add_comm_at(&(a.clone() * bc.clone()), &(a.clone() * b.clone()))?; // = a * b + a * (b * c)
            chain(&[t1, t2, t3])? // a * (b * S(c)) = a * b + a * (b * c)
        };
        chain(&[s1, s2, s3, sym(&right)?])?
    };
    let t = induction("c", &p, &base, &step)?; // forall c. (a * b) * c = a * (b * c)
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// `(x * y) * z = x * (y * z)` for any three terms.
pub fn mul_assoc_at(x: &Expr, y: &Expr, z: &Expr) -> Result<Thm, Error> {
    let t = at!(mul_assoc()?, x, y)?;
    all_elim(&t, z)
}

/// `a * (c + d) = a * c + a * d`, for every `a`, `c`, `d`.
pub fn distrib() -> Result<Thm, Error> {
    let (a, c, d) = (Expr::var("a"), Expr::var("c"), Expr::var("d"));
    let cd = c.clone() + d.clone();
    let p = Prop::Eq(
        a.clone() * cd.clone(),
        (a.clone() * c.clone()) + (a.clone() * d.clone()),
    );
    let base = {
        let a1 = zero_mul_ax(&cd)?; // 0 * (c + d) = 0
        let a2 = add_congr(&zero_mul_ax(&c)?, &zero_mul_ax(&d)?)?; // 0 * c + 0 * d = 0 + 0
        let a3 = zero_add_ax(&Expr::lit(0))?; // 0 + 0 = 0
        chain(&[a1, sym(&chain(&[a2, a3])?)?])?
    };
    let step = {
        let ih = assume(p.clone())?; // a * (c + d) = a * c + a * d
        let ac = a.clone() * c.clone();
        let ad = a.clone() * d.clone();
        let s1 = succ_mul_ax(&a, &cd)?; // S(a) * (c + d) = (c + d) + a * (c + d)
        let s2 = add_congr(&refl(&cd)?, &ih)?; // (c + d) + a*(c+d) = (c + d) + (a*c + a*d)
        let s3 = { let t = add_assoc_at(&cd, &ac, &ad)?; sym(&t)? }; // (c+d) + (a*c + a*d) = ((c+d) + a*c) + a*d
        let s4 = { let t = add_assoc_at(&c, &d, &ac)?; add_congr(&t, &refl(&ad)?)? }; // ((c+d) + a*c) + a*d = (c + (d + a*c)) + a*d
        let s5 = { let t = add_comm_at(&d, &ac)?; let u = add_congr(&refl(&c)?, &t)?; add_congr(&u, &refl(&ad)?)? }; // = (c + (a*c + d)) + a*d
        let s6 = { let t = add_assoc_at(&c, &ac, &d)?; add_congr(&sym(&t)?, &refl(&ad)?)? }; // = ((c + a*c) + d) + a*d
        let s7 = add_assoc_at(&(c.clone() + ac.clone()), &d, &ad)?; // = (c + a*c) + (d + a*d)
        let s8 = { let t = add_congr(&succ_mul_ax(&a, &c)?, &succ_mul_ax(&a, &d)?)?; sym(&t)? }; // = S(a)*c + S(a)*d
        chain(&[s1, s2, s3, s4, s5, s6, s7, s8])?
    };
    induction("a", &p, &base, &step)
}

/// `forall x. forall y. forall d. (x + d = y + d -> x = y)`: cancellation.
///
/// Induction on `d`. The step assumes `x + S(d) = y + S(d)`, and that
/// assumption mentions the induction variable, which `induction` refuses to see
/// in a step (`kernel.rs`: "the step depends on the induction variable").
/// Discharging it is the only way it leaves the step, and discharging it is what
/// `imp_intro` does. That is why the arrow had to become a proposition: the
/// statement being inducted over contains a hypothesis, so `induction` has to be
/// able to substitute into it.
pub fn add_cancel() -> Result<Thm, Error> {
    let (x, y, d) = (Expr::var("x"), Expr::var("y"), Expr::var("__d"));
    let zero = Expr::lit(0);
    let arrow = |at: &Expr| {
        Prop::Imp(
            Box::new(Prop::Eq(x.clone() + at.clone(), y.clone() + at.clone())),
            Box::new(Prop::Eq(x.clone(), y.clone())),
        )
    };
    // `x` and `y` are held fixed and bound at the end; only `__d` is inducted on.
    let p = arrow(&d);

    // base: x + 0 = y + 0 gives x = y through the two `x + 0 = x` equations
    let base = {
        let h = assume(Prop::Eq(x.clone() + zero.clone(), y.clone() + zero.clone()))?;
        let eq = chain(&[sym(&add_zero_at(&x)?)?, h, add_zero_at(&y)?])?; // x = y
        imp_intro(&Prop::Eq(x.clone() + zero.clone(), y.clone() + zero.clone()), &eq)?
    };

    // step: assume p, assume x + S(d) = y + S(d), read both sides back to
    // x + d and y + d, apply p, and discharge the assumption
    let step = {
        let ih = assume(p.clone())?;
        let sd = Expr::Succ(Box::new(d.clone()));
        let h = assume(Prop::Eq(x.clone() + sd.clone(), y.clone() + sd.clone()))?;
        let same_succ = chain(&[
            sym(&add_succ_at(&x, &d)?)?, // S(x + d) = x + S(d)
            h,                           // x + S(d) = y + S(d)
            add_succ_at(&y, &d)?,        // y + S(d) = S(y + d)
        ])?;
        let same = succ_inj(&same_succ)?; // x + d = y + d
        let x_is_y = imp_elim(&ih, &same)?;
        imp_intro(&Prop::Eq(x.clone() + sd.clone(), y.clone() + sd.clone()), &x_is_y)?
    };

    let t = induction("__d", &p, &base, &step)?; // forall __d. p
    let t = all_intro("y", &t)?; // forall y. forall __d. p
    all_intro("x", &t) // forall x. forall y. forall __d. p
}

/// `(x + d = y + d) -> x = y`: cancellation at the terms the caller needs.
pub fn add_cancel_at(x: &Expr, y: &Expr, d: &Expr) -> Result<Thm, Error> {
    let t = at!(add_cancel()?, x, y)?;
    all_elim(&t, d)
}

/// `(y + z) * x = y * x + z * x`: the other side of `distrib`.
///
/// `distrib` states `x * (y + z) = x*y + x*z`, so a sum on the left of a product
/// had no law at all. Three steps and no induction: commute the product, split
/// it, commute the two halves back.
pub fn mul_distrib_right(x: &Expr, y: &Expr, z: &Expr) -> Result<Thm, Error> {
    chain(&[
        mul_comm_at(&(y.clone() + z.clone()), x)?, // (y+z)*x = x*(y+z)
        distrib_at(x, y, z)?,                      // x*(y+z) = x*y + x*z
        add_congr(&mul_comm_at(x, y)?, &mul_comm_at(x, z)?)?, // x*y + x*z = y*x + z*x
    ])
}

/// The theorems, in the order a reader wants them.
/// `(a + b) * c = a * c + b * c`: distribution on the right.
///
/// `distrib` states the left form, `a * (c + d) = a * c + a * d`, and the right
/// one is that statement read through `mul_comm`: commute the product,
/// distribute, and commute the two products back. No new axiom, no induction,
/// and nothing about the numerals.
pub fn distrib_right() -> Result<Thm, Error> {
    let (a, b, c) = (Expr::var("a"), Expr::var("b"), Expr::var("c"));
    let sum = a.clone() + b.clone();
    let want = Prop::Eq(
        sum.clone() * c.clone(),
        (a.clone() * c.clone()) + (b.clone() * c.clone()),
    );
    let to_left = mul_comm_at(&sum, &c)?; // (a + b) * c = c * (a + b)
    let distribute = distrib_at(&c, &a, &b)?; // c * (a + b) = c * a + c * b
    let back = add_congr(&mul_comm_at(&c, &a)?, &mul_comm_at(&c, &b)?)?; // c*a + c*b = a*c + b*c
    let t = chain(&[to_left, distribute, back])?;
    if *t.concl() != want {
        return Err(Error::Mismatch("distrib_right: the two sides are not the statement"));
    }
    Ok(t)
}

/// `a + 1 = a + 0  |-  False`: adding one is not adding nothing.
///
/// `+` commutes on both sides, so the hypothesis reads `1 + a = 0 + a`;
/// `add_cancel_at` drops the `a` from both sides and leaves `1 = 0`, which is
/// `S(0) = 0` and `succ_ne_zero` refuses. The premise is discharged into the
/// arrow, so the theorem has no hypotheses.
pub fn add_distinct(a: &Expr) -> Result<Thm, Error> {
    let one = Expr::Succ(Box::new(Expr::lit(0)));
    let zero = Expr::lit(0);
    let hyp = Prop::Eq(a.clone() + one.clone(), a.clone() + zero.clone());
    let h = assume(hyp.clone())?;
    let left = add_comm_at(a, &one)?; // a + 1 = 1 + a
    let right = add_comm_at(a, &zero)?; // a + 0 = 0 + a
    let to = trans(&trans(&sym(&left)?, &h)?, &right)?; // 1 + a = 0 + a
    let cancel = add_cancel_at(&one, &zero, a)?;
    let eq = imp_elim(&cancel, &to)?; // 1 = 0
    let no = succ_ne_zero(&eq)?; // False
    imp_intro(&hyp, &no)
}

pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    Ok(vec![
        ("add_zero", add_zero()?),
        ("add_succ", add_succ()?),
        ("add_comm", add_comm()?),
        ("add_assoc", add_assoc()?),
        ("mul_zero", mul_zero()?),
        ("mul_succ", mul_succ()?),
        ("mul_comm", mul_comm()?),
        ("mul_assoc", mul_assoc()?),
        ("distrib", distrib()?),
        ("distrib_right", distrib_right()?),
        ("add_cancel", add_cancel()?),
        ("add_distinct", add_distinct(&Expr::var("a"))?),
        ("zero_sum_all", zero_sum_all()?),
        ("no_self_successor", no_self_successor()?),
        ("pow_total", crate::pow::pow_total()?),
        ("pow_add", crate::pow::pow_add_all()?),
        ("pow_associative", crate::pow::pow_associative()?),
        ("pow_monotone", crate::pow::pow_monotone()?),
        ("mul_cancel", mul_cancel()?),
        ("mul_distinct", mul_distinct()?),
        ("mul_injective", mul_injective()?),
        (
            "mul_distrib_right",
            mul_distrib_right(&Expr::var("x"), &Expr::var("y"), &Expr::var("z"))?,
        ),
    ])
}

/// A proposition as one line of text.
pub fn show(p: &Prop) -> String {
    match p {
        Prop::Eq(a, c) => format!("{} = {}", se(a), se(c)),
        Prop::Le(a, c, k) => format!("{} <= {} (witness {})", se(a), se(c), se(k)),
        Prop::Ceil(a, k, c, e, _, _) => format!(
            "{} <= {} * {} and {} * {} <= {} + {}",
            se(a), se(c), se(k), se(c), se(k), se(a), se(e)
        ),
        Prop::DivMod(a, k, q, r, w) => format!(
            "{} = {} * {} + {} and {} + {} = {}",
            se(a), se(q), se(k), se(r), se(r), se(w), se(k)
        ),
        Prop::Imp(p, q) => format!("({} -> {})", show(p), show(q)),
        Prop::Or(p, q) => format!("({} or {})", show(p), show(q)),
        Prop::And(p, q) => format!("({} and {})", show(p), show(q)),
        Prop::False => "false".to_string(),
        Prop::All(x, body) => format!("forall {}. {}", x, show(body)),
        Prop::Exists(x, body) => format!("exists {}. {}", x, show(body)),
        Prop::Pow(a, b, c) => format!("{} ^ {} = {}", se(a), se(b), se(c)),
        Prop::ZEq(a, b, c, d) => format!("({} - {}) = ({} - {})", se(a), se(b), se(c), se(d)),
    }
}
/// A term as one line of text. The chain reader prints with this too, so a
/// term reads the same wherever it is printed.
pub fn show_term(e: &Expr) -> String {
    match e {
        Expr::Var(v) => v.clone(),
        Expr::Lit(n) => n.to_string(),
        Expr::Succ(a) => format!("S({})", show_term(a)),
        Expr::App(f, args) => format!(
            "{}({})",
            f,
            args.iter().map(show_term).collect::<Vec<_>>().join(", ")
        ),
        Expr::Add(a, c) => format!("({} + {})", show_term(a), show_term(c)),
        Expr::Mul(a, c) => format!("({} * {})", show_term(a), show_term(c)),
    }
}
/// The variables a proposition leaves free.
///
/// A theorem in this tree is not always closed: `add_comm` is
/// `forall n. n + m = m + n` with `m` free, a scheme whose remaining parameter
/// the `*_at` wrappers bind before they use it. That is a legitimate design and
/// it was never written down anywhere, so a printed statement read as a closed
/// one and a reader had no way to tell. The report now says which variables are
/// free, and `tests/scheme_declarations.rs` makes every theorem declare itself
/// `closed` or `scheme` so the shape cannot change by accident.
pub fn free_vars(p: &Prop) -> Vec<String> {
    fn expr(e: &Expr, bound: &[String], out: &mut Vec<String>) {
        match e {
            Expr::Var(v) => {
                if !bound.contains(v) {
                    out.push(v.clone())
                }
            }
            Expr::Lit(_) => {}
            Expr::Succ(a) => expr(a, bound, out),
            Expr::Add(a, c) | Expr::Mul(a, c) => {
                expr(a, bound, out);
                expr(c, bound, out)
            }
            Expr::App(_, args) => {
                for a in args {
                    expr(a, bound, out)
                }
            }
        }
    }
    fn prop(p: &Prop, bound: &mut Vec<String>, out: &mut Vec<String>) {
        match p {
            Prop::Eq(a, c) => {
                expr(a, bound, out);
                expr(c, bound, out)
            }
            Prop::Le(a, c, k) => {
                expr(a, bound, out);
                expr(c, bound, out);
                expr(k, bound, out)
            }
            Prop::DivMod(a, k, q, r, w) => {
                for e in [a, k, q, r, w] {
                    expr(e, bound, out)
                }
            }
            Prop::Ceil(a, k, c, e, u, d) => {
                for e in [a, k, c, e, u, d] {
                    expr(e, bound, out)
                }
            }
            Prop::ZEq(a, b, c, d) => {
                for e in [a, b, c, d] {
                    expr(e, bound, out)
                }
            }
            Prop::Pow(a, b, c) => {
                for e in [a, b, c] {
                    expr(e, bound, out)
                }
            }
            Prop::Imp(p, q) | Prop::Or(p, q) | Prop::And(p, q) => {
                prop(p, bound, out);
                prop(q, bound, out)
            }
            Prop::False => {}
            Prop::All(x, body) | Prop::Exists(x, body) => {
                bound.push(x.clone());
                prop(body, bound, out);
                bound.pop();
            }
        }
    }
    let mut out = Vec::new();
    prop(p, &mut Vec::new(), &mut out);
    out.sort();
    out.dedup();
    out
}

/// `   [m free]`, or nothing when the statement is closed.
fn free_note(p: &Prop) -> String {
    let free = free_vars(p);
    if free.is_empty() {
        String::new()
    } else {
        format!("   [{} free]", free.join(", "))
    }
}

fn se(e: &Expr) -> String { show_term(e) }

/// The trusted list and the derived theorems, each rebuilt through the kernel.
pub fn report() -> Result<String, Error> {
    let mut out = String::new();
    out.push_str(&format!("trusted arithmetic and arrow rules ({}):\n", TRUSTED.len()));
    for t in TRUSTED {
        out.push_str(&format!("  {}\n", t));
    }
    let bridge = crate::bridge::report();
    out.push_str(&format!("bridge ({}):\n", bridge.len()));
    for (name, claim) in &bridge {
        out.push_str(&format!("  {}: {}\n", name, claim));
    }
    let derived = derived()?;
    out.push_str(&format!("derived ({}):\n", derived.len()));
    for (name, t) in &derived {
        out.push_str(&format!("  {}: {}{}\n", name, show(t.concl()), free_note(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    under {} hypotheses\n", t.hyps().len()));
        }
    }
    let divmod = crate::divmod::derived()?;
    out.push_str(&format!("derived about division ({}):\n", divmod.len()));
    for (name, t) in &divmod {
        out.push_str(&format!("  {}: {}{}\n", name, show(t.concl()), free_note(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    under {} hypotheses\n", t.hyps().len()));
        }
    }
    let order = crate::order::derived()?;
    out.push_str(&format!("derived about <= ({}):\n", order.len()));
    for (name, t) in &order {
        out.push_str(&format!("  {}: {}{}\n", name, show(t.concl()), free_note(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    under {} hypotheses\n", t.hyps().len()));
        }
    }
    let integers = crate::z::derived()?;
    out.push_str(&format!("derived about integers ({}):\n", integers.len()));
    for (name, t) in &integers {
        out.push_str(&format!("  {}: {}{}\n", name, show(t.concl()), free_note(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    under {} hypotheses\n", t.hyps().len()));
        }
    }
    let powers = crate::pow::derived()?;
    out.push_str(&format!("derived about powers ({}):\n", powers.len()));
    for (name, t) in &powers {
        out.push_str(&format!("  {}: {}{}\n", name, show(t.concl()), free_note(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    under {} hypotheses\n", t.hyps().len()));
        }
    }
    let total = crate::total::derived()?;
    out.push_str(&format!("derived about totality ({}):\n", total.len()));
    for (name, t) in &total {
        out.push_str(&format!("  {}: {}{}\n", name, show(t.concl()), free_note(t.concl())));
        if !t.hyps().is_empty() {
            out.push_str(&format!("    under {} hypotheses\n", t.hyps().len()));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// A nonzero factor cancels, and therefore tells products apart.

/// `forall k. forall j. j * S(k) = 0 -> j = 0`.
///
/// Induction on `j`. The base is `0 = 0` under the assumption; the step reads
/// `S(j) * S(k)` as `S(k) + j*S(k)` and then as `S(k + j*S(k))`, which is a
/// successor and cannot be zero. Nothing about `k` is needed, so `k` is bound
/// afterwards rather than inducted on.
fn no_zero_factor_all() -> Result<Thm, Error> {
    let (k, j) = (Expr::var("k"), Expr::var("j"));
    let sk = Expr::Succ(Box::new(k.clone()));
    let zero = Expr::lit(0);
    let at_zero = Prop::Eq(zero.clone() * sk.clone(), zero.clone());
    let p = Prop::Imp(
        Box::new(Prop::Eq(j.clone() * sk.clone(), zero.clone())),
        Box::new(Prop::Eq(j.clone(), zero.clone())),
    );

    // `0 * S(k) = 0` gives `0 = 0`, and the assumption rides along in a
    // conjunction so the arrow has something to discharge.
    let base = {
        let h = assume(at_zero.clone())?;
        let carried = and_elim_right(&and_intro(&h, &refl(&zero)?)?)?;
        imp_intro(&at_zero, &carried)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let sj = Expr::Succ(Box::new(j.clone()));
        let sj_sk = Prop::Eq(sj.clone() * sk.clone(), zero.clone());
        let h = assume(sj_sk.clone())?;
        let to_sum = succ_mul_ax(&j, &sk)?;
        let to_succ = succ_add_ax(&k, &(j.clone() * sk.clone()))?;
        let succ_is_zero = chain(&[sym(&to_succ)?, sym(&to_sum)?, h])?;
        let absurd = succ_ne_zero(&succ_is_zero)?;
        let goal = false_elim(&absurd, &Prop::Eq(sj.clone(), zero.clone()))?;
        // the step cannot use `p` here, but `induction` requires the step to
        // assume it, so it rides along in a conjunction and is handed back.
        let carried = and_elim_right(&and_intro(&ih, &goal)?)?;
        imp_intro(&sj_sk, &carried)?
    };

    let t = induction("j", &p, &base, &step)?;
    all_intro("k", &t)
}

/// `x = y` from `x * S(m) = y * S(m)` and `x + j = y`.
fn cancel_given_sum(x: &Expr, m: &Expr, eq: &Thm, sum: &Thm) -> Result<Thm, Error> {
    let j = Expr::var("j");
    let sm = Expr::Succ(Box::new(m.clone()));
    let zero = Expr::lit(0);
    let xm = x.clone() * sm.clone();
    let jm = j.clone() * sm.clone();

    let congr = mul_congr(sum, &refl(&sm)?)?;
    let expand = chain(&[
        mul_comm_at(&(x.clone() + j.clone()), &sm)?,
        distrib_at(&sm, x, &j)?,
        add_congr(&mul_comm_at(&sm, x)?, &mul_comm_at(&sm, &j)?)?,
    ])?;
    let split = chain(&[eq.clone(), sym(&congr)?, expand])?;
    let cancels = chain(&[
        add_comm_at(&jm, &xm)?,
        sym(&split)?,
        sym(&zero_add_ax(&xm)?)?,
    ])?;
    let jm_is_zero = imp_elim(&add_cancel_at(&jm, &zero, &xm)?, &cancels)?;
    let j_is_zero = imp_elim(
        &all_elim(&all_elim(&no_zero_factor_all()?, m)?, &j)?,
        &jm_is_zero,
    )?;
    chain(&[
        sym(&add_zero_at(x)?)?,
        add_congr(&refl(x)?, &sym(&j_is_zero)?)?,
        sum.clone(),
    ])
}

/// `forall a b m. a * S(m) = b * S(m) -> a = b`.
///
/// `le_total` splits `a` and `b` apart. In the case `a + j = b` the product
/// `b*S(m)` is `a*S(m) + j*S(m)`, so the equation says `j*S(m) = 0`, and
/// `no_zero_factor_all` says `j = 0`, which is `a = b`. The other case is the
/// same argument the other way round.
pub fn mul_cancel() -> Result<Thm, Error> {
    let (a, b, m) = (Expr::var("a"), Expr::var("b"), Expr::var("m"));
    let sm = Expr::Succ(Box::new(m.clone()));
    let eq = Prop::Eq(a.clone() * sm.clone(), b.clone() * sm.clone());
    let le = |x: &Expr, y: &Expr| {
        Prop::Exists(
            "k".to_string(),
            Box::new(Prop::Eq(x.clone() + Expr::var("k"), y.clone())),
        )
    };
    let left = le(&a, &b);
    let right = le(&b, &a);

    let h_m = assume(eq.clone())?;

    let left_branch = {
        let h_d = assume(left.clone())?;
        let j = Expr::var("j");
        let h_j = assume(Prop::Eq(a.clone() + j.clone(), b.clone()))?;
        let same = cancel_given_sum(&a, &m, &h_m, &h_j)?;
        let done = exists_elim(&h_d, "j", &same)?;
        imp_intro(&left, &done)?
    };

    let right_branch = {
        let h_d = assume(right.clone())?;
        let j = Expr::var("j");
        let h_j = assume(Prop::Eq(b.clone() + j.clone(), a.clone()))?;
        let same = cancel_given_sum(&b, &m, &sym(&h_m)?, &h_j)?;
        let flipped = sym(&exists_elim(&h_d, "j", &same)?)?;
        imp_intro(&right, &flipped)?
    };

    let split = all_elim(&all_elim(&crate::total::le_total()?, &a)?, &b)?;
    let t = or_elim(&split, &left_branch, &right_branch)?;
    let t = imp_intro(&eq, &t)?;
    let t = all_intro("m", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// `forall a b m. (a = b -> False) -> (a * S(m) = b * S(m) -> False)`.
///
/// A nonzero factor tells products apart: if the products agree, `mul_cancel`
/// makes the factors agree, and the premise refuses that.
pub fn mul_distinct() -> Result<Thm, Error> {
    let (a, b, m) = (Expr::var("a"), Expr::var("b"), Expr::var("m"));
    let sm = Expr::Succ(Box::new(m.clone()));
    let ne = Prop::Imp(
        Box::new(Prop::Eq(a.clone(), b.clone())),
        Box::new(Prop::False),
    );
    let eq = Prop::Eq(a.clone() * sm.clone(), b.clone() * sm.clone());

    let h_ne = assume(ne.clone())?;
    let h_eq = assume(eq.clone())?;
    let cancel = all_elim(&all_elim(&all_elim(&mul_cancel()?, &a)?, &b)?, &m)?;
    let same = imp_elim(&cancel, &h_eq)?;
    let absurd = imp_elim(&h_ne, &same)?;
    let t = imp_intro(&eq, &absurd)?;
    let t = imp_intro(&ne, &t)?;
    let t = all_intro("m", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

/// `forall a b m. S(m) * a = S(m) * b -> a = b`.
///
/// The same cancellation on the left factor, which `mul_comm` moves to the
/// right where `mul_cancel` reads it.
pub fn mul_injective() -> Result<Thm, Error> {
    let (a, b, m) = (Expr::var("a"), Expr::var("b"), Expr::var("m"));
    let sm = Expr::Succ(Box::new(m.clone()));
    let eq = Prop::Eq(sm.clone() * a.clone(), sm.clone() * b.clone());

    let h = assume(eq.clone())?;
    let forward = chain(&[h, mul_comm_at(&sm, &b)?])?;
    let flipped = chain(&[sym(&mul_comm_at(&sm, &a)?)?, forward])?;
    let cancel = all_elim(&all_elim(&all_elim(&mul_cancel()?, &a)?, &b)?, &m)?;
    let same = imp_elim(&cancel, &flipped)?;
    let t = imp_intro(&eq, &same)?;
    let t = all_intro("m", &t)?;
    let t = all_intro("b", &t)?;
    all_intro("a", &t)
}

// ---------------------------------------------------------------------------
// A sum that is zero leaves nothing on either side.

/// `forall k. forall j. k + j = 0 -> k = 0`.
///
/// Induction on `k`: at zero the conclusion is `0 = 0`; at a successor
/// `S(k) + j` is `S(k + j)`, which `succ_ne_zero` refuses as zero. The step
/// cannot use its hypothesis, so it carries it through a conjunction, the shape
/// the kernel documents for exactly this case.
pub fn zero_sum_all() -> Result<Thm, Error> {
    let (k, j) = (Expr::var("k"), Expr::var("j"));
    let zero = Expr::lit(0);
    let at = |n: &Expr| Prop::Eq(n.clone() + j.clone(), zero.clone());
    let p = Prop::Imp(
        Box::new(at(&k)),
        Box::new(Prop::Eq(k.clone(), zero.clone())),
    );

    let base = {
        let h = assume(at(&zero))?;
        let carried = and_elim_right(&and_intro(&h, &refl(&zero)?)?)?;
        imp_intro(&at(&zero), &carried)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let sk = Expr::Succ(Box::new(k.clone()));
        let h = assume(at(&sk))?;
        let as_succ = chain(&[
            sym(&succ_add_ax(&k, &j)?)?, // S(k) + j = S(k + j)
            h,                           // S(k) + j = 0
        ])?;                             // S(k + j) = 0
        let absurd = succ_ne_zero(&as_succ)?;
        let goal = false_elim(&absurd, &Prop::Eq(sk.clone(), zero.clone()))?;
        let carried = and_elim_right(&and_intro(&ih, &goal)?)?;
        imp_intro(&at(&sk), &carried)?
    };

    let t = induction("k", &p, &base, &step)?;
    all_intro("j", &t)
}

/// `k + j = 0 -> k = 0`, at the terms the caller needs.
///
/// `j` is bound first, so it comes out outermost: the first elimination is the
/// one for `j`, and the second for `k`.
pub fn zero_sum_at(k: &Expr, j: &Expr) -> Result<Thm, Error> {
    let t = all_elim(&zero_sum_all()?, j)?;
    all_elim(&t, k)
}

/// `forall a k. a + S(k) = a -> False`: a positive step always changes the
/// number.
///
/// `S(k) + a` is `a + S(k)`, which is `a`, and `0 + a` is `a` too, so
/// `add_cancel_at` leaves `S(k) = 0`, which `succ_ne_zero` refuses.
pub fn no_self_successor() -> Result<Thm, Error> {
    let (a, k) = (Expr::var("a"), Expr::var("k"));
    let sk = Expr::Succ(Box::new(k.clone()));
    let zero = Expr::lit(0);
    let hyp = Prop::Eq(a.clone() + sk.clone(), a.clone());
    let h = assume(hyp.clone())?;
    let same = chain(&[
        add_comm_at(&sk, &a)?,        // S(k) + a = a + S(k)
        h,                            // a + S(k) = a
        sym(&zero_add_ax(&a)?)?,      // a = 0 + a
    ])?;                              // S(k) + a = 0 + a
    let sk_is_zero = imp_elim(&add_cancel_at(&sk, &zero, &a)?, &same)?;
    let absurd = succ_ne_zero(&sk_is_zero)?;
    let t = imp_intro(&hyp, &absurd)?;
    let t = all_intro("k", &t)?;
    all_intro("a", &t)
}

// The declarations below use this: the import sits with them so that adding
// a cell moves no theorem down a line.
use crate::cells::{cell, test, theorem};

// ---------------------------------------------------------------------------
// The cells of the `add` row: this is the module that defines `+`.
//
// One `cell!` per column, in the order the matrix prints them. A pull request
// that proves something about `add` edits this block and no other file, which
// is the point: the matrix was one tsv that every theorem pull request edited.
// `cargo xtask matrix --check` refuses a cell declared twice, a malformed one,
// and one the generated page does not carry.
// ---------------------------------------------------------------------------

cell! {
    row: "add",
    column: "commutative",
    state: "proved",
    evidence: [theorem("add_comm", "peano.rs", 250, "2160a00d099c0415")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "associative",
    state: "proved",
    evidence: [theorem("add_assoc", "peano.rs", 270, "56f432b0d34414e3")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "distributive-left",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "second-operation",
    note: "distributivity is one operation over another, and the law belongs to the row that distributes: `*` distributes over `+`, which is `mul/distributive-*`",
}

cell! {
    row: "add",
    column: "distributive-right",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "second-operation",
    note: "same: the law is `*`'s, not `+`'s",
}

cell! {
    row: "add",
    column: "identity",
    state: "proved",
    evidence: [theorem("add_zero", "peano.rs", 209, "29530be8e1531461")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "cancellation",
    state: "proved",
    evidence: [theorem("add_cancel", "peano.rs", 438, "f5c2c2a9211b4aff"), test("crates/burhan/tests/implication.rs::cancellation_is_statable_and_proved")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "monotone",
    state: "proved",
    evidence: [theorem("add_le_right", "order.rs", 54, "5e7f0327d6104156"), theorem("add_le_left", "divmod.rs", 25, "cd120af3c3b098f9"), test("crates/burhan/tests/bounds.rs::the_four_lemmas_hold_at_every_width_the_readers_write")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "total",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "order",
    note: "comparability is a property of `<=`, not of `+`; it is `le/total`",
}

cell! {
    row: "add",
    column: "distinct",
    state: "proved",
    evidence: [theorem("add_distinct", "peano.rs", 514, "6c077cc5300ee138"), test("crates/burhan/tests/proofs.rs::adding_one_is_not_adding_nothing")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "injective",
    state: "proved",
    evidence: [theorem("add_cancel", "peano.rs", 438, "f5c2c2a9211b4aff")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "add",
    column: "transport",
    state: "proved",
    evidence: [theorem("add_congr", "kernel.rs", 232, "1e4a13db0fcf896f")],
    risk: "-",
    shape: "-",
    note: "-",
}

// ---------------------------------------------------------------------------
// The cells of the `mul` row: this is the module that defines `*`.
//
// One `cell!` per column, in the order the matrix prints them. A pull request
// that proves something about `mul` edits this block and no other file, which
// is the point: the matrix was one tsv that every theorem pull request edited.
// `cargo xtask matrix --check` refuses a cell declared twice, a malformed one,
// and one the generated page does not carry.
// ---------------------------------------------------------------------------

cell! {
    row: "mul",
    column: "commutative",
    state: "proved",
    evidence: [theorem("mul_comm", "peano.rs", 334, "5eb7a34656f0e8dd")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "associative",
    state: "proved",
    evidence: [theorem("mul_assoc", "peano.rs", 360, "dd80e782b108b73c"), test("crates/burhan/tests/mul_assoc.rs::the_theorem_is_what_it_says")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "distributive-left",
    state: "proved",
    evidence: [theorem("distrib", "peano.rs", 399, "e49f6350af554283")],
    risk: "-",
    shape: "-",
    note: "a * (c + d) = a * c + a * d, the left direction only",
}

cell! {
    row: "mul",
    column: "distributive-right",
    state: "proved",
    evidence: [theorem("distrib_right", "peano.rs", 491, "a2eb7e1481669778"), test("crates/burhan/tests/proofs.rs::distrib_right_states_the_right_distribution")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "identity",
    state: "proved",
    evidence: [theorem("mul_one", "divmod.rs", 127, "5f9cb767657aa58e"), theorem("mul_zero", "peano.rs", 293, "fbfe917767ac2aa0")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "cancellation",
    state: "proved",
    evidence: [theorem("mul_cancel", "peano.rs", 833, "447087621299a542"), test("crates/burhan/tests/proofs.rs::a_nonzero_factor_cancels")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "monotone",
    state: "proved",
    evidence: [theorem("mul_le_left", "order.rs", 67, "57878663bd72d740"), theorem("mul_le_right", "divmod.rs", 139, "6e78f49800eaa2d1"), test("crates/burhan/tests/bounds.rs::h264_cavlc_the_level_shift_stays_inside_an_i64")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "total",
    state: "not-a-shape",
    evidence: [],
    risk: "-",
    shape: "order",
    note: "comparability is a property of `<=`, not of `*`; it is `le/total`",
}

cell! {
    row: "mul",
    column: "distinct",
    state: "proved",
    evidence: [theorem("mul_distinct", "peano.rs", 878, "a47eee4a3434d4f4"), test("crates/burhan/tests/proofs.rs::a_nonzero_factor_tells_products_apart")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "injective",
    state: "proved",
    evidence: [theorem("mul_injective", "peano.rs", 903, "7595caf06f6199a0"), test("crates/burhan/tests/proofs.rs::a_nonzero_left_factor_cancels")],
    risk: "-",
    shape: "-",
    note: "-",
}

cell! {
    row: "mul",
    column: "transport",
    state: "proved",
    evidence: [theorem("mul_congr", "kernel.rs", 238, "292ab342734445cd")],
    risk: "-",
    shape: "-",
    note: "-",
}

#[cfg(test)]
mod report_tests {
    //! `report` prints one section per theorem table, and this holds the print to
    //! what its headings claim: every section once, and the number in each heading
    //! equal to the rows under it.
    //!
    //! It catches a block printed twice, which is what the "derived about
    //! totality" section did: the same two theorems, one after the other, and a
    //! reader counting headings would have counted nine sections where the crate
    //! has eight.

    /// The number a section heading carries in its parentheses.
    fn declared(header: &str) -> usize {
        header
            .rsplit_once('(')
            .and_then(|(_, rest)| rest.strip_suffix("):"))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("a section heading with no count: `{header}`"))
    }

    #[test]
    fn every_section_is_printed_once_and_counts_its_rows() {
        let report = super::report().expect("the report builds");
        let mut headers: Vec<String> = Vec::new();
        let mut counts: Vec<usize> = Vec::new();
        let mut rows: Vec<usize> = Vec::new();
        for line in report.lines() {
            if !line.starts_with(' ') && line.ends_with(':') {
                headers.push(line.to_string());
                counts.push(declared(line));
                rows.push(0);
            } else if line.starts_with("  ") && !line.starts_with("    ") {
                if let Some(last) = rows.last_mut() {
                    *last += 1;
                }
            }
        }
        assert!(!headers.is_empty(), "the report printed no section");
        let unique: std::collections::BTreeSet<&String> = headers.iter().collect();
        assert_eq!(
            unique.len(),
            headers.len(),
            "a section is printed more than once: {headers:?}"
        );
        for ((header, count), printed) in headers.iter().zip(counts.iter()).zip(rows.iter()) {
            assert_eq!(
                count, printed,
                "`{header}` says {count} and {printed} rows follow it"
            );
        }
    }
}
