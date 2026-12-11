# A value read from the stream that reaches a use before its range is checked

**The class.** A number comes off a bit reader, or out of a length or count field,
and reaches arithmetic, an index, an allocation, a loop count or a shift before
anything refuses it. Two shapes carry most of the harm:

- **The sum is checked after it is made.** `let x = ue()? + 4;` followed by
  `if !(4..=16).contains(&x)`. `ue()` returns at most `u32::MAX - 1` (the reader
  refuses a longer code), so the addition overflows first. In a build with
  overflow checks, which is what the tests and the fuzz harness run, that is a
  panic on a malformed file. In a release build it wraps, and the wrapped value
  is then compared against the range: a value that lands inside the range is a
  bit count or a block size the decoder goes on to use, and nothing reports it.
- **The check is on a different quantity than the use.** A ceiling on the
  cropped picture while the allocation is sized by the macroblock grid; a guard
  on a count in one function while the loop that spends it is in another.

**Verdicts.** Every row ends with exactly one of these, and a row without one is
unfinished rather than clean:

| verdict | means |
| --- | --- |
| `checked at file:line` | a comparison on this value exists, runs before the use, and its range is tight enough that the use cannot overflow, index past its target, or allocate past a ceiling |
| `bounded by construction: X` | the reader or the type cannot produce a value that makes the use unsafe (a fixed-width read, a table with known entries, a checked conversion), so no comparison is needed |
| `defect` | neither holds |

Line numbers are at this branch's tree (`d0f7db9` plus the five commits named in
section 5). A row keyed by `file:line` goes stale when the file above it grows a
line; `tests/harness/src/bin/stream_scan.rs` exists for the same reason and keys
its rows by `path|variable|use`.

## Coverage, and what this list is not

Read line by line, in this order:

- `crates/sigha-codecs/src/media/video/h264/{sps,pps,slice,cavlc,dpb,nal,frame}.rs`
- `crates/sigha-codecs/src/media/video/hevc/{sps,pps,slice,nal,frame}.rs`
- `crates/sigha-codecs/src/media/container/{mp4,mkv,avi}.rs`: the allocation and
  index sites, each read with the check that is supposed to bound it
- `src/webp/lossless.rs`: the header and the allocation it sizes
- `src/tiff_read.rs`: the header fields, the two size checks and the strip stitch (rows 88)

Screened, not read line by line, and therefore **not covered**: the rest of
`crates/sigha-codecs/src/media/container/` (`mpegts.rs`, `flv.rs`, the two muxers),
`crates/sigha-codecs/src/media/audio/` (29 files), `crates/sigha-codecs/src/media/image/`
(`jpeg/`, `jxl/`), and the document and image readers under `src/` and
`crates/sigha-formats/src/` (`pdf.rs`, `pdf_text.rs`, `zip.rs`, `docx.rs`,
`xlsx.rs`, `jpeg_read.rs`, `png`/`gif`/`bmp`/`tiff` readers). For those, the only
pass was `stream_scan` over the tree plus a grep for the shapes in this list
(`? + N`, `with_capacity(`, `vec![..; n]`, `<<`). The scan reports 0 rows in
`crates/sigha-codecs/src/media/container` and 1 in `src/`, and it cannot see a
byte-slice reader at all: its readers are `ue()`, `se()`, `.u(`, `.bits(`. So the
absence of a row below is not a verdict about those files.

The image and document layer is the third area in the agreed order and the next
round's work.

## 1. H.264 parameter sets and slice headers

| # | site | value | used at | verdict |
| --- | --- | --- | --- | --- |
| 1 | `h264/sps.rs:145` | `log2_max_frame_num` (`ue()` + 4) | `slice.rs:140` bit count; `slice.rs:447` `1u32 <<`; `dpb.rs:38` `1i64 <<` | defect, closed in `ceae70f`: the field is compared (0..=12) before the four is added |
| 2 | `h264/sps.rs:154` | `log2_max_pic_order_cnt_lsb` (`ue()` + 4) | `slice.rs:159` bit count; `slice.rs:450` `1i32 <<` | defect, closed in `ceae70f`, same function |
| 3 | `h264/sps.rs:161` | `num_ref_frames_in_pic_order_cnt_cycle` (`ue()`) | loop count for `offsets_for_ref_frame` | checked at `sps.rs:161` (refused above 255 before the loop) |
| 4 | `h264/sps.rs:170` | `pic_width_in_mbs` (`ue()` as usize + 1) | `decode.rs:101` `width_mbs * height_mbs`; `decode.rs:103` `vec![0i32; total_mbs]`; `frame.rs:48` | defect, closed in `af128df`: the ceiling is now asked about the macroblock grid, `width_mbs * 16` by `height_mbs * 16`, before the frame and the two tables are allocated |
| 5 | `h264/sps.rs:171` | `pic_height_in_map_units` (`ue()` as usize + 1) | same rows as 4 | defect, closed in `af128df`, same guard |
| 6 | `h264/sps.rs:182` | `2 * (crop.0 + crop.1)`, four `ue()` values summed and doubled | the refusal at `:183`, and through it the width every allocation is sized by | bounded by construction on a 64-bit target: each `ue()` is at most 2^32 - 2, so the sum is below 2^34 and `usize` holds it. On a 32-bit target the four conversions at `:178` truncate before this line, which is a cast row in `gates/laws/casts.txt`, not this class |
| 7 | `h264/pps.rs:81` | `num_ref_idx_l0_default_active` (`ue()` + 1) | `slice.rs:184` initial `num_ref_idx_l0`; `slice.rs:346` `Vec::with_capacity(l0)` | defect, closed in `ca7b092`: the field is compared (0..=31) before the one is added |
| 8 | `h264/pps.rs:82` | `num_ref_idx_l1_default_active` | `slice.rs:185`, `slice.rs:350` | defect, closed in `ca7b092`, same function |
| 9 | `h264/pps.rs:91` | `pic_init_qp` (`26 + se()`) | `decode.rs:127`, `:186`, `cabac_res.rs:148` `slice_base`; `reconstruct.rs:524` `(base + delta + 52).rem_euclid(52)` | defect, closed in `f596c1a`: the field is compared (-26..=25) before the 26 is added. `se()` reaches i32::MAX - 1, so `26 + v` wrapped to a QP inside 0..=51 |
| 10 | `h264/pps.rs:92` | `pic_init_qs` (`26 + se()`) | stored, read by no one today | defect, closed in `f596c1a`, same function. Unused is not a reason to keep the overflow: the field is read from the stream and the sum is still made |
| 11 | `h264/pps.rs:89` | `weighted_bipred_idc` (`u(2)`) | compared `== 1` at `slice.rs:210` | bounded by construction: two bits |
| 12 | `h264/slice.rs:140` | `frame_num` (`u(sps.log2_max_frame_num)`) | `slice.rs:472` `prev_frame_num > h.frame_num`; `PocState` | checked at `sps.rs:145`: the bit count is 4..=16 before it is used as a width |
| 13 | `h264/slice.rs:159` | `pic_order_cnt_lsb` (`u(sps.log2_max_pic_order_cnt_lsb)`) | `slice.rs:454` `i32::try_from` | checked at `sps.rs:154` for the width, and at `slice.rs:454` for the conversion |
| 14 | `h264/slice.rs:195` | `num_ref_idx_l0_active` (`ue()` + 1) | `slice.rs:346` `Vec::with_capacity(l0)`, before the first weight bit is read | defect, closed in `ca7b092` |
| 15 | `h264/slice.rs:197` | `num_ref_idx_l1_active` | `slice.rs:350` | defect, closed in `ca7b092` |
| 16 | `h264/slice.rs:161` | `delta_pic_order_cnt_bottom` (`se()`) | `slice.rs:468` `top + h.delta_pic_order_cnt_bottom` | defect, closed in `210efe8`: the sum is `checked_add`, and a stream whose bottom field does not fit a count is refused with the field named |
| 17 | `h264/slice.rs:225` | `slice_qp_delta` (`se()`) | `decode.rs:127`, `:186` `pic_init_qp + slice_qp_delta`; `reconstruct.rs:524` | defect, closed in `23767ad`: the field is refused outside -26..=25 where it is read |
| 18 | `h264/slice.rs:241` | `slice_alpha_c0_offset_div2`, `slice_beta_offset_div2` (`se()`) | `deblock.rs:390` `params.alpha_c0_offset_div2 * 2`, then `clip3(0, 51, qp + offset)` into the 52-entry `ALPHA`/`BETA` tables | defect, closed in `8bc416e`: both refused outside -6..=6 where they are read, so the product is at most 12 |
| 19 | `h264/slice.rs:233` | `disable_deblocking_filter_idc` (`ue()`) | compared `> 2` at `:234` before any use | checked at `slice.rs:234` |
| 20 | `h264/slice.rs:318` | `luma_log2_weight_denom`, `chroma_log2_weight_denom` (`ue()`) | `slice.rs:344` `1i32 << luma_log2` | checked at `slice.rs:320` (refused above 7 before the shift) |
| 21 | `h264/slice.rs:346` | `l0 as usize` in `Vec::with_capacity` | the allocation itself | defect, closed in `ca7b092` at the read, which is the only site that can bound it |
| 22 | `h264/slice.rs:447` | `1u32 << sps.log2_max_frame_num` | shift | checked at `sps.rs:145` (4..=16) |
| 23 | `h264/slice.rs:450` | `1i32 << sps.log2_max_pic_order_cnt_lsb` | shift | checked at `sps.rs:154` (4..=16) |
| 24 | `h264/slice.rs:459` | `self.prev_msb + max_lsb`, `lsb - self.prev_lsb` | the POC it returns | defect, recorded: `prev_msb` accumulates one `max_lsb` per wrap, so the sum leaves i32 after 32768 wraps, which a crafted stream can reach with tiny slices. See section 6, row 5 |
| 25 | `h264/slice.rs:482` | `2 * (frame_num_offset as i32 + frame_num)` | the POC it returns | defect, recorded: `prev_frame_num_offset` accumulates across pictures and is cast to i32 at `:482` with no bound. Same row as 24 |
| 26 | `h264/slice.rs:424` | `ops.len() > 66` for the memory-management operations | the `Vec` it pushes into | checked at `slice.rs:424`, after each push and before the next read |
| 27 | `h264/cavlc.rs:89` | `1i64 << (level_prefix - 3)` | shift | checked at `cavlc.rs:140` (`level_prefix` refused above 32, so the shift is at most 29) |
| 28 | `h264/cavlc.rs:85` | `<< *suffix_length` | shift | bounded by construction: `suffix_length` starts at 0 or 1 and is only raised while `< 6` (`cavlc.rs:160`) |
| 29 | `h264/cavlc.rs:114` | `total_coeff` from the coefficient table | `.take(total_coeff)`, `out.coeffs[i]` | checked at `cavlc.rs:118` (refused above the block's capacity) |
| 30 | `h264/cavlc.rs:200` | `total_zeros` from the table | `zeros_left`, the run loop | checked at `cavlc.rs:200` (cannot exceed the coefficients left) |
| 31 | `h264/cavlc.rs:233` | `coeff_num` | `out.coeffs[at]` | checked at `cavlc.rs:237`, and the conversion after it is `try_from` |
| 32 | `h264/dpb.rs:38` | `log2_max_frame_num` into `1i64 <<` | shift in the constructor | bounded by construction: the one caller passes `sps.log2_max_frame_num`, which `sps.rs:145` refuses outside 4..=16 |
| 33 | `h264/dpb.rs:135` | `max_long_term_frame_idx_plus1` (`ue()`) | `- 1` into `max_long_term_index` | checked at `dpb.rs:135` (`i32::try_from` before the subtraction) |
| 34 | `h264/dpb.rs:165` | `long_term_frame_idx` (`ue()`) | `Some(idx)` on a picture, compared to `max_long_term_index` | checked at `dpb.rs:165` (refused at or above 16) |
| 35 | `h264/dpb.rs:169` | `max_refs` (SPS `max_num_ref_frames`, `ue()`) | `refs < self.max_refs` in `sliding_window` | bounded by construction for this class: a large value makes the window *keep* more pictures, and the count of pictures is bounded by the input. It is a memory-ceiling question, not an overflow one |
| 36 | `h264/decode.rs:127` | `pic_init_qp + header.slice_qp_delta` | `mb_qp` | defect, closed in `23767ad`: both addends are bounded now (rows 9 and 17), so the sum is at most 76 |
| 37 | `h264/reconstruct.rs:524` | `(base + delta + 52).rem_euclid(52)` | the QP every macroblock uses | defect, closed in `23767ad`: the sum is made in i64 and the remainder converted back with `try_from` |
| 38 | `h264/decode.rs:101` | `width_mbs * height_mbs` | `vec![0i32; total_mbs]` at `:103`, `reconstruct::Counts::new` at `:110` | defect, closed in `af128df`: the grid is refused before the product is used to allocate |

## 2. HEVC parameter sets and slice headers

| # | site | value | used at | verdict |
| --- | --- | --- | --- | --- |
| 39 | `hevc/sps.rs:385` | `bit_depth_luma` (`ue()` + 8) | `1 << (bit_depth - 5)`; `check_supported` | defect, closed in `f0d798f`: the field is compared (0..=8) before the eight is added |
| 40 | `hevc/sps.rs:386` | `bit_depth_chroma` (`ue()` + 8) | same | defect, closed in `f0d798f` |
| 41 | `hevc/sps.rs:387` | `log2_max_poc_lsb` (`ue()` + 4) | `slice.rs:128`, `slice.rs:169` bit counts; `sps.rs:485` bit count | defect, closed in `f0d798f` |
| 42 | `hevc/sps.rs:405` | `log2_min_cb_size` (`ue()` + 3) | `log2_ctb_size` below; `ctu.rs:30` | defect, closed in `f0d798f` |
| 43 | `hevc/sps.rs:415` | `log2_min_tb_size` (`ue()` + 2) | `1usize << log2_size` in `residual.rs:263` | defect, closed in `f0d798f` |
| 44 | `hevc/sps.rs:434` | `log2_min_pcm_cb_size` (`ue()` + 3) | compared to `log2_ctb_size` at `:435` | defect, closed in `f0d798f` |
| 45 | `hevc/sps.rs:411` | `log2_ctb_size = log2_min_cb_size + diff` | `1 << ctb_size()` at `sps.rs:302`; `slice.rs:110`; `ctu.rs:101` | bounded by construction after rows 42 and 45: the minimum is 3..=6 and `diff` is refused above 3 at `sps.rs:409`, so the sum is at most 9 and cannot overflow |
| 46 | `hevc/sps.rs:425` | `log2_max_tb_size = log2_min_tb_size + tb_diff` | transform sizes | bounded by construction: 2..=5 plus `tb_diff` at most 3 (`sps.rs:423`) |
| 47 | `hevc/sps.rs:437` | `pcm_diff` (`ue()`) | `log2_max_pcm_cb_size` | checked at `sps.rs:436` (refused above 3) |
| 48 | `hevc/sps.rs:152` | `delta_s0` (`ue()` + 1) | sorted and stored | bounded by construction: `ue()` is at most `u32::MAX - 1`, so `+ 1` reaches `u32::MAX` and no further |
| 49 | `hevc/sps.rs:156` | `delta_s1` (`ue()` + 1) | same | same as 48 |
| 50 | `hevc/sps.rs:147` | `num_negative + num_positive` | the two loops that read the deltas | checked at `sps.rs:147` (refused above 16). The sum itself cannot overflow: both are `ue()` values converted to `usize` on a 64-bit target |
| 51 | `hevc/sps.rs:458` | `num_short_term_ref_pic_sets` (`ue()`) | the loop that parses each set | checked at `sps.rs:457` (refused above 64) |
| 52 | `hevc/sps.rs:478` | `num_long_term_ref_pics` (`ue()`) | loop count; `b.u(s.log2_max_poc_lsb)` | bounded by construction for the loop (each iteration reads bits, so the reader runs out first), and the bit count is row 41 |
| 53 | `hevc/sps.rs:35` | `max_sub_layers_minus1` | `sub_profile[i]` over `[bool; 8]` | checked at `sps.rs:352` (refused above 6) |
| 54 | `hevc/pps.rs:59` | `num_ref_idx_l0_default_active` (`ue()` + 1) | `slice.rs:80`, then `slice.rs:199` `l0 + l1` | bounded by construction for the addition (`ue()` + 1 reaches `u32::MAX`); the value itself is unbounded, and row 57 is where that shows |
| 55 | `hevc/pps.rs:60` | `num_ref_idx_l1_default_active` | same | same as 54 |
| 56 | `hevc/pps.rs:77` | tile columns (`ue()` + 1) | loop counts at `:91`, and the refusal at `:79` | checked at `pps.rs:79`; the addition is `saturating_add`, so the count is at most `u32::MAX` and the comparison sees it |
| 57 | `hevc/pps.rs:78` | tile rows (`ue()` + 1) | loop counts at `:94`, refusal at `:84` | checked at `pps.rs:84`, `saturating_add` as above |
| 58 | `hevc/pps.rs:119` | `log2_parallel_merge_level` (`ue()` + 2) | stored, read by no one today | defect, closed in `9f3dd90`: the field is compared (0..=2) before the two is added |
| 59 | `hevc/slice.rs:110` | `sps.width + sps.ctb_size() - 1`, and the product of two such quotients | `b.u(bits)` at `:113` | defect, recorded: `width` is a `ue()` refused only when zero, and the addition is made before the one line later that returns "not supported". A debug build panics on a stream it would otherwise refuse. See section 6, row 6 |
| 60 | `hevc/slice.rs:128` | `sps.log2_max_poc_lsb` as a bit count | `b.u()` | checked at `sps.rs:387` (4..=16) |
| 61 | `hevc/slice.rs:139` | `idx` into `sps.short_term_rps` | `.get(idx)` | bounded by construction: `.get` answers `None` |
| 62 | `hevc/slice.rs:188` | `num_ref_idx_l0_active` (`ue()` + 1) | `slice.rs:199` `l0 + l1`, `:219` comparisons | bounded by construction for the addition; the sum at `:199` is not (row 64) |
| 63 | `hevc/slice.rs:190` | `num_ref_idx_l1_active` | same | same as 62 |
| 64 | `hevc/slice.rs:199` | `num_ref_idx_l0_active + num_ref_idx_l1_active` | compared `> 0` at `:203` | defect, closed in `6428b9e`: `saturating_add`, because the only use is `> 0`. A spec range on the two counts is its own commit (HEVC 7.4.7.1 bounds them by lists this decoder does not build) |
| 65 | `hevc/slice.rs:256` | `offset_len` (`ue()` + 1) | `b.u(offset_len)` at `:258` | bounded by construction: `u()` refuses a width above 32 |
| 66 | `hevc/slice.rs:254` | `num_entry_point_offsets` (`ue()`) | loop count at `:257` | bounded by construction: every iteration reads at least one bit, so the reader refuses before the loop is long |
| 67 | `hevc/slice.rs:264` | `len` of the header extension | loop count at `:267` | checked at `slice.rs:264` (refused above 1024) |
| 68 | `hevc/slice.rs:220` | `collocated_ref_idx` (`ue()`) | an index into a reference list | defect, recorded: the spec bounds it by the active reference count and nothing here does. It is read only when `num_ref_idx_*_active > 1` and used as a list index downstream. See section 6, row 8 |
| 69 | `hevc/frame.rs:12` | `width * height` in `vec![0; ..]` | the plane allocation | defect, latent: nothing bounds either side, and no caller in the tree reaches it. See row 87 and section 9 |
| 87 | `hevc/ctu.rs:71`, `:72` | `grid_w * grid_h` where `grid_w = cfg.width.div_ceil(4)`, and the same for the height | `vec![0; grid_w * grid_h]` and `vec![u8::MAX; grid_w * grid_h]` | defect, latent: `Walk::new` has one caller, `ctu::decode_i_picture` (`ctu.rs:634`), and no file in `crates/`, `src/` or `tests/` calls it. See section 9 |
| 88 | `src/tiff_read.rs:246` | `samples` (`SamplesPerPixel`, a `LONG` field, so up to u32::MAX) | `tiff_read.rs:607` `row_samples = width * samples`, `:608` `row_bytes = row_samples * bits`, `:624` `Vec::with_capacity(row_bytes * height)` | defect, recorded: `samples == 0` is refused at `:252` and nothing bounds it above. `bits` **is** bounded (`:265` refuses anything outside 1, 2, 4, 8 and 16), so the proposer's claim about `bits` is wrong. The only thing that bounds `samples` is the row check at `:551-562`, which computes the row in u64 and refuses a row the file cannot supply, and that check is inside `if let Some(expansion) = max_expansion(compression)`, which answers `None` for compression 2, 3, 4, 6, 7 and anything unknown (`:364-372`). A file with compression 2, width 80,000,000 and height 1 passes `check_pixels`, skips the row check, and reaches `with_capacity` with 6.9e17 bytes: the product fits usize, so it is not an overflow, it is an allocation the header chose. See section 6, row 10 |

## 3. Containers

| # | site | value | used at | verdict |
| --- | --- | --- | --- | --- |
| 70 | `mp4.rs:175` | `stsz` sample `count` | `Vec::with_capacity(count)` at `:176`, `sizes.resize` at `:180` | checked at `mp4.rs:178` (a fixed size needs `count <= file bytes`; a variable one needs `count <= (end - base) / 4`) |
| 71 | `mp4.rs:190` | `stco`/`co64` chunk count | `with_capacity(nchunks)` at `:197` | checked at `mp4.rs:193` (`nchunks <= (len - base) / entry`) |
| 72 | `mp4.rs:204` | `stsc` entry count | `with_capacity(nent)` at `:209` | checked at `mp4.rs:205` (`nent <= (len - base) / 12`) |
| 73 | `mp4.rs:215` | `count` again, for the packet table | `with_capacity(count)` | checked: the same count as row 70 |
| 74 | `mp4.rs:312` | `total_bytes()` of a track | `with_capacity(total as usize)` at `:320` | checked at `mp4.rs:313` (refused when the sum exceeds the file's length) |
| 75 | `mp4.rs:605` | `trun` sample count | `with_capacity(count)` at `:617` | checked at `mp4.rs:606` (refused above 5,000,000) |
| 76 | `mkv.rs:171` | lacing count `d[p] + 1` | `resize(n - 1, ..)`, `with_capacity(n)` | bounded by construction: one byte, so 1..=256 |
| 77 | `mkv.rs:207` | `sizes.iter().sum::<usize>()` over up to 255 EBML lacing sizes | `q + used > end`, the truncation branch | defect, recorded: each size can be a 56-bit vint value, so 255 of them overflow `usize` in the sum before the comparison that is supposed to refuse the block. See section 6, row 9 |
| 78 | `mkv.rs:397` | `total` of a track's frames | `with_capacity(total as usize)` at `:400` | checked at `mkv.rs:398` (refused when the sum exceeds the file's length) |
| 79 | `avi.rs:241` | `media.len()` | `with_capacity(media.len())` | bounded by construction: `media` is one entry per chunk the file's own structure walked |
| 80 | `avi.rs:359` | `ch.body.len() / 16` | `with_capacity` for the index | bounded by construction: the chunk's length in this file |
| 81 | `mpegts.rs:547`, `:593` | `streams.len()` | `vec![None; streams.len()]` | bounded by construction: one entry per program stream the tables named inside the packets read so far |

## 4. Images and documents

| # | site | value | used at | verdict |
| --- | --- | --- | --- | --- |
| 82 | `src/webp/lossless.rs:28` | `width` (`read(14)` + 1) | the pixel ceiling at `:37`, then `stream()` | bounded by construction: fourteen bits, so at most 16384 |
| 83 | `src/webp/lossless.rs:29` | `height` (`read(14)` + 1) | same | same as 82 |
| 84 | `src/webp/lossless.rs:54` | `pixels.len() * 4` | `with_capacity` for the RGBA buffer | checked at `webp/lossless.rs:37` (`MAX_PIXELS`, 80,000,000, refused before `stream` allocates) |
| 85 | `src/webp/lossless.rs:88`, `:199` | `size_bits` (`read(3)` + 2) | shift widths in the Huffman reader | bounded by construction: three bits, so 2..=9 |
| 86 | `src/webp/lossless.rs:284` | `count` (`read(4)` + 4) | `1 << count`, the code-count ceiling | bounded by construction: four bits, so 4..=19 |

The rest of this area is unswept, as section "Coverage" says. `stream_scan`'s own
note applies: it reads `ue()`, `se()`, `.u(` and `.bits(`, so a reader that pulls
a length out of a byte slice with `u32be(d, p)` is invisible to it.

## 5. The five patches

Each was made by removing the guard and watching its test go red, then restoring
it. The command and its output are in the commit body.

| commit | site | what the guard is | the test, red with the guard removed |
| --- | --- | --- | --- |
| `ceae70f` | rows 1, 2 | the `log2_*_minus4` field is compared against 12 before the four is added | `h264_sps_bounds::a_log2_max_frame_num_whose_sum_overflows_is_refused` panics inside `sps.rs` |
| `f596c1a` | rows 9, 10 | `pic_init_qp_minus26` and `pic_init_qs_minus26` are compared against -26..=25 before the 26 is added | `h264_pps_qp_and_ref_idx::a_pic_init_qp_past_the_spec_range_is_refused` panics inside `pps.rs` |
| `ca7b092` | rows 7, 8, 14, 15, 21 | the `*_minus1` reference count is compared against 31 before the one is added, at both places it is read | `h264_pps_qp_and_ref_idx::a_reference_count_past_thirty_two_is_refused` fails: the set parses |
| `f0d798f` | rows 39 to 44 | six HEVC SPS fields are compared against their own maximum before the constant is added | `hevc_sps_field_bounds::*` panics inside `sps.rs` |
| `9f3dd90` | row 58 | `log2_parallel_merge_level_minus2` is compared against 2 before the two is added | `hevc_pps_tile_limits::a_merge_level_past_the_spec_range_is_refused` fails: the set parses |

## 6. Defects recorded and not patched this round

Each of these is a verdict of `defect` in the tables above, with the fix the row
names. They are one commit each and they need tests that build a slice header or
a decode call rather than a parameter set, which is the next round's work. Listing
them here is the point of the ledger: a defect with a row and no patch is visible,
and a defect with neither is not.

| # | site | the fix |
| --- | --- | --- |
| 1 | rows 4, 5, 38 | **closed in `af128df`**: the ceiling is asked about the grid before the allocations. A stream with a 2048x2048 grid and a crop that leaves 2x32768 pixels is refused, and with the guard removed the same stream reaches "the slices of this intra picture cover 0 of 4194304 macroblocks" |
| 2 | row 16 | **closed in `210efe8`**: `checked_add` on the sum, since the spec gives the field no range of its own to check |
| 3 | rows 17, 36, 37 | **closed in `23767ad`**: `slice_qp_delta` refused outside -26..=25, and `mb_qp` sums in i64. The macroblock delta still has no range of its own; the sum is safe for it, a range is its own commit |
| 4 | row 18 | **closed in `8bc416e`**: both refused outside -6..=6 at the read |
| 5 | rows 24, 25 | the POC accumulators (`prev_msb`, `prev_frame_num_offset`) are the only unbounded state in the header path; the sum and the cast need to be made in a width that holds the worst case, or refused |
| 6 | row 59 | `sps.width + sps.ctb_size() - 1` in `hevc/slice.rs:110` made with `checked_add`, or the whole branch moved below the refusal it returns |
| 7 | row 64 | **closed in `6428b9e`**: `saturating_add` |
| 8 | row 68 | `collocated_ref_idx` refused at or above the active reference count it indexes |
| 9 | row 77 | `sizes.iter().sum::<usize>()` in `mkv.rs:207` summed with `checked_add`, refusing the block rather than wrapping into the comparison |
| 10 | row 88 | a bound on `SamplesPerPixel` where it is read, beside the `samples == 0` refusal at `tiff_read.rs:252`, and the row check asked for every compression rather than only the ones `max_expansion` knows. Not patched on the instruction that a proof is being built on this site and has to land with the fix |

## What a row is not

A row says what a value can be and where it goes. It does not say the reader
refuses the file at the right moment for the user, and it does not say a value
that passes its check produces the right picture: rows 12 and 13 are bit counts
that are correct and a POC that is not, and that is a different sweep.

## 7. The allocation class, on its own

The same class read by what it costs: an allocation whose size comes off the
stream. `with_capacity`, `vec![_; n]` and `resize` are the three shapes in the
readers (`reserve` appears in the writers and in `src/util.rs`, in none of the
readers). What matters here is not a wrong number in a register, it is a number the
sender chooses that decides how much memory the reader asks the system for before
it has read a payload byte.

| row | site | the allocation | what bounds it today |
| --- | --- | --- | --- |
| 4, 5, 38 | `h264/sps.rs:170`, `h264/decode.rs:101` | `vec![0i32; width_mbs * height_mbs]` | the grid, through `picture_guard` on `width_mbs * 16` (`af128df`) |
| 7, 8, 14, 15, 21 | `h264/slice.rs:346` | `Vec::with_capacity(l0)` | the reference count, refused above 32 at the read (`ca7b092`) |
| 70, 73 | `mp4.rs:176`, `:215` | `Vec::with_capacity(count)` | `count <= file bytes` or `count <= (end - base) / 4` (`mp4.rs:178`) |
| 71 | `mp4.rs:197` | `Vec::with_capacity(nchunks)` | `nchunks <= (len - base) / entry` (`mp4.rs:193`) |
| 72 | `mp4.rs:209` | `Vec::with_capacity(nent)` | `nent <= (len - base) / 12` (`mp4.rs:205`) |
| 74 | `mp4.rs:320` | `Vec::with_capacity(total)` | the sample sizes sum to no more than the file (`mp4.rs:313`) |
| 75 | `mp4.rs:617` | `Vec::with_capacity(count)` | 5,000,000 (`mp4.rs:606`) |
| 76 | `mkv.rs:173`, `:189`, `:223` | `with_capacity(n)`, `resize(n - 1, ..)` | one byte, so 1..=256 |
| 77 | `mkv.rs:207` | the sum that decides the block is refused | nothing: 255 values of up to 56 bits overflow the sum (defect, section 6 row 9) |
| 78 | `mkv.rs:400` | `Vec::with_capacity(total)` | the frame sizes sum to no more than the file (`mkv.rs:398`) |
| 79, 80 | `avi.rs:241`, `:359` | `with_capacity(media.len())`, `with_capacity(body.len() / 16)` | the file's own structure, walked |
| 81 | `mpegts.rs:547`, `:593` | `vec![None; streams.len()]` | one entry per program stream named in the packets read |
| 84 | `src/webp/lossless.rs:54` | `with_capacity(pixels.len() * 4)` | `MAX_PIXELS` before `stream` allocates (`:37`) |

Two of the thirteen are defects. The rest are bounded by something that is not a
ceiling of its own: a comparison against the length of the file the number came
from. That is the right bound for a container, because a sample table cannot
describe more bytes than the file holds, and it is why the same shape is a defect
in a parameter set, where there is no file length to compare against.

## 8. Open items, for the tracker

Two things this sweep leaves open. They are work items, not conclusions to be
drawn from an absence of rows:

1. **The unswept readers.** `crates/sigha-codecs/src/media/audio/` (29 files),
   `crates/sigha-codecs/src/media/image/{jpeg,jxl}/`, the containers
   `mpegts.rs`, `flv.rs`, `mpegts_mux.rs`, `avi_mux.rs`, and the document and
   image readers under `src/` and `crates/sigha-formats/src/` (`pdf.rs`,
   `pdf_text.rs`, `zip.rs`, `docx.rs`, `xlsx.rs`, `jpeg_read.rs`, the
   `png`/`gif`/`bmp`/`tiff` readers). Read line by line in the order this sweep
   used, with a row and a verdict each, before anyone says the readers are swept.
2. **`stream_scan` cannot see a byte-slice reader.** Its readers are `ue()`,
   `se()`, `.u(` and `.bits(`, so every container and document parser that pulls a
   length out of a byte slice with `u32be(d, p)` or `vint(d, p, ..)` is invisible
   to it, and its `0 rows` for `crates/sigha-codecs/src/media/container` is a
   statement about the scanner, not about those files. Either it learns the
   byte-slice readers this tree uses, or the sweep is a hand's work with the scan
   as a lead and the number it prints is never quoted as coverage.
3. **The HEVC decoder's wiring, with the guards it owes.** `ctu::decode_i_picture`
   has no caller, `Sps::check_supported` and `Pps::check_supported` have no caller,
   and `picture_guard` is not asked on any hevc path. The two unbounded
   allocations (`hevc/frame.rs:12`, `hevc/ctu.rs:71`) are latent until the first
   commit that decodes an HEVC picture, and that commit owes the four guards
   section 9 lists.

## 9. What is reachable today, and what is latent

`hevc/frame.rs:12` and `hevc/ctu.rs:71` are the two allocations in the tree whose
size nothing bounds, and neither is reachable: **the HEVC picture decoder is not
wired into any decode path.** Measured on this tree, by name:

| what | who calls it |
| --- | --- |
| `hevc::probe` (`hevc/mod.rs:24`) | `tests/harness/src/bin/fuzz.rs:705`, the fuzz harness. It parses SPS and PPS and counts NAL units; it decodes no picture |
| `hevc::ctu::decode_i_picture` (`ctu.rs:634`) | no caller in `crates/`, `src/` or `tests/` |
| `hevc::frame::Frame::new` / `Plane::new` | `hevc/frame.rs` itself (`Frame::new`, `cropped`) and `ctu.rs`. Nothing outside the module |
| `Sps::check_supported` (`hevc/sps.rs:473`), `Pps::check_supported` (`hevc/pps.rs:130`) | no caller. The h264 twins are called from `h264/p_slice.rs:274`; these two have no call site at all |
| `video::source::picture_guard`, `decoded_size_guard` | `video/source.rs` only, for the h264 and mpeg4 paths. No hevc path calls either |
| `src/sniff.rs:195`, `:270` and `src/matrix.rs:218` | the format is recognised and named: a user can open an HEVC file and be told it is one. Nothing decodes it |

So the reachable HEVC surface today is the two parameter-set parsers, through
`probe`, and those are the two this series bounded (`f0d798f`, `9f3dd90`). The two
allocations are latent, which is not the same as closed: a defect that ships the
day the decoder is wired is a defect with a fuse on it, and the fuse is one commit
long.

**What the first wiring commit owes**, so the fuse is not lit: call
`Sps::check_supported` and `Pps::check_supported` (both exist and neither runs),
ask `video::source::picture_guard(sps.width, sps.height)` before `Frame::new`, and
ask the same rule about the CTB grid - `ctb_size() * ceil(width / ctb_size())` by
the same for the height - before `Walk::new` allocates `grid_w * grid_h` twice.
`log2_ctb_size` is bounded to 4..=6 by `check_supported` and by nothing else, so
`1 << log2_ctb_size` in `ctu.rs:101` is the third thing that arrives with the
wiring.

This is recorded as open item 3 in section 8 rather than fixed here, on the
instruction that a latent defect is not patched before its reachability is known:
patching `Plane::new` to refuse would change a function whose contract no caller
has stated yet, and the wiring commit is where that contract gets written.
