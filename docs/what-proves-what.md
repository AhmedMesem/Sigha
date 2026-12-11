# What proves what

A green check is not a proof. The lists under `gates/laws/` are walks over the
source: they find a shape in the text and record that it is there. A row means
"no test has shown this is broken", not "this is proven", and every list says
so in its own header.

The properties that are proven, and where:

- `render_rgb_bytes` and `padded_picture_bytes` are proven in the kernel and
  linked from `tests/proofs.rs`.
- The narrowing write is proven at every field width the code writes, and it is
  a cast rather than a byte count: given `w <= 2^bits - 1`, the field carries the
  value whole (`machine::prove_field_is_exact`, linked from `tests/proofs.rs`),
  and one past the bound it carries zero. Five writers are bound to it, each
  through its own guard and constant: `gif_write::MAX_SIDE`, `mp4_write`'s
  `u16::MAX`, `mpegts_mux`'s packet length, which refuse a value over the bound,
  `mp4_write`'s five durations, which clamp to `u32::MAX` with a `min`, and its
  movie header, which widens the field to 64 bits instead. The
  width is not what limits this: the same lemma proves at 32 and at 64 bits for
  the same cost, measured, so what a cast row needs to be provable is a stated
  bound and a guard, not a narrow field. The gif frame's `w*h*3` is not proven; the same bound carries it
  and nothing has been pointed at it.
- Where the kernel can reach at all is a measured line now, not a guess. A bound
  whose claim is arithmetic is reachable with the kernel's rules (45 of them,
  named at the top of `crates/burhan/src/kernel.rs` and pinned as 24 + 20 + 1 by
  `crates/burhan/tests/trusted_lists.rs`): the gif side is
  a remainder claim, and `divmod_intro` was already there. A bound whose claim is
  an index into a collection is a third case: the logic has no array and no
  length of its own, but the index bound can be stated numerically, and a length
  rule derived from those rules reaches it (`machine::prove_index_in_range`, on
  the track-two branch, at `cavlc_enc::write_residual`'s `levels: &[i32; 16]`).
  A length with a stated bound below the field's maximum is the same claim with
  the bound carried up: `machine::prove_len_is_exact` does that, and `tls.rs`
  supplies both shapes of it, the HKDF label's length against `u16::MAX` and a
  record's payload against `MAX_PLAIN`. What no theorem here can state is that a
  Rust type has a length: the numeral comes from the binding. Read the rows `limits.txt` records as
  `none: unrecorded` this way: the arithmetic ones are provable next, and the
  ones about a collection need a rule that states the length numerically.
- The cast registry covers a shape, not the tree: `gates/laws/castwrite.txt` has
  175 rows, the tree has 1743 `as u8` / `as u16` / `as u32` expressions, and a
  cast bound to a local before it is written (`mpegts_mux`'s `total as u16`) is
  not a row at all, so a claim that narrowing casts are covered is a claim about
  175 of 1743. That is a fact about the extractor, not about burhan.
- The same check says of itself that it cannot tell when a registered cast's line
  changes: `cargo xtask laws --check` prints `castwrite: 175 rows with no line
  text, so a row that rebounds is invisible` on every run, so a cast that moves
  under a recorded row keeps its row and stops being the cast the row was written
  about.
- A fourth shape of guard exists in the tree and is named here, not proven:
  `mp4_write`'s `push_desc_len` and `axml`'s length writer neither refuse, clamp
  nor widen the field. They widen the *encoding*: `len < 0x80` is one byte, and
  past it the length goes out in four seven-bit groups. The claim that shape
  needs is that the decoder's inverse returns the same number, which is a
  variable-length-integer rule and not a field-width one.
- The length rule is the first shape bound the logic can reach. An index is in
  range when it is below a count, and the count is at most the length
  (`machine::prove_index_in_range`), and it is derived rather than assumed:
  `order::lit_le` and `order::le_trans` come out of the fifteen. The site is
  `cavlc_enc::write_residual`'s `levels: &[i32; 16]`, whose count is 16, 15 or 4
  by block kind. Two things the rule does not do: it does not see the type, so
  the 16 is supplied by the binding and a source assertion is what ties it to the
  array; and it refuses a count past the length rather than proving one, so it
  cannot be used to bless a site whose count outruns its array. The guard this
  patch adds is a `debug_assert!`, so it is a test-time tripwire and it does not
  protect a release build: in release the `take` still stops quietly and the
  coefficients past the count are still never written.
- The containment law needs a rule the kernel does not have. It is a source
  check like the rest until that rule exists.

- Three bit-level claims are blocked by the term language, and are recorded here
  as blocked rather than attempted. `x & (x - 1)` clears the lowest set bit,
  `x & !(x - 1)` isolates it, and a popcount loop equals the number of set bits.
  `Expr` has no `And`, no complement, no shift and no subtraction, so none of the
  three is a formula this kernel can state: the fast path and the function it
  computes cannot both be written down, and a claim about one of them has nothing
  to be written in. What the same language can state is the arithmetic the bit
  tricks are built from, and two of those are proved and wired: a mask of width
  `w` is the top of a `w`-bit field (`bits::mask_is_the_fields_top`, wired to
  `src/pdf_read.rs:683` in `tests/pdf_mask_site.rs`), and a shift table's entry at
  position `k` is the bit `2^k`, with two positions never sharing a bit
  (`bits::shift_entry_is_a_bit` and `bits::two_positions_are_two_bits`, wired to
  `src/shaper.rs`'s `action_mask` in `tests/shaper_flags_site.rs`). The wall is
  the representation, not the prover: a bitvector term would have to be added to
  the kernel before the other three can even be stated.

Everything else in these lists is a source check. Reading a green
`cargo xtask laws --check` as "the bounds are proven" is the misreading this file
exists to stop.
