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

## Bundled fonts

`assets/fonts` ships six font files, 2,024,676 bytes in total, under their upstream names. Each
was added in `0f08fa3` and has not been modified since. The family, version and licence below
were read from the name table inside each file, not from the file name, and the licence text for
each family is in `assets/fonts/LICENSES`.

| File | Family | Version | Upstream | Licence | Licence text |
|---|---|---|---|---|---|
| `DejaVuSansMono-Regular.ttf` | DejaVu Sans Mono | 2.37 | DejaVu fonts (dejavu.sourceforge.net) | Bitstream Vera Fonts licence; DejaVu changes public domain | `LICENSES/DejaVu.txt` |
| `DejaVuSansMono-Bold.ttf` | DejaVu Sans Mono | 2.37 | DejaVu fonts | same | `LICENSES/DejaVu.txt` |
| `LiberationSans-Regular.ttf` | Liberation Sans | 2.1.5 | liberation-fonts 2.1.5, digitized data (c) 2010 Google, (c) 2012 Red Hat | SIL Open Font License 1.1, with Reserved Font Name "Liberation" | `LICENSES/LiberationSans-OFL.txt` |
| `LiberationSans-Bold.ttf` | Liberation Sans | 2.1.5 | same | same | `LICENSES/LiberationSans-OFL.txt` |
| `NotoNaskhArabic-Regular.ttf` | Noto Naskh Arabic | 2.021 | notofonts/arabic (github.com/notofonts/arabic) | SIL Open Font License 1.1, no Reserved Font Name | `LICENSES/NotoNaskhArabic-OFL.txt` |
| `NotoNaskhArabic-Bold.ttf` | Noto Naskh Arabic | 2.021 | same | same | `LICENSES/NotoNaskhArabic-OFL.txt` |

Notes on the three families:

- DejaVu Sans Mono 2.37 carries the Bitstream Vera Fonts licence in its own name table, with the
  DejaVu changes in the public domain. `LICENSES/DejaVu.txt` is the DejaVu project's licence file:
  the same Bitstream Vera terms, plus the Arev notice for the glyphs imported from that project.
  The copy inside the font is the same terms reflowed and without the Arev section.
- Liberation Sans 2.1.5 is SIL OFL 1.1 with Reserved Font Name "Liberation". We ship the files
  unmodified and under that name, which the licence allows; a modified copy would have to be
  renamed. The copyright lines in `LICENSES/LiberationSans-OFL.txt` are the ones embedded in both
  files.
- Noto Naskh Arabic 2.021 is SIL OFL 1.1 with no Reserved Font Name; the name table points at
  openfontlicense.org. `LICENSES/NotoNaskhArabic-OFL.txt` is the `OFL.txt` published by
  notofonts/arabic, whose copyright line, "Copyright 2022 The Noto Project Authors", is the one
  embedded in both bundled files. The OFL 1.1 text itself does not change between releases.

## Linux Libertine (test fixture)

One font file, `fixtures/font/LinLibertine_R.otf` (505,280 bytes, sha256
`057bbfa1ac76133c8ae596eff0baf1fd662b2b60e830e6d45cfec5d21489eda3`), is in the tree as a test
fixture. It is the Linux Libertine Regular face, unmodified, and it is used only by
`crates/sigha-base/tests/cff_oracle.rs`. It is an OpenType face with CFF outlines, which no
other file here is, so it is the only input that runs the charstring interpreter. It is **not
bundled into the program** and is not part of `assets/fonts`.

Licence: the font's authors offer it under the GNU General Public License version 2 or later
with the font exception, **and** under the SIL Open Font License 1.1. We use it under the SIL
Open Font License 1.1. The Debian copyright file for the package, which carries the OFL-1.1
text and the copyright line (© 2003-2009 Philipp H. Poll), is kept beside the font as
`fixtures/font/LinLibertine-copyright.txt` (7,091 bytes, sha256
`d1596e5ce3a19be004ca1882be66da33a121189bd18b62586bc8869327a61701`), unchanged. "Linux
Libertine" is a Reserved Font Name of that font; the file is not modified and keeps its name.

`fixtures/font/LinLibertine_R.oracle.txt` is ours: outlines taken from the font by a separate
decoder so the test has an answer the reader did not give itself.
