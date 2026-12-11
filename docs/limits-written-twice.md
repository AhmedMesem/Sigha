# Limits written in more than one place

The question: which limits are written twice, and does a second copy mean two
different numbers walking two live paths. The inventory is **by value**, not by
name: `MAX_DEPTH` alone has ten definitions and eight concepts (object nesting,
charstring nesting, bidi, squashfs folders, x509 chains, draw model, font
source, zip folders, the file tree), so a name-based sweep raises false alarms
and hides the real one.

Method: every `const NAME: TYPE = <number>` in the tree (838 of them), grouped
by value and by name, then each group read at its sites.

## A correction, corrected

My first pass said `MAX_PIXELS` was one definition and one re-export. That was
wrong, and the fuzz lane was right: there are **two definitions**, both live,
both 80,000,000 - `crates/sigha-base/src/pixels.rs:110` and
`crates/sigha-base/src/pixel.rs:83` - plus `pub use` in `src/util.rs:752`, which
is not a third number. Each file's own `checked_pixels` compares against its own
copy, so raising one and not the other lets one path hold 80,000,000 pixels and
the other 160,000,000. It is now a group in `gates/laws/limits-shared.txt`, and
the comment in `pixel.rs` that sends a reader to `src/util.rs` for the number is
a dead reference, because the number is in that same file eight lines above it.

The two checks in `src/webp/lossless.rs:37` and `:72` are still two checks
against one constant, not two definitions; `:72`'s message just drops the number
that `:37` carries.

The lesson, not the case: a `pub use` is not a third definition, and the two
definitions that each compare against their own copy are both real duplicates.
Seeing `pub use` next to a number says nothing about whether another `const` of
that name exists elsewhere.

## (a) Two different values, both paths live, same concept

None in the const scan. The only one found was the form-nesting depth (8 in the
text path, 16 in the render path), fixed by giving both one measured cap.

## (b) One value today, two live paths

These are the drift risks: the pair is correct now, and nothing fails when one
side is edited.

| limit | value | sites | what drifts if one side moves |
| --- | --- | --- | --- |
| `ATLAS_MAX`, `PICTURES_MAX` | 4096, 4 | `lawha/gfx_cpu.rs:18,20`, `gfx_vk.rs:22,24` | the CPU and Vulkan backends disagree about atlas size, so a document draws differently by machine |
| `TAG_ROWS_PER_STRIP`, `TAG_STRIP_COUNTS` | 278, 279 | `tiff_write.rs:10,11`, `tiff_read.rs:13,14` | a writer and a reader disagree, and the files stop reading |
| `MAX_MATCH`, `MIN_MATCH`, `MAX_CHAIN`, `WINDOW` | 258, 3, 128, 32,768 | `sigha-inflate`, `sigha-base/deflate` | two deflate implementations drift apart on RFC 1951 constants |
| `FIX_*` (twelve constants) | 2446 … 25172 | `jpeg_write.rs:139-150`, `jpeg_read.rs:1201-1212` | the reader and the writer use different JPEG tables |
| `METADATA_SIZE`, `SUPERBLOCK_BYTES` | 8192, 96 | `squashfs/write.rs:30,31`, `squashfs/lib.rs:27,47` | one format written to two different shapes |
| `MAX_STYLE_CHAIN` | 16 | `odt.rs:9`, `docx_model.rs:9` | one nesting rule for two formats |
| `MAX_CODE_LEN` | 15 | `webp/lossless.rs:3`, `webp/encode.rs:8` | a decoder and an encoder disagree |
| `ID_BIT_DEPTH` | 0x6264 | `mkv_write.rs:305`, `mkv.rs:20` | the tag written is not the tag read |

## (c) The same name on different concepts (a false alarm by name)

`MAX_ROWS`: 100,000 in `xlsx.rs:8` (read cap), 1,048,576 in `xlsx_write.rs:197`
(the format's own maximum), 1,200 in `lawha/fs_tree.rs:3` (rows in the file
tree). `MAX_COLS`: 1,024 read cap against 16,384 format maximum. `WINDOW`: 42 in
the window layout against 32,768 in zlib. `MAX_DEPTH`: the ten sites listed
above, eight concepts. None of these is a duplicate; all of them would be
"found" by a sweep that matched names.

## One file, two names, one number

`src/pdf_read.rs:382` and `:384`: `MAX_CANVAS_PIXELS` and `MAX_DECODED_PIXELS`
are both 40,000,000. The split is real, not a leftover:

- `MAX_DECODED_PIXELS` is compared at `:264` against the **sum of every image
  declared on the page**, before any of them is decoded: it caps the memory one
  page's images can ask for together.
- `MAX_CANVAS_PIXELS` is compared at `:331` against **one canvas**, `cw x ch`,
  and at `:218` it caps the source image a page image is sampled from: it caps
  the memory of the picture being built.

Two allocations, two limits, equal by choice. Neither name is wrong, and
merging them would tie the canvas size to the sum of the page's images. What is
missing is one line on each saying what it counts.
