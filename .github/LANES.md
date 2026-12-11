# The night's order

Rule 5 in `CONTRIBUTING.md` says a path has one owner at a time and that the
night's order is written down before the work starts. This is where it is
written: one row per lane, added before the lane starts and not edited after.
| night | lane | paths |
| --- | --- | --- |
| 2026-12-09 | README | `README.md`, `CONTRIBUTING.md`, `.github/LANES.md` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | notice | `NOTICE`, `crates/sigha-codecs/src/media/video/h264/cavlc_tables.rs`, `tests/data-table-provenance.tsv`, `tests/no_third_party_code.rs`, `README.md` |
| 2026-12-10 | execution | `crates/sigha-codecs/src/media/video/h264/cabac_init.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_res.rs`, `crates/sigha-codecs/tests/h264_terminate_ctx.rs` |
| 2026-12-11 | execution | `crates/sigha-codecs/src/media/audio/mod.rs` |
| 2026-12-10 | libraries | `crates/sigha-base/` |
| 2026-12-10 | formats | `crates/sigha-formats/` |
| 2026-12-10 | pdf-text | `src/lib.rs`, `src/pdf_read.rs`, `src/pdf_write.rs`, `src/pdf_text.rs`, `tests/pdf_text_reads_back_as_itself.rs`, `tests/pdf_keeps_a_paragraph_hard_break.rs`, `tests/pdf_text_loss_is_counted.rs`, `fixtures/pdf/`, `fixtures/pdf-tables/` |
| 2026-12-10 | video | `src/video.rs`, `crates/sigha-codecs/src/media/video/`, `crates/sigha-codecs/tests/h264_multiref.rs`, `fixtures/h264/`, `.gitattributes` |
| 2026-12-10 | fuzz | `tests/fuzz/`, `fixtures/jbig2/`, `tests/jbig2_generic_streams.rs` |
| 2026-12-10 | ui | `src/wui/`, `src/gfx_cpu.rs` |
| 2026-12-10 | matrix | `src/matrix.rs`, `src/route_tests.rs` |
| 2026-12-10 | arm-bench | `crates/sigha-codecs/benches/`, `crates/sigha-codecs/build.rs`, `crates/sigha-codecs/src/ocr.rs`, `crates/sigha-codecs/Cargo.toml`, `.github/workflows/macos.yml` |
| 2026-12-10 | gate | `crates/xtask/src/` |
| 2026-12-10 | gate-shards | `crates/xtask/src/gates.rs` (the `gate` row holds that directory; this lane touches gates.rs only, and the change is the shard loop and one new step) |
| 2026-12-10 | burhan | `crates/burhan/`, `gates/laws/catchall.txt`, `.github/LANES.md`, and one line of `crates/xtask/src/gates.rs` (`TEST_SHARDS` gains burhan; the gate-shards row names that file too, and the two changes sit in the same constant, so whichever lands second resolves that one line) |
| 2026-12-11 | execution | `src/sniff.rs`, `src/audio_out.rs`, `tests/sniff_extensionless.rs` |
| 2026-12-11 | execution | `src/sniff.rs`, `tests/sniff_extensionless.rs`, `fixtures/aac/` (the row above is merged; this lane touches two of its paths again and adds the fixture directory) |
| 2026-12-11 | appimage | `crates/sigha-squashfs/`, `fixtures/squashfs/`, `Cargo.toml`, `Cargo.lock`, `gates/laws/castwrite.txt` (the `README` row holds this file; this adds one row and changes nothing else, the way the `burhan` row did. The cast list gains the ten casts in the new crate: a cast that is not in the list is a decision nobody wrote down) |
| 2026-12-11 | appimage | `crates/sigha-appimage/` (the same lane as the row above: the runtime and the packer it needs) |
| 2026-12-11 | fuzz | `tests/fuzz/`, `fixtures/jbig2/`, `tests/jbig2_generic_streams.rs`, `crates/sigha-fuzz/`, and as a consumer of the `video` row, `crates/sigha-codecs/src/media/video/` (the sweep found the Part 2 reader had no ceiling at all, and the ceiling belongs in the reader) |
| 2026-12-11 | burhan-t1-field-width | `crates/burhan/`, `src/gif_write.rs`, `src/gif_read.rs` (the round-trip test sits with the reader: a call to `gif_read::decode` from `src/gif_write.rs` would become that reader's recorded call site, and a test is not the path a reader is on), `crates/sigha-codecs/src/enc/mp4_write.rs` (the side bound becomes `MAX_SIDE`, the guard is the only line that changes, and the two tests that drive it are new), `gates/laws/limits.txt` (the row that records that comparison moves with its text), `docs/what-proves-what.md`, `.github/LANES.md` (this row), `gates/laws/casts.txt` (two rows leave with the two casts they described), `crates/xtask/src/casts.rs` (the pin comes down with them, 1858 to 1856) |
| 2026-12-11 | font-decoder | `src/pdf_text.rs`, `src/pdf_raster.rs` (the renderer's font decode and its two raster call sites: one per-code iterator, then the sites read it) |
| 2026-12-11 | release-dmg | `.github/workflows/landing.yml`, `.github/workflows/macos.yml` (the arm-bench row also names macos.yml; this lane removes its publishing job and its push-to-main trigger, and leaves that row's paths as they are) |
| 2026-12-11 | preview-tag | `.github/workflows/landing.yml`, `.github/workflows/macos.yml` (the tag a landing publishes under and every reference to it; the arm-bench row also names macos.yml, and this changes one variable in it) |
| 2026-12-11 | fuzz | `tests/harness/` (the harness the gate's fuzz step runs, and where the readers live: the squashfs reader is reached from it), and as a consumer of the `appimage` row, `crates/sigha-squashfs/`, plus one line in `Cargo.lock` (the harness gains the crate as a dependency, which is one entry in the harness package's dependency list and nothing else in that file; the `appimage` row holds it) |
| 2026-12-11 | execution | `crates/sigha-codecs/src/media/video/h264/nal.rs` |
| 2026-12-11 | release-names | `tools/asset-name.sh`, `.github/workflows/landing.yml`, `.github/workflows/macos.yml`, `.github/workflows/release.yml` (the one scheme every published file is named under, and the script that spells it. The `release-dmg`, `preview-tag` and `ci` rows name these workflows too; this changes the strings they hand `gh release`, and their triggers, jobs and check names are untouched) |
| 2026-12-11 | burhan-limits | `crates/burhan/` (the certificates: `rgba_bytes`, `render_rgb_bytes`, `padded_picture_bytes`, and the division and successor lemmas they rest on), `crates/sigha-base/src/pixels.rs` (`MAX_RENDER_BYTES`, `render_rgb_bytes`, `rgb_fits_render_budget`, `padded_picture_bytes`), `src/pdf_raster.rs` (its own budget becomes a call into base), `src/util.rs` (the pixel check reads the same numbers) |
| 2026-12-11 | fuzz | `crates/sigha-squashfs/tests/appimage_footer.rs` (one new file, at the `appimage` row's request, and left red on purpose: the witness for the AppImage footer reader the launcher lane is building, so that lane builds against it. The directory stays the `appimage` row's and nothing already in it changes) |
| 2026-12-11 | mutation | `crates/xtask/src/mutate.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/laws.rs` (one function's visibility), `crates/xtask/src/gates.rs` (one step), `gates/mutants.txt`, `CONTRIBUTING.md`, `.github/LANES.md`, `docs/mutation-testing.md` (the `gate` row holds `crates/xtask/src/` and `gate-shards` holds `gates.rs`; this lane is a consumer of both, and the change to each is one verb and one step) |
| 2026-12-11 | limits-measured | `gates/laws/` (the limit rows and the three line-keyed lists), `docs/limits-that-do-not-limit.md`, `crates/xtask/src/laws.rs`, `crates/sigha-guardmax/`, `crates/sigha-formats/src/pdf.rs`, `crates/sigha-base/Cargo.toml`, `crates/sigha-codecs/Cargo.toml`, `crates/sigha-formats/Cargo.toml`, `crates/sigha-text/Cargo.toml`, `crates/lawha/Cargo.toml`, `src/jbig2.rs`, `src/pdf_read.rs`, `src/pdf_raster.rs`, `src/font_source.rs`, `src/util.rs`, `crates/sigha-base/src/pixels.rs`, `crates/sigha-text/src/font.rs`, `crates/lawha/src/uiicon.rs`, `crates/sigha-codecs/src/media/`, `tests/harness/`, `Cargo.toml`, `Cargo.lock` (the audit the limits table asked for: the extractor reads past a `#[cfg(test)]` item again, the two guards that could be reached past their own number, and one instrument that records the largest value each guard was asked to decide, with the harness mode that runs it over the corpus) |
| 2026-12-11 | clippy | `crates/xtask/src/gates.rs` (the `DENIED_IN` list, the attribution helper and the two tests beside it; `gate` and `gate-shards` hold that directory, and this changes one list and adds tests), `crates/sigha-text/src/font_cache.rs` (one line in a test: an index replaced by `first()`), `.github/LANES.md` (this row). The burndown that follows touches every file that carries a clippy site, one lint per commit, and `cargo xtask clippy-sites --by-file` is the list it works from |
| 2026-12-11 | laws-limits2 | `gates/laws/` (the six lists: the cast list, the catchall list, the limit rows, the shared-limit groups, their classes and the unknown count), `docs/limits-written-twice.md`, `docs/limits-that-do-not-limit.md`, `docs/output-channels.md`, `crates/xtask/src/laws.rs`, `crates/xtask/src/prove.rs`, `crates/sigha-formats/src/pdf_text.rs`, `crates/sigha-formats/src/warn.rs`, `crates/sigha-formats/tests/warn_round_trip.rs`, `crates/lawha/src/`, `src/`, `tests/` (the lists and the rows they hold, and the sites those rows key on: the shared-limit groups are cut on today's main, the two `tests/` files are the nesting-cap and the fallback-output witnesses, and the `crates/lawha/src/` and `src/` changes are the sites a row names where the site itself moved) |
| 2026-12-11 | gate-audit | `tests/video_gif_frame_budget.rs`, `tests/pdf_raster_picture_budget.rs`, `tests/pdf_page_raster_budget.rs`, `tests/gltf_zero_accessor_budget.rs`, `tests/pdf_declared_area_budget.rs`, `tests/pdf_canvas_budget.rs`, `tests/h264_decoded_size_guard.rs` (one witness per budget, one test per file so `VmPeak` measures once), `tests/harness/README.md` (the `fuzz` row holds that file; this adds the "which gate decides" table), and one paragraph in `fixtures/decoded-size/PROVENANCE`, which the `notice` row holds: the odd-row reachability note belongs with the numbers it describes, and that lane was told rather than asked, after the fact |
| 2026-12-11 | laws-clippy | `gates/laws/` (the lists the source-shape laws key on, reconciled after the clippy burndown changed the text of lines they name: a dead row is deleted, a row that moved is renamed with that reason, and a genuinely new site either is fixed or carries the reason it exists), `.github/LANES.md` (this row) |
| 2026-12-11 | appimage | `crates/sigha-appimage/src/launcher.rs`, `crates/sigha-squashfs/src/appimage.rs` (the `appimage` rows hold both directories; this lane changes one file in each: the repair of a damaged cache and the numbers in the cut-short message) |
| 2026-12-11 | guard-counts-allocation | `crates/sigha-codecs/src/media/video/h264/frame.rs`, `crates/sigha-codecs/src/media/video/source.rs` (the one place a picture's allocation is computed, and the two ceilings that count it), `fixtures/decoded-size/` (the rows the guard is checked on and the provenance of both numbers), `tests/harness/src/bin/decoded_size_guard.rs` (the check reads the allocation column), `tests/harness/src/bin/decoded_size_alloc.rs` (the instrument that measures it) |
| 2026-12-11 | burhan-limits | `src/pixels.rs` (deleted), `src/util.rs`, `src/lib.rs`, `Cargo.toml`, `crates/sigha-limits/`, `crates/xtask/src/gates.rs` (`TEST_SHARDS` gains `sigha-limits`), `.github/LANES.md` |
| 2026-12-11 | claims-matrix | `gates/matrix/`, `docs/burhan-matrix.md`, `.github/LANES.md` (the claims about `crates/burhan` as data, and the page generated from it. The checker that reads both is a following patch, and this row lands the formulations first so a proof can be written against something in the tree) |
| 2026-12-11 | fixtures | `crates/xtask/src/fixtures.rs` (new), `crates/xtask/src/main.rs` (one verb), `crates/xtask/src/push.rs` (the gate list gains one name and the trailer line changes with it), `crates/xtask/src/git_identity.rs` (the trailer text in one message), `crates/xtask/Cargo.toml` and `Cargo.lock` (the gate reads `sigha-base` for the digest the record is in), `gates/fixtures/`, `docs/fixtures.md` (new), `tools/hooks/pre-push` (the same gate list as `push.rs`), `.github/workflows/verify.yml`, `CONTRIBUTING.md`, `.github/LANES.md` (this row). The `gate` row holds `crates/xtask/src/` and the `ci` row holds `verify.yml`; this lane is a consumer of both, and each change is an addition: one module, one `mod` line, one verb, one name in each gate list, one row in a table |
The next lane adds its row before it starts. A lane that needs a path another
lane holds asks that lane first, and the answer goes in the row.
A lane exists here from the moment it has paths and a queued patch. A lane that
exists only in a proposal has no row, because there is nothing for it to
collide with yet.
## What the check reads
The `Lane:` trailer in a commit names a lane here, **exactly as this table
spells it**: `Lane: ci`, `Lane: formats`, `Lane: pdf-text`. Not a suffix, not a
variant, and the check does not accept both spellings - a loose match on an
ownership column is worse than no check at all.
A commit whose trailer is not in this file, or whose paths belong to another
lane's row, is a claim with nothing behind it, and `git log --name-only` over
one night shows the same split.
## Shared paths
A path in two rows is expected and it is not a collision. The row names the
owner of record; the other lane is a consumer. Two rules make that decidable:
- **Add-only.** A lane may add its own line or its own section to a file it
  does not own - a `mod` declaration, a paragraph, a row in a table. It may not
  reorder, reformat or edit a line it did not write. An addition is fine; an
  edit is a collision, and that is the distinction the check flags.
- **A shared crate is an area.** A lane adopting a shared stage names the area
  row of the path it edits, not the row of the feature it serves. Adopting the
  shared bit reader names `libraries`, because that is where the change is.
When one patch touches a shared crate and one consumer of it, the `Lane:`
trailer names the shared crate's area and the commit body names the consumer.
There is no multi-lane trailer: a comma-separated value would either fail the
row match or start matching loosely, and a check that matches loosely is a line
scan with better manners.
## Two things a commit says about where it came from
- `Base:` names a commit in the **shared** history - a commit on `main` or an
  ancestor of it. Never a sha that exists only in one lane's clone: the check
  asks whether the named commit is an ancestor of the branch, and a private sha
  is not an object in anyone else's repository, which reads as an error and
  never as a pass.
- A claim about the remote tip is made with `git ls-remote <the github url>
  main`, or after a fetch, and never with `ls-remote origin` in a tree whose
  `remote.origin.url` has not been printed in the same run. A check that cannot
  tell whether it looked at the right thing will pass on the wrong one.
| 2026-12-11 | fuzz-pdf-limits | `.github/LANES.md`, `src/jbig2.rs`, `src/meta.rs`, `src/imgconv.rs`, `src/lib.rs`, `crates/sigha-formats/src/pdf.rs`, `docs/limits-that-do-not-limit.md`, `tests/harness/README.md`, `tests/icc_profile_budget.rs`, `tests/jbig2_page_information_budget.rs`, `tests/jbig2_unknown_height_grow.rs`, `tests/pdf_array_item_budget.rs`, `tests/pdf_ascii85_stream_budget.rs`, `tests/pdf_flate_stream_budget.rs`, `tests/pdf_page_raster_budget.rs`, `fixtures/fuzz/SOURCES`, `fixtures/fuzz/jbig2-unknown-height.bin`, `fixtures/foreign/SOURCES`, `fixtures/foreign/type1c.png` (the four ceilings a fuzzed file reached: the ascii85 and array counts in `pdf.rs`, the colour profile in `meta.rs`, the megapixel ceiling `jbig2.rs` did not have; seven witnesses, one per budget, and the two fixture indexes that name where the inputs came from) |
| 2026-12-11 | ci | `.github/workflows/`, `fixtures/SHA256SUMS`, `src/vk/ffi.rs`, `.github/LANES.md` (the `ci` row from 2026-12-10 holds `verify.yml`; this is the same lane on the next night, and it adds the two paths the CI fix reaches outside that file: the record of the fixture bytes, which is a shared file no other row lists, and the Vulkan FFI struct whose field type the Windows build reads) |
| 2026-12-11 | ci | `tests/no_third_party_code.rs` (one entry and its comment in `FILES_THAT_START_A_PROCESS`), `.github/LANES.md` (this row) |
| 2026-12-11 | ci | `crates/sigha-appimage/src/pack.rs`, `crates/sigha-appimage/src/launcher.rs` (the Unix-only calls, each behind `cfg(unix)` with the other platform's answer beside it), `.github/LANES.md` (this row) |
| 2026-12-11 | ci | `crates/xtask/src/gates.rs` (the `gate` row holds `crates/xtask/src/` and `gate-shards` holds that file; this lane is a consumer, and the change is one entry in `HARNESS_NOT_RUN`, one sibling table and the loop that reads it), `.github/LANES.md` (this row) |
| 2026-12-11 | ci | `crates/xtask/src/laws.rs` (one branch in `report`; the `mutation`, `laws-limits2` and `limits-measured` rows name this file, this lane is a consumer, and the change is the summary line `limits-shared` prints), `.github/LANES.md` (this row) |
| 2026-12-11 | ci | `gates/laws/limits-shared.txt`, `.github/LANES.md` (the `limits-measured`, `laws-limits2` and `laws-clippy` rows hold `gates/laws/`; this is one group row added to `limits-shared.txt` for the two `PADDING` consts the squashfs writer and the AppImage reader share, and nothing else in that file moves) |
| 2026-12-11 | execution | `crates/sigha-codecs/src/media/container/mp4.rs` (the `execution` rows already hold single `sigha-codecs` files - `media/video/h264/cabac_init.rs`, `media/audio/mod.rs` - and this is the same lane on the one container file that had no row; the burhan lane found a silent truncation in `push_desc_len` there and could not name an owner, which is what a file in no row looks like from the outside) |
| 2026-12-11 | ci | `gates/laws/readers.txt` (one row re-keyed to the line the law now reports; the `laws-limits2` and `limits-measured` rows name this directory and this lane is a consumer), `.github/LANES.md` (this row) |
| 2026-12-11 | decoder-sweep | `tests/decoder_sweep.rs` (a shard writes only the cases its plan names: the corpus is built per case instead of all ten per process) |
| 2026-12-11 | mcp-txt-warning | `src/lib.rs` (three refusal and note strings; the `limits-measured` and `laws-limits2` rows name `src/`, this lane is a consumer and the change is three sentences), `.github/LANES.md` (this row) |
| 2026-12-11 | rtl-scripts | `crates/sigha-text/src/script.rs`, `crates/sigha-text/src/bidi.rs`, `crates/lawha/src/tree.rs`, `crates/lawha/src/docx_view.rs`, `crates/lawha/src/demo.rs`, `crates/lawha/src/i18n_tests.rs`, `.github/LANES.md` (the RTL and language lane: one direction decision, `is_rtl` derived from the bidi class table, and one unchecked i18n field) |
| 2026-12-11 | cast-rows | `gates/laws/catchall.txt` (six rows re-keyed to the lines the law now reports; the `rtl-scripts` row names `crates/lawha/src/demo.rs` and `crates/sigha-text/src/bidi.rs`, and this lane only moves the list rows those two files' edits shifted), `.github/LANES.md` (this row) |
| 2026-12-11 | flv-temp-names | `crates/sigha-codecs/src/media/video/source.rs` (one function in `flv_source_tests`: the fixture's temp name is per call instead of per fixture length, because two tests build 32-byte fixtures and the harness runs them on threads of one process; the `execution` rows hold this crate's files and this is the test helper for `media/video/source.rs`), `.github/LANES.md` (this row) |
| 2026-12-11 | burhan-t2-definitions | `crates/burhan/src/defs.rs` (new: a checked table of `name | parameters | body`, and the unfolding that turns a name into the term it means), `crates/burhan/src/kernel.rs` (`Expr::App`, and `mk` as the one place that keeps a name out of a theorem), `crates/burhan/src/chain.rs` (`defs:` section, `name(args)` in the term parser, one printer), `crates/burhan/src/peano.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/src/divmod.rs`, `crates/burhan/src/order.rs` (the six premise-free rules return `Result`, and `App` arms where a term is walked), `crates/burhan/chains/double_3.chain`, `crates/burhan/chains/mutants/wrong-definition.chain`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/chains.rs`, `crates/burhan/tests/hypotheses.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/examples/definitions.rs`, `crates/burhan/README.md`, `gates/laws/catchall.txt` (two rows in `defs.rs` and the `machine.rs` row moves 72 -> 78, because the `App` arm in `walk` sits above it) |
| 2026-12-11 | burhan-t2-integers | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/z.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/tests/defs.rs`, `gates/laws/catchall.txt`, `.github/LANES.md` (this row. The integer rung: `a - b` as the pair `(a, b)`, the trusted base 15 -> 17, and the count pin raised in the same commit with both new entries written out. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why. `README.md` is here because the trusted count belongs to the lane that moves it, and a count that does not match the list beside it is the same lie one paragraph later: the `README` row owns the file, this lane owns the number in it. `defs.rs` and `tests/defs.rs` are here because the rebase onto the definitions lane puts `mk` and `refl` behind `Result` and gives `Prop` one more exhaustive match, so the integer rules need the `ZEq` arm there and the definitions lane's count pin has to say which lane moved the number. `catchall.txt` is one row re-keyed to the line this lane's new arm shifted, the way the `rtl-scripts` lane re-keyed six) |
| 2026-12-11 | scratch-names | `src/util.rs` (`Scratch::beside`: the number in `.sigha-scratch-<pid>-<n>` comes from one counter for the process instead of one counted from zero for each base folder, because a name handed out twice can come back while its previous holder is still being removed and Windows answers `ERROR_ACCESS_DENIED` to that create; plus `a_scratch_name_is_never_handed_out_twice`), `.github/LANES.md` (this row). No open pull request's diff names `src/util.rs` |
| 2026-12-11 | burhan-t1-ceil-witness | `crates/burhan/src/kernel.rs`, `crates/burhan/tests/ceil.rs`, `.github/LANES.md` (this row. The ceiling rule checks both sides of both premises and carries the witnesses the premises proved instead of two variables it invented. A rule made sound, not a rule added: `TRUSTED` does not move, still 15. The `burhan` row already holds `crates/burhan/` and the `burhan-t2-integers` row names `kernel.rs` too; this row names which of its functions moved and why) |
| 2026-12-11 | burhan-t1-implication | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/z.rs`, `crates/burhan/tests/implication.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `docs/burhan-implication.md`, `gates/laws/catchall.txt` (one row re-keyed: the `defs.rs` row at 252 moved to 256 because the `Imp` arm in `expand_prop` sits above it), `.github/LANES.md` (this row. The arrow: `Prop::Imp`, `imp_intro`, `imp_elim`, and cancellation, which is the proof they unlock. `TRUSTED` 17 -> 19, both entries written out and the pins raised in the same commit. The `burhan` row already holds `crates/burhan/` and `gates/laws/catchall.txt`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-t0-trusted-lists | `crates/burhan/src/kernel.rs` (a module comment, no code), `crates/burhan/src/peano.rs` (two comments and the header line `report` prints), `crates/burhan/tests/trusted_lists.rs` (new: the pin), `crates/burhan/README.md`, `docs/burhan-implication.md`, `.github/LANES.md` (this row. The kernel's 29 rules are three lists - 17 arithmetic axioms, 11 logic rules, 1 numeral computation - and `TRUSTED` names 19 of them; the paperwork said `TRUSTED` was the whole list, which was wrong. Comments and one new test, no rule added, removed or renamed. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-t1-ztrans | `crates/burhan/src/z.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `.github/LANES.md` (this row. The rung the implication lane was for: `z_trans`, two integer equalities composing. A proof, not a rule: `TRUSTED` does not move, still 19, and the rule count does not move, still 29. The `burhan` row already holds `crates/burhan/` and the `burhan-t1-implication` row names `z.rs` and `tests/integers.rs` too; this row names which of their functions moved and why) |
| 2026-12-11 | burhan-t3-or | `crates/burhan/src/kernel.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `gates/laws/catchall.txt`, `.github/LANES.md` (this row. The disjunction: `Prop::Or`, `or_intro_left`, `or_intro_right`, `or_elim`, and the split. `TRUSTED` 19 -> 22, the three entries written out and every count pin raised in the same commit with the lane named. `catchall.txt` is one row re-keyed: the `defs.rs` row at 256 moved to 260 because the `Or` arm in `expand_prop` sits above it, the way the implication lane re-keyed the same row. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | shaped-face | `src/pdf_raster.rs`, `tests/pdf_shaped_face.rs`, `gates/laws/` (the shaped path draws from the face the document embeds, the glyph counts that prove it, and the two lists that name sites by line) |
| 2026-12-11 | burhan-t3-and | `crates/burhan/src/kernel.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `gates/laws/catchall.txt`, `.github/LANES.md` (this row. The conjunction: `Prop::And`, `and_intro`, `and_elim_left`, `and_elim_right`. `TRUSTED` 19 -> 22 on this branch's base, the three entries written out and every count pin raised in the same commit with the lane named; on top of the disjunction lane's three the same rebase makes it 25, and the pin is re-measured there. `catchall.txt` is one row re-keyed: the `defs.rs` row at 256 moved to 260 because the `And` arm in `expand_prop` sits above it. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-t4-notfalse | `crates/burhan/src/kernel.rs`, `crates/burhan/src/neg.rs` (new), `crates/burhan/src/lib.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `gates/laws/catchall.txt`, `.github/LANES.md` (this row. `False`, `false_elim` and `succ_ne_zero`, and negation as notation over the arrow in `neg.rs` with no rule of its own. `TRUSTED` 19 -> 21 on this branch's base: 18 arithmetic (the seventeen plus `succ_ne_zero`, a Peano axiom the arithmetic list was missing) + 12 logic (the eleven plus `false_elim`) + 1 numeral = 31. `catchall.txt` is one row re-keyed: the `defs.rs` row at 256 moved to 257 because the `False` arm in `expand_prop` sits above it. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-t5-exists | `crates/burhan/src/kernel.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `gates/laws/catchall.txt`, `.github/LANES.md` (this row. The existential: `Prop::Exists`, `exists_intro` with the witness handed to it, `exists_elim` with the eigenvariable condition. `TRUSTED` 19 -> 21 on this branch's base: 17 arithmetic + 13 logic + 1 numeral = 31. `catchall.txt` is one row re-keyed: the `defs.rs` row at 256 moved to 257 because the `Exists` arm in `expand_prop` sits above it. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-t4b-litne | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/lit_ne.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/README.md`, `.github/LANES.md` (this row. `lit_ne`: two different numerals are different. The second arithmetic axiom the list was missing, found the same way as `succ_ne_zero`. `TRUSTED` 21 -> 22 on this branch's base, which is 19 arithmetic + 12 logic + 1 numeral = 32. Stacked on the false lane's branch because `False` is the conclusion; the row and the commit name that base rather than pretending the branch sits on main. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-doc-counts | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs` (the two module comments still said 29 rules, 17 + 11 + 1 and `TRUSTED` 19; the tree on this head has 40 rules, 19 + 20 + 1, and `TRUSTED` 30, which `tests/trusted_lists.rs` pins), `.github/LANES.md` (this row). Rides on `lane/burhan-t4b-litne` (#102) |
| 2026-12-11 | identity | `crates/xtask/src/git_identity.rs` (the two constants `--check` verifies), `.github/COMMIT-IDENTITY.md`, `CONTRIBUTING.md` (rules 3 and 5), `.github/workflows/landing.yml` (the four `GIT_AUTHOR_*`/`GIT_COMMITTER_*` env values; the `release-dmg`, `preview-tag` and `release-names` rows name that file and this lane is a consumer of those four lines only), `.github/LANES.md` (this row) |
| 2026-12-11 | burhan-t1-mul-assoc | `crates/burhan/src/peano.rs`, `crates/burhan/tests/mul_assoc.rs`, `.github/LANES.md` (this row. Associativity of multiplication, the semiring's fourth law: `mul_assoc` and `mul_assoc_at`, plus the two `_at` wrappers the proof needed, `mul_zero_at` and `mul_succ_at`. A theorem, so `TRUSTED` does not move: still 30 on the rebased base, three lists 19 + 20 + 1 = 40. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | direction-by-script | `crates/sigha-text/src/script.rs`, `crates/sigha-text/src/bidi.rs` (the one function `is_rtl_text` splits into the two questions its 27 call sites were asking - `line_rtl` is UAX #9 P2 and `has_rtl` is containment; the `rtl-scripts` row names both files and this is the same lane's next step), `src/docx_write.rs`, `src/odt_write.rs`, `src/epub_write.rs`, `src/pdf_write.rs`, `src/pdf_tables.rs`, `src/pdf_text.rs`, `crates/sigha-formats/src/pdf_text.rs`, `crates/lawha/src/tree.rs` (the call sites, one per writer and engine; the `rtl-scripts` and `rtl-faces` rows hold `demo.rs`, `docx_view.rs` and `tree.rs`, and this lane touches a comment in `tree.rs` only), `.github/LANES.md` (this row) |
| 2026-12-11 | rtl-faces | `crates/lawha/src/tree.rs` (a button measures its label at the size the label is drawn at, `text_px(&self.label, self.px)`, and the test that holds it; the `rtl-scripts` row names `tree.rs` and this is the same lane's next step), `crates/lawha/src/docx_view.rs` (one pitch per paragraph instead of one per line - the `rtl-faces` row above already names this file and this commit is the pitch half of it), `.github/LANES.md` (this row) |
| 2026-12-11 | rtl-faces | `src/text_tex.rs`, `crates/lawha/src/demo.rs`, `crates/lawha/src/docx_view.rs`, `crates/sigha-text/src/bidi.rs` (the face is chosen per character by cmap coverage instead of per run by "contains an Arabic letter", and the window's direction stops deciding a document's: `flow()` becomes `chrome_rtl()` at its 112 call sites, the four places that forced the window's direction onto user text ask `Dir::Auto`, and `DocxView::open` takes the window's answer as a fallback behind the new `bidi::strong_dir`), `gates/laws/catchall.txt` (six rows re-keyed to the lines this lane moves; the `rtl-scripts` row holds these two files and this is the same lane's next step), `.github/LANES.md` (this row) |
| 2026-12-11 | induction-vacuous-step | `crates/burhan/src/kernel.rs` (the doc comment on `induction`, two shapes and two ways through: a step that cannot assume its hypothesis goes in through `and_intro`/`and_elim_right`, and a statement quantified over a variable other than the induction variable keeps that quantifier inside as `Exists` rather than a mutual induction, which the two checks in the rule refuse), `crates/burhan/README.md` (the kernel line count, 777 -> 790; it said 775 on main and the tree was 777), `.github/LANES.md` (this row. A comment, no code: the check is unchanged and `TRUSTED` does not move, still 30) |
| 2026-12-11 | burhan-t5-pow | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/pow.rs` (new), `crates/burhan/tests/pow.rs` (new), `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/trusted_lists.rs`, `crates/burhan/tests/mul_assoc.rs` (its `TRUSTED` pin, 30 -> 34, since that pin arrived on main with `lane/burhan-t1-mul-assoc` after this branch was cut), `crates/burhan/README.md`, `gates/laws/catchall.txt`, `gates/laws/limits.txt`, `.github/LANES.md` (this row. Powers: `Prop::Pow`, `pow_zero`, `pow_succ`, `pow_zero_inv`, `pow_succ_inv`, and `src/pow.rs` with uniqueness proved as a theorem and `pow_at` computing at two numerals. `TRUSTED` 30 -> 34 on the rebased base, four arithmetic entries written out, every count pin raised in the same commit with the lane named - including the one in `tests/lit_ne.rs`, which arrived on main after this branch was cut and pins the same total. `catchall.txt` is one row re-keyed (`defs.rs` 266 -> 267, the `Pow` arm in `expand_prop`) and `limits.txt` gains the one `checked_mul` site in `pow.rs`, which returns an error on overflow rather than wrapping) |
| 2026-12-11 | burhan-t5-pow | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/pow.rs` (new), `crates/burhan/tests/pow.rs` (new), `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/mul_assoc.rs` (the `TRUSTED` pin the multiplication lane landed, 30, is this branch's 34: `mul_assoc` adds no rule, the power lane does, and a pin left at the base's number passes there and fails here), `crates/burhan/tests/trusted_lists.rs` (the four numbers, and the sentence beside them that still said 17 + 14 + 1 = 40), `crates/burhan/README.md`, `gates/laws/catchall.txt`, `gates/laws/limits.txt`, `.github/LANES.md` (this row. Powers: `Prop::Pow`, `pow_zero`, `pow_succ`, `pow_zero_inv`, `pow_succ_inv`, and `src/pow.rs` with uniqueness proved as a theorem and `pow_at` computing at two numerals. `TRUSTED` 30 -> 34 on the rebased base, four arithmetic entries written out, every count pin raised in the same commit with the lane named - including the one in `tests/lit_ne.rs`, which arrived on main after this branch was cut and pins the same total. `catchall.txt` is one row re-keyed (`defs.rs` 266 -> 267, the `Pow` arm in `expand_prop`) and `limits.txt` gains the one `checked_mul` site in `pow.rs`, which returns an error on overflow rather than wrapping) |
| 2026-12-11 | burhan-t5b-powcongr | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/pow_congr.rs` (new), `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/lit_ne.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/pow.rs`, `crates/burhan/tests/mul_assoc.rs` (the `TRUSTED` pin the multiplication lane landed: 30 at the base, 34 with the power lane, 35 here), `crates/burhan/tests/trusted_lists.rs`, `crates/burhan/README.md`, `.github/LANES.md` (this row. `pow_congr`: one arithmetic rule that carries a power across an equation, which is what makes exponent laws statable, and the comment beside it says why it is a rule and not a theorem. `TRUSTED` 34 -> 35 on the rebased base, every count pin raised in the same commit, and the kernel's own module comment re-counted in the same commit. Stacked on the power lane's branch because `Prop::Pow` is there, and the row names that base rather than pretending the branch sits on main) |
| 2026-12-11 | ci-one-run | `.github/workflows/verify.yml`, `.github/LANES.md` (this row. The concurrency group is keyed on the branch name rather than the ref, so the run a push starts and the run its pull request starts share one group and the second cancels the first: measured on the last 100 runs of the day, every lane push produced two `verify` runs, one from `push: lane/**` and one from `pull_request: main`, which spent half the runner time on a duplicate. `main` keeps a group of its own because `github.head_ref` is empty on a push and `ref_name` there is `main`) |
| 2026-12-11 | burhan-trusted-why | `crates/burhan/src/peano.rs` (the `TRUSTED` list: a one-line reason beside every entry, so a trusted rule carries why it is trusted and not only what it says), `.github/LANES.md` (this row). A comment, no code: the list has the same 30 entries and `tests/defs.rs` pins it. The four arithmetic clauses (`zero_add`, `succ_add`, `zero_mul`, `succ_mul`) have no call site under those names because they are applied through the `*_ax` builders in `kernel.rs`; none of the 30 is unused. |
| 2026-12-11 | burhan-t6-total | `crates/burhan/src/total.rs` (new), `crates/burhan/src/lib.rs`, `crates/burhan/tests/total.rs` (new), `crates/burhan/README.md`, `.github/LANES.md` (this row. Totality of `<=`: `zero_or_succ` and `le_total`, both proved. No rule and no trusted entry, so every count in the tree is unchanged: `TRUSTED` 30, three lists 19 + 20 + 1 = 40, measured on the rebased base. The `burhan` row already holds `crates/burhan/`; this row names which of its files moved and why) |
| 2026-12-11 | burhan-assume-needs-its-question-mark | `crates/burhan/src/machine.rs`, `.github/LANES.md` (this row. `main` did not compile: `3426e48` wrote `prove_field_is_exact_from` and `prove_len_is_exact` against the signatures the axioms had before they returned `Result`, so `assume`, `zero_mul_ax`, `zero_add_ax`, `succ_add_ax` and `refl` were used as `Thm` where they return `Result<Thm, Error>`. Five `?` put back; `cargo build -p burhan` clean and `cargo test -p burhan` 122 passed) |
| 2026-12-11 | checkout-the-merge-result | `.github/workflows/verify.yml`, `.github/LANES.md` (this row. The checkout pinned `ref: github.event.pull_request.head.sha`, so a pull request was measured on its own commit on the base it was written on, not on the merge GitHub builds. Measured on 11 December: `d81618f` (#40) is the commit that stopped `crates/burhan` compiling - `cargo build -p burhan` reports 7 errors there and 0 on `7d61434` - and #40's own diff is three files, none of them `machine.rs`. The break was semantic: main had `assume -> Result<Thm, Error>`, the branch was written against `assume -> Thm`, so the rebase had no textual conflict and the gate said green about a tree nobody shipped. The `ref:` line is gone, the default `refs/pull/N/merge` is the tree measured, and `git-identity --trailers` is given the pull request's head as the end of its range because the merge commit carries no trailers. This is not a change of what the gate checks: it is a correction of what it was checking) |
| 2026-12-11 | burhan-mul-cancel | `crates/burhan/src/peano.rs`, `crates/burhan/tests/proofs.rs`, `.github/LANES.md` (this row. Three cells in one branch: `mul_cancel` (`a*S(m) = b*S(m) -> a = b`), `mul_distinct` (`a = b -> False` gives `a*S(m) = b*S(m) -> False`) and `mul_injective` (`S(m)*a = S(m)*b -> a = b`). `le_total` splits the two factors apart, and in each case the product equation turns into `j*S(m) = 0`, which the new lemma `no_zero_factor_all` refutes by induction on `j`. No rule and no trusted entry: `TRUSTED` 30, three lists 19 + 20 + 1 = 40, `peano::derived` 10 -> 13, `cargo test -p burhan` 125 passed, 122 on the base) |
| 2026-12-11 | main-runs-do-not-cancel | `.github/workflows/verify.yml`, `.github/LANES.md` (this row. `cancel-in-progress: true` on every event meant each push to main cancelled the verify of the merge before it: measured 11 December, the last verify to complete on main was `2f6071c` at 16:44Z, and `1a6c419`, `395f5a0`, `7d61434`, `d81618f`, `907f1d9` were each cancelled by the next push. A pull request still cancels its own older run - its branch moves often and the last push is the one that matters - and main queues instead, because a run that is cancelled leaves no record that the tree it measured was ever good) |
| 2026-12-11 | burhan-divmod-total | `crates/burhan/src/divmod.rs`, `crates/burhan/tests/proofs.rs`, `.github/LANES.md` (this row. Two cells in one branch. `divmod_identity`: `forall a. DivMod(a, S(0), a, 0, 0)`, dividing by one keeps the number. `divmod_total`: `forall m. forall a. exists q r w. DivMod(a, S(m), q, r, w)`, induction on the dividend with the divisor fixed; the step opens the hypothesis as `a = q0*S(m) + r0` with `S(r0) + w0 = S(m)` and cases `w0` apart: room zero means the remainder is the last one, so the quotient goes up by one and the remainder restarts at zero; room `S(j)` means the remainder takes one step and the room loses one. No rule and no trusted entry: `TRUSTED` 30, three lists 19 + 20 + 1 = 40, `divmod::derived` 15 -> 17, `cargo test -p burhan` 124 passed, 122 on the base) |
| 2026-12-11 | ci-pr-runs | `.github/workflows/verify.yml`, `.github/workflows/macos.yml`, `.github/workflows/landing.yml`, `.github/LANES.md` (this row. A pull request ran three workflows - `verify` (4 jobs), `landing` (4) and `macos` (1) - measured on three real pull requests at 18:20: 9 jobs each. 27 of the 53 queued runs at 18:10 were macOS and that is the queue every other run waited behind. A pull request now runs `verify` only: 3 jobs (linux, windows, doc-tests). The macOS job in `verify.yml` runs on a pull request that carries `full-ci` or `macos`; `macos.yml` no longer triggers on a pull request or a lane push, and builds when `landing` calls it on main; `landing` no longer triggers on a pull request or a lane push, because `windows-check` asks whether the artifact we ship runs, which is a question about a landing and not about a tree. `windows` stays on every pull request: a Windows break that reaches main silently is worse than the job it costs) |
| 2026-12-11 | force-push-guard | `docs/force-push-guard.md` (new), `.github/LANES.md` (this row. Three pull requests - #157 #159 #161 - were closed on 11 December by a loop whose `git checkout -q` failed silently, leaving `HEAD` on main, and whose `push --force-with-lease origin HEAD:<branch>` then made each branch equal to main. The lease was satisfied: it protects the branch from someone else's change, not from yours. The doc records what happened and the three checks that would have refused the push - on a `lane/` branch, `HEAD` is not `origin/main`, and the tree is clean - plus the reset between iterations that stops one failed cycle carrying into the next) |
| 2026-12-11 | claims-matrix | `gates/matrix/`, `docs/burhan-matrix.md`, `crates/xtask/src/matrix.rs`, `crates/xtask/src/main.rs` (one module line, one dispatch line, one usage line), `CONTRIBUTING.md` (one row in the table of checks), `.github/LANES.md` (the claims about `crates/burhan` as data, the page generated from it, and the checker that reads both. The `gate` row holds `crates/xtask/src/` and the `README` row holds `CONTRIBUTING.md`; this lane adds a module and one line in each of the other two, and changes nothing that is already in either file) |
| 2026-12-11 | matrix-red-fix | `gates/matrix/`, `docs/burhan-matrix.md`, `crates/xtask/src/matrix.rs`, `crates/burhan/src/bin/burhan-statements.rs`, `.github/workflows/verify.yml` (one line in the step that runs the checks, which the `ci` row holds: the matrix gate exists and nothing ran it, so a merge landed a checker that could not read the data beside it), `.github/LANES.md` (this row) |
| 2026-12-11 | pdf-table-tests-cfg-test | `src/lib.rs`, `.github/LANES.md` (this row. `mod pdf_table_tests;` was the only module in that list without `#[cfg(test)]`, so it compiled into the library on every build while its three `#[test]` functions did not - and the two helpers they share, `squeezed_doc` and `render_text`, had no caller. That is the whole of the warnings gate's 2 against a pin of 0. The tests did run in a test build; the attribute was the missing line) |
| 2026-12-11 | pdf-text | `src/pdf_write.rs`, `src/shaper.rs`, `src/text_tex.rs`, `tests/gsub_type5.rs`, `tests/pdf_arabic_text_reads_back.rs` (the `pdf-text` row above holds `src/pdf_write.rs` and this is that lane continuing; the shaped tuple gains the cluster offset, which one other caller in `text_tex.rs` and one test destructure) |
| 2026-12-11 | burhan-report-coverage | `crates/burhan/tests/report_coverage.rs` (new), `crates/burhan/src/total.rs`, `crates/burhan/src/peano.rs`, `.github/LANES.md` (this row. The gate: every `pub fn NAME() -> Result<Thm, Error>` in the crate's own source has to be printed by `report()` as `  NAME: ...`, read from `src/*.rs` at test time so a new module is covered without anyone remembering to register it. It found two theorems that were in the tree and in no report - `zero_or_succ_all` and `le_total` from the totality lane - and they now sit in a new `total::derived()` printed as its own section. Proved by probe: a zero-argument theorem added and not registered failed the gate by name, then removed. No rule and no trusted entry: `TRUSTED` 30, three lists 19 + 20 + 1 = 40, `cargo test -p burhan` 123 passed, 122 on the base) |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/tests/report_coverage.rs`, `crates/burhan/src/z.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/src/order.rs`, `crates/burhan/src/peano.rs`, `.github/LANES.md` (this row. Stacked on `lane/burhan-report-coverage` (#162) because the gate file is there; the base is `92fe70b`, not main. The gate now has a second half: every theorem constructor that takes arguments has to be called by something, read from `src/*.rs` and `tests/*.rs`, proved by probe (`probe_unused_step` failed the gate by name and was removed). The four theorems four cells claim as `proved` and no report rebuilt - `z_refl`, `z_sym`, `z_add_congr`, `z_trans` - plus `le_congr_left` and `pow_unique` are now instances in new `z::derived()`, `pow::derived()` and one more entry in `order::derived()`, printed as their own sections. No rule and no trusted entry: `TRUSTED` 35 of 45 rules, measured on `origin/main` and on every branch of this lane; `kernel.rs` diff against main is empty. `cargo test -p burhan` 126 passed, 122 on the base. A third commit adds `le_congr_right` to `order::derived()` - the fifth cell the matrix calls `proved` with no report rebuilding it; the other four are `le_total` (in `total::derived()`, above) and the three kernel rules, which stay rules and are the matrix's to label. A second commit adds `crates/burhan/tests/scheme_declarations.rs` and the free-variable note in `report()`: 34 of the 41 printed theorems are schemes with free variables and 7 are closed, `add_comm` was `forall n. (n + m) = (m + n)` with `m` free and printed like a closed statement, and every theorem now declares `Closed` or `Scheme` so the shape cannot change by accident. Proved by probe: a declaration removed failed the gate by name) |
| 2026-12-11 | burhan-report-coverage | `crates/burhan/tests/report_coverage.rs` (new), `crates/burhan/src/total.rs`, `crates/burhan/src/peano.rs`, `.github/LANES.md` (this row. The gate: every `pub fn NAME() -> Result<Thm, Error>` in the crate's own source has to be printed by `report()` as `  NAME: ...`, read from `src/*.rs` at test time so a new module is covered without anyone remembering to register it. It found two theorems that were in the tree and in no report - `zero_or_succ_all` and `le_total` from the totality lane - and they now sit in a new `total::derived()` printed as its own section. Proved by probe: a zero-argument theorem added and not registered failed the gate by name, then removed. No rule and no trusted entry: `TRUSTED` 35 of 45 rules - 24 arithmetic + 20 logic + 1 numeral, the pins in `tests/defs.rs` and `tests/trusted_lists.rs` - `cargo test -p burhan` 131 passed on the rebase onto `6af951a`, 127 on that base) |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/tests/report_coverage.rs`, `crates/burhan/src/z.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/src/order.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/trusted_lists.rs`, `.github/LANES.md` (this row. Stacked on `lane/burhan-report-coverage` (#162) because the gate file is there; the base is `92fe70b`, not main. The gate now has a second half: every theorem constructor that takes arguments has to be called by something, read from `src/*.rs` and `tests/*.rs`, proved by probe (`probe_unused_step` failed the gate by name and was removed). The four theorems four cells claim as `proved` and no report rebuilt - `z_refl`, `z_sym`, `z_add_congr`, `z_trans` - plus `le_congr_left` and `pow_unique` are now instances in new `z::derived()`, `pow::derived()` and one more entry in `order::derived()`, printed as their own sections. No rule and no trusted entry: `TRUSTED` 35 of 45 rules, measured on `origin/main` and on every branch of this lane; `kernel.rs` diff against main is empty. `cargo test -p burhan` 131 passed on the rebase onto `6af951a`, 127 on that base. A third commit adds `le_congr_right` to `order::derived()` - the fifth cell the matrix calls `proved` with no report rebuilding it; the other four are `le_total` (in `total::derived()`, above) and the three kernel rules, which stay rules and are the matrix's to label. A second commit adds `crates/burhan/tests/scheme_declarations.rs` and the free-variable note in `report()`: 34 of the 46 printed theorems are schemes with free variables and 12 are closed, `add_comm` was `forall n. (n + m) = (m + n)` with `m` free and printed like a closed statement, and every theorem now declares `Closed` or `Scheme` so the shape cannot change by accident. Proved by probe: a declaration removed failed the gate by name. Rebased onto `6af951a` on 11 December: five theorems landed in main after this gate was written - `mul_cancel`, `mul_distinct` and `mul_injective` from #155, `divmod_identity` and `divmod_total` from #166 - and the gate failed on all five by name, so nothing counted: the branch reported 124 tests against main's 127 while the only thing wrong was the gate. Each of the five was declared from its printed line and all five are closed: 12 closed, 34 schemes, 46 printed. Proved by probe again: `divmod_total` declared `Scheme` failed with both shapes - `[("divmod_total", Scheme, Closed)]` - then reverted. `cargo test -p burhan` 131 passed on the merged tree. One more commit fixes the two paragraphs that said 19 arithmetic + 20 logic + 1 numeral = 40 rules and `TRUSTED` 30 of the 40 - `src/peano.rs` module doc and `TRUSTED`'s own doc, and the header of `tests/trusted_lists.rs`. They were wrong before this lane and they cost a day: the row above carried their numbers. Now 24 + 20 + 1 = 45 and `TRUSTED` 35 of the 45, which is what `tests/defs.rs` and `tests/trusted_lists.rs` pin) |
| 2026-12-11 | laws-rekey | `gates/laws/` (the four files whose rows the four moving lanes left behind: `castwrite.txt` five rows in `mp4_write.rs`, `catchall.txt` twenty-three in `pdf_raster.rs`, `pdf_read.rs` and `pdf.rs`, `readers.txt` three call sites, `limits.txt` one row for a guard that is new), `.github/LANES.md` (this row. The `limits-measured`, `laws-limits2` and `laws-clippy` rows hold this directory; this is a consumer of it. Every dead row was compared by code text, not by number: twenty-seven moved and none of them changed, the one that looks changed is a cast that landed on a line another row already held, and the one genuinely new site is the descriptor-length guard the audio lane added, recorded with the test that drives it) |
| 2026-12-11 | laws-symbol-keys | `crates/xtask/src/laws.rs`, `.github/LANES.md` (this row. The `gate` row holds `crates/xtask/src/`; this lane is a consumer and the change is the key, not the gate. `catchall`, `castwrite` and `lzw` are written down by `path::fn` and the code on the line instead of `path:line`, a row still keyed by a line is resolved at read time so a branch cut before the rewrite stays green, and the number of such rows may only go down. No list file moves here: the rewrite is its own lane, one file at a time, so a failure in it is limited to one list) |
| 2026-12-11 | warnings-pdfwrite | `src/pdf_write.rs` (the destructuring in `shape`'s first loop drops the two offsets it never reads, with the reason written beside it), `gates/laws/readers.txt` (one `on-path` line moved by the five lines this patch adds; the `laws-rekey` row landed today for the same reason), `.github/LANES.md` (this row. The `pdf-text` row holds `src/pdf_write.rs`; this lane is a consumer and the change is one pattern) |
| 2026-12-11 | burhan-pow-batch | `crates/burhan/src/pow.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/proofs.rs`, `.github/LANES.md` (this row. Four cells in one branch, the two lane branches they were on merged because each was rebasing over the other's `proofs.rs` and `LANES.md`: `pow/total` (`forall a b. exists c. Pow(a, b, c)`), `le/distinct` (`a + S(k) = a -> False`), `pow/associative` (`Pow(a,m,b) -> Pow(b,n,c) -> Pow(a, m*n, c)`) and `pow/monotone` (`Pow(S(j),m,b) -> Pow(S(j),n,c) -> m <= n -> b <= c`), with the lemmas they need: `zero_sum` (`k + j = 0 -> k = 0`, induction), `no_self_successor`, `pow_add` (`Pow(a,p,x) -> Pow(a,q,y) -> Pow(a, p+q, x*y)`, induction). No rule and no trusted entry: `TRUSTED` 35 of 45 rules, `kernel.rs` untouched, `peano::derived` 13 -> 19, `report()` 37 -> 43 theorems, `cargo test -p burhan` 133 passed, 127 on the base) |
| 2026-12-11 | burhan-chain-premises | `crates/burhan/src/chain.rs`, `crates/burhan/tests/chain_rules.rs` (new), `.github/LANES.md` (this row. The chain reader's rule table: the argument count and the premise positions live in one `RULES` table instead of eleven `need(args, N, rule)?` calls spread over the arms, the premises are resolved once in `premises_of` so an arm cannot reach for a premise the chain did not give, and the arms index the slice. Measured: 10 rules before, 10 after, and the new tests hold the table to the arms - the declared set and counts, that every declared rule has an arm, that a wrong argument count fails by name, and that a premise naming nothing fails by name. No rule and no trusted entry: `TRUSTED` 35 of 45, `kernel.rs` untouched, `cargo test -p burhan` 131 passed, 127 on the base) |
| 2026-12-11 | warnings-dir-cleanup | `crates/xtask/src/gates.rs`, `.github/LANES.md` (this row. `warning_step` builds a whole `target/` under the temporary directory - 0.5 GB on this tree - and left it behind on every run. Measured on 11 December: seven of them in sixteen minutes took the machine's temporary filesystem to 96%, and a full disk fails the next build in a way that reads as a code problem. A `Cleanup` guard removes the directory when it goes out of scope, so the early returns do not each need to remember) |
| 2026-12-11 | concurrency-main-per-commit | `.github/workflows/verify.yml`, `.github/LANES.md` (this row. A push to main is now keyed by its own commit. Keyed by the branch, a run that arrived while another was pending replaced it and the last one stayed `pending` with zero jobs for as long as the branch was quiet - GitHub cancels the pending run it replaces and does not re-evaluate the one it leaves behind. Measured on 11 December on a fresh branch from main: a push run started at once with linux and windows running, and a `workflow_dispatch` on the same commit, same group, was still `pending` with zero jobs a minute later. The same shape left main unverified from 16:44Z while commits kept landing. One group per commit costs one full run per merge, and that is the price of being able to say which commit broke) |
| 2026-12-11 | laws-lzw-rekey | `gates/laws/lzw.txt`, `CONTRIBUTING.md` (the `README` row holds it; this lane adds one paragraph and changes nothing already in it), `.github/LANES.md` (this row. Two tiff pull requests landed on main without the gates run, and `src/tiff_read.rs::decompress` is a new `lzw_decode` call site with no row: `laws --check` was red on `854b5d6` and refused every push. The list is regenerated by the command the gate prints, `cargo xtask laws --list lzw > gates/laws/lzw.txt`, which also moves the three rows off line numbers onto symbols as the `laws-symbol-keys` row asks. The paragraph in `CONTRIBUTING.md` records the thing the refusal exposed: a direct `git push` with the token skips all four gates and nothing says so) |
| 2026-12-11 | ci | `.github/workflows/verify.yml` (two steps after `the checks`, the toolchain comment they make true, and one line in the job summary; the `ci` row from the previous night holds this file), `.github/LANES.md` (this row) |
| 2026-12-11 | apt-retries | `.github/workflows/landing.yml` (two `apt-get update` lines: `-qq` off, `-o Acquire::Retries=3` on), `.github/workflows/release.yml` (the same for its one), `.github/LANES.md` (this row). Workflow-only: no source file changes |
| 2026-12-11 | landing-per-commit | `.github/workflows/landing.yml`, `.github/LANES.md` (this row. The `ci-pr-runs` row holds the workflows; this lane changes one line in one of them, the concurrency group, and nothing else. `landing` was keyed by the branch, so a landing that arrived while another was pending replaced it and the one left behind stayed `pending` with zero jobs: measured on 11 December, `landing` on `d299e65` (run 48846319770 at 18:21:10Z) was `pending` with 0 jobs while the `verify` of the same commit ran with its four. Keyed by the commit the `workflow_run` carries, as `verify` is) |
| 2026-12-11 | casts-list | `crates/xtask/src/casts.rs` (new: the list of every cast clippy can prove can lose bits, keyed by function and code, with the reason each one is safe), `crates/xtask/src/main.rs` (one verb), `crates/xtask/src/clippy_sites.rs` and `crates/xtask/src/laws.rs` (one word each: `capture` and `enclosing_fn` are `pub(crate)` now), `gates/laws/casts.txt` (new: one row per site, counted by `cargo xtask casts --check`, all legacy), `gates/wiring.tsv` (the row that says why the workflow does not run it yet), `.github/LANES.md` (this row. The `gate` row holds `crates/xtask/src/` and the `laws-limits` row holds `gates/laws/`; this lane is a consumer of both) |
| 2026-12-11 | casts-shape | `crates/xtask/src/casts.rs` (the production and test counts split, the name, and the note that a re-wrapped line shows up as a new/dead pair), `crates/xtask/src/git_identity.rs` (the `Gates:` trailer is checked against the tree it cites, and an unreadable sha is a failure), `crates/xtask/src/laws.rs` and `gates/laws/castwrite.txt` (the list retires: `casts` holds all 172 of its rows and the two it had left were false positives), `.github/LANES.md` (this row) |
| 2026-12-11 | casts-reasons | `gates/laws/casts.txt` (59 of the 70 sites the burhan sweep read now carry a reason: 5 `limit:`, 43 `pending:`, 9 `not-a-cast-risk:`; the legacy count follows them down 1970 -> 1913), `crates/xtask/src/casts.rs` (the `not-a-cast-risk:` vocabulary, and the pin), `.github/LANES.md` (this row. The `casts-list` row landed today and holds both files; this lane is the same list's next step) |
| 2026-12-11 | xtask-stamp | `crates/xtask/src/main.rs` (every run prints the binary and its digest, and a binary older than `crates/xtask` refuses to answer), `crates/xtask/src/git_identity.rs` and `crates/xtask/src/push.rs` (the trailer's gate names come from the list `xtask push` runs, so a fifth gate is enforced the day it lands), `CONTRIBUTING.md` (the rule that a negative test runs a binary built for it), `.github/LANES.md` (this row) |
| 2026-12-11 | fetch-backoff | `src/fetch/transfer.rs`, `src/fetch/cli.rs` (the wait between one attempt and the next becomes a value on `transfer::Options` so a test can set it to zero; one sleep call, one struct, and the test bodies that used to wait) |
| 2026-12-11 | fuzz | `tests/jbig2_tiny_page.rs` (a hand-built page-information segment and generic MMR region, carried through an ordinary PDF image and checked pixel-for-pixel after rendering; the existing `src/jbig2.rs` unit fixtures exercise decoder internals, while this witness checks the PDF caller) |
| 2026-12-11 | fuzz-xml-refusal | `src/sniff.rs` (as a consumer of the `execution` row's sniffer, it separates XML from HTML and marks generic XML as recognized but unreadable), `tests/xml_refusal.rs` (one minimal XML conversion proving named refusal and no partial text), `.github/LANES.md` (this row) |
| 2026-12-11 | laws-cast-guards | `gates/laws/limits.txt` (six rows get their second column filled in: the three `MAX_BYTES` checks in `zip_write.rs` and the cast each one covers, the `MAX_PLAIN` check that covers the TLS record length, the `len < 0x80` branch that covers the mp4 descriptor length, and the 4 GiB check that covers the WAV chunk lengths, which is recorded `untestable`), `.github/LANES.md` (this row. Not a fix: the guards already exist and the list said nobody had looked at them. A guard that exists and a list that says there is none is worse than either, because the reader believes the place is open and the next edit to the guard gets no alarm. No site added or removed, so no pin moves: 548 without a witness and 20 untestable against pins of 549 and 23) |
| 2026-12-11 | contrib-collatz-note | `CONTRIBUTING.md` (one section; the `README` row holds the file and this adds a section to it), `.github/LANES.md` (this row. A search for `collatz`, `syracuse` or `3n+1` finds three HEVC comments about an array of 3n+1 entries, and the next person to run that search needs to find the answer rather than a violation. Nothing in the tree changes; the comments stay as written) |
| 2026-12-11 | guard-drops-absent-slot | `crates/xtask/src/guard.rs`, `.github/LANES.md` (this row. A saved copy whose path the commit does not have - `gates/laws/castwrite.txt`, renamed to `casts.txt` by the laws-rekey lane - was put back, so the restore created an untracked file and `mutate` refused with `?? gates/laws/castwrite.txt`. The slot now asks git three things: is there a commit, does the commit have the path, and are the bytes the same; a path the commit lacks is dropped, not written) |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/` (the module's 54 casts, and the two defects the pass turned up: `log2_max_frame_num` and `log2_max_pic_order_cnt_lsb` were unbounded where they are read), `crates/sigha-codecs/src/media/video/hevc/sps.rs` (the same missing bounds in the twin fields, plus the bit depth and block sizes), `crates/sigha-codecs/tests/h264_sps_bounds.rs` (new), `tests/harness/src/bin/stream_scan.rs` (new: the scan that finds a stream value used before it is bounded), `.github/LANES.md` (this row) |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/` (the module's 54 casts, and the two defects the pass turned up: `log2_max_frame_num` and `log2_max_pic_order_cnt_lsb` were unbounded where they are read), `crates/sigha-codecs/src/media/video/hevc/sps.rs` (the same missing bounds in the twin fields, plus the bit depth and block sizes), `crates/sigha-codecs/tests/h264_sps_bounds.rs` (new), `tests/harness/src/bin/stream_scan.rs` (new: the scan that finds a stream value used before it is bounded), `gates/laws/halfmb.txt` (one row moves from `@497` to `@498`: the conversion added a line above it), `.github/LANES.md` (this row) |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/` (the module's 54 casts, and the two defects the pass turned up: `log2_max_frame_num` and `log2_max_pic_order_cnt_lsb` were unbounded where they are read), `crates/sigha-codecs/src/media/video/hevc/sps.rs` (the same missing bounds in the twin fields, plus the bit depth and block sizes), `crates/sigha-codecs/tests/h264_sps_bounds.rs` (new), `tests/harness/src/bin/stream_scan.rs` (new: the scan that finds a stream value used before it is bounded), `gates/laws/halfmb.txt` (one row moves from `@497` to `@498`: the conversion added a line above it), `gates/laws/limits.txt` (one new comparison, the PCM block against the CTB, recorded as unrecorded like its neighbours), `.github/LANES.md` (this row) |
| 2026-12-11 | test-shards | `.github/workflows/verify.yml` (the workspace suite leaves the linux job and becomes the `suite` job, five shards of `cargo nextest run --workspace --offline --partition hash:m/5`; the linux job keeps the doctests and the checks), `.github/LANES.md` (this row and the push rule at the top). Workflow-only: no source file changes. The cache lane #87 was closed on its own measurement (58 s restore + 18 s save against 48 s saved) and none of it is here |
| 2026-12-11 | tempdir-unique | `tests/harness/src/lib.rs` and `tests/harness/src/tempdir.rs` (new: one scratch path per call rather than per process, and the eight harness bins that built their own move onto it), `.github/LANES.md` (this row) |
| 2026-12-11 | contrib-one-platform | `CONTRIBUTING.md` (one section; the `README` row holds the file and this adds a section to it), `.github/LANES.md` (this row. Two `stream_scan` tests shared one pid-named file and read each other's source; Linux was green for dozens of runs and the first Windows run named both. The section records that a green run on one platform is not evidence when a test touches paths, time or order) |
| 2026-12-11 | len-bounds | `src/png_read.rs` (the test writer's stored-block stream split at 65_535 bytes instead of truncating its length field, with the test that round-trips 70_000), `.github/LANES.md` (this row) |

The rows above are the hand-written record, kept as it was written. Everything
below the marker is generated from the commits themselves by `cargo xtask lanes
--write`: one row per commit, from its `Lane:` trailer and the paths it touched.
A pull request no longer edits this file, so it can no longer conflict on it.

<!-- generated by cargo xtask lanes --write: one row per commit, from its Lane: trailer and its paths -->
| night | lane | paths |
| --- | --- | --- |
| 2026-12-10 | README | `crates/xtask/src/git_identity.rs`, `crates/xtask/src/main.rs` |
| 2026-12-10 | README | `README.md`, `crates/xtask/src/git_identity.rs` |
| 2026-12-10 | README | `.github/COMMIT-IDENTITY.md` |
| 2026-12-10 | README | `CONTRIBUTING.md` |
| 2026-12-10 | clippy lane | `src/draw_export.rs`, `src/gfx_cpu.rs`, `src/jpeg_read.rs`, `src/jpeg_write.rs`, `src/mesh_preview.rs`, `src/png_read.rs`, `src/tiff_read.rs`, `src/vt/parse.rs`, `src/webp/lossless.rs`, `tests/no_third_party_code.rs` |
| 2026-12-10 | clippy lane | `CONTRIBUTING.md`, `crates/xtask/src/clippy_sites.rs`, `crates/xtask/src/gates.rs`, `crates/xtask/src/main.rs` |
| 2026-12-10 | clippy lane | `crates/sigha-codecs/src/ocr/gemm.rs`, `crates/sigha-codecs/src/ocr/q4.rs`, `crates/sigha-codecs/src/ocr/quant.rs`, `crates/sigha-codecs/src/ocr/tok.rs`, `crates/sigha-codecs/src/ocr/vlimg.rs` |
| 2026-12-10 | clippy lane | `src/svg_draw.rs` |
| 2026-12-10 | README | `crates/xtask/src/gates.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/predictions.rs` |
| 2026-12-10 | assembly | `CONTRIBUTING.md`, `crates/xtask/src/gates.rs` |
| 2026-12-10 | assembly | `crates/xtask/src/gates.rs` |
| 2026-12-10 | gates | `crates/xtask/src/gates.rs` |
| 2026-12-10 | gates | `crates/xtask/src/gates.rs`, `crates/xtask/src/git_identity.rs` |
| 2026-12-10 | video/h264-cabac-p | `crates/sigha-codecs/src/media/video/h264/cabac_i.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_p.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_res.rs`, `crates/sigha-codecs/src/media/video/h264/inter_recon.rs`, `crates/sigha-codecs/src/media/video/h264/p_slice.rs`, `crates/sigha-codecs/src/media/video/h264/reconstruct.rs`, `crates/sigha-codecs/tests/h264_cabac_p_dc_coded.rs`, `fixtures/h264/cabac_p_two_coded_inter_chroma.264`, `fixtures/h264/cabac_p_two_coded_inter_chroma.reference.yuv`, `fixtures/h264/cabac_p_two_coded_intra16x16.264`, `fixtures/h264/cabac_p_two_coded_intra16x16.reference.yuv` |
| 2026-12-10 | gates | `crates/xtask/src/gates.rs` |
| 2026-12-10 | video/frame-times | `crates/xtask/src/gates.rs`, `fixtures/video/three_flat_frames.264`, `fixtures/video/three_flat_frames.mkv`, `src/video_out.rs`, `tests/harness/src/bin/dec_nofilter.rs`, `tests/video_frame_choice.rs` |
| 2026-12-10 | build | `README.md`, `crates/sigha-codecs/src/media/video/h264/decode.rs`, `crates/sigha-codecs/src/media/video/h264/mb.rs`, `crates/sigha-codecs/src/media/video/h264/pps.rs`, `crates/sigha-codecs/src/media/video/h264/reconstruct.rs`, `crates/sigha-codecs/src/media/video/h264/sps.rs`, `crates/sigha-codecs/src/media/video/h264/transform.rs`, `crates/sigha-codecs/tests/h264_transform_8x8.rs`, `fixtures/h264/cabac8x8.264`, `fixtures/h264/cabac8x8_off.264`, `fixtures/h264/cabac8x8_off.yuv`, `fixtures/h264/flag8x8.264`, `fixtures/h264/flag8x8.yuv`, `fixtures/h264/flag8x8_off.264`, `fixtures/h264/make.sh`, `fixtures/h264/uses8x8.264` |
| 2026-12-10 | build | `gates/laws/catchall.txt`, `src/wui/demo.rs` |
| 2026-12-10 | build | `src/lib.rs`, `src/pdf_read.rs`, `tests/pdf_thin_page_is_named_not_fatal.rs` |
| 2026-12-10 | video/h264-bs-levels | `crates/sigha-codecs/src/media/video/h264/p_slice.rs` |
| 2026-12-10 | video/h264-prefilter | `crates/sigha-codecs/src/enc/h264/mod.rs`, `crates/sigha-codecs/src/media/video/h264/deblock.rs`, `crates/sigha-codecs/src/media/video/h264/decode.rs`, `crates/sigha-codecs/src/media/video/h264/p_slice.rs`, `crates/xtask/src/gates.rs`, `gates/laws/castwrite.txt`, `tests/harness/src/bin/dec_prefilter.rs` |
| 2026-12-10 | wui/preview-every-kind | `gates/laws/catchall.txt`, `src/wui/demo.rs` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | pdf ocr | `examples/thin_page_note.rs`, `fixtures/pdf/SOURCES`, `fixtures/pdf/text-page-and-scan.pdf`, `src/lib.rs`, `src/ocr.rs`, `src/qari.rs` |
| 2026-12-10 | wui | `src/wui/mod.rs`, `src/wui/win32.rs`, `src/wui/win_msg.rs` |
| 2026-12-10 | notice | `NOTICE` |
| 2026-12-10 | notice | `NOTICE`, `crates/sigha-codecs/src/media/video/h264/cavlc_tables.rs`, `tests/data-table-provenance.tsv` |
| 2026-12-10 | notice | `README.md` |
| 2026-12-10 | notice | `NOTICE` |
| 2026-12-10 | notice | `tests/no_third_party_code.rs` |
| 2026-12-10 | execution | `crates/sigha-codecs/src/media/video/h264/cabac_init.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_res.rs`, `crates/sigha-codecs/tests/h264_terminate_ctx.rs` |
| 2026-12-10 | execution | `.gitattributes`, `fixtures/h264/refused_high.mp4`, `src/video.rs`, `tests/fallback_output_reopens.rs` |
| 2026-12-10 | wui/audit-one-walk | `src/wui/audit.rs` |
| 2026-12-10 | wui/rail-two-questions | `src/wui/demo.rs` |
| 2026-12-10 | wui | `src/wui/win32.rs` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | build | `crates/xtask/src/gates.rs`, `src/shaper.rs`, `src/shaper_gpos.rs`, `tests/harness/Cargo.toml`, `tests/harness/src/bin/shape_page.rs` |
| 2026-12-10 | build | `crates/xtask/src/gates.rs`, `src/font_layout.rs`, `src/shaper.rs`, `src/shaper_gpos.rs`, `tests/harness/src/bin/mark_cache_two_faces.rs` |
| 2026-12-10 | README | `gates/laws/castwrite.txt` |
| 2026-12-10 | gate | `crates/xtask/src/main.rs` |
| 2026-12-10 | README | `CONTRIBUTING.md` |
| 2026-12-10 | video | `.gitattributes`, `crates/sigha-codecs/src/media/video/h264/cabac_p.rs`, `crates/sigha-codecs/tests/h264_p_partition_neighbour.rs`, `fixtures/h264/p8x8_partition_neighbour.264` |
| 2026-12-10 | video | `crates/sigha-codecs/src/media/video/h264/deblock.rs`, `crates/sigha-codecs/src/media/video/h264/p_slice.rs` |
| 2026-12-10 | build | `crates/sigha-codecs/src/media/audio/mod.rs` |
| 2026-12-10 | gate | `gates/laws/catchall.txt` |
| 2026-12-10 | gate | `.github/COMMIT-IDENTITY.md`, `.github/workflows/landing.yml`, `.github/workflows/macos.yml` |
| 2026-12-10 | gate-shards | `crates/xtask/src/gates.rs` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | ci | `tools/land.sh` |
| 2026-12-10 | ci | `crates/xtask/src/predictions.rs` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | ci | `tools/land.sh` |
| 2026-12-10 | ci | `.github/COMMIT-IDENTITY.md`, `.github/workflows/landing.yml`, `.github/workflows/macos.yml` |
| 2026-12-10 | ci | `.github/workflows/prune-branches.yml` |
| 2026-12-10 | ci | `crates/xtask/src/gates.rs` |
| 2026-12-10 | builder | `src/wui/audit.rs` |
| 2026-12-10 | builder | `src/wui/demo.rs` |
| 2026-12-10 | tests | `tests/decoder_sweep.rs` |
| 2026-12-10 | tests | `tests/raster_bands.rs` |
| 2026-12-10 | tests | `tests/percent_number_survives.rs` |
| 2026-12-10 | ci | `src/wui/audit.rs` |
| 2026-12-10 | gate | `crates/xtask/src/gates.rs`, `crates/xtask/src/laws.rs`, `gates/laws/halfmb.txt` |
| 2026-12-10 | build | `.github/workflows/verify.yml`, `README.md`, `crates/sigha-base/src/refusal.rs`, `crates/sigha-formats/src/warn.rs`, `crates/sigha-formats/tests/warn_round_trip.rs`, `crates/xtask/src/gates.rs`, `examples/thin_page_note.rs`, `gates/laws/catchall.txt`, `src/doctor.rs`, `src/lang.rs`, `src/lib.rs`, `src/ocr.rs`, `src/qari.rs`, `src/wui/demo.rs`, `src/wui/i18n_tests.rs`, `src/wui/lang.rs`, `src/wui/strings.rs`, `src/wui/words.rs`, `tests/no_third_party_code.rs`, `tests/pdf_thin_page_is_named_not_fatal.rs`, `tests/percent_number_survives.rs`, `tests/repair.rs`, `tests/tool_timeout.rs` |
| 2026-12-10 | codecs | `crates/sigha-codecs/src/media/video/source.rs`, `tests/harness/src/bin/color_probe.rs` |
| 2026-12-10 | ci | `.github/workflows/verify.yml` |
| 2026-12-10 | ui | `src/wui/input.rs`, `src/wui/win_msg.rs` |
| 2026-12-10 | wui | `src/wui/tree.rs` |
| 2026-12-10 | burhan | `Cargo.toml`, `crates/burhan/Cargo.toml`, `crates/burhan/README.md`, `crates/burhan/examples/prove_double.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan | `crates/xtask/src/gates.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan | `crates/burhan/tests/hypotheses.rs`, `crates/burhan/tests/merge-mutation.sh` |
| 2026-12-11 | execution | `crates/sigha-codecs/src/media/audio/mod.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | execution | `src/audio_out.rs`, `src/sniff.rs`, `tests/sniff_extensionless.rs` |
| 2026-12-11 | execution | `src/sniff.rs`, `tests/sniff_extensionless.rs` |
| 2026-12-11 | perf | `crates/xtask/src/main.rs`, `crates/xtask/src/perf.rs`, `perf/baseline.txt`, `perf/corpus.txt` |
| 2026-12-11 | perf | `crates/xtask/src/perf.rs`, `perf/baseline.txt`, `src/audio_out.rs`, `src/lib.rs`, `src/pdf_raster.rs`, `src/pdf_read.rs`, `src/stageclock.rs` |
| 2026-12-11 | perf | `crates/xtask/src/perf.rs` |
| 2026-12-11 | perf | `gates/laws/catchall.txt` |
| 2026-12-11 | execution | `fixtures/aac/chirp.aac`, `fixtures/aac/chirp.aac.provenance`, `src/sniff.rs`, `tests/sniff_extensionless.rs` |
| 2026-12-11 | gate | `crates/xtask/src/gates.rs` |
| 2026-12-11 | lawha | `Cargo.lock`, `crates/xtask/src/gates.rs`, `gates/laws/castwrite.txt`, `gates/laws/catchall.txt` |
| 2026-12-11 | appimage | `Cargo.toml`, `crates/sigha-squashfs/Cargo.toml`, `crates/sigha-squashfs/src/lib.rs`, `fixtures/squashfs/make.sh`, `fixtures/squashfs/v4-gzip-128k.sqfs`, `fixtures/squashfs/v4-gzip-128k.sqfs.provenance` |
| 2026-12-11 | appimage | `crates/sigha-squashfs/Cargo.toml`, `crates/sigha-squashfs/src/lib.rs`, `crates/sigha-squashfs/src/write.rs` |
| 2026-12-11 | appimage | `Cargo.lock`, `crates/sigha-squashfs/src/lib.rs`, `crates/sigha-squashfs/src/write.rs` |
| 2026-12-11 | appimage | `crates/sigha-squashfs/src/lib.rs` |
| 2026-12-11 | appimage | `crates/sigha-squashfs/src/lib.rs` |
| 2026-12-11 | appimage | `crates/sigha-squashfs/src/lib.rs` |
| 2026-12-11 | appimage | `crates/sigha-squashfs/src/lib.rs` |
| 2026-12-11 | appimage | `crates/xtask/src/gates.rs`, `gates/laws/castwrite.txt` |
| 2026-12-11 | lane/pdf-layout-once | `src/pdf_write.rs` |
| 2026-12-11 | video | `crates/sigha-codecs/src/media/video/mpeg4_decode.rs`, `crates/sigha-codecs/src/media/video/sequence.rs`, `crates/sigha-codecs/src/media/video/source.rs`, `crates/sigha-codecs/tests/mpeg4_picture_ceiling.rs` |
| 2026-12-11 | video | `crates/sigha-codecs/src/media/video/h264/p_slice.rs`, `crates/sigha-codecs/src/media/video/source.rs` |
| 2026-12-11 | ci | `.github/workflows/verify.yml` |
| 2026-12-11 | ci | `.github/workflows/landing.yml` |
| 2026-12-11 | ci | `.github/workflows/landing.yml` |
| 2026-12-11 | ci | `.github/workflows/landing.yml`, `crates/sigha-cli/src/main.rs`, `src/lib.rs`, `src/zip_dir.rs` |
| 2026-12-11 | lane/ci-no-external-tools | `src/zip_dir.rs` |
| 2026-12-11 | notice | `NOTICE`, `tests/no_third_party_code.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | lane/stage-marks | `crates/sigha-base/src/lib.rs`, `crates/sigha-base/src/stageclock.rs`, `crates/sigha-codecs/src/media/audio/mod.rs`, `src/stageclock.rs`, `src/video_out.rs` |
| 2026-12-11 | font-decoder | `gates/laws/catchall.txt`, `src/pdf_text.rs` |
| 2026-12-11 | font-decoder | `crates/sigha-formats/src/pdf_text.rs`, `crates/sigha-text/src/lib.rs`, `crates/sigha-text/src/pdf_codes.rs`, `gates/laws/catchall.txt`, `src/pdf_text.rs` |
| 2026-12-11 | perf | `crates/sigha-base/src/pixel.rs` |
| 2026-12-11 | ci | `rust-toolchain.toml` |
| 2026-12-11 | font-decoder | `crates/sigha-formats/src/pdf_text.rs`, `crates/sigha-text/src/lib.rs`, `crates/sigha-text/src/pdf_font.rs`, `gates/laws/castwrite.txt`, `gates/laws/catchall.txt` |
| 2026-12-11 | release-dmg | `.github/workflows/landing.yml`, `.github/workflows/macos.yml` |
| 2026-12-11 | preview-tag | `.github/workflows/landing.yml` |
| 2026-12-11 | burhan | `crates/burhan/examples/axioms.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/src/peano.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan | `crates/burhan/examples/axioms.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/src/peano.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | fuzz | `Cargo.lock`, `tests/harness/Cargo.toml`, `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | burhan | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs` |
| 2026-12-11 | burhan | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs` |
| 2026-12-11 | burhan | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/src/order.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/src/order.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/proofs.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan | `src/pixels.rs` |
| 2026-12-11 | burhan-limits | `Cargo.toml`, `crates/sigha-limits/Cargo.toml`, `crates/sigha-limits/src/lib.rs`, `crates/xtask/src/gates.rs`, `src/lib.rs`, `src/pixels.rs`, `src/util.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/Cargo.toml`, `crates/burhan/README.md`, `crates/burhan/src/machine.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan-limits | `crates/sigha-limits/src/lib.rs`, `src/pdf_raster.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/src/machine.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | lane/rbsp-last-one | `crates/sigha-codecs/src/media/video/h264/nal.rs` |
| 2026-12-11 | appimage | `crates/sigha-squashfs/src/appimage.rs`, `crates/sigha-squashfs/src/lib.rs` |
| 2026-12-11 | appimage | `Cargo.lock`, `Cargo.toml`, `crates/sigha-appimage/Cargo.toml`, `crates/sigha-appimage/src/launcher.rs`, `crates/sigha-appimage/src/pack.rs`, `crates/sigha-squashfs/src/lib.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | lane/appimage-cache-repair | `crates/sigha-appimage/src/launcher.rs`, `crates/sigha-squashfs/src/appimage.rs` |
| 2026-12-11 | lane/guard-counts-allocation | `crates/sigha-codecs/src/media/video/h264/frame.rs`, `crates/sigha-codecs/src/media/video/source.rs` |
| 2026-12-11 | lane/guard-counts-allocation | `fixtures/decoded-size/PROVENANCE`, `fixtures/decoded-size/decoded-size.tsv`, `tests/harness/src/bin/decoded_size_alloc.rs`, `tests/harness/src/bin/decoded_size_guard.rs` |
| 2026-12-11 | lane/guard-counts-allocation | `crates/sigha-codecs/src/media/video/source.rs`, `fixtures/decoded-size/PROVENANCE`, `fixtures/decoded-size/decoded-size.tsv`, `tests/harness/src/bin/decoded_size_guard.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/Cargo.toml`, `crates/burhan/README.md`, `crates/burhan/src/machine.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan-limits | `crates/sigha-base/src/pixels.rs`, `src/pdf_raster.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/src/machine.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/src/divmod.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/peano.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/src/divmod.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/src/divmod.rs`, `crates/burhan/tests/proofs.rs`, `crates/sigha-base/src/pixels.rs` |
| 2026-12-11 | burhan-limits | `crates/burhan/src/divmod.rs`, `crates/burhan/tests/proofs.rs`, `crates/sigha-base/src/pixels.rs` |
| 2026-12-11 | burhan-limits | `Cargo.lock`, `crates/burhan/src/divmod.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs` |
| 2026-12-11 | burhan-limits | `gates/laws/catchall.txt`, `gates/laws/limits.txt` |
| 2026-12-11 | burhan-limits | `gates/laws/castwrite.txt` |
| 2026-12-11 | laws-limits | `crates/sigha-codecs/src/enc/h264/cavlc_enc.rs`, `gates/laws/limits.txt`, `gates/laws/readers.txt`, `tests/data-table-provenance.tsv` |
| 2026-12-11 | laws-limits | `crates/sigha-codecs/src/enc/h264/cavlc_enc.rs` |
| 2026-12-11 | gate | `crates/xtask/src/git_identity.rs` |
| 2026-12-11 | gate | `crates/xtask/src/gates.rs`, `crates/xtask/src/git_identity.rs` |
| 2026-12-11 | gate | `crates/sigha-base/src/pixel.rs`, `crates/sigha-formats/tests/docx_wiring.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | gate | `crates/xtask/src/gates.rs` |
| 2026-12-11 | gate | `.gitattributes`, `fixtures/SHA256SUMS`, `tests/fixtures_are_what_was_committed.rs` |
| 2026-12-11 | fixtures-manifest | `tests/fixtures_are_what_was_committed.rs` |
| 2026-12-11 | lane/guard-counts-allocation | `crates/sigha-formats/tests/zip_corpus_pin.rs` |
| 2026-12-11 | lane/guard-counts-allocation | `crates/sigha-formats/tests/zip_corpus_pin.rs` |
| 2026-12-11 | lane/guard-counts-allocation | `crates/lawha/Cargo.toml`, `crates/sigha-codecs/Cargo.toml`, `crates/sigha-formats/Cargo.toml`, `crates/sigha-net/Cargo.toml` |
| 2026-12-11 | lane/guard-counts-allocation | `.github/workflows/verify.yml` |
| 2026-12-11 | clippy-37 | `crates/burhan/src/divmod.rs`, `crates/burhan/src/order.rs`, `crates/sigha-base/src/pixels.rs`, `crates/sigha-codecs/src/media/video/source.rs`, `crates/sigha-inflate/src/enc.rs`, `crates/sigha-inflate/src/lib.rs`, `crates/sigha-kinds/src/lib.rs`, `crates/sigha-squashfs/src/write.rs`, `src/lib.rs`, `src/zip_dir.rs` |
| 2026-12-11 | clippy-37 | `crates/sigha-codecs/tests/mpeg4_picture_ceiling.rs`, `crates/sigha-fuzz/src/main.rs`, `crates/sigha-fuzz/src/mutate.rs`, `crates/sigha-fuzz/src/target.rs`, `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | clippy-37 | `crates/xtask/src/gates.rs`, `crates/xtask/src/git_identity.rs`, `crates/xtask/src/laws.rs`, `crates/xtask/src/prove.rs` |
| 2026-12-11 | clippy-37 | `gates/laws/limits.txt`, `gates/laws/readers.txt` |
| 2026-12-11 | gate | `crates/xtask/src/laws.rs`, `gates/laws/limits.txt` |
| 2026-12-11 | gate | `.github/workflows/verify.yml`, `crates/xtask/src/gates.rs`, `docs/gate-history.md` |
| 2026-12-11 | gate | `crates/sigha-codecs/src/media/video/mpeg4_decode.rs`, `crates/xtask/src/laws.rs` |
| 2026-12-11 | gate | `.github/workflows/verify.yml`, `docs/gate-history.md` |
| 2026-12-11 | gate | `.github/workflows/landing.yml` |
| 2026-12-11 | gate | `crates/sigha-matrix-check/src/lib.rs` |
| 2026-12-11 | gate | `.github/workflows/landing.yml` |
| 2026-12-11 | gate | `docs/gate-history.md` |
| 2026-12-11 | gate | `.github/workflows/landing.yml` |
| 2026-12-11 | gate | `crates/lawha/src/demo.rs` |
| 2026-12-11 | release-names | `.github/workflows/landing.yml`, `.github/workflows/macos.yml`, `.github/workflows/release.yml`, `tools/asset-name.sh` |
| 2026-12-11 | release-names | `tools/asset-name.sh` |
| 2026-12-11 | release-names | `.github/workflows/landing.yml`, `.github/workflows/macos.yml`, `.github/workflows/release.yml`, `tools/asset-name.sh` |
| 2026-12-11 | gate | `docs/gate-history.md` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs`, `crates/xtask/src/prove.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs`, `crates/xtask/src/prove.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/prove.rs` |
| 2026-12-11 | laws-limits2 | `docs/output-channels.md`, `gates/laws/limits-classes.txt` |
| 2026-12-11 | laws-limits2 | `docs/output-channels.md` |
| 2026-12-11 | laws-limits2 | `crates/sigha-formats/src/warn.rs` |
| 2026-12-11 | laws-limits2 | `crates/lawha/src/audit.rs`, `crates/lawha/src/lib.rs`, `crates/lawha/src/strings.rs`, `crates/lawha/src/warning_fields_tests.rs`, `crates/lawha/src/words.rs` |
| 2026-12-11 | laws-limits2 | `src/lib.rs`, `src/video.rs`, `tests/fallback_output_reopens.rs` |
| 2026-12-11 | laws-limits2 | `src/pdf_raster.rs`, `src/pdf_read.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/prove.rs` |
| 2026-12-11 | laws-limits2 | `docs/output-channels.md` |
| 2026-12-11 | laws-limits2 | `gates/laws/limits-classes.txt` |
| 2026-12-11 | laws-limits2 | `gates/laws/limits-classes.txt` |
| 2026-12-11 | laws-limits2 | `gates/laws/limits-classes.txt` |
| 2026-12-11 | laws-limits2 | `crates/sigha-formats/src/pdf_text.rs`, `src/pdf_raster.rs`, `src/webp/lossy.rs` |
| 2026-12-11 | laws-limits2 | `docs/output-channels.md` |
| 2026-12-11 | laws-limits2 | `crates/sigha-formats/src/pdf_text.rs`, `crates/sigha-formats/src/warn.rs`, `crates/sigha-formats/tests/warn_round_trip.rs` |
| 2026-12-11 | laws-limits2 | `crates/sigha-formats/src/pdf_text.rs`, `src/lib.rs`, `src/pdf_read.rs`, `tests/pdf_nesting_past_the_cap_names_the_reader.rs` |
| 2026-12-11 | laws-limits2 | `docs/limits-written-twice.md` |
| 2026-12-11 | laws-limits2 | `crates/sigha-formats/src/pdf_text.rs` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs`, `gates/laws/limits-shared.txt` |
| 2026-12-11 | laws-limits2 | `docs/limits-that-do-not-limit.md`, `gates/laws/limits.txt` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs`, `gates/laws/castwrite.txt`, `gates/laws/catchall.txt`, `gates/laws/limits-shared.txt`, `gates/laws/limits.txt`, `gates/laws/readers.txt` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs`, `docs/limits-written-twice.md`, `gates/laws/limits-shared-unknown.txt`, `gates/laws/limits-shared.txt` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs`, `docs/limits-written-twice.md`, `gates/laws/limits-shared-unknown.txt`, `gates/laws/limits-shared.txt` |
| 2026-12-11 | laws-limits2 | `gates/laws/catchall.txt` |
| 2026-12-11 | laws-limits2 | `tests/data-table-provenance.tsv` |
| 2026-12-11 | laws-limits2 | `docs/output-channels.md` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `tests/data_table_provenance.rs` |
| 2026-12-11 | laws-limits2 | `docs/output-channels.md` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/laws.rs` |
| 2026-12-11 | laws-limits2 | `docs/docx-reader-silence-sites.md` |
| 2026-12-11 | laws-limits2 | `gates/laws/limits.txt` |
| 2026-12-11 | laws-limits2 | `crates/sigha-formats/src/epub.rs`, `crates/sigha-formats/src/html.rs`, `crates/sigha-formats/src/warn.rs`, `crates/xtask/src/gates.rs`, `docs/gate-history.md` |
| 2026-12-11 | laws-limits2 | `crates/xtask/src/gates.rs` |
| 2026-12-11 | gate-shards | `crates/xtask/src/gates.rs` |
| 2026-12-11 | limits-measured | `gates/laws/limits.txt`, `src/jbig2.rs` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/pdf.rs`, `gates/laws/limits.txt` |
| 2026-12-11 | limits-measured | `Cargo.lock`, `Cargo.toml`, `crates/lawha/Cargo.toml`, `crates/lawha/src/uiicon.rs`, `crates/sigha-base/Cargo.toml`, `crates/sigha-base/src/pixels.rs`, `crates/sigha-codecs/Cargo.toml`, `crates/sigha-codecs/src/media/container/mp4.rs`, `crates/sigha-codecs/src/media/container/mpegts.rs`, `crates/sigha-codecs/src/media/util.rs`, `crates/sigha-formats/Cargo.toml`, `crates/sigha-formats/src/pdf.rs`, `crates/sigha-guardmax/Cargo.toml`, `crates/sigha-guardmax/src/lib.rs`, `crates/sigha-text/Cargo.toml`, `crates/sigha-text/src/font.rs`, `crates/xtask/src/gates.rs`, `gates/laws/castwrite.txt`, `gates/laws/catchall.txt`, `gates/laws/limits.txt`, `gates/laws/lzw.txt`, `gates/laws/readers.txt`, `src/font_source.rs`, `src/jbig2.rs`, `src/pdf_raster.rs`, `src/pdf_read.rs`, `src/util.rs`, `tests/harness/Cargo.toml`, `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | limits-measured | `Cargo.lock`, `tests/harness/Cargo.toml`, `tests/harness/src/bin/fuzz.rs`, `tests/harness/src/bin/guardfiles.rs`, `tests/harness/src/bin/guardmem.rs` |
| 2026-12-11 | limits-measured | `crates/burhan/tests/proofs.rs`, `crates/sigha-base/src/pixels.rs`, `crates/sigha-formats/src/pdf.rs`, `gates/laws/catchall.txt`, `gates/laws/limits-shared.txt`, `gates/laws/lzw.txt`, `tests/harness/src/bin/guardmem.rs` |
| 2026-12-11 | gate-shards | `crates/xtask/src/gates.rs` |
| 2026-12-11 | gate-shards | `crates/sigha-formats/src/pdf.rs`, `tests/harness/src/bin/guardfiles.rs`, `tests/harness/src/bin/guardmem.rs` |
| 2026-12-11 | limits-measured | `gates/laws/catchall.txt`, `gates/laws/lzw.txt` |
| 2026-12-11 | mutation | `crates/xtask/src/laws.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/mutate.rs` |
| 2026-12-11 | mutation | `CONTRIBUTING.md`, `crates/xtask/src/gates.rs`, `docs/mutation-testing.md`, `gates/mutants.txt` |
| 2026-12-11 | mutation | `crates/xtask/src/mutate.rs`, `gates/mutants.txt` |
| 2026-12-11 | gate-shards | `crates/xtask/src/gates.rs` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/pdf.rs`, `gates/laws/catchall.txt`, `gates/laws/lzw.txt`, `gates/mutants.txt` |
| 2026-12-11 | limits-measured | `crates/sigha-base/src/deflate/inflate.rs`, `gates/mutants.txt` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/pdf.rs`, `gates/mutants.txt` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/pdf.rs`, `gates/laws/catchall.txt`, `gates/laws/lzw.txt` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/pdf_text.rs`, `gates/laws/castwrite.txt`, `gates/laws/catchall.txt` |
| 2026-12-11 | limits-measured | `crates/xtask/src/gates.rs` |
| 2026-12-11 | lane/params-jpeg-read | `crates/xtask/src/gates.rs`, `src/jpeg_read.rs` |
| 2026-12-11 | lane/params-jpeg-read | `gates/laws/catchall.txt`, `src/pdf_raster.rs` |
| 2026-12-11 | lane/params-jpeg-read | `src/pdf_raster.rs` |
| 2026-12-11 | formats | `crates/sigha-formats/tests/zip_corpus_pin.rs` |
| 2026-12-11 | gate-shards | `crates/xtask/src/gates.rs` |
| 2026-12-11 | ci | `.github/workflows/verify.yml` |
| 2026-12-11 | fuzz-pdf-limits | `crates/sigha-formats/src/pdf.rs`, `tests/pdf_array_item_budget.rs` |
| 2026-12-11 | fuzz-pdf-limits | `docs/limits-that-do-not-limit.md`, `tests/harness/README.md` |
| 2026-12-11 | fuzz-pdf-limits | `fixtures/foreign/SOURCES`, `fixtures/foreign/type1c.png`, `src/imgconv.rs`, `src/lib.rs`, `src/meta.rs`, `tests/icc_profile_budget.rs` |
| 2026-12-11 | fuzz-pdf-limits | `tests/pdf_page_raster_budget.rs` |
| 2026-12-11 | fuzz-pdf-limits | `tests/jbig2_page_information_budget.rs` |
| 2026-12-11 | fuzz-pdf-limits | `fixtures/fuzz/SOURCES`, `fixtures/fuzz/jbig2-unknown-height.bin`, `src/jbig2.rs`, `tests/jbig2_unknown_height_grow.rs` |
| 2026-12-11 | fuzz-pdf-limits | `tests/pdf_flate_stream_budget.rs` |
| 2026-12-11 | gate | `crates/xtask/src/gates.rs` |
| 2026-12-11 | gate-blindness | `crates/xtask/src/laws.rs` |
| 2026-12-11 | gate-blindness | `crates/xtask/src/laws.rs` |
| 2026-12-11 | gate-blindness | `crates/xtask/src/laws.rs` |
| 2026-12-11 | fuzz-pdf-limits | `gates/laws/catchall.txt`, `gates/laws/lzw.txt` |
| 2026-12-11 | gate-blindness | `crates/xtask/src/laws.rs`, `docs/what-proves-what.md`, `gates/laws/castwrite.txt`, `gates/laws/catchall.txt`, `gates/laws/halfmb.txt`, `gates/laws/limits-shared.txt`, `gates/laws/limits.txt`, `gates/laws/readers.txt` |
| 2026-12-11 | gate-blindness | `crates/xtask/src/laws.rs` |
| 2026-12-11 | gate | `crates/xtask/src/gates.rs`, `crates/xtask/src/guard.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/mutate.rs`, `crates/xtask/src/prove.rs` |
| 2026-12-11 | fuzz | `crates/sigha-squashfs/tests/appimage_footer.rs` |
| 2026-12-11 | clippy | `crates/sigha-text/src/font_cache.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | clippy | `crates/lawha/src/gfx_cpu.rs`, `crates/sigha-base/src/audio.rs`, `crates/sigha-base/src/deflate/inflate.rs`, `crates/sigha-codecs/src/enc/h264/mod.rs`, `crates/sigha-codecs/src/media/audio/fft_mixed.rs`, `crates/sigha-codecs/src/media/audio/flac.rs`, `crates/sigha-codecs/src/media/audio/mdct.rs`, `crates/sigha-codecs/src/media/audio/opus_packet.rs`, `crates/sigha-codecs/src/media/container/mkv.rs`, `crates/sigha-codecs/src/media/container/mpegts.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_i.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_p.rs`, `crates/sigha-codecs/src/media/video/h264/reconstruct.rs`, `crates/sigha-codecs/src/media/video/h264/slice.rs`, `crates/sigha-codecs/src/media/video/hevc/nal.rs`, `crates/sigha-codecs/src/media/video/mpeg4_decode.rs`, `crates/sigha-codecs/src/ocr/gguf.rs`, `crates/sigha-codecs/src/ocr/ocr.rs`, `crates/sigha-codecs/src/ocr/q4.rs`, `crates/sigha-codecs/src/ocr/quant.rs`, `crates/sigha-codecs/src/ocr/vit.rs`, `crates/sigha-codecs/src/simd/mod.rs`, `crates/sigha-formats/src/axml.rs`, `crates/sigha-formats/src/pdf_crypt/aes.rs`, `crates/sigha-formats/src/pdf_crypt/security.rs`, `crates/sigha-scene/src/mesh/gltf.rs`, `crates/xtask/src/gates.rs`, `src/fetch/cli.rs`, `src/font_subset.rs`, `src/jpeg_read.rs`, `src/jpeg_write.rs`, `src/repair.rs`, `src/shaper_norm.rs`, `src/sniff.rs`, `src/svg_draw.rs`, `src/vk/frame.rs`, `tests/harness/src/bin/bn_check.rs`, `tests/harness/src/bin/slice_align.rs`, `tests/harness/src/bin/x509_check.rs` |
| 2026-12-11 | clippy | `crates/lawha/src/gfx_cpu.rs`, `crates/lawha/src/wl_shm.rs`, `crates/sigha-codecs/src/media/audio/aac.rs`, `crates/sigha-codecs/src/media/audio/aac_search.rs`, `crates/sigha-codecs/src/media/audio/flac.rs`, `crates/sigha-codecs/src/media/audio/mp3.rs`, `crates/sigha-codecs/src/media/image/jpeg/coeff.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_res.rs`, `crates/sigha-codecs/src/media/video/hevc/intra.rs`, `crates/sigha-codecs/src/media/video/mpeg4_decode.rs`, `crates/xtask/src/gates.rs`, `src/ccitt.rs`, `src/jbig2.rs`, `src/jpeg_write.rs`, `src/pdf_raster.rs`, `src/pdf_read.rs`, `src/video.rs`, `src/vk/mod.rs`, `tests/bmp_core_header.rs`, `tests/pdf_fixture_pages.rs` |
| 2026-12-11 | clippy | `crates/lawha/src/demo.rs`, `crates/lawha/tests/raster_bands.rs`, `crates/sigha-cli/tests/mcp_pipe.rs`, `crates/xtask/src/gates.rs`, `src/cli.rs`, `src/fetch/cli.rs`, `tests/harness/src/bin/ecdsa_check.rs`, `tests/harness/src/bin/roots_check.rs`, `tests/harness/src/bin/x509_check.rs` |
| 2026-12-11 | clippy | `crates/sigha-codecs/src/enc/h264/mod.rs`, `crates/sigha-codecs/src/media/audio/mod.rs`, `crates/sigha-codecs/src/media/container/flv.rs`, `crates/sigha-codecs/src/media/video/h264/avcc.rs`, `crates/sigha-codecs/src/media/video/h264/cabac.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_i.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_p.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_res.rs`, `crates/sigha-codecs/src/media/video/h264/nal.rs`, `crates/sigha-codecs/src/media/video/h264/slice.rs`, `crates/sigha-codecs/src/media/video/hevc/ctu.rs`, `crates/sigha-codecs/src/media/video/hevc/sps.rs`, `crates/sigha-codecs/src/media/video/mpeg4_decode.rs`, `crates/xtask/src/clippy_sites.rs`, `crates/xtask/src/gates.rs`, `crates/xtask/src/map.rs`, `crates/xtask/src/prove.rs`, `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | clippy | `crates/lawha/src/demo.rs`, `crates/lawha/src/draw_export.rs`, `crates/sigha-codecs/src/media/audio/flac.rs`, `crates/sigha-codecs/src/media/audio/vorbis.rs`, `crates/sigha-codecs/src/ocr/gguf.rs`, `crates/sigha-codecs/src/ocr/tok.rs`, `crates/sigha-draw/tests/draw_dxf.rs`, `crates/sigha-formats/src/pdf_text.rs`, `crates/xtask/src/gates.rs`, `src/gif_write.rs`, `src/pdf_tables.rs`, `src/pdf_text.rs`, `src/vk/mem.rs`, `src/vk/mod.rs`, `src/webp/lossy.rs`, `tests/harness/src/bin/scene_prove.rs` |
| 2026-12-11 | clippy | `crates/sigha-codecs/src/media/audio/vorbis_tables.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | clippy | `crates/lawha/src/browser.rs`, `crates/lawha/src/demo.rs`, `crates/lawha/src/draw_export.rs`, `crates/lawha/src/gfx_vk.rs`, `crates/lawha/src/lang.rs`, `crates/lawha/src/window.rs`, `crates/lawha/src/x11.rs`, `crates/lawha/tests/fill_mesh.rs`, `crates/sigha-base/src/lzw.rs`, `crates/sigha-base/src/refusal.rs`, `crates/sigha-cli/tests/mcp_pipe.rs`, `crates/sigha-codecs/src/enc/mp4_write.rs`, `crates/sigha-codecs/src/media/audio/aac_cpe.rs`, `crates/sigha-codecs/src/media/audio/mod.rs`, `crates/sigha-codecs/src/media/audio/mp3.rs`, `crates/sigha-codecs/src/media/audio/ogg.rs`, `crates/sigha-codecs/src/media/container/avi.rs`, `crates/sigha-codecs/src/media/container/avi_mux.rs`, `crates/sigha-codecs/src/media/container/flv.rs`, `crates/sigha-codecs/src/media/container/mpegts.rs`, `crates/sigha-codecs/src/media/image/jpeg/coeff.rs`, `crates/sigha-codecs/src/media/image/jxl/container.rs`, `crates/sigha-codecs/src/media/util.rs`, `crates/sigha-codecs/src/media/video/color.rs`, `crates/sigha-codecs/src/media/video/h264/cabac.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_res.rs`, `crates/sigha-codecs/src/media/video/h264/dpb.rs`, `crates/sigha-codecs/src/media/video/h264/inter_recon.rs`, `crates/sigha-codecs/src/media/video/h264/reconstruct.rs`, `crates/sigha-codecs/src/media/video/h264/slice.rs`, `crates/sigha-codecs/src/media/video/h264/transform.rs`, `crates/sigha-codecs/src/media/video/hevc/cabac.rs`, `crates/sigha-codecs/src/media/video/hevc/ctu.rs`, `crates/sigha-codecs/src/media/video/hevc/frame.rs`, `crates/sigha-codecs/src/media/video/hevc/nal.rs`, `crates/sigha-codecs/src/media/video/hevc/sps.rs`, `crates/sigha-codecs/src/media/video/hevc/transform.rs`, `crates/sigha-codecs/src/media/video/sequence.rs`, `crates/sigha-codecs/src/ocr/knobs.rs`, `crates/sigha-codecs/src/ocr/model.rs`, `crates/sigha-codecs/src/ocr/ocr.rs`, `crates/sigha-codecs/src/ocr/tok.rs`, `crates/sigha-draw/src/draw/account.rs`, `crates/sigha-draw/src/draw/aci.rs`, `crates/sigha-draw/src/draw/model.rs`, `crates/sigha-formats/src/docx_model.rs`, `crates/sigha-formats/src/pdf_text.rs`, `crates/sigha-ipc/src/dispatch.rs`, `crates/sigha-ipc/src/framing.rs`, `crates/sigha-ipc/src/stage.rs`, `crates/sigha-raster/src/raster/coverage.rs`, `crates/sigha-scene/src/mesh/obj.rs`, `crates/sigha-scene/src/scene/frame.rs`, `crates/sigha-text/src/bidi.rs`, `crates/xtask/src/gates.rs`, `crates/xtask/src/graph.rs`, `crates/xtask/src/map.rs`, `examples/image_pareto.rs`, `src/bmp_write.rs`, `src/docx_edit.rs`, `src/docx_write.rs`, `src/font_source.rs`, `src/font_subset.rs`, `src/gif_read.rs`, `src/imgconv.rs`, `src/jpeg_read.rs`, `src/linebreak.rs`, `src/matrix.rs`, `src/pdf_page_images.rs`, `src/pdf_raster.rs`, `src/pdf_read.rs`, `src/pdf_tables.rs`, `src/pdf_text.rs`, `src/pdf_write.rs`, `src/pix.rs`, `src/repair.rs`, `src/shaper.rs`, `src/sniff.rs`, `src/svg.rs`, `src/svg_draw.rs`, `src/tiff_read.rs`, `src/video_overlay.rs`, `src/vk/frame.rs`, `src/webp/lossy.rs`, `tests/bmp_core_header.rs`, `tests/harness/src/bin/audio_diff.rs`, `tests/harness/src/bin/bn_check.rs`, `tests/harness/src/bin/color_probe.rs`, `tests/harness/src/bin/der_check.rs`, `tests/harness/src/bin/net_check.rs`, `tests/harness/src/bin/tls_check.rs`, `tests/image_writer_roundtrip.rs`, `tests/pdf_text_loss_is_counted.rs` |
| 2026-12-11 | clippy | `crates/lawha/src/demo.rs` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/docx_model.rs`, `crates/sigha-formats/tests/docx_part_limit.rs` |
| 2026-12-11 | limits-measured | `crates/sigha-scene/src/mesh/gltf.rs`, `gates/mutants.txt` |
| 2026-12-11 | fuzz-squashfs | `crates/sigha-squashfs/tests/appimage_footer.rs` |
| 2026-12-11 | main-repair | `tests/harness/Cargo.toml` |
| 2026-12-11 | gate-history-5c | `docs/gate-history.md` |
| 2026-12-11 | main-repair | `Cargo.lock` |
| 2026-12-11 | main-repair | `gates/laws/castwrite.txt`, `gates/laws/catchall.txt`, `gates/laws/halfmb.txt`, `gates/laws/limits.txt`, `gates/laws/readers.txt` |
| 2026-12-11 | main-repair | `crates/xtask/src/laws.rs` |
| 2026-12-11 | gate | `crates/xtask/src/guard.rs`, `crates/xtask/src/mutate.rs` |
| 2026-12-11 | gate | `crates/xtask/src/mutate.rs` |
| 2026-12-11 | main-repair | `.gitignore` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/compat.rs`, `crates/sigha-formats/tests/zip_names_limit.rs`, `src/sniff.rs` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/xlsx.rs`, `gates/mutants.txt` |
| 2026-12-11 | limits-measured | `crates/sigha-formats/src/xlsx.rs`, `gates/mutants.txt` |
| 2026-12-11 | gate-steps | `.github/workflows/verify.yml`, `CONTRIBUTING.md`, `README.md`, `crates/xtask/src/gates.rs`, `crates/xtask/src/laws.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/memory.rs`, `crates/xtask/src/predictions.rs`, `docs/what-proves-what.md` |
| 2026-12-11 | burhan-chain | `crates/burhan/chains/mutants/forged-numeral.chain`, `crates/burhan/chains/mutants/missing-guard.chain`, `crates/burhan/chains/mutants/undeclared-node.chain`, `crates/burhan/chains/render_rgb_bytes.chain`, `crates/burhan/src/bin/burhan-check.rs`, `crates/burhan/src/chain.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/tests/chains.rs` |
| 2026-12-11 | burhan-binds-term | `crates/burhan/src/chain.rs`, `crates/burhan/tests/chains.rs` |
| 2026-12-11 | ci | `fixtures/SHA256SUMS` |
| 2026-12-11 | ci | `src/vk/ffi.rs` |
| 2026-12-11 | ci | `.github/workflows/verify.yml` |
| 2026-12-11 | ci | `tests/no_third_party_code.rs` |
| 2026-12-11 | ci | `crates/sigha-appimage/src/launcher.rs`, `crates/sigha-appimage/src/pack.rs` |
| 2026-12-11 | fuzz-pdf-limits | `crates/sigha-formats/src/pdf.rs`, `gates/mutants.txt` |
| 2026-12-11 | gate-audit | `tests/pdf_raster_picture_budget.rs` |
| 2026-12-11 | ci | `gates/laws/limits-shared.txt` |
| 2026-12-11 | ci | `crates/xtask/src/gates.rs` |
| 2026-12-11 | ci | `crates/xtask/src/laws.rs` |
| 2026-12-11 | ci | `gates/laws/readers.txt` |
| 2026-12-11 | fuzz | `tests/harness/src/bin/fuzz.rs` |
| 2026-12-11 | decoder-sweep | `tests/decoder_sweep.rs` |
| 2026-12-11 | cmap-bound | `gates/laws/castwrite.txt`, `gates/laws/limits.txt`, `src/font_subset.rs` |
| 2026-12-11 | clippy-pin | `crates/xtask/src/clippy_sites.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | clippy-burndown | `crates/lawha/src/win.rs`, `crates/xtask/src/gates.rs`, `gates/laws/catchall.txt`, `src/lib.rs` |
| 2026-12-11 | clippy-burndown | `crates/sigha-codecs/src/ocr/quant.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | clippy-burndown | `crates/burhan/src/order.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | clippy-burndown | `crates/lawha/src/work.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | clippy-burndown | `crates/burhan/src/chain.rs`, `crates/xtask/src/gates.rs` |
| 2026-12-11 | mcp-txt-warning | `src/lib.rs` |
| 2026-12-11 | rtl-scripts | `crates/lawha/src/demo.rs`, `crates/lawha/src/docx_view.rs`, `crates/lawha/src/i18n_tests.rs`, `crates/lawha/src/tree.rs`, `crates/sigha-text/src/bidi.rs`, `crates/sigha-text/src/script.rs` |
| 2026-12-11 | cast-rows | `gates/laws/catchall.txt` |
| 2026-12-11 | flv-temp-names | `crates/sigha-codecs/src/media/video/source.rs` |
| 2026-12-11 | burhan-t2-definitions | `crates/burhan/README.md`, `crates/burhan/chains/double_3.chain`, `crates/burhan/chains/mutants/wrong-definition.chain`, `crates/burhan/examples/definitions.rs`, `crates/burhan/src/chain.rs`, `crates/burhan/src/defs.rs`, `crates/burhan/src/divmod.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/machine.rs`, `crates/burhan/src/order.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/chains.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/hypotheses.rs`, `crates/burhan/tests/proofs.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan-t2-integers | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/z.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan-t2-integers | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/z.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | scratch-names | `src/util.rs` |
| 2026-12-11 | burhan-t1-ceil-witness | `crates/burhan/src/kernel.rs`, `crates/burhan/tests/ceil.rs` |
| 2026-12-11 | burhan-t1-implication | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/z.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/implication.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/proofs.rs`, `docs/burhan-implication.md`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan-t0-trusted-lists | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/trusted_lists.rs`, `docs/burhan-implication.md` |
| 2026-12-11 | burhan-t1-ztrans | `crates/burhan/README.md`, `crates/burhan/src/z.rs`, `crates/burhan/tests/integers.rs` |
| 2026-12-11 | burhan-t3-or | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | shaped-face | `src/pdf_raster.rs`, `tests/pdf_shaped_face.rs` |
| 2026-12-11 | shaped-face | `src/pdf_raster.rs` |
| 2026-12-11 | shaped-face | `gates/laws/catchall.txt`, `gates/laws/readers.txt` |
| 2026-12-11 | burhan-t3-and | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan-t4-notfalse | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/neg.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan-t5-exists | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs`, `gates/laws/catchall.txt` |
| 2026-12-11 | burhan-t4b-litne | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/lit_ne.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs` |
| 2026-12-11 | burhan-t4b-litne | `crates/burhan/tests/neg.rs` |
| 2026-12-11 | burhan-doc-counts | `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs` |
| 2026-12-11 | identity | `.github/COMMIT-IDENTITY.md`, `.github/workflows/landing.yml`, `CONTRIBUTING.md`, `crates/xtask/src/git_identity.rs` |
| 2026-12-11 | burhan-t1-mul-assoc | `crates/burhan/src/peano.rs`, `crates/burhan/tests/mul_assoc.rs` |
| 2026-12-11 | burhan-t1-mul-assoc | `crates/burhan/src/peano.rs` |
| 2026-12-11 | direction-by-script | `crates/lawha/src/tree.rs`, `crates/sigha-formats/src/pdf_text.rs`, `crates/sigha-text/src/bidi.rs`, `crates/sigha-text/src/script.rs`, `src/docx_write.rs`, `src/epub_write.rs`, `src/odt_write.rs`, `src/pdf_tables.rs`, `src/pdf_text.rs`, `src/pdf_write.rs` |
| 2026-12-11 | rtl-faces | `crates/lawha/src/demo.rs`, `crates/lawha/src/docx_view.rs`, `crates/sigha-text/src/bidi.rs`, `gates/laws/catchall.txt`, `src/text_tex.rs` |
| 2026-12-11 | rtl-faces | `crates/lawha/src/docx_view.rs`, `crates/lawha/src/tree.rs` |
| 2026-12-11 | induction-vacuous-step | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs` |
| 2026-12-11 | burhan-readme-no-line-count | `crates/burhan/README.md` |
| 2026-12-11 | laws-shared-render-budget | `gates/laws/limits-shared.txt` |
| 2026-12-11 | laws-rows-with-no-caller | `crates/sigha-base/src/audio.rs`, `crates/sigha-base/src/color.rs`, `crates/sigha-base/src/pixels.rs` |
| 2026-12-11 | burhan-budget-binding | `crates/burhan/tests/chains.rs` |
| 2026-12-11 | codecs-padded-picture-binding | `Cargo.lock`, `crates/sigha-codecs/Cargo.toml`, `crates/sigha-codecs/src/media/video/h264/frame.rs` |
| 2026-12-11 | laws | `crates/xtask/src/laws.rs` |
| 2026-12-11 | burhan-assertion-name | `crates/burhan/tests/chains.rs` |
| 2026-12-11 | burhan-drop-sigha-base | `Cargo.lock`, `crates/burhan/Cargo.toml` |
| 2026-12-11 | burhan-every-rule-carries-its-hypotheses | `crates/burhan/tests/hypotheses.rs` |
| 2026-12-11 | burhan-t5-pow | `crates/burhan/README.md`, `crates/burhan/src/defs.rs`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/lit_ne.rs`, `crates/burhan/tests/mul_assoc.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/pow.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs`, `gates/laws/catchall.txt`, `gates/laws/limits.txt` |
| 2026-12-11 | burhan-t5-pow | `crates/burhan/tests/trusted_lists.rs` |
| 2026-12-11 | burhan-t5b-powcongr | `crates/burhan/README.md`, `crates/burhan/src/kernel.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/tests/and.rs`, `crates/burhan/tests/defs.rs`, `crates/burhan/tests/exists.rs`, `crates/burhan/tests/hypotheses.rs`, `crates/burhan/tests/integers.rs`, `crates/burhan/tests/lit_ne.rs`, `crates/burhan/tests/mul_assoc.rs`, `crates/burhan/tests/neg.rs`, `crates/burhan/tests/or.rs`, `crates/burhan/tests/pow_congr.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/trusted_lists.rs` |
| 2026-12-11 | ci-one-run | `.github/workflows/verify.yml` |
| 2026-12-11 | clippy-pin-scan-explicit-counts | `crates/xtask/src/clippy_sites.rs` |
| 2026-12-11 | burhan-test-names-say-what-they-check | `crates/burhan/tests/chains.rs`, `crates/burhan/tests/lit_ne.rs` |
| 2026-12-11 | burhan-trusted-why | `crates/burhan/src/peano.rs` |
| 2026-12-11 | burhan-t1-field-width | `crates/burhan/README.md`, `crates/burhan/src/machine.rs`, `crates/burhan/tests/proofs.rs`, `crates/sigha-codecs/src/enc/mp4_write.rs`, `docs/what-proves-what.md`, `gates/laws/limits.txt`, `src/gif_write.rs` |
| 2026-12-11 | burhan-t1-field-width | `src/gif_read.rs`, `src/gif_write.rs` |
| 2026-12-11 | burhan-t6-total | `crates/burhan/README.md`, `crates/burhan/src/lib.rs`, `crates/burhan/src/total.rs`, `crates/burhan/tests/total.rs` |
| 2026-12-11 | burhan-assume-needs-its-question-mark | `crates/burhan/src/machine.rs` |
| 2026-12-11 | checkout-the-merge-result | `.github/workflows/verify.yml` |
| 2026-12-11 | burhan-mul-cancel | `crates/burhan/src/peano.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | claims-matrix | `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv` |
| 2026-12-11 | main-runs-do-not-cancel | `.github/workflows/verify.yml` |
| 2026-12-11 | burhan-divmod-total | `crates/burhan/src/divmod.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | ci-pr-runs | `.github/workflows/landing.yml`, `.github/workflows/macos.yml`, `.github/workflows/verify.yml` |
| 2026-12-11 | force-push-guard | `docs/force-push-guard.md` |
| 2026-12-11 | claims-matrix | `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv` |
| 2026-12-11 | claims-matrix | `gates/matrix/burhan.tsv` |
| 2026-12-11 | claims-matrix | `CONTRIBUTING.md`, `crates/xtask/src/main.rs`, `crates/xtask/src/matrix.rs`, `docs/burhan-matrix.md`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | claims-matrix | `crates/xtask/src/matrix.rs`, `docs/burhan-matrix.md`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | critic/render-streams-lost | `crates/sigha-formats/src/pdf.rs`, `src/lib.rs`, `src/pdf_raster.rs`, `src/pdf_read.rs`, `src/pdf_render_loss_tests.rs` |
| 2026-12-11 | critic/tool-path-progress | `src/video.rs`, `tests/tool_path_progress.rs` |
| 2026-12-11 | critic/mp4-desc-len | `crates/sigha-codecs/src/enc/mp4_write.rs`, `crates/sigha-codecs/src/media/container/mp4.rs` |
| 2026-12-11 | critic/mp4-desc-len | `crates/sigha-codecs/src/enc/mp4_write.rs` |
| 2026-12-11 | claims-matrix | `crates/burhan/src/bin/burhan-statements.rs`, `crates/xtask/src/matrix.rs`, `docs/burhan-matrix.md`, `gates/matrix/burhan-statements.tsv`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | matrix-red-fix | `.github/workflows/verify.yml` |
| 2026-12-11 | matrix-red-fix | `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | matrix-red-fix | `.github/workflows/verify.yml`, `crates/xtask/src/main.rs`, `crates/xtask/src/wiring.rs`, `docs/gate-history.md`, `gates/wiring.tsv` |
| 2026-12-11 | matrix-red-fix | `crates/xtask/src/matrix.rs`, `docs/burhan-matrix.md`, `docs/gate-history.md`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | pdf-table-tests-cfg-test | `src/lib.rs` |
| 2026-12-11 | matrix-red-fix | `crates/xtask/src/matrix.rs` |
| 2026-12-11 | ci | `.github/workflows/verify.yml` |
| 2026-12-11 | edit-fidelity | `src/docx_edit.rs` |
| 2026-12-11 | edit-fidelity | `src/docx_edit.rs` |
| 2026-12-11 | edit-fidelity | `src/docx_edit.rs` |
| 2026-12-11 | edit-fidelity | `gates/laws/limits.txt`, `src/xlsx_write.rs` |
| 2026-12-11 | cast-bounds | `crates/xtask/src/laws.rs`, `gates/laws/castwrite.txt`, `gates/laws/limits.txt`, `src/repair.rs` |
| 2026-12-11 | pdf-text | `src/pdf_write.rs`, `src/shaper.rs`, `src/text_tex.rs`, `tests/gsub_type5.rs`, `tests/pdf_arabic_text_reads_back.rs` |
| 2026-12-11 | burhan-report-coverage | `crates/burhan/src/peano.rs`, `crates/burhan/src/total.rs`, `crates/burhan/tests/report_coverage.rs` |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/src/order.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/src/z.rs`, `crates/burhan/tests/report_coverage.rs` |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/src/peano.rs`, `crates/burhan/tests/scheme_declarations.rs` |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/src/order.rs`, `crates/burhan/tests/scheme_declarations.rs` |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/tests/scheme_declarations.rs` |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/src/peano.rs`, `crates/burhan/tests/trusted_lists.rs` |
| 2026-12-11 | burhan-report-reachability | `crates/burhan/README.md` |
| 2026-12-11 | burhan-report-coverage | `crates/xtask/src/matrix.rs`, `docs/burhan-matrix.md`, `gates/matrix/burhan-statements.tsv`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | laws-rekey | `gates/laws/castwrite.txt`, `gates/laws/catchall.txt`, `gates/laws/limits.txt`, `gates/laws/readers.txt` |
| 2026-12-11 | laws-symbol-keys | `crates/xtask/src/laws.rs` |
| 2026-12-11 | warnings-pdfwrite | `gates/laws/readers.txt`, `src/pdf_write.rs` |
| 2026-12-11 | burhan-pow-batch | `crates/burhan/src/peano.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/tests/proofs.rs` |
| 2026-12-11 | burhan-pow-batch | `docs/burhan-matrix.md`, `gates/matrix/burhan-statements.tsv`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | burhan-pow-batch | `crates/burhan/src/peano.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/tests/proofs.rs`, `crates/burhan/tests/scheme_declarations.rs`, `docs/burhan-matrix.md`, `gates/matrix/burhan-statements.tsv`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | burhan-chain-premises | `crates/burhan/src/chain.rs`, `crates/burhan/tests/chain_rules.rs` |
| 2026-12-11 | burhan-chain-premises | `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | gates-trailer | `CONTRIBUTING.md`, `crates/xtask/src/git_identity.rs`, `crates/xtask/src/hooks.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/push.rs`, `gates/gates-trailer-legacy.txt`, `gates/wiring.tsv`, `tools/hooks/pre-push` |
| 2026-12-11 | push-credentials | `crates/xtask/src/push.rs` |
| 2026-12-11 | warnings-dir-cleanup | `crates/xtask/src/gates.rs` |
| 2026-12-11 | concurrency-main-per-commit | `.github/workflows/verify.yml` |
| 2026-12-11 | critic/tiff-pin-split | `tests/tiff_corpus_pin.rs` |
| 2026-12-11 | critic/tiff-supplied-rows | `tests/tiff_declared_size_budget.rs` |
| 2026-12-11 | critic/tiff-supplied-rows | `src/tiff_read.rs`, `tests/tiff_corpus_pin.rs` |
| 2026-12-11 | guard-dir | `crates/xtask/src/guard.rs` |
| 2026-12-11 | critic/win32-warnings | `crates/lawha/src/win32.rs` |
| 2026-12-11 | laws-lzw-rekey | `CONTRIBUTING.md`, `gates/laws/lzw.txt` |
| 2026-12-11 | ci | `.github/workflows/verify.yml` |
| 2026-12-11 | apt-retries | `.github/workflows/landing.yml`, `.github/workflows/release.yml` |
| 2026-12-11 | mutate-originals | `crates/xtask/src/guard.rs` |
| 2026-12-11 | landing-per-commit | `.github/workflows/landing.yml` |
| 2026-12-11 | casts-list | `crates/xtask/src/casts.rs`, `crates/xtask/src/clippy_sites.rs`, `crates/xtask/src/git_identity.rs`, `crates/xtask/src/laws.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/push.rs`, `gates/laws/casts.txt`, `gates/laws/castwrite.txt`, `gates/wiring.tsv` |
| 2026-12-11 | xtask-stamp | `CONTRIBUTING.md`, `crates/xtask/src/main.rs` |
| 2026-12-11 | casts-list | `crates/xtask/src/casts.rs`, `gates/laws/casts.txt` |
| 2026-12-11 | fixtures | `.github/workflows/verify.yml`, `CONTRIBUTING.md`, `Cargo.lock`, `crates/xtask/Cargo.toml`, `crates/xtask/src/fixtures.rs`, `crates/xtask/src/git_identity.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/push.rs`, `docs/fixtures.md`, `gates/fixtures/no-real-fixture.tsv`, `tools/hooks/pre-push` |
| 2026-12-11 | fetch-backoff | `src/fetch/cli.rs`, `src/fetch/transfer.rs` |
| 2026-12-11 | qari-words | `crates/lawha/src/strings.rs`, `docs/output-channels.md`, `src/doctor.rs`, `src/qari.rs` |
| 2026-12-11 | qari-words | `crates/lawha/src/strings.rs` |
| 2026-12-11 | fuzz | `tests/jbig2_tiny_page.rs` |
| 2026-12-11 | jbig2-witness | `gates/laws/casts.txt` |
| 2026-12-11 | fuzz-xml-refusal | `src/sniff.rs`, `tests/xml_refusal.rs` |
| 2026-12-11 | laws-cast-guards | `gates/laws/limits.txt` |
| 2026-12-11 | contrib-collatz-note | `CONTRIBUTING.md` |
| 2026-12-11 | guard-drops-absent-slot | `crates/xtask/src/guard.rs` |
| 2026-12-11 | codecs-frame-new-reads-the-rule | `crates/sigha-codecs/Cargo.toml`, `crates/sigha-codecs/src/media/video/h264/frame.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/sps.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/inter_recon.rs`, `crates/sigha-codecs/src/media/video/h264/mod.rs`, `crates/sigha-codecs/src/media/video/h264/reconstruct.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/cavlc.rs`, `crates/sigha-codecs/src/media/video/h264/nal.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/cabac_init.rs`, `crates/sigha-codecs/src/media/video/h264/mb.rs`, `crates/sigha-codecs/src/media/video/h264/motion.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/cabac_i.rs`, `crates/sigha-codecs/src/media/video/h264/cabac_p.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/cabac_i.rs`, `crates/sigha-codecs/src/media/video/h264/inter_recon.rs`, `crates/sigha-codecs/src/media/video/h264/mod.rs`, `crates/sigha-codecs/src/media/video/h264/nal.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/cabac_res.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/intra.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/p_slice.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/dpb.rs`, `crates/sigha-codecs/src/media/video/h264/slice.rs`, `crates/sigha-codecs/src/media/video/h264/sps.rs`, `crates/sigha-codecs/tests/h264_sps_bounds.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/mod.rs`, `crates/sigha-codecs/src/media/video/hevc/sps.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/hevc/sps.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/hevc/sps.rs` |
| 2026-12-11 | casts-h264 | `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | casts-h264 | `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | casts-h264 | `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | casts-h264 | `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | casts-h264 | `gates/laws/halfmb.txt` |
| 2026-12-11 | casts-h264 | `gates/laws/limits.txt` |
| 2026-12-11 | casts-h264 | `crates/xtask/src/casts.rs`, `gates/laws/casts.txt` |
| 2026-12-11 | test-shards | `.github/workflows/verify.yml` |
| 2026-12-11 | what-proves-fifteen | `docs/what-proves-what.md` |
| 2026-12-11 | burhan-eleven-bounds | `crates/burhan/src/bounds.rs`, `crates/burhan/src/lib.rs`, `crates/burhan/tests/bounds.rs`, `docs/burhan-bounds.md`, `docs/burhan-matrix.md`, `gates/laws/limits.txt`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | burhan-eleven-bounds | `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | burhan-eleven-bounds | `crates/burhan/tests/bounds.rs`, `docs/burhan-bounds.md`, `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | tempdir-unique | `tests/harness/src/bin/annex_b_dispatch.rs`, `tests/harness/src/bin/cli_check.rs`, `tests/harness/src/bin/fuzz.rs`, `tests/harness/src/bin/guardfiles.rs`, `tests/harness/src/bin/pdf_tables_truth.rs`, `tests/harness/src/bin/repair_writes.rs`, `tests/harness/src/bin/stream_scan.rs`, `tests/harness/src/bin/term_replay.rs`, `tests/harness/src/lib.rs`, `tests/harness/src/tempdir.rs` |
| 2026-12-11 | contrib-one-platform | `CONTRIBUTING.md` |
| 2026-12-11 | harness-stream-scan-list | `crates/xtask/src/gates.rs` |
| 2026-12-11 | len-bounds | `crates/xtask/src/casts.rs`, `gates/laws/casts.txt`, `src/png_read.rs` |
| 2026-12-11 | casts-h264 | `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | lanes-row-optional | `CONTRIBUTING.md`, `crates/xtask/src/clippy_sites.rs`, `crates/xtask/src/git_identity.rs`, `crates/xtask/src/lanes.rs`, `crates/xtask/src/main.rs`, `gates/wiring.tsv` |
| 2026-12-11 | README | `CONTRIBUTING.md` |
| 2026-12-11 | limits-measured | `crates/sigha-codecs/src/media/video/hevc/pps.rs`, `crates/sigha-codecs/tests/hevc_pps_tile_limits.rs`, `gates/laws/limits.txt` |
| 2026-12-11 | test-debug-level | `Cargo.toml`, `crates/xtask/src/lanes.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-base/src/lib.rs`, `crates/sigha-base/src/size.rs`, `crates/sigha-codecs/src/media/container/avi_mux.rs`, `crates/sigha-codecs/src/media/util.rs`, `crates/xtask/src/casts.rs`, `gates/laws/casts.txt` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/media/video/h264/p_slice.rs`, `gates/stream-scan/examined.txt`, `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-base/src/size.rs`, `crates/sigha-formats/src/zip.rs`, `crates/xtask/src/casts.rs`, `gates/laws/casts.txt` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/enc/mp4_write.rs`, `crates/xtask/src/casts.rs`, `gates/laws/casts.txt` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/enc/mp4_write.rs` |
| 2026-12-11 | casts-h264 | `crates/sigha-codecs/src/enc/mp4_write.rs`, `crates/xtask/src/casts.rs`, `gates/laws/casts.txt`, `gates/laws/limits.txt` |
| 2026-12-11 | README | `CONTRIBUTING.md` |
| 2026-12-11 | matrix-inventory-stamp | `crates/xtask/src/matrix.rs`, `docs/burhan-matrix.md`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | trailer-cites-tree | `crates/xtask/src/git_identity.rs`, `gates/gates-trailer-legacy.txt` |
| 2026-12-11 | burhan-one-way-to-a-theorem | `crates/burhan/src/kernel.rs` |
| 2026-12-11 | macos-one-run | `.github/workflows/macos.yml` |
| 2026-12-11 | casts-cache-keyed-by-tree | `crates/xtask/src/casts.rs` |
| 2026-12-11 | push-cites-tree | `crates/xtask/src/push.rs` |
| 2026-12-11 | delete-dead-files | `gates/laws/readers.txt`, `src/lib.rs`, `src/shaper_corpus.rs`, `src/shaper_norm.rs` |
| 2026-12-11 | proofs-counts-nothing | `crates/burhan/tests/proofs.rs`, `crates/xtask/src/casts.rs`, `gates/laws/casts.txt`, `gates/matrix/unbound-tests.tsv` |
| 2026-12-11 | matrix-pin-not-stamp | `crates/xtask/src/matrix.rs`, `gates/matrix/burhan.tsv`, `gates/matrix/unbound-tests.tsv`, `gates/matrix/unclaimed.tsv` |
| 2026-12-11 | casts-h264 | `crates/xtask/src/casts.rs`, `gates/laws/casts.txt`, `tests/harness/src/bin/stream_scan.rs` |
| 2026-12-11 | gates | `crates/xtask/src/casts.rs`, `crates/xtask/src/lanes.rs`, `crates/xtask/src/wiring.rs` |
| 2026-12-11 | gates | `CONTRIBUTING.md`, `crates/xtask/src/git_identity.rs`, `crates/xtask/src/push.rs` |
| 2026-12-11 | clippy-burndown | `crates/sigha-codecs/src/media/video/h264/p_slice.rs`, `crates/sigha-codecs/tests/hevc_pps_tile_limits.rs`, `crates/sigha-formats/src/pdf_text.rs`, `crates/xtask/src/gates.rs`, `crates/xtask/src/laws.rs`, `crates/xtask/src/main.rs`, `crates/xtask/src/matrix.rs`, `crates/xtask/src/wiring.rs`, `src/video.rs`, `tests/foreign_files.rs`, `tests/harness/src/bin/stream_scan.rs`, `tests/pdf_arabic_text_reads_back.rs` |
| 2026-12-11 | gates | `crates/xtask/src/git_identity.rs` |
| 2026-12-12 | gates | `crates/xtask/src/git_identity.rs` |
| 2026-12-12 | ci | `.github/workflows/verify.yml` |
| 2026-12-11 | burhan-tactics | `crates/burhan/src/lib.rs`, `crates/burhan/src/peano.rs`, `crates/burhan/src/pow.rs`, `crates/burhan/src/tactics.rs`, `docs/burhan-matrix.md`, `docs/burhan-tactics-measured.md` |
| 2026-12-12 | gates | `crates/xtask/src/git_identity.rs` |
| 2026-12-11 | deflate-try-from | `crates/sigha-base/src/deflate/crc.rs`, `crates/sigha-base/src/deflate/enc.rs`, `crates/sigha-base/src/deflate/inflate.rs`, `crates/sigha-base/src/deflate/zlib.rs`, `crates/sigha-inflate/tests/refusal.rs`, `crates/xtask/src/casts.rs`, `gates/laws/casts.txt`, `gates/laws/limits.txt` |
