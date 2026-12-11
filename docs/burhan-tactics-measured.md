# What a tactic is worth in `crates/burhan`

Two tactics landed in `crates/burhan/src/tactics.rs`: `at!` is `all_elim` repeated and `close!` is
`all_intro` repeated. This file records what was measured before them, and the tactic that was
measured and then not built, so the next person reads the answer instead of repeating the count.

`docs/burhan-bounds.md` is about the bounds the video readers state; this file is about the shape of
the proofs, and the two were written the same evening, which is why the names are close.

## The population

Counted with a script over `crates/burhan/src/*.rs`, with `kernel.rs` and `tactics.rs` left out, and
counting rule calls at every nesting depth: **144 proof functions, 2338 lines, 807 rule calls.**

An earlier count over a narrower set, the 87 functions that return `Result<Thm, Error>`, gave 861
calls in 1858 lines. The two numbers differ in their population, not in their conclusion: every share
below is within a point of itself on both sets.

## The shapes

| shape | sites |
| --- | --- |
| `sym`, `refl`, `trans`, `*_congr` (equality plumbing) | 233 of 807 calls, 28.9% |
| that plus `all_elim` and `all_intro` (binder plumbing) | 359 of 807 calls, 44.5% |
| `*_congr` with a `refl` on one side | 36 (`add_congr` 29, `mul_congr` 7) |
| `sym` inside a `*_congr` | 31 |
| `*_congr` inside a `sym` | 19 |
| `sym` inside `chain` | 27 of the 87 `sym` calls |
| runs of two or more statements whose outermost call is plumbing | 10 runs, 30 lines |

## The tactic that was not built

A `rewrite` tactic, with a direction flag and the reflexive side filled in, would turn
`add_congr(&refl(&x)?, &h)?` into `congr!(x, h)` at 36 sites, and `sym(&add_congr(...)?)?` into one
directed rewrite at 19. Neither removes a line: the congruence call is still a statement, so the
saving is one argument per site.

The only lines a tactic could remove are in those 10 plumbing runs, 30 lines, 1.3% of the proof code,
and 27 of the 87 `sym` calls already sit inside `chain`, which is the helper that exists for exactly
that job. So: 36 sites to save an argument each is complexity for zero lines, and the lines that are
there are mostly taken already. That is a measurement, not a preference.

## What the two tactics did take

23 `all_elim` chains and 25 `all_intro` chains were the whole prize: 69 lines, 3.7% of the proof
code. Eight of those chains are converted: `pow_add_at` and the closing chain in `pow_induction` in
the first commit, and six more in `peano.rs` and `pow.rs` in the second. Measured with
`git diff --numstat` across both, the chains save 12 lines, not the 20 the first count suggested: the
two chains that carried a comment on every line trade two comments for one and save nothing.

The rest was attempted as one rewrite over the source and reverted. The kernel refused a step in
`mul_assoc` (`subst: the binder shadows the variable being replaced`), which means the rewrite had
reordered terms somewhere a text pattern could not see. The tactic was right and the migration was
wrong, so the remaining chains are converted one site at a time with the tests run in between. One is
left alone on purpose: `pow.rs` builds `ih1` and then `ih2` from it, which is not the threaded shape
the tactic takes.
