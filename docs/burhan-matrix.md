# The claims matrix for `crates/burhan`

Generated from `gates/matrix/burhan.tsv`; edit the data, not this page. The rows are the
operations the crate proves things about, the columns are the properties, and one cell is
one claim. Tree `2f6071c`, 11 December 2026.

## This page is not coverage

66 cells: **22 proved, 25 unwritten, 19 undefined, 0 refuted**.

A `proved` cell says a theorem with that name is in the tree. It does not say a test calls
it, and it does not say the theorem is right: every one of them rests on the kernel rules,
so a wrong rule makes all of them wrong at once and this page cannot see it.

Read the unwritten column before the proved one. A matrix with 25 of its 66 cells
empty is a work list, not a certificate.

## The matrix

`✓` proved, `✗` refuted, `—` unwritten, `·` not a property of that row.

| row | commutative | associative | distributive-left | distributive-right | identity | cancellation | monotone | total | distinct | injective | transport |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **add** | ✓ | ✓ | · | · | ✓ | ✓ | ✓ | — | — | ✓ | ✓ |
| **mul** | ✓ | ✓ | ✓ | — | ✓ | — | ✓ | — | — | — | ✓ |
| **le** | — | · | · | · | ✓ | — | ✓ | — | — | · | ✓ |
| **divmod** | · | · | · | · | — | · | ✓ | — | ✓ | · | — |
| **pow** | — | — | · | · | — | · | — | — | · | ✓ | ✓ |
| **z** | — | — | · | · | ✓ | — | · | — | — | — | ✓ |

## The 22 proved cells and the theorem behind each

| cell | theorem | in | note |
| --- | --- | --- | --- |
| `add/commutative` | `add_comm` | `peano.rs:248` | - |
| `add/associative` | `add_assoc` | `peano.rs:268` | - |
| `add/identity` | `add_zero` | `peano.rs:207` | - |
| `add/cancellation` | `add_cancel` | `peano.rs:437` | - |
| `add/monotone` | `add_le_right`, `add_le_left` | `order.rs:54, divmod.rs:24` | - |
| `add/injective` | `add_cancel` | `peano.rs:437` | - |
| `add/transport` | `add_congr` | `kernel.rs:211` | - |
| `mul/commutative` | `mul_comm` | `peano.rs:332` | - |
| `mul/associative` | `mul_assoc` | `peano.rs:358` | - |
| `mul/distributive-left` | `distrib` | `peano.rs:398` | a * (c + d) = a * c + a * d, the left direction only |
| `mul/identity` | `mul_one`, `mul_zero` | `divmod.rs:126, peano.rs:291` | - |
| `mul/monotone` | `mul_le_left`, `mul_le_right` | `order.rs:67, divmod.rs:138` | - |
| `mul/transport` | `mul_congr` | `kernel.rs:218` | - |
| `le/identity` | `le_refl`, `zero_le` | `order.rs:19, order.rs:25` | - |
| `le/monotone` | `le_trans` | `order.rs:104` | - |
| `le/transport` | `le_congr_left`, `le_congr_right` | `order.rs:89, order.rs:78` | - |
| `divmod/monotone` | `remainder_le_divisor`, `quotient_le_dividend` | `divmod.rs:38, divmod.rs:46` | two monotonicities: the remainder against the divisor, the quotient against the dividend |
| `divmod/distinct` | `remainder_under_two` | `divmod.rs:55` | the divisor is the literal 2; there is no lemma for a general divisor |
| `pow/injective` | `pow_unique` | `pow.rs:12` | - |
| `pow/transport` | `pow_congr` | `kernel.rs:633` | - |
| `z/identity` | `z_refl` | `z.rs:29` | - |
| `z/transport` | `z_trans`, `z_sym` | `z.rs:74, z.rs:35` | - |

## The 25 unwritten cells, by risk

The risk column is a judgement, one line of reason each, and it is the only ordering in
this file. 1: a number in the program rests on it. 2: it blocks another proof. 3: nothing
uses it yet.

| risk | cell | what it would take |
| --- | --- | --- |
| 1 | `le/total` | le_total is on lane #107, not in this tree |
| 1 | `le/distinct` | le_antisym is on lane #112, not in this tree |
| 1 | `divmod/total` | divmod_intro, divmod_eq and divmod_lt take the quotient and the remainder as premises; nothing proves one exists |
| 1 | `divmod/transport` | no rule rewrites a DivMod or a Ceil, and every other shape has one (trans, le_congr_*, z_trans, pow_congr). docs/what-proves-what.md keeps the containment law a source check until it exists |
| 2 | `mul/distributive-right` | (a + b) * c = a * c + b * c; mul_distrib_right is on lane #112, not in this tree |
| 2 | `mul/cancellation` | a * c = b * c |- a = b needs a total order on the multiplier |
| 2 | `le/commutative` | false: 0 <= 1, and 1 <= 0 is refused by lit_le (order.rs:32); no test asserts the refusal |
| 2 | `divmod/identity` | the quotient of a by a; the ceiling rule's arithmetic wants it |
| 2 | `pow/associative` | pow_add is not in this tree: pow.rs has pow_unique and pow_at |
| 2 | `z/commutative` | z_trans composes two integer equalities; addition itself has no commutativity here |
| 2 | `z/associative` | same: the integer lane has congruence and transitivity, not the arithmetic |
| 3 | `add/total` | every two naturals are comparable, which is le_total |
| 3 | `add/distinct` | a + 1 is not a |
| 3 | `mul/total` | no consumer |
| 3 | `mul/distinct` | no consumer |
| 3 | `mul/injective` | follows from cancellation, which is also unwritten |
| 3 | `le/cancellation` | a + c <= b + c |- a <= b, the reverse of add_le_right; add_cancel is in the tree |
| 3 | `pow/commutative` | no consumer |
| 3 | `pow/identity` | no consumer |
| 3 | `pow/monotone` | no consumer |
| 3 | `pow/total` | no consumer |
| 3 | `z/cancellation` | no consumer |
| 3 | `z/total` | no consumer |
| 3 | `z/distinct` | no consumer |
| 3 | `z/injective` | no consumer |

## What the four states mean

- **proved** - a theorem with that name is in the tree, at the file named in the data.
- **refuted** - the property is false, and a test asserts the counterexample.
- **unwritten** - nobody wrote it: no theorem, no test, no counterexample. A claim that is
  false and unrecorded is also unwritten, and its note says so.
- **undefined** - the property is not a property of that row, and no amount of work makes
  it one. `add/distributive-left` is the example: addition does not distribute over
  multiplication.

## What this page does not say

- It does not say a proved cell is checked. Measured on `2f6071c`: 16 of the 28
  theorem names above are called by no test in `crates/burhan/tests/`, and 8 of them
  appear in no `report()`. Those two counts are read from the tree, not from this file, so
  they are the first thing to go stale.
- It does not say the program uses any of this: no crate depends on `burhan`, and no
  non-test code calls it. What connects a proof to a number in the program is a test that
  reads the constant, and those live beside the constant.
- It does not cover the trusted rules. `peano::TRUSTED` and `tests/trusted_lists.rs` pin
  those by name and by count, and a rule is not a cell here.
- No cell is `refuted` today. That is not because every property holds: `le/commutative` is
  false and is marked unwritten, because a refuted cell needs a test that asserts the
  counterexample and no such test exists.

## Regenerating

`cargo xtask matrix --write` (not in the tree yet) must reproduce this page byte for byte,
and `cargo xtask matrix --check` must refuse a cell whose theorem, test or line has moved.
Until that command lands, this page is produced from the TSV by a script outside the tree
that does the same thing, and every `file:line` in the data was resolved against the tree
before this file was written.
