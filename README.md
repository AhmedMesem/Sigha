# Sigha

Sigha opens, edits and converts files on the machine it runs on: pictures,
documents, PDF, meshes, audio and video, with Arabic as a first-class language
rather than an extra.

It is a Rust workspace with no crates.io dependency at all. `Cargo.lock` lists
this workspace's own packages and nothing else, so a checkout builds and converts
with nothing from the network. Two faces sit on the same engine: a window that
shows a file and edits a `.docx` in place, and a command line that converts one
file to another and prints a line saying what it wrote.

What a build can convert is a table the program prints itself:

```sh
sigha --matrix
```

That table is the answer, not a list in a document, this one included: it comes
from the same data the window and the command line read, so it cannot promise a
conversion the build does not have. At this commit it reads 102 input formats
and writes 22 output targets, and every cell says whether that pair goes
through, what it needs from the machine, or why it is refused.

A route also carries what it costs - text without layout, shape without
materials, one frame out of a video - and the window shows those under the target
before the button is pressed.

What does not work yet is near the end of this file, in plain words. It is not a
short list.

## Build

Requirements: a Rust compiler, and nothing else. Every manifest declares
`rust-version = "1.100"`, so anything older is refused by name instead of failing
somewhere inside the build: 1.100 is the minimum the manifests name, 1.100.1 is
the version this tree is built and tested with, and the workflows pin 1.100.

```sh
cargo build --release --offline --locked -p sigha-cli
./target/release/sigha --version     # sigha 0.1.0 (<commit>+clean)
```

`-p sigha-cli` because the workspace holds more than one binary: the app, the OCR
tool, the harness instruments, the examples. `cargo run` cannot choose between
them, so the package is named.

On x86_64 the build passes `-C target-cpu=x86-64-v2` (`.cargo/config.toml`): the
binary needs a CPU from 2009 or later and will not load on anything older.

### Linux

That build is the whole story; there is no system library to install. The window
needs a Wayland or X11 session. Vulkan makes it faster, and without Vulkan the
window opens on the CPU presenter with the same output, slower - `sigha --doctor`
says which one is in use.

`.github/workflows/landing.yml` builds the release files on `ubuntu-22.04`: a
`.tar.gz` with the binary at the root, a `.deb`, an `.rpm`, an `.AppImage`, a
Windows zip, the exe itself, and one checksum file over all of them.

### Windows

Native, with the MSVC toolchain:

```powershell
cargo build --release --offline --locked -p sigha-cli
.\target\release\sigha.exe --version
```

Cross-compiled from Linux, which is how the published exe is made:

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --offline --locked -p sigha-cli --target x86_64-pc-windows-gnu
```

That needs `mingw-w64`. The icon is compiled into the exe, by `windres` on a gnu
target or `rc.exe` from the Windows SDK on a native build; the build script in
`crates/sigha-cli` searches the SDK's own directories because a plain
`cargo build` does not have them on `PATH`.

The release exe is a Windows GUI program (PE subsystem 2), so a console script
has to wait for it rather than read a pipe: `Start-Process -Wait`.

What has run, in `.github/workflows/windows-exe.yml` on `windows-latest`: the exe
is built, it prints its version and `--matrix`, it converts a PNG to a JPEG, and
it refuses a missing input. What has not run: the window, on Windows.

### macOS

```sh
CARGO_PROFILE_RELEASE_LTO=false cargo build --release --offline --locked -p sigha-cli
```

LTO is off on purpose: fat LTO crashes this toolchain's LLVM on arm64, and a
compiler crash is not a diagnostic about this code.

`.github/workflows/macos.yml` runs on `macos-latest` (arm64): it builds, runs the
binary it built, bundles `dist/Sigha.app` with the fonts, `NOTICE` and `LICENSE`,
signs it ad-hoc, makes a dmg, and runs the copy inside the dmg. What has not run:
the window, on macOS.

## Run

```sh
sigha photo.png photo.jpg    # convert; the output's extension names the target
sigha report.pdf             # the window, on that file
sigha                        # the window, on nothing
sigha --matrix               # what this build converts, pair by pair
sigha --doctor               # what this machine has, feature by feature
sigha --help                 # the usage block; --version for the version
sigha --licenses             # the third-party notices this binary carries
```

Exit status: 0 when the work was done; 1 when a conversion refused or failed, or
the window could not open, with no display for one; 2 for an argument it does not
know, or a path that is not a file when the window was asked to open it. A
refusal is a sentence saying what was not written, not a stack trace.

Other entry points, all of them in `--help`:

- `sigha --mcp [--root DIR]...` runs a tool server on stdin and stdout for an
  agent. Two tools: `convert`, and `review`, which lists the changes this session
  staged. Accept is not on that surface: accepting is the person's click in the
  window. With no `--root` the server may touch no path at all, and without
  `--allow-direct-writes` it will not replace a file that is already there.
- `sigha --get <url> --out <path>` writes a link to a file, and
  `sigha --fetch <address> --root <dir> --out <file>` does the same from a
  listing. The rule the layer is built on: a download that says it succeeded while
  the file is incomplete is worse than one that fails, so the last byte is
  checked.
- `sigha --pe <file.exe>` and `sigha --elf <file.so>` print a header report for a
  Windows or a Linux executable.

`SIGHA_BACKEND=vulkan|cpu` pins a renderer. Any other value, or a pinned backend
that cannot start or is not the one drawing, exits 2.

## What it can open, edit and convert today

Three columns, because they are three different answers: whether the window draws
it, whether it can be edited, and whether it converts with nothing installed.
`partial` means some files of that family work and the rest are refused by name.

| family | window draws it | edit | converts with nothing installed | state |
| --- | --- | --- | --- | --- |
| Pictures - PNG, JPEG, WebP, BMP, TIFF, GIF | yes | no | to each other | working |
| PDF | yes, page by page | no | to DOCX, ODT, EPUB, RTF, Markdown, HTML, TXT, XLSX through its tables, and PNG or JPEG pages | working, with the losses named |
| DOCX | yes, in the editor | yes, in place | to PDF, ODT, EPUB, RTF, Markdown, HTML, TXT | working |
| ODT, EPUB, RTF, Markdown, HTML, TXT, CSV, TSV, XLSX, PPTX | Markdown, HTML and TXT as text; the rest not yet | no | to PDF and to each other; PPTX is read only | working, with no preview for the office files |
| Meshes - STL, OBJ, glTF, GLB | no | no | to each other | working in the command line |
| Drawings - DXF | yes, as geometry | no | to PDF and PNG | working |
| Audio - WAV, FLAC, MP3, AAC; M4A, M4B, MKA and Ogg per codec | no | no | to WAV and FLAC | partial: Opus is refused by name |
| Video - MP4, M4V, MOV, TS, M2TS, AVI, MKV, 3GP, 3G2 | no | no | one frame to PNG, JPEG or TIFF; the audio track to WAV or FLAC; an animation to GIF; MP4 to MP4 | partial: see below |
| OCR - a page to Markdown, HTML or text | - | - | no: this build carries no OCR reader | refused by name |

The column says "window draws it" and not "supported" because the window and the
converter are at different distances: the converter reads far more than the
window paints.

### Video, in the detail it deserves

The decoders in the tree are MPEG-4 Part 2 (Simple Profile, 16x16 motion) and
H.264. H.264 is a subset and says so where it stops: intra and P slices, one
slice per picture, one reference list in output order, 4:2:0, 8-bit, the 4x4
transform. The parameter sets' transform_8x8_mode_flag and the scaling lists they
can state are read and carried, so a file that allows the 8x8 transform and codes
none of it decodes; a macroblock that does code one is refused at that flag, and
a picture whose slices are arithmetic-coded and that allows the transform is
refused before its macroblocks are read, because that path does not read the flag
yet. The reconstruction is the 4x4 transform only, and the scaling lists reach it.
B and SP slices, I_PCM, other chroma formats, other bit depths, reference list
reordering and a second slice in a picture are refused with a sentence naming the
one that stopped it. Each of those sentences names the property of the file that
stopped the decoder, and where in the picture it did, rather than a feature this
build lacks: the reader of a refusal is holding a file, and the question they are
asking is whether their file will work. The refusals are listed in
`crates/sigha-codecs/src/media/video/h264/p_slice.rs`, beside the code that would
have to change.

Encoding: MP4 output goes through our own encoder first and falls back to a
program outside the build only when ours declines the file, which is why that cell
is a `*` in the matrix and not an `=`.

### OCR

This build carries no OCR reader. The image-to-text route refuses with one
sentence that says exactly that - "this build carries no OCR reader: it cannot
read text out of a picture, so nothing was written" - from the command line, the
window and the JSON report alike, and it writes no file.

A second engine is written in the tree, in `crates/sigha-codecs/src/ocr/`
(`model.rs`, `vit.rs`, `q4.rs`, `quant.rs`, `tok.rs`, `vlimg.rs`, `gemm.rs` and
`gguf.rs`), and it is unverified. It needs a .gguf model file that this tree does
not carry, so no test has ever run it and no build has ever used it. Nothing here
claims otherwise: this build carries no OCR reader at all, and the image-to-text
route says so instead of writing a file.

The shipped binary names exactly one program outside itself: the media tool the
MP4 route falls back to. (The terminal pane starts whatever
shell the person types, and `repair`, `imgconv` and `util` restart this same
binary for one file.) `tests/no_third_party_code.rs` fails when a third name
arrives, and fails again when the media-tool exception is gone, so neither can
outlive the reason it was allowed.

### What is not there yet

- Legacy Office: `.doc`, `.xls`, `.ppt`, `.ods`, `.odp`. The names are known and
  refused; nothing reads them.
- Readers that do not exist: DWG, PLY, 3MF, and the picture formats HEIC, HEIF,
  AVIF, SVG, ICO, TGA, PPM, PGM, DDS, QOI. Each is named in the matrix and refused
  for its missing reader rather than left unknown.
- PPTX output. A `.pptx` is read, never written.
- A picture into a PDF page: there is no route for it, and the matrix counts it
  as a gap rather than a refusal.
- Opus: the packet framing is read, and there is no CELT, SILK or hybrid layer, so
  no Opus stream decodes.
- HEVC: named, no decoder.
- Window panes: meshes, video and audio have code in the tree
  (`src/mesh_preview.rs`, `src/video_overlay.rs`, `src/audio_out.rs`) that the
  window does not reach yet. A mesh or a video opens a tab with nothing drawn in
  it.
- XLSX editing: `src/xlsx_edit.rs` writes a cell and has tests, and nothing in the
  interface reaches it yet.
- Android and iOS. The platform order is Linux, then Windows and macOS, then the
  phones.

## Where things live

The workspace is a root package plus its member crates. The root package is the
application library; `sigha-cli` is the binary.

| path | what it owns |
| --- | --- |
| `src/` | the application: the window, the command line, the conversion routes, the PDF reader and writer, the picture codecs' glue, OCR |
| `crates/sigha-base` | the pieces everything stands on: buffers, endian, pixels and rasters, the error type, hashes, deflate, lzw, bidi, fonts and glyph metrics, the document model, meshes, the drawing model |
| `crates/sigha-codecs` | the media codecs and the OCR engine |
| `crates/sigha-formats` | readers and writers for PDF, DOCX, ODT, EPUB, RTF, XLSX, PPTX (read only), HTML, Markdown and CSV, and the OPC package they share |
| `crates/sigha-net` | the transport: names, sockets, the request protocol |
| `crates/sigha-ipc` | the interface between the window and an agent: transport, the path gate, stages, tools |
| `crates/sigha-ocr` | the OCR tool binary |
| `crates/sigha-cli` | the `sigha` binary: the flags, the window's entry, the icon on Windows |
| `crates/xtask` | the workspace's own commands: the gate, the code map, the screenshot tool |
| `tests/` | integration tests, one file per subject, and `tests/harness`, whose instruments measure what a `#[test]` cannot |
| `fixtures/` | the input files the tests and the instruments read |
| `assets/` | the fonts the program ships, and the icons |
| `examples/` | development examples, not part of the app |
| `shaders/` | shader sources; `cargo xtask regen-shaders` rebuilds the generated ones |
| `.github/workflows/` | landing, verify, mutate, macos, windows-exe, release - the record of what has actually run, where |

Inside `src/`, the files worth knowing first:

| file | what it is |
| --- | --- |
| `matrix.rs` | the support matrix as data: every cell, and the counts `--matrix` prints |
| `lib.rs` | `routes()` and the loss kinds: what each conversion costs |
| `cli.rs` | one input and one output, and the rules for a path |
| `doctor.rs` | the feature list `--doctor` checks, each with the sentence a person sees when it is missing |
| `mcp.rs` | the two tools an agent can call, and the gate every path goes through |
| `docx_edit.rs`, `xlsx_edit.rs` | changing a paragraph or a cell without rewriting the rest of the package |
| `wui/` | the window: one platform layer per OS, the drawing commands, the terminal grid, the interface strings |
| `pdf_read.rs`, `pdf_write.rs`, `pdf_text.rs`, `pdf_tables.rs`, `pdf_raster.rs` | the PDF side, split by what it answers |
| `imgconv.rs`, `png_read.rs`, `jpeg_read.rs`, `tiff_read.rs`, `gif_read.rs`, `webp.rs` | the picture side |

## Tests

```sh
cargo test --offline --workspace
```

Integration tests under `tests/`, one file per subject, more under the crates'
own `tests/`, and unit tests inside the crates. `cargo test --offline
--workspace` runs all of it in one invocation.

There is no gate. Until 11 December 2026 `cargo xtask gates` ran a list of checks
on the tree that was landing and refused the push over the first red one; it now
prints where the checks went and exits 2. CI's required checks are the only
automatic barrier, and they run after the push. Each check is its own command:

```sh
cargo xtask laws --check      # the source-shape lists under gates/laws/
cargo xtask mutate --check    # one deliberate change at a time
cargo xtask fuzz              # every reader, every crash ever found
cargo xtask sweeps            # the root crate's corpus targets
cargo xtask harness-checks    # the harness binaries cargo test never runs
cargo xtask warnings          # distinct warnings, against WARNING_PIN
```

The harness binaries are not `#[test]` cases, so `cargo test` never runs them:
`crates/xtask/src/gates.rs` names the ones the checks run and the ones they do
not, each with the reason it cannot run there.

## Contributing

Nothing has to pass before a push. What each check does, the two pins, and what
none of them cover are in `CONTRIBUTING.md`.

## Licence

MIT. Copyright (c) 2026 Ahmed Mesem. See `LICENSE`.

Third-party material is listed in `NOTICE`, item by item, with the licence that
covers it. `sigha --licenses` prints the notices the binary carries, because a bare
exe has no `NOTICE` beside it.

Code copied in from another project is allowed and is not a crate: it has to be
Rust, MIT, Apache-2.0 or BSD, it lives in a vendor directory, one per upstream
project, with the licence text beside it and an entry in `NOTICE` naming that
directory and the commit it was taken at. The copy keeps upstream's names and
layout, so a diff against that commit shows what was changed here.
`tests/no_third_party_code.rs` holds both lines: no registry package comes back
into the lock, and no copied-in code arrives without its notice.

## Deeper notes

- `cargo xtask map` prints the packages, the dependency edges their manifests
  declare, the module tree with line counts, and the public items of every module;
  `cargo xtask find NAME` and `cargo xtask callers NAME` answer "where is this" and
  "who calls it". All three read the tree when they run and write only stdout.
- The doc comment at the top of a file (`//!`) is where the reasoning lives: why
  a pair with no route is marked nonsense rather than counted as a gap, why the
  gate has seven steps, why the docx editor has no window over the file.
- `.github/COMMIT-IDENTITY.md`: the identity every commit uses, and the history
  rewrite that removed a placeholder one.
- `.github/workflows/`: what has actually run, on which platform, and what is
  type-checked only. `mutate.yml` is the mutation run on a schedule: its verdict
  cannot differ between a pull request and the push that follows it, so it is not
  on the merge path.
- `tests/fuzz/regressions/`: every crash ever found, kept as a file that is fed
  back on every gate run.
