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

## Run
    cargo test --offline
    cargo run --offline --example prove_double
    cargo run --offline --example axioms      # the trusted list and what is derived
    cargo run --offline --example definitions # a name is unfolded, then checked

## Layout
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
- src/total.rs   totality of `<=`: `zero_or_succ` is the case split as a theorem, and
  `le_total` is `forall a b. exists k. a + k = b or exists k. b + k = a`. No rule and
  no entry in `TRUSTED`: both are proved
- src/neg.rs     negation as notation over the arrow: `not p` is `p -> False`, stated by
  `imp_intro` and used by `imp_elim`. No rule, no entry in `TRUSTED`
- src/defs.rs    definitions: a checked table of `name | parameters | body`, unfolded before
  the kernel sees a term. A name is notation, never a rule
- tests/implication.rs 8 tests: `imp_intro` and `imp_elim`, the step each of them must refuse, and the cancellation they unlock
- tests/proofs.rs 10 tests: accepts bound 2^63-1; rejects 2^63, forged numerals, broken chains, missing/wrong/extra-hypothesis certificates, x*x+1; three that the certified count is the one the tree calls; the axiom-count pin

## Limits
- Naturals with +, *, <= only. No subtraction, division, signed types, loops or proof search. Proofs are written by hand. `forall` and induction exist; induction is on one named variable at a time, not a general induction schema. Integers exist as pairs of naturals in `z`: there is no subtraction operation, but two integer equalities compose (`z_trans`), which is what the arrow and cancellation were proved for - `(a + f) + d = (e + b) + d` gives `a + f = e + b` by `peano::add_cancel`, and `+`'s own laws carry the two premises into that shape. The arrow itself is `Prop::Imp` with `imp_intro` and `imp_elim`. A disjunction exists too: `Prop::Or` with `or_intro_left`, `or_intro_right` and `or_elim`, so a case split can be stated and taken, and a disjunction goes under a binder and substitutes like any other `Prop`. A conjunction exists too: `Prop::And` with `and_intro`, `and_elim_left` and `and_elim_right`, so two facts can be held as one and taken apart again, and it goes under a binder and substitutes like any other `Prop`. Negation is that arrow to `Prop::False` (`src/neg.rs`), stated and used with the same two rules, and `False` is reachable: `succ_ne_zero` refutes `S(a) = 0`, so `not (S(x) = 0)` is a theorem about every term. `lit_ne` refutes `1 = 2` the same way: two different numerals are different, and the rule that says so is arithmetic rather than logic. An existential exists too: `Prop::Exists` with `exists_intro`, which takes the witness, and `exists_elim`, which opens one under a variable of the branch's own and refuses a name that escapes into the goal or into another hypothesis, so `exists k. a + k = b` can be stated and both directions used, which is what an inequality stated without a witness in hand needs. What is still closed: the logic is intuitionistic, so `p or not p` and `not (not p) -> p` are not provable and are not meant to be. The first theorem that needed a split is `le_total` (`forall a b. a <= b or b <= a`), and it is proved in `src/total.rs` from `zero_or_succ`, which is the split itself as a theorem: every natural is zero or a successor. Both are theorems, so nothing here is trusted that was not trusted before.
- The kernel is reviewed only by its author, not formally verified. Forty-five rules are trusted, in three lists: **24 arithmetic axioms** (the two equations defining +, the two defining *, `succ_congr`/`succ_lit`/`succ_inj`, `succ_ne_zero`, which says zero is not a successor, and `lit_ne`, which says two different numerals are different, `pow_zero`/`pow_succ`/`pow_zero_inv`/`pow_succ_inv`, which write a power as `a ^ b = c` and open it again, `pow_congr`, which carries a power across an equation, `le_intro`/`le_elim` defining `<=` as `a + k = b`, `divmod_intro`/`divmod_eq`/`divmod_lt` and `ceil_intro`/`ceil_up`/`ceil_down`, and `z_intro`/`z_elim` defining equality of integer pairs by `a + d = c + b`), **20 logic rules** (`assume`, `refl`, `sym`, `trans`, `add_congr`, `mul_congr`, `all_elim`, `all_intro`, `induction`, the arrow's `imp_intro`/`imp_elim`, the disjunction's `or_intro_left`/`or_intro_right`/`or_elim`, the conjunction's `and_intro`/`and_elim_left`/`and_elim_right`, `false_elim`, the way out of `False`, and `exists_intro`/`exists_elim`, which state an existential from a witness and open one under an eigenvariable), and **1 numeral computation** (`eval_lit`). Not one of the twenty-four says a fact about +, * or <=. `peano::TRUSTED` names 35 of the 45 - the arithmetic axioms, the arrow's two directions, the disjunction's three, the conjunction's three, the false lane's two, the existential lane's two, `lit_ne` and the power lane's five - and is not the whole list; `tests/trusted_lists.rs` pins the three numbers and their total. Everything else is a theorem in `peano`, `order`, `divmod` and `z`, and `peano::report` rebuilds all of them on every call: 46 theorems in six sections, 12 closed and 34 schemes. A scheme carries a free variable the caller binds through a `*_at` wrapper, which is a design and not a defect, but it printed the same as a closed theorem until `tests/scheme_declarations.rs` declared which of the two every printed theorem is - so a reader of a `proved` cell can see the difference, and a new theorem has to say which one it is. The split and `le_total` are theorems in `src/total.rs`, so this lane adds no trusted rule and moves none of the three numbers.
- Definitions are notation and recursion is not supported. `defs::Defs` accepts `name | parameters | body`, refuses a body that mentions its own name or that closes a cycle, and unfolds every application before the kernel sees a term; `mk` refuses a theorem that still names one. A recursive definition would need a termination check and a rule that is not notation, so it is refused rather than accepted and unrolled.
- `subst` refuses a term that a binder would capture, and `induction` refuses a premise that depends on the induction variable. It refuses; it never renames.
- Binding to real code is by single-source generics over the `Arith` trait; it does not read arbitrary Rust. Compiler behaviour is assumed to match the u64 reading.
- Overflow model matches debug-mode panics; release wrapping is not modelled.
- Equality "result = 2x+1" is checked by differential test (10,006 values), not by a kernel theorem.
- Untrusted prover helper uses unchecked u128 arithmetic for huge bounds (cannot cause false acceptance).
