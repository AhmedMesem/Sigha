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
| 2026-12-10 | gate | `crates/xtask/src/main.rs` |

The next lane adds its row before it starts. A lane that needs a path another
lane holds asks that lane first, and the answer goes in the row.

The `Lane:` trailer in a commit names a lane here. A commit whose trailer is not
in this file, or whose paths belong to another lane's row, is a claim with
nothing behind it, and `git log --name-only` over one night shows the same split.
