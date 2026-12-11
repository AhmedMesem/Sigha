# The claims matrix for `crates/burhan`

Generated from `gates/matrix/burhan.tsv` by `cargo xtask matrix --write`; edit the
data, not this page. The rows are the operations the crate proves things about, the
columns are the properties, and one cell is one claim. The tree the data was
measured on is the one named in the header of `gates/matrix/burhan.tsv`.

## This page is not coverage

66 cells: **31 proved (28 closed, 3 given a trusted rule), 13 unwritten, 22 undefined (4 order, 16 operation, 2 second-operation), 0 refuted**.

A `proved` cell says a theorem with that name is in the tree. It does not say a test
calls it, and it does not say the theorem is right: every one of them rests on the
kernel rules, so a wrong rule makes all of them wrong at once and this page cannot
see it.

Read the unwritten column before the proved one. A matrix with 13 of its 66 cells
empty is a work list, not a certificate. And 85 of the crate's theorems are not cells
at all: they are in `gates/matrix/unclaimed.tsv` with the reason, listed below.

The tests are the third file. 144 tests are in `crates/burhan/tests`, 125 of them are not
evidence for a cell, and each of those carries a reason in
`gates/matrix/unbound-tests.tsv`. A test that is neither bound nor accounted for is
refused.

## The matrix

`✓` proved, `✗` refuted, `—` unwritten, `·` not a property of that row.

| row | commutative | associative | distributive-left | distributive-right | identity | cancellation | monotone | total | distinct | injective | transport |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **add** | ✓ | ✓ | · | · | ✓ | ✓ | ✓ | · | — | ✓ | ✓ |
| **mul** | ✓ | ✓ | ✓ | — | ✓ | ✓ | ✓ | · | ✓ | ✓ | ✓ |
| **le** | — | · | · | · | ✓ | — | ✓ | ✓ | — | · | ✓ |
| **divmod** | · | · | · | · | ✓ | · | ✓ | ✓ | ✓ | · | — |
| **pow** | — | ✓ | · | · | — | · | ✓ | ✓ | · | ✓ | ✓ |
| **z** | — | — | · | · | ✓ | — | · | · | — | — | ✓ |

## The 28 proved cells and the theorem behind each

| cell | theorem | in | what the kernel says | note |
| --- | --- | --- | --- | --- |
| `add/commutative` | `add_comm` | `peano.rs:251` | `forall n. (n + m) = (m + n)` | - |
| `add/associative` | `add_assoc` | `peano.rs:271` | `forall n. ((n + m) + k) = (n + (m + k))` | - |
| `add/identity` | `add_zero` | `peano.rs:210` | `forall __m. (__m + 0) = __m` | - |
| `add/cancellation` | `add_cancel` | `peano.rs:440` | `forall x. forall y. forall __d. ((x + __d) = (y + __d) -> x = y)` | - |
| `add/monotone` | `add_le_right`, `add_le_left` | `order.rs:54, divmod.rs:25` | `(x + 1) <= (y + 1) (witness k1)`; `(c + x) <= (c + y) (witness k)` | - |
| `add/injective` | `add_cancel` | `peano.rs:440` | `forall x. forall y. forall __d. ((x + __d) = (y + __d) -> x = y)` | - |
| `mul/commutative` | `mul_comm` | `peano.rs:335` | `forall n. (n * m) = (m * n)` | - |
| `mul/associative` | `mul_assoc` | `peano.rs:361` | `forall a. forall b. forall c. ((a * b) * c) = (a * (b * c))` | - |
| `mul/distributive-left` | `distrib` | `peano.rs:401` | `forall a. (a * (c + d)) = ((a * c) + (a * d))` | a * (c + d) = a * c + a * d, the left direction only |
| `mul/identity` | `mul_one`, `mul_zero` | `divmod.rs:127, peano.rs:294` | `(x * 1) = x`; `forall __m. (__m * 0) = 0` | - |
| `mul/cancellation` | `mul_cancel` | `peano.rs:791` | `forall a. forall b. forall m. ((a * S(m)) = (b * S(m)) -> a = b)` | - |
| `mul/monotone` | `mul_le_left`, `mul_le_right` | `order.rs:67, divmod.rs:139` | `(2 * x) <= (2 * y) (witness (2 * k1))`; `(x * c) <= (y * c) (witness (c * k))` | - |
| `mul/distinct` | `mul_distinct` | `peano.rs:836` | `forall a. forall b. forall m. ((a = b -> false) -> ((a * S(m)) = (b * S(m)) -> false))` | - |
| `mul/injective` | `mul_injective` | `peano.rs:861` | `forall a. forall b. forall m. ((S(m) * a) = (S(m) * b) -> a = b)` | - |
| `le/identity` | `le_refl`, `zero_le` | `order.rs:19, order.rs:25` | `x <= x (witness 0)`; `0 <= y (witness y)` | - |
| `le/monotone` | `le_trans` | `order.rs:104` | `x <= z (witness (k1 + k2))` | - |
| `le/total` | `le_total` | `total.rs:119` | (no report builds it: no statement to read) | - |
| `le/transport` | `le_congr_left`, `le_congr_right` | `order.rs:89, order.rs:78` | `x <= y (witness k1)`; `x <= y (witness k1)` | - |
| `divmod/identity` | `divmod_identity` | `divmod.rs:172` | `forall a. a = a * S(0) + 0 and 0 + 0 = S(0)` | - |
| `divmod/monotone` | `remainder_le_divisor`, `quotient_le_dividend` | `divmod.rs:39, divmod.rs:47` | `S(r) <= kd (witness w)`; `(q * 2) <= a (witness r)` | two monotonicities: the remainder against the divisor, the quotient against the dividend |
| `divmod/total` | `divmod_total` | `divmod.rs:255` | `forall m. forall a. exists w. exists r. exists q. a = q * S(m) + r and r + w = S(m)` | - |
| `divmod/distinct` | `remainder_under_two` | `divmod.rs:56` | `S(r) <= 2 (witness w)` | the divisor is the literal 2; there is no lemma for a general divisor |
| `pow/associative` | `pow_associative` | `pow.rs:242` | `forall a. forall m. forall b. forall n. forall c. (a ^ m = b -> (b ^ n = c -> a ^ (m * n) = c))` | - |
| `pow/monotone` | `pow_monotone` | `pow.rs:358` | `forall j. forall m. forall k. forall n. forall b. forall c. (m <= n (witness k) -> (S(j) ^ m = b -> (S(j) ^ n = c -> exists w. b <= c (witness w))))` | - |
| `pow/total` | `pow_total` | `pow.rs:464` | `forall a. forall b. exists c. a ^ b = c` | - |
| `pow/injective` | `pow_unique` | `pow.rs:15` | (no report builds it: no statement to read) | - |
| `z/identity` | `z_refl` | `z.rs:29` | (no report builds it: no statement to read) | - |
| `z/transport` | `z_trans`, `z_sym` | `z.rs:74, z.rs:35` | (no report builds it: no statement to read); (no report builds it: no statement to read) | - |

## The 3 proved cells that are proved given a trusted rule

A rule here is not a theorem: the kernel makes it, and nothing derives it. The
cell is still a claim about the crate and it still has a test, but it is not as
strong as a cell proved from theorems, so it is not counted with them.

| cell | rule, and what the crate says it is | note |
| --- | --- | --- |
| `add/transport` | `add_congr`: (a kernel rule `peano::TRUSTED` does not name) | - |
| `mul/transport` | `mul_congr`: (a kernel rule `peano::TRUSTED` does not name) | - |
| `pow/transport` | `pow_congr`: `a = a' and Pow(a, b, c)  |-  Pow(a', b, c)   (every occurrence rewritten; a power is a relation, so nothing else carries a theorem across an equation)` | - |

## The 13 unwritten cells, by risk

The risk column is a judgement, one line of reason each, and it is the only ordering
in this file. 1: a number in the program rests on it. 2: it blocks another proof.
3: nothing uses it yet.

### The 6 cells whose wording is not yet a proposition

A statement that names a value the relation does not give (`a^b`), or that is
false at a case nobody looked at (`c = 0`), or that was never written at all, is
work for a proof that has not started. This list is the review that has to happen
before the next proof, not after it.

- pow/identity: `a^1 = a` is not a term: the cell has to be `Pow(a, 1, c) -> c = a`
- pow/commutative: `a^b = b^a` is not a term either; the cell is false, and it has to be stated as a relation to be refused
- z/distinct: no statement is written, only `no consumer`
- z/injective: no statement is written, only `no consumer`
- z/associative: the statement is implied by the note and never written
- z/cancellation: the statement is implied by the note and never written

### The 2 statements that were wrong

- pow/associative said `a^b` and `(a^b)^c`; `Pow(a, b, c)` is a relation and `a^b` is not a term, so the cell is three powers composed
- pow/monotone said `a <= b |- a^c <= b^c`; that is false at base zero, where `0^0 = 1` and `0^1 = 0`

The wording of a cell is written by intuition about the mathematics, and the proof
is the first time anyone reads it carefully. Two statements and three estimates
changed after a proof started and not before it.

### The 3 estimates that were wrong

- le/cancellation said it needed a lemma; the proof needs five rewrites with `add_assoc_at`, `add_comm_at` and `add_cancel_at`
- le/distinct said it needed `zero_sum_at`; `add_cancel_at` on the two witness equations is enough
- z/total said a proof was missing; `z.rs` has no order and no proof can exist

**Every note here is an estimate, not a measurement.** Each one was written by reading
the rules that exist, and the proof is the measurement. Three cells said a lemma was
missing and the proof found it was not: `le/cancellation` needed no new lemma,
`le/distinct` needed no `zero_sum_at`, and `z/total` was not a proof at all. Read a note
as "where to start looking", never as a size.

| risk | cell | what it would take |
| --- | --- | --- |
| 1 | `le/distinct` | le_antisym: `add_cancel_at` on the two witness equations gives `k + j = 0`, and the step from there needs no new lemma - this line said `zero_sum_at` and the proof found otherwise |
| 1 | `divmod/transport` | no rule rewrites a DivMod or a Ceil, and every other shape has one (trans, le_congr_*, z_trans, pow_congr). docs/what-proves-what.md keeps the containment law a source check until it exists |
| 2 | `mul/distributive-right` | (a + b) * c = a * c + b * c: four rewrites with `mul_comm` and `distrib`, and `mul_distrib_right` on #112 does the same |
| 2 | `le/commutative` | false: 0 <= 1, and 1 <= 0 is refused by lit_le (order.rs:32); no test asserts the refusal |
| 2 | `z/commutative` | `ZEq(a, b, c, d)` is `a + d = c + b`, so this is `add_comm` twice through `z_intro` and `z_elim` |
| 2 | `z/associative` | `add_assoc` through `z_intro` and `z_elim` |
| 3 | `add/distinct` | a + 1 is not a: `add_cancel_at` turns `a + 1 = a + 0` into `1 = 0`, and `succ_ne_zero` refuses it |
| 3 | `le/cancellation` | a + c <= b + c |- a <= b: five rewrites with `add_assoc_at`, `add_comm_at` and `add_cancel_at`, and no new lemma |
| 3 | `pow/commutative` | false: 2^3 = 8 and 3^2 = 9; no test asserts it |
| 3 | `pow/identity` | a^1 = a: `pow_zero` then `pow_succ` with `mul_comm` and `mul_one`, and no induction |
| 3 | `z/cancellation` | `add_cancel` through `z_intro` and `z_elim` |
| 3 | `z/distinct` | no consumer |
| 3 | `z/injective` | no consumer |

## The 85 theorems that are not cells

Every `pub fn` in `crates/burhan/src` that returns a theorem is either a cell above
or a row in `gates/matrix/unclaimed.tsv`, and `cargo xtask matrix --check` refuses a
theorem that is neither. These are the ones that are not cells, by the reason the file
gives:

| reason | count | what it means |
| --- | --- | --- |
| rule | 35 | a trusted rule or the function behind one: pinned by `tests/trusted_lists.rs`, and a rule is not a property of an operation |
| structural | 9 | a rule about the shape of a proof, not about an operation |
| instance | 14 | a numeral instance of a theorem that does have a cell |
| applied | 22 | a claim about a number the program uses: it belongs in an applied matrix, which does not exist yet |
| pending | 5 | a theorem that should have a cell and does not |

- **rule** (35): `and_elim_left`, `and_elim_right`, `and_intro`, `ceil_down`, `ceil_intro`, `ceil_up`, `divmod_eq`, `divmod_intro`, `divmod_lt`, `eval_lit`, `exists_elim`, `exists_intro`, `false_elim`, `imp_elim`, `imp_intro`, `le_elim`, `le_intro`, `lit_ne`, `or_elim`, `or_intro_left`, `or_intro_right`, `pow_succ`, `pow_succ_inv`, `pow_zero`, `pow_zero_inv`, `succ_add_ax`, `succ_congr`, `succ_inj`, `succ_lit`, `succ_mul_ax`, `succ_ne_zero`, `z_elim`, `z_intro`, `zero_add_ax`, `zero_mul_ax`
- **structural** (9): `all_elim`, `all_intro`, `assume`, `induction`, `not_elim`, `not_intro`, `refl`, `sym`, `trans`
- **instance** (14): `add4_at`, `add_assoc_at`, `add_cancel_at`, `add_comm_at`, `add_succ_at`, `add_zero_at`, `distrib_at`, `mul_assoc_at`, `mul_comm_at`, `mul_succ_at`, `mul_zero_at`, `pow_add_at`, `pow_at`, `zero_sum_at`
- **applied** (22): `add_succ`, `ceil_costs_one`, `le_add_right`, `le_of_eq`, `lit_le`, `luma_fits_budget`, `mul_succ`, `picture_fits_budget`, `prove_double_plus_one`, `prove_field_is_exact`, `prove_field_is_exact_at`, `prove_field_is_exact_from`, `prove_field_is_exact_under_guard`, `prove_gif_side_is_exact`, `prove_gif_side_is_exact_at`, `prove_len_is_exact`, `prove_render_rgb_bytes`, `prove_rgba_bytes`, `prove_u16_field_is_exact`, `prove_u32_field_is_exact`, `remainder_le_one`, `z_add_congr`
- **pending** (5): `le_of_not_succ_le`, `no_self_successor`, `pow_add_all`, `zero_or_succ_all`, `zero_sum_all`

## The 125 tests that are not evidence for a cell

A cell's evidence can name a test, and 14 cells do, over 19 tests.
The rest of the suite covers
rules, the kernel's own machinery, or the certificate about a program constant, and
`cargo xtask matrix --check` refuses a test that is neither bound nor listed here:

| reason | count | what it means |
| --- | --- | --- |
| rule | 74 | the test exercises a trusted rule or pins the trusted base, and a rule is not a cell |
| structural | 2 | the test exercises the definition of negation, which is a rule about shape |
| kernel | 21 | the test exercises the kernel's own machinery: definitions, chains, the evaluator, the parser |
| applied | 17 | the test exercises a certificate about a number the program uses |
| incidental | 3 | the test calls a cell's theorem as a step in something else, so binding it would claim it is evidence for a property it is not about |
| report | 4 | a test that should be evidence for a cell and is not |
| pending | 4 | a test that should be evidence for a cell and is not |

## What the four states mean

- **proved** - a theorem with that name is in the tree, at the file named in the data.
- **refuted** - the property is false, and a test asserts the counterexample.
- **unwritten** - nobody wrote it: no theorem, no test, no counterexample. A claim
  that is false and unrecorded is also unwritten, and its note says so.
- **undefined** - the property is not a property of that row, and no amount of work
  makes it one. `add/distributive-left` is the example: addition does not distribute
  over multiplication.

`undefined` is a category error, not a missing proof: the law presupposes something
the row does not have. Three shapes cover all of them, and every `undefined` cell carries
the shape it is in its note: a law that needs an order where the row has none (`z.rs`
has no `<=`), a law that needs an operation where the row is a relation (`DivMod` and
`Pow` are relations, so there is no `a/k` or `a^b` to cancel, be injective or be
distinct in), and a law that needs a second operation (`*` distributes over `+`, which
is `mul`'s row and not `add`'s).

The state that does the most damage is `unwritten` on a property that does not belong
to its row: it says a proof is missing, a reader counts it as work, and nobody can ever
do it. `add/total` and `mul/total` said exactly that until the matrix was pointed at
`907f1d9` - comparability is a property of `<=`, and the note under `add/total` was
describing `le/total`. A cell that claims work that cannot exist is worse than an empty
one, because it looks like a plan.

## What this page does not say

- It does not say a proved cell is checked. Measured on `74bd9bab56804f57`: 16 of the 37
  theorem names this page lists are called by no test in `crates/burhan/tests/`, and 5 of
  them are theorems no `report()` rebuilds (a kernel rule is left out of that count:
  a rule is not a theorem a report can rebuild). Both counts are read from the tree on
  every run,
  so they cannot go stale in this file.
- It does not say the program uses any of this: no crate depends on `burhan`, and no
  non-test code calls it. What connects a proof to a number in the program is a test
  that reads the constant, and those live beside the constant.
- It does not cover the trusted rules. `peano::TRUSTED` and `tests/trusted_lists.rs`
  pin those by name and by count, and a rule is not a cell here.
- No cell is `refuted` today. That is not because every property holds:
  `le/commutative` is false and is marked unwritten, because a refuted cell needs a
  test that asserts the counterexample and no such test exists.

## Regenerating

`cargo xtask matrix --write` writes this page from the three data files, and
`cargo xtask matrix --check` refuses a page that is not what they produce, a cell whose
theorem or test is gone, a theorem that is neither a cell nor a reason, a reason whose
theorem is now a cell, and a count below the floor. A theorem that moved to another
line is printed as a rebound and does not fail.
