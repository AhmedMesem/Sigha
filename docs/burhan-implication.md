# Why implication is a `Prop`, and not a context

The kernel grew an arrow: `imp_intro` and `imp_elim`, two trusted rules, and
`Prop::Imp`. This file is the decision and the alternatives that were killed,
so that the next person does not have to re-litigate it from the code alone.

## The constraint that decides it

`kernel::induction` takes the statement it inducts over as a `Prop`:

    pub fn induction(var: &str, p: &Prop, base: &Thm, step: &Thm) -> Result<Thm, Error>

It computes `subst(p, var, Lit 0)` and `subst(p, var, Succ(var))` and compares
them to the premises' conclusions. So a statement with a hypothesis inside it
has to be a `Prop`, or the rule cannot quantify over it and cannot substitute
into it.

Cancellation needs exactly such a statement:

    p(d) = forall x. forall y. (x + d = y + d -> x = y)

The arrow is inside the `Prop`. There is no way to write cancellation's
induction statement without it, and cancellation is what `z_trans` needs, which
is what lets two integer equalities compose at all.

## The measurement, not the argument

The step of that induction assumes `x + S(d) = y + S(d)`, and that assumption
mentions the induction variable `d`. The kernel refuses the step before it looks
at anything else:

    Shape("induction: the step depends on the induction variable")

from `kernel.rs`, in `induction`:

    if step.hyps.iter().any(|h| h != p && mentions(h, var)) {

It is measured in `tests/implication.rs`, in
`a_step_that_carries_an_undischarged_hypothesis_about_the_variable_is_refused`:
a statement `p(d) = d = d`, a base, and a step whose hypotheses are `p` and a
second equation that mentions `d`. `induction` refuses it. Discharging that
hypothesis is the only way it leaves the step, and discharging is what produces
the arrow.

The second refusal is `imp_elim` applied to a proof of a proposition its
antecedent is not:

    Mismatch("imp_elim: the antecedent is not the proposition proved")

and the first is `imp_intro` discharging a hypothesis its premise does not
carry:

    Mismatch("imp_intro: the premise does not carry the hypothesis it discharges")

Both are pinned in `tests/implication.rs`, and both were checked by weakening
the rule and watching the test go red: drop the hypothesis check in `imp_intro`
and only `a_discharge_of_a_hypothesis_the_premise_does_not_carry_is_refused`
fails; drop the antecedent check in `imp_elim` and only
`an_application_to_a_different_proposition_is_refused` fails. A refusal test
that no mutation can turn red is decoration.

## The alternatives, and the sentence that kills each

**A separate context object** (a binder stack beside `Thm.hyps`). Killed by:
`Thm` already carries `hyps`, every rule already unions its premises'
hypotheses, and `assume(p)` already gives `{p} |- p`. A second place a premise
can live means all the rules have to say how they interact with both, and
`assume` becomes a second path to the same thing.

**Arrows as display only** (`Imp` in `Prop`, `hyps` never discharged). Killed
by: you could state an implication and never prove one, so `induction`'s step
could never have `p` as its only hypothesis, and cancellation would be
unreachable. This is the dead end the two rules exist to avoid.

**A distinct `Hyp` type from `assume`.** Killed by: `induction` checks
`step.hyps.contains(p)` with `Prop` equality, so the step's assumption has to be
a `Prop` in the vector regardless of what type `assume` returns.

## What it costs

The logic list 9 -> 11: the two directions of one connective, the same trust as
`le_intro`/`le_elim` and `z_intro`/`z_elim` have for `<=` and integer equality.
The arithmetic list stays at 17, and the total goes 27 -> 29. Cancellation and
the composition of integer equalities that follows cost nothing beyond these two
rules, because `succ_inj` is already trusted and enters exactly once, in the
step. The next rung that costs anything is the rational one.

## What it does not buy

No negation, no `False`, no case split, no ex falso. `S(a) != 0` still cannot be
stated, so `div_le` stays out of reach. Implication buys composition of
equations; it does not buy reasoning by contradiction, and the difference
between those two sentences is the difference between the ladder climbing and
the ladder reaching Lean.
