# Third-party notices

Vendored third-party code is listed here, one section per project: what was taken, where it came
from, and the licence it is used under.

## oxideav-h264 (H.264 decoder source)

`crates/sigha-codecs/vendor/oxideav-h264` is a copy of the decoder from
[`github.com/OxideAV/oxideav-h264`](https://github.com/OxideAV/oxideav-h264), taken at
upstream commit `a777d0f` (release v0.2.0) and added in this repository by commit
`2420100`. It is 40 Rust source files plus the upstream `LICENSE`, 81,597 lines of Rust.

Licence: MIT. Copyright (c) 2026 Karpelès Lab Inc. The upstream licence text is kept
beside the code at `crates/sigha-codecs/vendor/oxideav-h264/LICENSE`; the MIT terms
require that copyright notice and permission notice be included in all copies, which is
why that file travels with the source.

What was taken and what was not: the decoder only. The encoder modules
(`src/encoder/` and `src/h264_encoder.rs`) are not taken, and their two module
declarations are deleted from the vendored `src/lib.rs`, because this project only
decodes. File names and layout are upstream's, so a diff against `a777d0f` still shows
what we change.

**This code is not compiled.** No module declares it anywhere in the workspace: there is
no `mod h264_vendor` in `crates/sigha-codecs/src/lib.rs` or under
`crates/sigha-codecs/src/media/video/`, and nothing outside the vendor directory
references the directory or any name inside it. The vendored files refer to themselves
through the path they would have if mounted (`crate::media::video::h264_vendor::…`), and
that mount does not exist, so no build compiles a line of it and no binary in a release
contains it. It is here to be read and modified as a working copy, which is also why the
notices file records it: it is source in the tree under someone else's licence, and the
obligation follows the copy, not the build.
