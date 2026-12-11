# The night's order

Rule 5 in `CONTRIBUTING.md` says a path has one owner at a time and that the
night's order is written down before the work starts. This is where it is
written: one row per lane, added before the lane starts and not edited after.

**Push rule.** Any branch containing work is pushed to the remote immediately, as
a draft pull request, before any further work on it. No commit may exist only in a
local workspace. The download side holds no push credentials, so the agent that
owns the branch is the one that pushes it.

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
| 2026-12-11 | build-cache | `.github/workflows/verify.yml` (the linux job restores `target/` before the toolchain step and saves it at the end; `target/debug/incremental` is excluded, and the key carries the run id so the newest build is the one restored), `.github/LANES.md` (this row). Workflow-only: no source file changes |
