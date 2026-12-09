# Sigha

A file converter that runs on your own machine: pictures, documents, PDF, meshes,
audio and video, with Arabic as a first-class language rather than an afterthought.

Written in Rust with no external crates, so it builds and converts with nothing
from the network. What it can convert is a table it prints for you, pair by pair,
rather than a promise in a list.

**Version 0.1.0, early.** Read "What works today" and "What is not done yet"
below before you rely on it for anything you cannot check.

## Build

```sh
cargo run --release --bin sigha  # build the app and start the window
./target/release/sigha --matrix  # what this build converts, pair by pair
```

The workspace holds a few dozen binaries: the harness instruments, the
development examples, and the app. `cargo run` cannot choose between them, so the
name is required: `--bin sigha`. To build it without starting it,
`cargo build --release -p sigha-cli`.

Each manifest declares `rust-version = "1.100"`, so a compiler older than that
is refused by name rather than failing somewhere inside the build. Edition 2024,
built and tested here with rustc 1.100.1. There are no crates.io dependencies, so
the build also works offline:

```sh
cargo build --release --offline -p sigha-cli
cargo test --workspace
```

## Use

```sh
sigha photo.png photo.jpg      # convert one file to another
sigha --matrix                 # what this build converts, pair by pair
sigha --doctor                 # what this machine is missing
sigha --help                   # the usage block, and --version for the version
sigha                          # the window (needs Wayland or X11)
```

Other entry points:

- `sigha --mcp [--root DIR]...` runs a tool server on stdin and stdout, for an
  agent. With no `--root` it may touch no path at all, and without
  `--allow-direct-writes` it will not replace a file that is already there.
- `sigha --get <url> --out <path>` downloads a link to a file, and
  `sigha --fetch <address> --root <dir> --out <file>` does the same from a
  listing. The fetch layer is built around one rule: a download that says it
  succeeded while the file is incomplete is worse than one that fails.
- `sigha --pe <file.exe>` and `sigha --elf <file.so>` print a header report for a
  Windows or a Linux executable.

Exit status: 0 when the work was done, 1 when it was refused or the input was not
found, 2 for an argument it does not know. A refusal is a sentence that says what
was not written, not a stack trace.

## What works today

Every line here was checked against commit `a63f149`, tree `82d7b410`. The matrix
figures are from a run of `sigha --matrix` at that commit, and the format lists
and the test count are read from the files themselves. The sentences about what a
conversion does to a file are the program's own, and were not re-run here.

- **Pictures.** png, jpg, webp, bmp and tiff read; png, jpg, webp, bmp, tiff and
  gif write. `sigha photo.png photo.jpg` works, and a png to bmp conversion comes
  back pixel for pixel identical.
- **Documents.** pdf, docx, odt, epub, md, html, txt, rtf, xlsx, pptx, csv and
  tsv read; pdf, docx, odt, epub, md, html, txt, rtf and xlsx write. A markdown
  page with a heading, bold text and a table converts to docx, html, txt and pdf.
- **Meshes.** stl, obj, gltf and glb, in and out.
- **Audio.** wav and flac, in and out.
- **Video.** mp4, mkv, mov, avi and others, in-tree for the codecs this build
  decodes.
- **Arabic.** Bidirectional text, letter shaping, right-to-left layout, and error
  sentences in Arabic as well as English.

From `sigha --matrix` on this build: 102 input formats, 22 output formats, 454
routed pairs. 193 of those are handled inside the build with nothing external,
and 56 more are handled inside the build for the codecs this build decodes and
refused for the rest.

## What is not done yet

These are today's behaviour, not a plan.

- **GIF is write-only.** This program writes a GIF and refuses to read one, by
  name. The commonest picture in a chat thread cannot be converted.
- **Video entropy coding.** An h264 stream coded with CABAC is refused by name;
  this build decodes the CAVLC syntax only. That is most phone video and most
  video taken from the web. When the conversion falls back to a program outside
  the build, that program's default is CABAC, so the file it produces can be one
  this build cannot reopen.
- **PDF output needs a font.** Liberation Sans and Noto Naskh Arabic, taken from
  the system font directories, from `assets/fonts` beside the binary, or from the
  folder named by `FILECONV_ASSETS`. On the machine this file was checked on they
  came from the system.
- **The window needs a session.** Wayland or X11; with neither it prints one line
  and exits 1. `sigha --doctor` says which of these a machine is missing.
- **OCR needs the OCR program.** It is a separate program a person installs; when
  it is absent the message says so and names the package for the platform.
- **A .pptx file cannot be written.** The deck this program would produce has no
  slide master, layout or theme, so it refuses rather than let a viewer offer to
  repair the file.
- **Much of the matrix is empty.** 156 routed pairs are always refused, 40 work
  only through a program outside the build, and 1681 input and output pairs have
  no route at all. `sigha --matrix` prints which is which.
- **Some losses are not stated.** A picture with transparency converted to jpg
  loses its alpha channel and the transparent area is painted white, without a
  note. A 16-bit sample is narrowed to 8 bits, without a note. A merged cell in a
  spreadsheet is flattened and a formula cell with no stored result comes out
  empty, without a note.

## The support matrix

`sigha --matrix` prints one row per input format and one column per output, with
a mark in each cell:

| mark | meaning |
| --- | --- |
| `=` | converted inside the build, nothing external |
| `~` | inside the build for the codecs this build decodes, refused for the rest |
| `*` | inside the build for those codecs, through an outside program for the rest |
| `?` | only through a program outside the build |
| `x` | always refused, with a sentence |
| `.` | no route at all |

Below the grid it prints the totals and the reasons for the refusals, so the
document and the program cannot drift apart without one of them being wrong.

## What has to be installed

| for | what |
| --- | --- |
| building | Rust 1.100 or newer |
| the window | a Vulkan driver, or `SIGHA_BACKEND=cpu` to pin the software renderer |
| PDF output | Liberation Sans and Noto Naskh Arabic, from the system fonts, `assets/fonts`, or the folder named by `FILECONV_ASSETS` |
| OCR | the OCR program and the language data for the languages you read |
| video outside the build's codecs | the video program, which the matrix marks with `*` and `?` |

`sigha --doctor` checks all of this and prints what it found, with the sentence a
person would see if it is missing.

## Layout

| path | what it holds |
| --- | --- |
| `src/` | the application: the window, the command line, the conversion routes |
| `crates/sigha-base` | the pieces everything stands on: buffers, endian, pixels, rasters, the error type, hashes, deflate, lzw, bidi, fonts, the document model, meshes |
| `crates/sigha-codecs` | the media codecs and the OCR engine |
| `crates/sigha-formats` | readers and writers for PDF, DOCX, ODT, EPUB, RTF, XLSX, HTML, Markdown and CSV, a reader for PPTX, and the document model they share |
| `crates/sigha-net` | the transport: names, sockets, the request protocol |
| `crates/sigha-ipc` | the interface between the window and an agent: transport, gate, stages, tools |
| `crates/sigha-ocr` | the OCR model runner |
| `crates/sigha-cli` | the binary: subcommands and flags |
| `harness/` | development instruments and fixtures, not part of the application |
| `tests/` | integration tests, one file per subject |
| `shaders/` | the shader sources; the window ships them built, and `cargo xtask regen-shaders` rebuilds them |

## Tests

```sh
cargo test --workspace
```

Thirty integration test files under `tests/`, plus unit tests inside each crate.
A suite count comes from one workspace run, never from a sum of per-package runs,
and passed, failed and skipped are reported as three numbers.

## Licence

MIT. Copyright (c) 2026 Ahmed Mesem. See `LICENSE`.

Third-party material is listed in `NOTICE`. Three items, one line each:

- `crates/sigha-base/src/std14_widths.rs`, advance widths of the fourteen PDF core
  fonts generated from Adobe's AFM files, under Adobe's AFM permission notice.
- `harness/fixtures/draw/floorplan.dxf`, an architectural floor plan used as test
  input, MIT, copyright Ben Nortier.
- `harness/fixtures/pdf/wikipedia-ar-article-page1.pdf`, page 1 of the Arabic
  Wikipedia article on Egypt, CC BY-SA 4.0.

The third is the only item whose licence differs from MIT. Redistributing this
repository carries that licence's attribution and share-alike terms for that one
file.
