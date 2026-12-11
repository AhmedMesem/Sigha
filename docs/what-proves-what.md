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
  whose claim is arithmetic is reachable with the fifteen rules: the gif side is
  a remainder claim, and `divmod_intro` was already there. A bound whose claim is
  an index into a collection is a third case: the logic has no array and no
  length of its own, but the index bound can be stated numerically, and a length
  rule derived from the fifteen reaches it (`machine::prove_index_in_range`, on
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
- The decoder-inverse rule for a base-128 length is the second shape the logic
  can reach, and it needs no induction. `machine::prove_desc_len_roundtrip` takes
  the three divisions by 128 and returns the reader's own expression,
  `(((q3*128 + r3)*128 + r2)*128 + r1)`, equal to the length the writer was given,
  by substitution alone (`mul_congr`, `add_congr`, `trans`). The site is the pair
  that really round-trips: `mp4_write::push_desc_len` writes the digits and
  `media/container/mp4.rs`'s `descriptor` reads them back, and a test drives ten
  lengths through both. What it does not prove is that each digit fits seven bits:
  `& 0x7f` masks rather than refuses, so a length past 2^28 loses its top bits and
  the reader returns a different number with no error. The digit bound cannot be
  derived from the length bound without the case split the kernel does not have,
  so the fit stays a precondition and that part of the site stays stated, not
  proved.
- The containment law needs a rule the kernel does not have. It is a source
  check like the rest until that rule exists.

Everything else in these lists is a source check. Reading a green
`cargo xtask laws --check` as "the bounds are proven" is the misreading this file
exists to stop.
