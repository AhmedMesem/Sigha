# Sigha

A file converter that runs on your own machine: pictures, documents, PDF, meshes,
audio and video, with Arabic as a first-class language rather than an afterthought.

Written in Rust with no external crates, so it builds and converts with nothing
from the network. What it can convert is a table it prints for you, pair by pair,
rather than a promise in a list.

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

`sigha --doctor` reports, feature by feature, what this build can do on the
machine it is running on, and prints the sentence a person would see when
something is unavailable.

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

## Contributing

A push to main goes through `cargo xtask gates` on the tree that is landing, and
nothing else. What the seven steps check, what the two pins are, and what the gate
does not cover are in `CONTRIBUTING.md`.

## Licence

MIT. Copyright (c) 2026 Ahmed Mesem. See `LICENSE`.

Third-party material is listed in `NOTICE`: five items. The Adobe core-font
advance widths in `crates/sigha-base/src/std14_widths.rs`, under Adobe's AFM
permission notice; the floor plan used as test input at
`fixtures/draw/floorplan.dxf`, MIT; the fonts embedded in the PDF test
fixtures in `fixtures/pdf/` - seven faces under the SIL Open Font License
1.1 and one under Apache 2.0, present only as subsets inside those fixtures, so
the program uses no font from them and ships none; the six faces it does ship, in
`assets/fonts/`; and the Unicode character data in `src/shaping_data.rs` and
`src/linebreak.rs`. Everything third-party in this repository is under a
permissive licence.

Nothing is fetched from a registry: `Cargo.lock` holds this workspace's own
packages and nothing else. Code copied in from another project is a different
arrangement, and it is allowed - it has to be Rust, it has to be MIT, Apache-2.0
or BSD, it keeps its upstream identifiers so that a diff against the commit it
came from shows what was changed here, and `NOTICE` records the file, the source,
the commit and the licence text kept beside the copy. `tests/no_third_party_code.rs`
holds both of those lines, so neither arrives quietly.
