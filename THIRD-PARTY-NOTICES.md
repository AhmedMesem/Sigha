# Third-party notices

This repository vendors code from two projects.

Three files come from the WordCraft project (`github.com/storytold/wordcraft`) at commit
`78f8a5f4c0160e02a6a66c5bdae56db0adc81186`, used under the Apache License, Version 2.0.
The full licence text is in `LICENSE-APACHE`. They are documented below.

One directory, `crates/sigha-codecs/vendor/oxideav-h264`, comes from the oxideav-h264
project under the MIT License. It is documented at the end of this file, and it is **not
compiled into this program**: see that section before assuming anything in it ships.

## WordCraft attribution

Reproduced from the WordCraft `NOTICE` file (Apache-2.0 section 4(d)):

```
WordCraft
Copyright (c) 2026 ArtCraft Team and the WordCraft contributors.
Licensed under the MIT License or the Apache License, Version 2.0, at your option
(LICENSE-MIT, LICENSE-APACHE).

The ArtCraft name, wordmark and logos in docs/brand/ are trademarks of the ArtCraft Team. They are
not open source and are not covered by the license above; their terms are in
docs/brand/LICENSE-brand.txt.
```

The rest of that NOTICE covers bundled fonts, dictionaries, hyphenation patterns, UI icons and
Rust dependencies of the WordCraft application. None of that material is present here: these three
files are pure Rust with no assets and no crate dependencies, so those notices are excluded under
Apache-2.0 section 4(d) as not pertaining to this derivative work.

No WordCraft or ArtCraft name, wordmark or logo is used in this repository, its UI, its logs or
its messages (Apache-2.0 section 6 grants no trademark rights).

## Files

| File here | Upstream path | Upstream sha256 (unmodified) | Lines |
|---|---|---|---|
| `crates/sigha-formats/src/link.rs` | `crates/doc/src/link.rs` | `73ce5ba891800949cd1d4a52fcae74c841743e7f46bc2a13497f7d8966a8603a` | 218 |
| `crates/sigha-formats/src/symbol_fonts.rs` | `crates/doc/src/symbol_fonts.rs` | `73a58925b5a01d9db6fd5a6eedef73e64a307d810c61039c8e76adee9c5069e8` | 335 |
| `src/pixels.rs` | `crates/geom/src/pixels.rs` | `c23606c62d759cc2758ab7ae85f44dbd672fb2b76042b8eac206c2e26ea91bc0` | 98 |

Every vendored file carries a header naming its upstream path, the commit, the licence and what
changed (Apache-2.0 section 4(b)). The `mod pins` test module at the foot of each file is ours,
not upstream, and stays if the file is rewritten.

## Changes made to the vendored files

- All four: the module is self-contained; none of them had crate-local imports to remove.
- `link.rs`: one `let` chain in `hyperlink_target` desugared to a nested `if let`, so the file
  compiles under this workspace's settings; the crate's clippy denials are relaxed for this file.
- `symbol_fonts.rs`: crate clippy denials relaxed for this file.
- `pixels.rs`: `#[expect(clippy::...)]` rewritten as `#[allow(clippy::...)]` because this
  workspace denies unfulfilled lint expectations.
- No algorithm, table, constant or policy was changed in any of the four.

## Upstream licence

WordCraft is dual-licensed `MIT OR Apache-2.0`; this repository takes it under Apache-2.0. The
upstream `LICENSE-MIT` is not reproduced because we are not relying on it.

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
