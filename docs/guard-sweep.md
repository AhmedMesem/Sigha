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
| 11 | `gates/laws/{castwrite,catchall,readers,lzw,limits-classes}.txt` | 347 rows keyed `file:line`: a shift kills them in silence |
| 12 | `crates/xtask/src/laws.rs:1522-1527` | `check_one` compares `HashSet`s, so a row written twice, or a dead row that repeats a live one, cannot be seen |
| 13 | `crates/xtask/src/prove.rs:395` | `/tmp/prove-intent.txt` is the only protection; a `SIGKILL` mid-mutation leaves the file moved |

Closed before this sweep: `gate_tree()` returned the committed tree, so a dirty
tree reused a clean run's records (`crates/xtask/src/gates.rs`, fixed at
`1195481`).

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
