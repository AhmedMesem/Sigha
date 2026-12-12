# A guard that can say OK while it cannot see what it judges

One family, swept over the whole tree at `1195481`. Each entry is a place where
a check answers from something other than the thing it is checking: a prefix, a
set, a line number, a swallowed error, a stream it never decoded, a counter
nobody reads.

Ordered by what the person gets: wrong output or a short result first, a
swallowed message after.

## The list

| # | site | what silently becomes |
| --- | --- | --- |
| 1 | `crates/sigha-formats/src/pdf.rs:1415` | a stream with no `/Filter` that begins with a zlib header is tentatively inflated; when that fails the error is dropped and the **raw compressed bytes are returned as the decoded content**. Measured: `fixtures/guard/no-filter-bad-zlib.pdf` puts readable operators after the bad header and the reader extracts `LEAKED` out of the compressed bytes |
| 2 | `crates/sigha-formats/src/pdf.rs:1439` | `ascii_hex` returns `Vec<u8>`, not `Result`: malformed hex yields the bytes it managed to read, and the caller cannot tell |
| 3 | `crates/sigha-formats/src/pdf_text.rs:1765` (also `:424`, `:579`, `:2368`) | `let Ok(bytes) = decode_stream(..) else { return }`: a font stream that fails, including one past `MAX_STREAM`, leaves the font with no mapping and the page still reads. Measured: `fixtures/guard/font-stream-past-the-cap.pdf` prints `REAL TEXT` and names neither the font nor the stream |
| 4 | `crates/sigha-formats/src/pdf.rs:583`, `:597` | `adler_bad` and `unfiltered_flate` are incremented and read nowhere in the tree |
| 5 | nine guards, no call site | `is_cff_sfnt` (`sigha-text/src/font.rs:760`), `is_vcl` (`sigha-codecs/src/media/video/hevc/nal.rs:63`), `is_mono`/`is_stereo` (`sigha-base/src/audio.rs:82,86`), `is_non_blocking` (`lawha/src/gfx_backend.rs:21`), `is_configured` (`lawha/src/wl_win.rs:566`), `is_edited` (`sigha-formats/src/edit/model.rs:403`), `is_finished` (`lawha/src/work.rs:38`), `is_default` (`src/vt/mod.rs:61`), `is_progressive` (`src/jpeg_read.rs:249`, while the decoder does handle progressive at `:536`) |
| 6 | `crates/lawha/src/demo.rs:706` | `Ok(None) | Err(_) => Preview::Empty`: a preview that failed is an empty page in the window |
| 7 | `crates/lawha/src/fs_tree.rs:74` | `Err(_) => return`: the file tree stops halfway and the user sees a short list as the whole one |
| 8 | `crates/lawha/src/settings.rs:35` | `Err(_) => Settings::default()`: settings that failed to load are the defaults, silently |
| 9 | `crates/sigha-formats/src/pdf_text.rs:1116` | `Err(_) => out.push(Tok::Op(text))`: a number that does not parse becomes an operator |
| 10 | `crates/xtask/src/laws.rs:741` | the catch-all law classifies an arm's body by its **first twelve characters**: an `Err(` past character twelve is not seen, and the arm is recorded as one that answers `Ok` |
| 11 | `gates/laws/{readers,limits-classes}.txt` | `readers`' 58 rows are keyed `file:line`, so a shift kills them in silence. `limits-classes` was the worse case - 106 rows keyed by the code's own text with nothing reading them, and 15 of them naming code the tree no longer had - until 12 December: the 15 were re-keyed to the sites that replaced them, and `cargo xtask laws --check` now resolves all 114 rows against the limits walk and refuses a row that names no site. It also owns the class the limits list used to carry, so the two files cannot disagree about one site. What is left of the class is not this row: a guard written as a `let` is invisible to the walk, which is why 2 rows are marked `off-walk` and pinned. `catchall`'s 120 and `lzw`'s 3 were the largest blocks of the first kind; since 12 December those two, and `halfmb` and `kinds`, are declared at the site, and one comment inserted above a `match` no longer makes two rows dead |
| 12 | `crates/xtask/src/laws.rs:1522-1527` | `check_one` compares `HashSet`s, so a row written twice, or a dead row that repeats a live one, cannot be seen |
| 13 | `crates/xtask/src/prove.rs:395` | `/tmp/prove-intent.txt` is the only protection; a `SIGKILL` mid-mutation leaves the file moved |

Closed before this sweep: `gate_tree()` returned the committed tree, so a dirty
tree reused a clean run's records (`crates/xtask/src/gates.rs`, fixed at
`1195481`).

## What the limits record actually covered

Measured on 12 December, from `cargo xtask laws --sites limits` rather than from
the list: the walk finds 606 limit sites, the record covered 120 of them, and 486
had nothing at all. The number that matters is the last column, because it is the
part nobody could see: a site with no row is not a row the gate can complain
about.

    crate                  sites   rows   decl   no record
    sigha-codecs             173     17      0         156
    src (the app crate)      126     47      0          79
    sigha-formats             89     11      0          78
    sigha-base                48     11      0          37
    sigha-text                41      7      0          34
    sigha-net                 39      0      0          39
    lawha                     31     10      0          21
    sigha-scene               16      0      0          16
    burhan                    14      5      0           9
    sigha-squashfs             9      0      9           0
    sigha-limits               6      2      0           4
    sigha-draw                 4      0      0           4
    sigha-inflate              4      1      0           3
    sigha-kinds                3      0      0           3
    sigha-ipc                  2      0      0           2
    sigha-raster               1      0      0           1
    TOTAL                    606    111      9         486

The `decl` column is the count when the table was taken, and it grows as crates are
migrated; the walk's own output is the current number.

Two footnotes: two of the 111 rows name no site (the `off-walk` pair), so 109 rows
cover a site, and the class count is 494 rather than 492. And six crates had no
record at all - `sigha-net`, `sigha-scene`, `sigha-draw`, `sigha-kinds`,
`sigha-ipc`, `sigha-raster` - which is 65 sites between them.

A site marked `unclassified` in its declaration is **recorded**: the walk found it,
a person has not read it, and it has a place to be read. A site with no
declaration is **not recorded**. Those are different states, and telling them
apart is the whole gain of moving the class to the site - the gate's own count
does not fall much when the move finishes, because most sites were never
classified. What changes is that 486 invisible sites become 486 places with a line
to read.

### Sites a declaration cannot sit above, because the limit is the match guard

A limit site's record now sits beside the code, as the statement above the site.
Eleven sites have no such statement: the comparison is a match arm's guard, and the
arm's body is an expression, so there is nowhere to put a line without changing what
the arm says.

    crates/sigha-base/src/escape.rs:20        c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push(' '),
    crates/sigha-base/src/json.rs:38          Value::Num(n) if *n >= 0.0 && n.fract() == 0.0 && *n < 9e15 => Some(*n as usize),
    crates/sigha-base/src/json.rs:215         c if c < 0x20 => return self.err("control character in string"),
    crates/sigha-draw/src/draw/dxf.rs:839     Some(v) if v >= 0 => LineWeight::Stated(v as f32 / 100.0),
    crates/sigha-draw/src/draw/dxf.rs:926     Some(c) if c < 0 => Color::Index(c.unsigned_abs().min(255) as u8),
    crates/sigha-formats/src/sniff.rs:285     0b00 if second & 0xf0 == 0xf0 && (third >> 2) & 0x0f < 13 => Some(Kind::Aac),
    crates/sigha-scene/src/mesh/gltf.rs:688   c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
    crates/lawha/src/draw_export.rs:461       Some(mm) if per_metre > 0.0 => (mm as f64 / 1000.0 * per_metre * scale).max(floor),
    src/rtf_write.rs:191                      c if (c as u32) < 0x80 => out.push(c),
    src/util.rs:763                           c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push(' '),
    src/vt/parse.rs:397                       c if (c as u32) < 0x20 || c == '\u{7f}' => self.control(c),

These keep their rows in `gates/laws/limits.txt` and get no declaration. That is
not a silence and not a debt without a name: the row is the record, the row is
`file:line`, and a row whose line moves is `dead` and fails the gate - so the drift
this whole change is about is already caught for these eleven by the check that
existed before it.

**Two guard arms are not in that list, because their body is a block:**

    crates/sigha-ipc/src/json.rs:86           c if (c as u32) < 0x20 => {
    src/vt/mod.rs:339                         c if (c as u32) < 0x20 || (c as u32) == 0x7f => {

A block has room for a statement, and the declaration goes in as its first line;
the walk still sees the guard, because the guard is untouched. The ipc one has
carried its class since that crate was migrated. It is one record, not two: move
the declaration off the first line of the block and the gate says it is not the
statement above a site this law finds.

The count was taken from the walk, not from reading the file: 607 sites from
`cargo xtask laws --sites limits`, each one's own line read for a `pattern if cond
=>` shape. 13 came back; 2 are the block-bodied pair above, leaving 11.

### The 69 sites a line cannot be written above, split by why

Two shapes, and neither takes a declaration at the site. Counted the same way as the
eleven: 607 sites from `cargo xtask laws --sites limits`, then each site's own line
read - a line that begins with `.`, `?`, `,`, `&&`, `||`, `+` or `*` is the tail of an
expression whose statement starts above it, and a line carrying `=>` whose arm does not
end in `{` is a match arm with an expression body.

**48 continuation lines.** The limit is the tail of a `checked_*` chain, so the line
above it is the middle of the same expression and there is no statement to sit above.
Nothing can be done here without rewriting the expression, which is not this change's
work:

    crates/burhan/src/bounds.rs:45    .checked_add(b_top)
    crates/burhan/src/bounds.rs:66    .checked_mul(b_top)
    crates/burhan/src/bounds.rs:104   .checked_shl(u32::try_from(exp_top).map_err(|_| Error::Numeral("shift_fits_from: exponent too la
    crates/burhan/src/pow.rs:132   .checked_mul(a)
    crates/sigha-base/src/buf.rs:30    .checked_add(n)
    crates/sigha-base/src/lzw.rs:108   && entries.len() < 4096 - first as usize
    crates/sigha-base/src/pixel.rs:136   .checked_mul(self.width as usize)
    crates/sigha-base/src/pixel.rs:137   .and_then(|row| row.checked_add(x as usize))
    crates/sigha-base/src/pixel.rs:159   .and_then(|row| row.checked_mul(self.width as usize))?;
    crates/sigha-base/src/pixel.rs:199   .checked_mul(self.stride)
    crates/sigha-base/src/pixel.rs:200   .and_then(|row| row.checked_add(x as usize))?;
    crates/sigha-base/src/pixels.rs:109   * u64::from(h).saturating_mul(mid).checked_div(1 << 32).unwrap_or(0)
    crates/sigha-codecs/src/media/audio/wav.rs:70    && tf.saturating_mul((nch * bytes) as u64) + 60 > u32::MAX as u64 { return err("data too large f
    crates/sigha-codecs/src/media/video/h264/cabac.rs:137   && log.len() < 4096 {
    crates/sigha-codecs/src/media/video/hevc/ctu.rs:136   && log2_cb > self.cfg.log2_min_cb
    crates/sigha-codecs/src/media/video/hevc/ctu.rs:311   && log2_tb > self.cfg.log2_min_tb
    crates/sigha-codecs/src/ocr/gguf.rs:121   .checked_mul(d)
    crates/sigha-codecs/src/ocr/gguf.rs:314   .checked_add(t.offset)
    crates/sigha-codecs/src/ocr/gguf.rs:315   .and_then(|v| v.checked_add(n))
    crates/sigha-formats/src/docx_model.rs:329   *slot = slot.saturating_add(u32::try_from(lines).unwrap_or(u32::MAX));
    crates/sigha-formats/src/elf.rs:268   .checked_add(len)
    crates/sigha-formats/src/pdf.rs:1785  .checked_mul(85)
    crates/sigha-formats/src/pdf.rs:1786  .and_then(|a| a.checked_add(u32::from(c - b'!')))
    crates/sigha-formats/src/pdf.rs:1805  .and_then(|a| a.checked_add(84))
    crates/sigha-formats/src/pdf_text.rs:621   && code < 256
    crates/sigha-formats/src/pdf_text.rs:1916  && matches!(s.as_bytes().first(), Some(&b) if (b < 0x20 || b == 0x7F) && !matches!(b, b'\t' | b'
    crates/sigha-formats/src/zip_write.rs:117   .checked_add(30)
    crates/sigha-formats/src/zip_write.rs:118   .and_then(|n| n.checked_add(name_bytes.len()))
    crates/sigha-net/src/punycode.rs:186   .checked_mul(w)
    crates/sigha-net/src/punycode.rs:187   .and_then(|v| i.checked_add(v))
    crates/sigha-net/src/punycode.rs:201   .and_then(|v| n.checked_add(v))
    crates/sigha-scene/src/mesh/gltf.rs:199   .checked_mul(n)
    crates/sigha-scene/src/mesh/gltf.rs:200   .filter(|c| *c <= MAX_ZERO_ACCESSOR_ELEMS)
    crates/sigha-scene/src/mesh/gltf.rs:220   .checked_add(acc.get("byteOffset").and_then(|v| v.usize()).unwrap_or(0))
    crates/sigha-scene/src/mesh/gltf.rs:226   .checked_mul(count - 1)
    crates/sigha-scene/src/mesh/gltf.rs:227   .and_then(|x| x.checked_add(start))
    crates/sigha-scene/src/mesh/gltf.rs:228   .and_then(|x| x.checked_add(elem));
    src/font_layout.rs:935   .checked_mul(class2_count as usize)
    src/jbig2.rs:926   || (w as u64) * (h as u64) > crate::util::MAX_PIXELS
    src/pdf_raster.rs:2294  .checked_sub(1)
    src/pdf_raster.rs:2316  .filter(|n| *n <= MAX_RENDER_BYTES)
    src/pdf_text.rs:848   && code < 256 {
    src/repair.rs:231   && r#gen < 65536 {
    src/repair.rs:597   .checked_add(extra_len).needed()?
    src/repair.rs:598   .checked_add(compressed as usize).needed()?;
    src/sniff.rs:412   .filter(|c| **c < 0x09 || (**c > 0x0D && **c < 0x20))
    src/webp/lossy.rs:451   .checked_add(header.first_partition_size as usize)
    src/webp/lossy.rs:464   .checked_add(table)

**21 match arms with an expression body.** Above an arm there is another arm, and a
`law!` line between two arms is not Rust. These keep their rows:

    crates/burhan/src/kernel.rs:700   let r = match op { Op::Add => a.checked_add(c), Op::Mul => a.checked_mul(c) }
    crates/burhan/src/machine.rs:34    Expr::Add(a, b) => eval_math(a, env)?.checked_add(eval_math(b, env)?)?,
    crates/burhan/src/machine.rs:35    Expr::Mul(a, b) => eval_math(a, env)?.checked_mul(eval_math(b, env)?)?,
    crates/burhan/src/machine.rs:36    Expr::Succ(a) => eval_math(a, env)?.checked_add(1)?,
    crates/burhan/src/machine.rs:47    Expr::Add(a, b) => eval_u64(a, env)?.checked_add(eval_u64(b, env)?),
    crates/burhan/src/machine.rs:48    Expr::Mul(a, b) => eval_u64(a, env)?.checked_mul(eval_u64(b, env)?),
    crates/burhan/src/machine.rs:49    Expr::Succ(a) => eval_u64(a, env)?.checked_add(1),
    crates/burhan/src/machine.rs:81    Expr::Lit(v) => if *v <= MAX { Ok(()) } else { Err(CertError::BadLit(*v)) },
    crates/lawha/src/draw_export.rs:461   Some(mm) if per_metre > 0.0 => (mm as f64 / 1000.0 * per_metre * scale).max(floor),
    crates/sigha-base/src/escape.rs:20    c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push(' '),
    crates/sigha-base/src/json.rs:38    Value::Num(n) if *n >= 0.0 && n.fract() == 0.0 && *n < 9e15 => Some(*n as usize),
    crates/sigha-base/src/json.rs:215   c if c < 0x20 => return self.err("control character in string"),
    crates/sigha-codecs/src/media/video/color.rs:59    None => if height >= 720 { Matrix::Bt709 } else { Matrix::Bt601 },
    crates/sigha-draw/src/draw/dxf.rs:839   Some(v) if v >= 0 => LineWeight::Stated(v as f32 / 100.0),
    crates/sigha-draw/src/draw/dxf.rs:926   Some(c) if c < 0 => Color::Index(c.unsigned_abs().min(255) as u8),
    crates/sigha-formats/src/sniff.rs:285   0b00 if second & 0xf0 == 0xf0 && (third >> 2) & 0x0f < 13 => Some(Kind::Aac),
    crates/sigha-scene/src/mesh/gltf.rs:688   c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
    crates/sigha-text/src/cff.rs:300   Some(rel) => index(data, off.checked_add(rel)?)?.0,
    src/rtf_write.rs:191   c if (c as u32) < 0x80 => out.push(c),
    src/util.rs:763   c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push(' '),
    src/vt/parse.rs:397   c if (c as u32) < 0x20 || c == '\u{7f}' => self.control(c),

The rule the two shapes settle on: **the record adapts to the code; the code is not
reshaped to give the record a place.** So the 48 and the 21 keep their rows in
`gates/laws/limits.txt` and get no declaration, and the doc names them so that a known
class of site is not mistaken for an oversight.

Two arm-shaped sites are *not* in the 21, because their body is already a block and the
declaration goes in as its first statement without touching the arm - `sigha-ipc`'s
`json.rs:86`, which has carried its class since that crate was migrated, and
`src/vt/mod.rs:339`. A block that is already there is a statement position; a block
added to create one is the code being reshaped, and that is not done.

## The tenth shape

The nine shapes say a guard cannot see what it judges. A tenth says the guard
sees it, writes it down, and nothing carries it: **a counter or flag that is
written and never read**. `adler_bad`, `unfiltered_flate` (both above) and
`OcrOut::mean_conf` are three in one night. This one is the most reassuring to
read, because the code that computes the number is right there and looks like
coverage.

## The two files

`fixtures/guard/make.py` writes both, and says at the top what to run against
each one. Neither file is a test: they are the witness, so the claim can be
re-measured by somebody else.
