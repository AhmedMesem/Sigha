//! The one lemma totality needs: a natural is zero or a successor.

use crate::kernel::*;
use crate::peano;

fn zero() -> Expr {
    Expr::Lit(0)
}

/// `k = 0 or exists j. k = S(j)`, the statement.
fn zero_or_succ(k: &Expr) -> Prop {
    Prop::Or(
        Box::new(Prop::Eq(k.clone(), zero())),
        Box::new(Prop::Exists(
            "j".to_string(),
            Box::new(Prop::Eq(k.clone(), Expr::Succ(Box::new(Expr::var("j"))))),
        )),
    )
}

/// `forall k. k = 0 or exists j. k = S(j)`.
///
/// A theorem, not a rule: the base is `refl` on the left of the disjunction, and
/// the step states the right side with `k` itself as the witness, so `refl` again.
/// It is what a proof that has to case a value apart needs, and the kernel has no
/// rule that does that - it has induction on a variable, and this turns the shape
/// of a term into a disjunction the existing rules can split.
pub fn zero_or_succ_all() -> Result<Thm, Error> {
    let k = Expr::var("k");
    let p = zero_or_succ(&k);

    let base = {
        let left = refl(&zero())?; // 0 = 0
        or_intro_left(&left, &succ_of(&zero()))?
    };

    let step = {
        let hyp = assume(p.clone())?;
        let sk = Expr::Succ(Box::new(k.clone()));
        let at_succ = zero_or_succ(&sk);

        // The step's conclusion does not need the hypothesis, but the rule wants
        // it carried, so the split on it is what carries it: either case proves
        // the same disjunction at `S(k)`, with `k` itself as the witness.
        let goal = || -> Result<Thm, Error> {
            let witness = exists_intro(&Prop::Eq(sk.clone(), Expr::Succ(Box::new(Expr::var("j")))), "j", &k, &refl(&sk)?)?;
            or_intro_right(&Prop::Eq(sk.clone(), zero()), &witness)
        };
        // `and_intro` then `and_elim_right` is how a proof that does not need an
        // assumption still carries it: the conjunction holds both, and taking the
        // half back leaves the goal with the assumption in its hypotheses.
        let left_case = {
            let assumed = Prop::Eq(k.clone(), zero());
            let h = assume(assumed.clone())?;
            let carried = and_elim_right(&and_intro(&h, &goal()?)?)?;
            imp_intro(&assumed, &carried)?
        };
        let right_case = {
            let assumed = succ_of(&k);
            let h = assume(assumed.clone())?;
            let carried = and_elim_right(&and_intro(&h, &goal()?)?)?;
            imp_intro(&assumed, &carried)?
        };
        let _ = at_succ;
        or_elim(&hyp, &left_case, &right_case)?
    };

    induction("k", &p, &base, &step)
}

/// `(S(b) <= a) -> False`, the shape a guard leaves behind: the code refused
/// the case above the bound, so what is left is the negation.
fn not_succ_le(b: &Expr, a: &Expr) -> Prop {
    Prop::Imp(
        Box::new(le(&Expr::Succ(Box::new(b.clone())), a)),
        Box::new(Prop::False),
    )
}

/// `not (S(b) <= a) -> a <= b`: a value the code refused to treat as above `b`
/// is at most `b`.
///
/// This is the lemma a narrowing cast needs when its bound is a guard rather
/// than a clamp: `if x > u16::MAX as u32 { return }` leaves `not (S(MAX) <= x)`,
/// and `prove_field_is_exact_from` wants `x <= MAX`.
///
/// The proof is `le_total` and one case split. `a <= b` is the left disjunct.
/// `b <= a` gives `b + j = a`, and `j` is zero or a successor: zero makes `b = a`
/// and the witness for `a <= b` is zero; a successor makes `S(b) + j' = a`,
/// which is the hypothesis's antecedent, so the hypothesis gives `False` and
/// `false_elim` gives the goal.
pub fn le_of_not_succ_le(a: &Expr, b: &Expr) -> Result<Thm, Error> {
    let goal = le(a, b);
    let assumed = not_succ_le(b, a);
    let h = assume(assumed.clone())?;

    let tot = all_elim(&all_elim(&le_total()?, a)?, b)?;

    // a <= b: the disjunct is the goal, carried as an implication.
    let left = {
        let hg = assume(goal.clone())?;
        imp_intro(&goal, &hg)?
    };

    // b <= a: open the witness and split it.
    let right = {
        let ex = assume(le(b, a))?;
        let j = Expr::var("__j");
        let eq = Prop::Eq(b.clone() + j.clone(), a.clone());
        let heq = assume(eq.clone())?;

        let split = all_elim(&zero_or_succ_all()?, &j)?;

        // j = 0: b + 0 = a, so b = a, and zero is the witness for a <= b.
        let zero_case = {
            let hz = assume(Prop::Eq(j.clone(), zero()))?;
            let flipped = trans(&sym(&peano::add_comm_at(b, &j)?)?, &heq)?; // j + b = a
            let at_zero = trans(&add_congr(&sym(&hz)?, &refl(b)?)?, &flipped)?; // 0 + b = a
            let b_is_a = trans(&sym(&zero_add_ax(b)?)?, &at_zero)?; // b = a
            let a_plus_zero = trans(&peano::add_zero_at(a)?, &sym(&b_is_a)?)?; // a + 0 = b
            let witness = exists_intro(&Prop::Eq(a.clone() + Expr::var("k"), b.clone()), "k", &zero(), &a_plus_zero)?;
            imp_intro(&Prop::Eq(j.clone(), zero()), &witness)?
        };

        // j = S(j'): S(b) + j' = a, which the hypothesis refutes.
        let succ_case = {
            let hs = assume(succ_of(&j))?;
            let jp = Expr::var("__jp");
            let jeq = Prop::Eq(j.clone(), Expr::Succ(Box::new(jp.clone())));
            let hj = assume(jeq.clone())?;

            let flipped = trans(&sym(&peano::add_comm_at(b, &j)?)?, &heq)?; // j + b = a
            let at_succ = trans(&add_congr(&sym(&hj)?, &refl(b)?)?, &flipped)?; // S(j') + b = a
            let back = trans(&sym(&peano::add_comm_at(&Expr::Succ(Box::new(jp.clone())), b)?)?, &at_succ)?; // b + S(j') = a
            let sb_plus = trans(&succ_add_ax(b, &jp)?, &sym(&peano::add_succ_at(b, &jp)?)?)?; // S(b) + j' = b + S(j')
            let above = trans(&sb_plus, &back)?; // S(b) + j' = a
            let antecedent = exists_intro(
                &Prop::Eq(Expr::Succ(Box::new(b.clone())) + Expr::var("k"), a.clone()),
                "k",
                &jp,
                &above,
            )?;
            let no = imp_elim(&h, &antecedent)?; // False
            let reached = false_elim(&no, &goal)?;
            let opened = exists_elim(&hs, "__jp", &reached)?;
            imp_intro(&succ_of(&j), &opened)?
        };

        let from_cases = or_elim(&split, &zero_case, &succ_case)?;
        let opened = exists_elim(&ex, "__j", &from_cases)?;
        imp_intro(&le(b, a), &opened)?
    };

    let reached = or_elim(&tot, &left, &right)?;
    imp_intro(&assumed, &reached)
}

/// `exists j. k = S(j)`.
fn succ_of(k: &Expr) -> Prop {
    Prop::Exists(
        "j".to_string(),
        Box::new(Prop::Eq(k.clone(), Expr::Succ(Box::new(Expr::var("j"))))),
    )
}

/// `a <= b`, as `exists k. a + k = b`.
fn le(a: &Expr, b: &Expr) -> Prop {
    Prop::Exists(
        "k".to_string(),
        Box::new(Prop::Eq(a.clone() + Expr::var("k"), b.clone())),
    )
}

/// `a <= b or b <= a`.
fn total(a: &Expr, b: &Expr) -> Prop {
    Prop::Or(Box::new(le(a, b)), Box::new(le(b, a)))
}

/// `S(x) + S(y) = S(z)` from `S(x) + y = z`, which is the left disjunct one
/// `succ` up.
fn step_left(x: &Expr, y: &Expr, _z: &Expr, h: &Thm) -> Result<Thm, Error> {
    let sy = Expr::Succ(Box::new(y.clone()));
    let chain = [
        succ_add_ax(x, &sy)?,                       // S(x) + S(y) = S(x + S(y))
        succ_congr(&peano::add_succ_at(x, y)?)?,    // S(x + S(y)) = S(S(x + y))
        succ_congr(&sym(&succ_add_ax(x, y)?)?)?,    // S(S(x + y)) = S(S(x) + y)
        succ_congr(h)?,                             // S(S(x) + y) = S(z)
    ];
    chain_of(&chain)
}

/// `S(y) + x = S(z)` from `y + x = z`.
fn step_right(y: &Expr, x: &Expr, _z: &Expr, h: &Thm) -> Result<Thm, Error> {
    let chain = [
        succ_add_ax(y, x)?,      // S(y) + x = S(y + x)
        succ_congr(h)?,          // S(y + x) = S(z)
    ];
    chain_of(&chain)
}

/// `forall a b. a <= b or b <= a`.
///
/// Induction on `a`, whose step is an induction on `b`. The left case is one
/// `succ` up from the inner hypothesis; the right case is too, except when the
/// witness is zero, and that is the one place `zero_or_succ` is needed.
pub fn le_total() -> Result<Thm, Error> {
    let a = Expr::var("a");
    let b = Expr::var("b");
    let p = Prop::All("b".to_string(), Box::new(total(&a, &b)));

    // a = 0: `0 + b = b`, so `b` itself is the witness.
    let base = {
        let witness = exists_intro(
            &Prop::Eq(zero() + Expr::var("k"), b.clone()),
            "k",
            &b,
            &zero_add_ax(&b)?,
        )?;
        all_intro("b", &or_intro_left(&witness, &le(&b, &zero()))?)?
    };

    let step = {
        let ih = assume(p.clone())?;
        let sa = Expr::Succ(Box::new(a.clone()));
        let q = total(&sa, &b);

        // b = 0: `0 + S(a) = S(a)`, the right disjunct.
        let inner_base = {
            let witness = exists_intro(
                &Prop::Eq(zero() + Expr::var("k"), sa.clone()),
                "k",
                &sa,
                &zero_add_ax(&sa)?,
            )?;
            or_intro_right(&le(&sa, &zero()), &witness)?
        };

        let inner_step = {
            let qh = assume(q.clone())?;
            let sb = Expr::Succ(Box::new(b.clone()));

            // `S(a) + k = b`, so `S(a) + S(k) = S(b)`: the left disjunct, always.
            let left_branch = {
                let ex = assume(le(&sa, &b))?;
                let k = Expr::var("__k");
                let eq = Prop::Eq(sa.clone() + k.clone(), b.clone());
                let h = assume(eq.clone())?;
                let step_eq = step_left(&a, &k, &b, &h)?; // S(a) + S(k) = S(b)
                let witness = exists_intro(
                    &Prop::Eq(sa.clone() + Expr::var("k"), sb.clone()),
                    "k",
                    &Expr::Succ(Box::new(k.clone())),
                    &step_eq,
                )?;
                let reached = or_intro_left(&witness, &le(&sb, &sa))?;
                let opened = exists_elim(&ex, "__k", &reached)?;
                imp_intro(&le(&sa, &b), &opened)?
            };

            // `b + j = S(a)`: the right disjunct unless `j` is zero.
            let right_branch = {
                let ex = assume(le(&b, &sa))?;
                let j = Expr::var("__j");
                let eq = Prop::Eq(b.clone() + j.clone(), sa.clone());
                let h = assume(eq.clone())?;

                // j = S(j'): `S(b) + j' = S(b + j') = S(a)`.
                let at_succ = {
                    let jj = Expr::var("__jj");
                    let outer = succ_of(&j); // exists j'. j = S(j')
                    let ex = assume(outer.clone())?;
                    let assumed = Prop::Eq(j.clone(), Expr::Succ(Box::new(jj.clone())));
                    let jz = assume(assumed.clone())?;
                    // `j = S(j')`, so `b + j = b + S(j')`, and `h` says that is `S(a)`.
                    let same = add_congr(&refl(&b)?, &jz)?; // b + j = b + S(j')
                    let b_sjj_is_sa = trans(&sym(&same)?, &h).expect("b + S(j') = S(a)"); // b + S(j') = S(a)
                    let b_jj_is_sa = trans(&sym(&peano::add_succ_at(&b, &jj)?)?, &b_sjj_is_sa).expect("S(b + j') = S(a)"); // S(b + j') = S(a)
                    let b_jj = succ_inj(&b_jj_is_sa)?; // b + j' = a
                    let step_eq = step_right(&b, &jj, &a, &b_jj)?; // S(b) + j' = S(a)
                    let witness = exists_intro(
                        &Prop::Eq(sb.clone() + Expr::var("k"), sa.clone()),
                        "k",
                        &jj,
                        &step_eq,
                    )?;
                    let reached = or_intro_right(&le(&sa, &sb), &witness)?;
                    let carried = and_elim_right(&and_intro(&jz, &reached)?)?;
                    let opened = exists_elim(&ex, "__jj", &carried)?;
                    imp_intro(&outer, &opened)?
                };

                // j = 0: then `b = S(a)` and the left disjunct is `S(a) + S(0) = S(b)`.
                let at_zero = {
                    let assumed = Prop::Eq(j.clone(), zero());
                    let jz = assume(assumed.clone())?;
                    // `j = 0`, so `b + j = b`, and `h` says that is `S(a)`.
                    let same = add_congr(&refl(&b)?, &jz)?; // b + j = b + 0
                    let sa_is_b0 = trans(&sym(&h)?, &same).expect("sa = b + 0"); // S(a) = b + 0
                    let sa_is_b = trans(&sa_is_b0, &peano::add_zero_at(&b)?).expect("sa = b"); // S(a) = b
                    let b_is_sa = sym(&sa_is_b)?; // b = S(a)
                    let sb_is_ssa = succ_congr(&b_is_sa)?; // S(b) = S(S(a))
                    let s0 = Expr::Succ(Box::new(zero()));
                    let chain = [
                        succ_add_ax(&a, &s0)?,                            // S(a) + S(0) = S(a + S(0))
                        succ_congr(&peano::add_succ_at(&a, &zero())?)?,   // = S(S(a + 0))
                        succ_congr(&succ_congr(&peano::add_zero_at(&a)?)?)?, // = S(S(a))
                    ];
                    let step_eq = trans(&chain_of(&chain)?, &sym(&sb_is_ssa)?).expect("S(a) + S(0) = S(b)"); // S(a) + S(0) = S(b)
                    let witness = exists_intro(
                        &Prop::Eq(sa.clone() + Expr::var("k"), sb.clone()),
                        "k",
                        &s0,
                        &step_eq,
                    )?;
                    let reached = or_intro_left(&witness, &le(&sb, &sa))?;
                    let carried = and_elim_right(&and_intro(&jz, &reached)?)?;
                    imp_intro(&assumed, &carried)?
                };

                let split = or_elim(&zero_or_succ_at(&j)?, &at_zero, &at_succ)?;
                let opened = exists_elim(&ex, "__j", &split)?;
                imp_intro(&le(&b, &sa), &opened)?
            };

            // The step's conclusion is the inner statement at S(b), not a
            // quantified form: the induction rule quantifies, and quantifying
            // here would have to put the variable back under a binder while the
            // hypothesis still mentions it.
            let split = or_elim(&qh, &left_branch, &right_branch)?;
            // The outer hypothesis is carried through the conjunction: this
            // step does not need it, and the outer rule requires it.
            and_elim_right(&and_intro(&ih, &split)?)?
        };

        let _ = &ih;
        induction("b", &q, &inner_base, &inner_step)?
    };

    induction("a", &p, &base, &step)
}

/// `k = 0 or exists j. k = S(j)` at a given term, from the quantified theorem.
fn zero_or_succ_at(k: &Expr) -> Result<Thm, Error> {
    all_elim(&zero_or_succ_all()?, k)
}

fn chain_of(steps: &[Thm]) -> Result<Thm, Error> {
    let mut it = steps.iter();
    let mut acc = it.next().ok_or(Error::Shape("chain needs a step"))?.clone();
    for t in it {
        acc = trans(&acc, t)?;
    }
    Ok(acc)
}

/// The theorems about totality, in the order a reader wants them.
///
/// Both were in the tree and in no report until the report gate found them:
/// `zero_or_succ_all` and `le_total` are theorems, so `report()` has to rebuild
/// them like every other theorem, and nothing was doing it.
pub fn derived() -> Result<Vec<(&'static str, Thm)>, Error> {
    Ok(vec![
        ("zero_or_succ_all", zero_or_succ_all()?),
        ("le_total", le_total()?),
    ])
}
