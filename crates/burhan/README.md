# burhan 0.1.0

Burhan is intended to grow toward an independent, offline proof assistant inspired
by Lean's developer experience, not as a Lean-compatible implementation or Lean
kernel clone. See [ROADMAP.md](ROADMAP.md) for the staged specification.

A small proof kernel in Rust (std only, two dependencies: `sigha-limits`, whose `rgba_bytes` it certifies, and `sigha-base`, for the `law!` macro the crate's catch-all arms declare with - a macro, so nothing of it is called; no Lean). It checks proof steps; it does not try sample values.

The initial source-language slice is in `source`: it parses theorem, example,
and definition declarations into a public AST with source spans. Source starts
with `burhan 1`; `Module::encode` emits a canonical versioned source form.
`environment` indexes named declarations and rejects duplicate names. The chain
reader rejects unknown or duplicate sections and reused input/step IDs. These
are syntax and structure checks only: they do not elaborate types or validate
source proofs; the kernel remains the only source of theorem values.

First property: if x <= 2^63-1 then every Add and Mul node of `2*x+1` is <= u64::MAX, so the u64 function never overflows.

Second property, on code the tree really calls: if `w` and `h` are `u32` and `(w*h)*4 <= 320_000_000` (the budget `util::check_pixels` enforces), then every node of `sigha_limits::rgba_bytes` stays inside u64, so the byte count of an RGBA8 raster is the true one and `None` happens exactly when it does not fit.

Third property, on code that writes a file, and it is one proof at every field
width: a narrowing write is exact under the field's own width. Given
`w <= 2^bits - 1`, dividing `w` by `2^bits` has quotient zero and remainder `w`
(`machine::prove_field_is_exact`), and one past the bound the field carries
zero. Six writers are bound to it, each through its own guard and its own
constant, in the three shapes a guard takes: `gif_write::encode_with` (`MAX_SIDE`),
`mp4_write`'s `avc1_entry` (`u16::MAX`) and `mpegts_mux`'s packet length
(`u16::MAX`) refuse a value over the bound; `mp4_write`'s five durations
(`u32::MAX`) clamp to it with a `min` before the cast; and `mp4_write`'s movie
header widens the field to 64 bits one past it. The guard is the whole difference
between a correct file and a number the file states and the picture does not
have.
Fourth property, the first one about a bound the code states as a length: an
index is in range when it is below a count and the count is at most the length.
`machine::prove_index_in_range` derives that from the fifteen rules, and the site
it is bound to is `cavlc_enc::write_residual`, which walks
`levels.iter().take(max)` over a `&[i32; 16]` with `max` of 16, 15 or 4 by block
kind. A count past the array is refused rather than assumed, and the type itself
is the binding's business, not the logic's.

## The prover

`src/prove.rs` answers a goal with a proof nobody wrote. The goal is a source
declaration (`theorem add_comm_goal (a b : Nat) : a + b = b + a := by auto`), it is
lowered to the kernel's own `Prop`, and the prover searches: each library fact is a
theorem the kernel already proves, read as `lhs = rhs` at fresh variables, and one
step replaces a subterm that matches `lhs` with `rhs` - or the other way round -
lifting the step to the whole term with `add_congr`/`mul_congr`. A chain of steps
is closed with `trans`, and the value it hands back is a `Thm`: a goal the prover
did not prove cannot be reported as proved, because there is nothing else it can
return. Fourteen laws, the kernel's own numeral rules, a reducing pass, a polynomial normal
form, two bounds (depth and expansions), and an induction path that is wired but that
no goal in the fragment needs: a goal outside all of it is `unsolved`, not guessed.

Measured on the corpus in the module's tests: 41 of 41 goals closed unaided - the
fourteen arithmetic laws, ground arithmetic (`2 * 3 = 6`), `a * 2 = a + a`,
`(a + b) * 2 = a * 2 + b * 2`, `(a+b)*(a+b) = a*a + a*b + b*a + b*b`, permutations
of up to ten summands, `(a+b+c)*(a+b+c)` and `(a+b+c+d)*(a+b+c+d)` - and a false
goal (`a + b = a`) answered `unsolved`. The whole corpus takes under a second.

Two things make that reachable. `simplify` applies the laws that only reduce until
nothing changes, so the numerals are read as successors before the search starts
(six rewrites of `a * 2` that no search has to find). The search then runs from
both ends and stops where the two meet, which is the same chain at half the width. `burhan-prove
<file>` prints one line per goal and exits non-zero if any was not proved.

## Run
    cargo test --offline
    cargo run --offline --example prove_double
    cargo run --offline --example axioms      # the trusted list and what is derived
    cargo run --offline --example definitions # a name is unfolded, then checked
    cargo run --offline --bin burhan-prove -- goals.burhan   # a file of `by auto` goals

## Layout
- src/prove.rs   the prover: goals in, kernel-checked proofs out. Thirteen laws read
  off `peano`'s own theorems, a bounded rewrite search, and `check_source` for a
  whole file of `:= by auto` goals
- src/kernel.rs  the rules (Thm has private fields; only a rule builds one): 45 of them,
  in three lists - 24 arithmetic axioms, 20 logic rules and 1 numeral computation - and
  the module comment at the top of the file names every one
- src/peano.rs   the theorems built from those rules, and `TRUSTED`, which names 35 of
  the 45: the arithmetic axioms, the arrow's two directions, the disjunction's three,
  the conjunction's three, the false lane's two, the existential lane's two, `lit_ne`
  and the power lane's five
- src/pow.rs     powers: `Pow(a, b, c)` is `a ^ b = c`, unique in `c` by a theorem, and
  computable at two numerals by stepping the rules
- src/order.rs   `<=`, derived from its definition: `a <= b` when some `k` makes `a + k = b`
- src/machine.rs one generic source `double_plus_one<T: Arith>` run at u64 and at Expr; certificate checker
- src/z.rs       integers as pairs: `(a, b)` is `a - b`, and `a + d = c + b` is what makes
  two pairs the same integer. Addition, and transitivity: two integer equalities compose
- src/contracts.rs  the contracts the readers' guards rest on: one entry per guard,
  `file::function`, the bound the guard admits and the width of the field a value
  under it fits, proved by `bounds::cast_fits`. `gates/contracts.tsv` holds the
  guards' own numbers and `cargo xtask contracts --check` holds the two together
- src/zorder.rs  the order on the integers: `a - b` is at most `c - d` exactly when
  `a + d <= c + b`, written as the kernel's own `<=` between the two sums, so no rule is
  added. Reflexive, antisymmetric, transitive and total, and it survives adding the same
  integer to both sides and multiplying both sides by a natural. The two `z` cells that
  said `z.rs` has no order (`monotone`, `total`) are proved here
- src/total.rs   totality of `<=`: `zero_or_succ` is the case split as a theorem, and
  `le_total` is `forall a b. exists k. a + k = b or exists k. b + k = a`. No rule and
  no entry in `TRUSTED`: both are proved
- src/neg.rs     negation as notation over the arrow: `not p` is `p -> False`, stated by
  `imp_intro` and used by `imp_elim`. No rule, no entry in `TRUSTED`
- src/defs.rs    definitions: a checked table of `name | parameters | body`, unfolded before
  the kernel sees a term. A name is notation, never a rule
- src/pi.rs      the Pi layer: sorts with levels, dependent function types, a bidirectional
  checker and definitional equality as beta plus alpha. A second layer above the kernel, not in
  it: the 45 rules and the three pinned numbers do not move
- tests/implication.rs 1 test: `imp_intro` and `imp_elim`, the step each of them must refuse, and the cancellation they unlock
- tests/bounds.rs 5 tests: the four bounds lemmas at the widths the readers write, and the two H.264 constants the readers refuse past, proved at the number `sigha-limits` carries
- tests/proofs.rs 18 tests: accepts bound 2^63-1; rejects 2^63, forged numerals, broken chains, missing/wrong/extra-hypothesis certificates, x*x+1; three that the certified count is the one the tree calls; the division transports; the integer rung

## Limits
- The prover is a rewriter: no case analysis, no arithmetic decision procedure, and
  only the fourteen laws in `prove::library()`. It proves equations between terms over
  `0`, `+` and `*`, and it closes a sum or a product by normal form before it searches.
  Its induction path is wired (`prove_by_induction`: a base, a step that carries the
  hypothesis as a rewrite rule, `kernel::induction`) and no goal in the corpus needs it,
  because every law it would induct over is already a theorem in `peano`; a goal that
  needs induction, or that is not an equation, comes back `unsolved`.
- The source surface writes `S(a)` and `a ^ b`, and `a ^ b = c` lowers to the kernel's
  `Pow(a, b, c)` - a power is a relation and not a term. A power goal is closed by
  computing the power forward (`pow_zero`, one `pow_succ` per step, each step's product
  normalised, `pow_congr` to carry the result to the stated value), so the exponent has
  to be a numeral.
- A polynomial normal form decides the fragment `+`/`*` over variables with no numeral
  and no successor: two different normal forms refute the goal, so a false identity is
  answered instead of searched (measured: `a + b = a` went from 1.7 s of budget to 1 ms).
  The restriction is the soundness argument - `2 * a` and `a + a` are equal in the
  naturals and have different normal forms here - so a goal with a numeral is left to the
  search rather than decided wrongly.
- A goal with a hypothesis (`p -> q`) assumes `p` and proves `q` with it as a rewrite
  rule, then discharges it with `imp_intro`, which refuses a premise that does not carry
  the hypothesis.
- `prove::pi_statement` elaborates a declaration's statement to a type of the Pi layer,
  one Pi per binder, and `pi::infer` types it as `Prop`. The proof term the prover
  returns is checked against the Pi type `pi::Term::all` states - one leading Pi, then
  the kernel proposition - which is the shape that atom has.
- The normal form is a decision, not a proof: it says the two sides are equal, and the
  search still has to get there through laws the kernel checks. A proof-producing
  normaliser (assoc/comm merge lemmas) is the next step, and the measured boundary is
  why: `(a+b+c) * (a+b+c)` with nine summands is past what the search reaches - it did
  not finish in 30 s - while `(a+b) * (c+d)` closes in 4 rewrites.
- `prove_by_induction` is wired: a base at zero, a step at the successor with the
  proposition itself as a rewrite rule, and `kernel::induction` between them. No goal in
  the corpus needs it - every law it would induct over is already a theorem in `peano` -
  so the tests call it directly rather than through the corpus. The first goals that will
  need it are about a variable exponent or a recursive definition, and the language has
  neither yet.
- Naturals with +, *, <= only. No subtraction, division, signed types, loops or proof search. Proofs are written by hand. `forall` and induction exist; induction is on one named variable at a time, not a general induction schema. Integers exist as pairs of naturals in `z`: there is no subtraction operation, but two integer equalities compose (`z_trans`), which is what the arrow and cancellation were proved for - `(a + f) + d = (e + b) + d` gives `a + f = e + b` by `peano::add_cancel`, and `+`'s own laws carry the two premises into that shape. The arrow itself is `Prop::Imp` with `imp_intro` and `imp_elim`. A disjunction exists too: `Prop::Or` with `or_intro_left`, `or_intro_right` and `or_elim`, so a case split can be stated and taken, and a disjunction goes under a binder and substitutes like any other `Prop`. A conjunction exists too: `Prop::And` with `and_intro`, `and_elim_left` and `and_elim_right`, so two facts can be held as one and taken apart again, and it goes under a binder and substitutes like any other `Prop`. Negation is that arrow to `Prop::False` (`src/neg.rs`), stated and used with the same two rules, and `False` is reachable: `succ_ne_zero` refutes `S(a) = 0`, so `not (S(x) = 0)` is a theorem about every term. `lit_ne` refutes `1 = 2` the same way: two different numerals are different, and the rule that says so is arithmetic rather than logic. An existential exists too: `Prop::Exists` with `exists_intro`, which takes the witness, and `exists_elim`, which opens one under a variable of the branch's own and refuses a name that escapes into the goal or into another hypothesis, so `exists k. a + k = b` can be stated and both directions used, which is what an inequality stated without a witness in hand needs. What is still closed: the logic is intuitionistic, so `p or not p` and `not (not p) -> p` are not provable and are not meant to be. The first theorem that needed a split is `le_total` (`forall a b. a <= b or b <= a`), and it is proved in `src/total.rs` from `zero_or_succ`, which is the split itself as a theorem: every natural is zero or a successor. Both are theorems, so nothing here is trusted that was not trusted before.
- The kernel is reviewed only by its author, not formally verified. Forty-five rules are trusted, in three lists: **24 arithmetic axioms** (the two equations defining +, the two defining *, `succ_congr`/`succ_lit`/`succ_inj`, `succ_ne_zero`, which says zero is not a successor, and `lit_ne`, which says two different numerals are different, `pow_zero`/`pow_succ`/`pow_zero_inv`/`pow_succ_inv`, which write a power as `a ^ b = c` and open it again, `pow_congr`, which carries a power across an equation, `le_intro`/`le_elim` defining `<=` as `a + k = b`, `divmod_intro`/`divmod_eq`/`divmod_lt` and `ceil_intro`/`ceil_up`/`ceil_down`, and `z_intro`/`z_elim` defining equality of integer pairs by `a + d = c + b`), **20 logic rules** (`assume`, `refl`, `sym`, `trans`, `add_congr`, `mul_congr`, `all_elim`, `all_intro`, `induction`, the arrow's `imp_intro`/`imp_elim`, the disjunction's `or_intro_left`/`or_intro_right`/`or_elim`, the conjunction's `and_intro`/`and_elim_left`/`and_elim_right`, `false_elim`, the way out of `False`, and `exists_intro`/`exists_elim`, which state an existential from a witness and open one under an eigenvariable), and **1 numeral computation** (`eval_lit`). Not one of the twenty-four says a fact about +, * or <=. `peano::TRUSTED` names 35 of the 45 - the arithmetic axioms, the arrow's two directions, the disjunction's three, the conjunction's three, the false lane's two, the existential lane's two, `lit_ne` and the power lane's five - and is not the whole list; the `const _: () = assert!(TRUSTED.len() == 35);` beside `TRUSTED` pins the count at compile time, and the three lists are the module comment at the top of `kernel.rs`. Everything else is a theorem in `peano`, `order`, `divmod` and `z`, and `peano::report` rebuilds all of them on every call: 65 theorems in six sections, 26 of them closed and 39 carrying a free variable the caller binds through a `*_at` wrapper. A printed row says which of the two it is, in the row itself: `[n free]` after the statement, or nothing when the statement is closed. The report prints each section once and the number in a heading is the rows under it, which a test in `src/peano.rs` holds. The split and `le_total` are theorems in `src/total.rs`, so this lane adds no trusted rule and moves none of the three numbers.
- Definitions are notation and recursion is not supported. `defs::Defs` accepts `name | parameters | body`, refuses a body that mentions its own name or that closes a cycle, and unfolds every application before the kernel sees a term; `mk` refuses a theorem that still names one. A recursive definition would need a termination check and a rule that is not notation, so it is refused rather than accepted and unrolled.
- `subst` refuses a term that a binder would capture, and `induction` refuses a premise that depends on the induction variable. It refuses; it never renames.
- Binding to real code is by single-source generics over the `Arith` trait; it does not read arbitrary Rust. Compiler behaviour is assumed to match the u64 reading.
- The Pi layer (`src/pi.rs`) is the first typed thing in the crate, and it is a second layer and
  not part of the kernel: sorts (`Prop`, `Type n`) with `Sort n : Sort (n+1)` and `imax`,
  dependent function types with `lam` and application, one `infer` and one `check`, definitional
  equality as beta plus alpha-equivalence, and capture-avoiding substitution. The 45 rules and
  the three pinned numbers do not move, and a theorem is still made only by a rule: the layer
  reads theorems through two atoms - `Term::proof` (a closed theorem is a proof of its
  conclusion) and `Term::all` (an `All` theorem inhabits `Pi (x : Nat). Prop(body)`) - and refuses
  a theorem that carries a hypothesis or an open conclusion. It has no inductive types or
  recursors, no `let`, no global environment, no `delta` or `iota`, and no termination or
  positivity check: nothing recursive can be written at all, so there is nothing to check yet.
  Normalisation carries a step budget and refuses rather than runs, because a term that does not
  type-check can still be handed to `def_eq`. Its tests are unit tests in the module and not in
  `tests/`, because the matrix rule is that every test in `tests/` is a cell's evidence and a
  cell is a property of an arithmetic operation, which a Pi is not.
- Overflow model matches debug-mode panics; release wrapping is not modelled.
- Equality "result = 2x+1" is checked by differential test (10,006 values), not by a kernel theorem.
- Untrusted prover helper uses unchecked u128 arithmetic for huge bounds (cannot cause false acceptance).
