# burhan 0.1.0

A small proof kernel in Rust (std only, one dependency: `sigha-limits`, whose `rgba_bytes` it certifies; no Lean). It checks proof steps; it does not try sample values.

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

## Run
    cargo test --offline
    cargo run --offline --example prove_double
    cargo run --offline --example axioms      # the trusted list and what is derived
    cargo run --offline --example prove_double

## Layout
- src/kernel.rs  trusted base (Thm has private fields; only kernel rules build one): the
  logic rules, the Peano equations that define + and *, and induction
- src/peano.rs   the theorems built from those rules, and `TRUSTED`, the whole list of
  what a caller may take without proof
- src/order.rs   `<=`, derived from its definition: `a <= b` when some `k` makes `a + k = b`
- src/machine.rs one generic source `double_plus_one<T: Arith>` run at u64 and at Expr; certificate checker
- tests/proofs.rs 6 tests: accepts bound 2^63-1; rejects 2^63, forged numerals, broken chains, missing/wrong/extra-hypothesis certificates, x*x+1

## Limits
- Naturals with +, *, <= only. No subtraction, division, signed types, loops or proof search. Proofs are written by hand. `forall` and induction exist; induction is on one named variable at a time, not a general induction schema.
- Kernel is ~260 lines, reviewed only by its author, not formally verified. Eight rules are trusted (`peano::TRUSTED`), and all eight are definitions or logic: the two equations defining +, the two defining *, `succ_congr`/`succ_lit` for the successor, and `le_intro`/`le_elim`, which define `<=` as `a + k = b` with the witness written down. Not one of them says a fact about +, * or <=. Everything else is a theorem in `peano` and `order`, and `peano::report` rebuilds all of them on every call.
- `subst` refuses a term that a binder would capture, and `induction` refuses a premise that depends on the induction variable. It refuses; it never renames.
- Binding to real code is by single-source generics over the `Arith` trait; it does not read arbitrary Rust. Compiler behaviour is assumed to match the u64 reading.
- Overflow model matches debug-mode panics; release wrapping is not modelled.
- Equality "result = 2x+1" is checked by differential test (10,006 values), not by a kernel theorem.
- Untrusted prover helper uses unchecked u128 arithmetic for huge bounds (cannot cause false acceptance).
