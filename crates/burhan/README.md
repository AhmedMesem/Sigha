# burhan 0.1.0

A small proof kernel in Rust (std only, one dependency: `sigha-limits`, whose `rgba_bytes` it certifies; no Lean). It checks proof steps; it does not try sample values.

First property: if x <= 2^63-1 then every Add and Mul node of `2*x+1` is <= u64::MAX, so the u64 function never overflows.

Second property, on code the tree really calls: if `w` and `h` are `u32` and `(w*h)*4 <= 320_000_000` (the budget `util::check_pixels` enforces), then every node of `sigha_limits::rgba_bytes` stays inside u64, so the byte count of an RGBA8 raster is the true one and `None` happens exactly when it does not fit.

## Run
    cargo test --offline
    cargo run --offline --example prove_double
    cargo run --offline --example axioms      # the trusted list and what is derived
    cargo run --offline --example definitions # a name is unfolded, then checked

## Layout
- src/kernel.rs  the rules (Thm has private fields; only a rule builds one): 29 of them,
  in three lists - 17 arithmetic axioms, 11 logic rules and 1 numeral computation - and
  the module comment at the top of the file names every one
- src/peano.rs   the theorems built from those rules, and `TRUSTED`, which names 19 of
  the 29: the arithmetic axioms and the arrow's two directions
- src/order.rs   `<=`, derived from its definition: `a <= b` when some `k` makes `a + k = b`
- src/machine.rs one generic source `double_plus_one<T: Arith>` run at u64 and at Expr; certificate checker
- src/z.rs       integers as pairs: `(a, b)` is `a - b`, and `a + d = c + b` is what makes
  two pairs the same integer. Addition only; no transitivity yet
- src/defs.rs    definitions: a checked table of `name | parameters | body`, unfolded before
  the kernel sees a term. A name is notation, never a rule
- tests/implication.rs 8 tests: `imp_intro` and `imp_elim`, the step each of them must refuse, and the cancellation they unlock
- tests/proofs.rs 10 tests: accepts bound 2^63-1; rejects 2^63, forged numerals, broken chains, missing/wrong/extra-hypothesis certificates, x*x+1; three that the certified count is the one the tree calls; the axiom-count pin

## Limits
- Naturals with +, *, <= only. No subtraction, division, signed types, loops or proof search. Proofs are written by hand. `forall` and induction exist; induction is on one named variable at a time, not a general induction schema. Integers exist as pairs of naturals in `z`: there is no subtraction operation, and two integer equalities cannot yet be composed, because composition needs cancellation, and cancellation is proved (`peano::add_cancel`) but the composition lemma that uses it, `z_trans`, is not written yet. Until it is, the integer rung states and proves single identities only. The arrow itself exists: `Prop::Imp` with `imp_intro` and `imp_elim`.
- Kernel is 549 lines, reviewed only by its author, not formally verified. Twenty-nine rules are trusted, in three lists: **17 arithmetic axioms** (the two equations defining +, the two defining *, `succ_congr`/`succ_lit`/`succ_inj`, `le_intro`/`le_elim` defining `<=` as `a + k = b`, `divmod_intro`/`divmod_eq`/`divmod_lt` and `ceil_intro`/`ceil_up`/`ceil_down`, and `z_intro`/`z_elim` defining equality of integer pairs by `a + d = c + b`), **11 logic rules** (`assume`, `refl`, `sym`, `trans`, `add_congr`, `mul_congr`, `all_elim`, `all_intro`, `induction`, and the arrow's `imp_intro`/`imp_elim`), and **1 numeral computation** (`eval_lit`). Not one of the seventeen says a fact about +, * or <=. `peano::TRUSTED` names 19 of the 29 - the arithmetic axioms and the arrow's two directions - and is not the whole list; `tests/trusted_lists.rs` pins the three numbers and their total. Everything else is a theorem in `peano`, `order`, `divmod` and `z`, and `peano::report` rebuilds all of them on every call.
- Definitions are notation and recursion is not supported. `defs::Defs` accepts `name | parameters | body`, refuses a body that mentions its own name or that closes a cycle, and unfolds every application before the kernel sees a term; `mk` refuses a theorem that still names one. A recursive definition would need a termination check and a rule that is not notation, so it is refused rather than accepted and unrolled.
- `subst` refuses a term that a binder would capture, and `induction` refuses a premise that depends on the induction variable. It refuses; it never renames.
- Binding to real code is by single-source generics over the `Arith` trait; it does not read arbitrary Rust. Compiler behaviour is assumed to match the u64 reading.
- Overflow model matches debug-mode panics; release wrapping is not modelled.
- Equality "result = 2x+1" is checked by differential test (10,006 values), not by a kernel theorem.
- Untrusted prover helper uses unchecked u128 arithmetic for huge bounds (cannot cause false acceptance).
