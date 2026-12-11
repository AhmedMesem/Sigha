# The bounds the video readers state, and the proofs behind them

Eleven sites in the video readers used a value before anything checked its
range. They are nine defects: two of them are one defect counted twice, at the
read that states a width and at the shift that uses it. All eleven have one
shape:

> a value read from the stream reaches a shift, a sum, a product or a narrowing
> cast before its bound is checked.

Each fix is a guard. A guard is worth what the claim behind it is worth, and the
claim is arithmetic: given the bound, the use stays inside the type. That is
what `crates/burhan/src/bounds.rs` proves, and `crates/burhan/tests/bounds.rs`
holds each site to its own number.

## What each site needed

`bits` is the width of the type the value lands in; `top(bits)` is its largest
value. A theorem's hypotheses are the guard's bound and nothing else.

| # | site | the value | the use | the claim | theorem |
| --- | --- | --- | --- | --- | --- |
| 1 | `h264/sps.rs` `log2_max_frame_num = r.ue()? + 4` | a width, 4..=16 | `1u32 << n` at `h264/slice.rs` | `n <= 16` |- `2^n <= u32::MAX` | `bounds::shift_fits(32, 16)` |
| 2 | `h264/sps.rs` `log2_max_pic_order_cnt_lsb = r.ue()? + 4` | a width, 4..=16 | `1i32 << n` at `h264/slice.rs` | `n <= 16` |- `2^n <= i32::MAX` | `bounds::shift_fits(31, 16)` |
| 3 | `h264/slice.rs` `frame_num = r.u(sps.log2_max_frame_num)?` | the same width | `2 * (offset + frame_num)` | the shift of #1 | `bounds::shift_fits(32, 16)` |
| 4 | `h264/slice.rs` `pic_order_cnt_lsb = r.u(...)` | the same width | `1i32 << n` | the shift of #2 | `bounds::shift_fits(31, 16)` |
| 5 | `h264/slice.rs` `h.pic_order_cnt_lsb as i32` | 16 bits | a narrowing cast | `w <= 65535` |- the field carries `w` whole | `bounds::cast_fits(32, 65_535)` |
| 6 | `h264/dpb.rs` `max_long_term_frame_idx_plus1 as i32 - 1` | a `ue()` value | a narrowing cast | `w <= i32::MAX` |- the field carries `w` whole | `bounds::cast_fits(32, 2^31 - 1)` |
| 7 | `h264/cavlc.rs` `(level_prefix.min(15) as i64) << *suffix_length` | 15 shifted by at most 29 | an i64 product | `a <= 15`, `b <= 2^29` |- `a*b <= i64::MAX` | `bounds::mul_fits(63, 15, 2^29)` |
| 8 | `h264/cavlc.rs` `level_code as i32` | the level the check bounds | a narrowing cast | `w <= MAX_COEFF_LEVEL` |- the field carries `w` whole | `bounds::cast_fits(32, 32_768)` |
| 9 | `hevc/sps.rs` `bit_depth_luma = b.ue()? + 8` (and chroma) | 8..=16 | a sum stored in a `u32` | `a <= 8`, `b <= 8` |- `a+b <= u32::MAX` | `bounds::sum_fits(32, 8, 8)` |
| 10 | `hevc/sps.rs` `log2_min_cb_size`, `log2_ctb_size`, `log2_max_tb_size` | 3..=6, and a delta | sums stored in a `u32` | `a <= 6`, `b <= 6` |- `a+b <= u32::MAX` | `bounds::sum_fits(32, 6, 6)` |
| 11 | `hevc/sps.rs` `pcm_sample_bit_depth_*`, `log2_min/max_pcm_cb_size` | 1..=16, 3..=6 | sums stored in a `u32` | `a <= 15`, `b <= 1`; `a <= 6`, `b <= 6` | `bounds::sum_fits` at each |

Eleven sites, four claims: a shift of a bounded exponent, a product of two
bounded values, a sum of two bounded values, and a narrowing cast under a stated
bound. That is why the matrix gains three lemmas and not eleven.

## The three lemmas, and what each one leans on

`bounds.rs` adds `sum_fits`, `mul_fits` and `shift_fits` (each with a `_from`
form that takes the guard's theorem instead of assuming it) and names
`machine::prove_len_is_exact` as `cast_fits`. The cast lemma already existed and
is not new work; what is new is the other three, and one of them needed a step
nothing had taken:

- `sum_fits` and `mul_fits` are `add_le_right`/`add_le_left` and
  `mul_le_right`/`mul_le_left` composed twice, then `le_congr_right` onto the
  numeral and `lit_le` against the field's top. They are the shape
  `machine::prove_double_plus_one` already had, at two variables instead of one.
- `shift_fits` is `pow_monotone` applied at a **literal base**. The law is
  stated at `S(j)`, so `2` has to be read as `S(1)` on both the hypothesis and
  the numeral instance `pow_at(2, K)`, and `pow_at` writes its exponent as a
  successor chain, so the numeral has to be read onto that too. The conclusion is
  an existential because the witness the monotone law returns is the
  eigenvariable of its own elimination, and a witness cannot be renamed without
  an equation. None of that is a new rule: it is the first use of
  `pow/monotone` and `pow/unique` from a site rather than from a test of the
  cell.

The kernel rules involved are the fifteen, unchanged. No rule was added, and
`peano::TRUSTED` is the same list.

## What the matrix gets from this

The cells these claims actually lean on, and what each one carried:

| cell | theorem | what it carried here |
| --- | --- | --- |
| `add/monotone` | `add_le_right`, `add_le_left` | both sides of every sum bound |
| `mul/monotone` | `mul_le_left`, `mul_le_right` | both sides of every product bound |
| `pow/monotone` | `pow_monotone` | `2^n <= 2^K` from `n <= K` |
| `pow/identity` (unwritten) | - | not needed: `pow_at` reaches `2^K` from `pow_zero` and `pow_succ` |
| `divmod/identity` | `divmod_identity`, `divmod_intro` | the cast claim is a division with quotient zero |
| `le/transport` | `le_congr_left`, `le_congr_right` | every numeral written onto a bound |
| `divmod/transport` (unwritten) | - | **not needed here, and would be next**: a claim that has to move a division across an equation has no rule |

These eleven claims are not cells of `gates/matrix/burhan.tsv`: that matrix is
one operation against one property, and a claim about a number a program uses is
not a property of `+` or of `pow`. They are rows in
`gates/matrix/unclaimed.tsv` with the reason `applied`, which is the bucket the
matrix page names as work that has no home yet. This page is that home's first
entry, not the matrix.

## What this page does not say

- **The guard is not proved to run.** A theorem here says "if the value is under
  this bound, the use is inside the type". That the code establishes the bound
  at that site is a source check. On the six sites whose guard is not in the
  tree yet, the test binds the read and the use, not the guard line.
- **The type is the compiler's, not a theorem.** The kernel's naturals have no
  width. `w <= 2^32 - 1` is a claim about a number; that a `u32` holds exactly
  those is `bridge.rs`'s "guaranteed by the compiler, not proved". A proof of
  that would need a rule about the machine, and no site needs one yet.
- **One adjacent site is not covered.** `h264/slice.rs`'s
  `2 * (frame_num_offset as i32 + h.frame_num as i32)` is the third use of the
  same width: a sum and a product into an `i32`. It is the same two lemmas and
  it is not written here, because the defect was at the read and the shift.
- **No cell closed because of this.** The matrix counts are unchanged; what
  changed is that eleven `applied` claims exist where none did, and that the
  four lemmas now have a caller that is a site rather than a test.
