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
# One limit, two places

**The rule.** A number that decides whether a file is refused has one site. When
it is written twice, the two copies can move apart: one is edited, the other
stays, and the file is refused by whichever one the code reaches first - or
accepted, if the one that moved was the one that decided.

Neither entry below is fixed here. Both were found by taking a guard out and
watching which one answered.

## 1. `MAX_PIXELS` for a WebP lossless image - `src/webp/lossless.rs:37` and `:72`

The same check, on the same two numbers, written twice in the same file:

```rust
// :37, in decode
if width as u64 * height as u64 > crate::util::MAX_PIXELS { ... "the header claims ..." }
// :72, at the top of stream
if width as u64 * height as u64 > crate::util::MAX_PIXELS { ... "a sub-image ..." }
```

`decode` parses the header and calls `stream(width, height, ..)`, so `stream` is
asked the same question about the same pair. Measured on a 28-byte file that
declares 16384 by 4884 (`tests/vp8l_declared_size_budget.rs`):

- both checks in place: refused by `:37`, "the header claims 16384 x 4884 pixels";
- `:37` removed: still refused, now by `:72`, "a sub-image past the megapixel
  limit" - the file is safe, the sentence is different;
- both removed: decoded, 320,077,824 bytes of rgba.

So `:37` does not refuse anything `:72` would not; its only effect today is the
wording. That is the shape to be afraid of: either copy can be edited alone and
nothing breaks until the other one is edited too, and then a well-formed file
that `stream` would have accepted is refused by a header check that nobody
changed, or a malformed one is accepted because the copy that moved was the one
that decided.

The fix, when it is taken: one check in `stream` (it sees the top-level image
and every sub-image), with `decode` passing nothing but the numbers; the
sentence for the top-level case comes from the same site. That changes the
message the witness asserts, so the witness changes with it.

## 2. `MAX_PIXELS` = 80,000,000 for a raster - `crates/sigha-base/src/pixels.rs:101` and `crates/sigha-base/src/pixel.rs:83`

Two modules in the same crate, both holding the same number, both with their own
refusal and their own wording:

- `pixels.rs` (`check_pixels`): "the picture claims W x H pixels (N megapixels),
  which is too large to open safely; the limit is 80 megapixels" - used by every
  decoder: `png_read.rs:240`, `tiff_read.rs:510`, `gif_read.rs:57`,
  `jpeg_read.rs:346`, `pdf_read.rs:533`, `imgconv.rs:44`;
- `pixel.rs` (`checked_pixels`, private): "image: WxH is N pixels, past the
  80000000 this program holds in one image" - used by `Image::filled` (`:101`)
  and `Image::from_vec` (`:111`).

The doc comment on the second says outright that "the number is the one
src/util.rs already holds a decoded image to". A comment is not a shared
constant: raising the decoder ceiling to 120 megapixels leaves the constructors
at 80, and a picture a decoder accepts then fails in the conversion that follows,
with a different sentence and no hint that a limit was the reason.

Ranked second, and it has to be said plainly: neither constructor has a caller
in this tree. `rg 'Image::filled|Image::from_vec'` returns one line, a test inside
`pixel.rs` itself, and `rg 'pixel::Image'` outside that file returns nothing - the
only thing anything uses from the module is `RgbF32`, in `color.rs:1`. So today
the drift would be silent rather than dangerous, and it becomes dangerous the day
a decoder takes the short path through `Image::filled`. Recorded because a number
with two homes is the defect, not the crash it has not caused yet.

The fix, when it is taken: `pixel.rs` re-exports `pixels::MAX_PIXELS` and calls
`check_pixels`, so one number and one sentence cover both.

A note on the comment itself, because it is the part that will mislead the next
person: it points at `src/util.rs` for the number, and `src/util.rs` does not hold
the number - it re-exports `pixels::MAX_PIXELS` at `:752` and wraps
`pixels::check_pixels` at `:757`. So the comment names a place that holds no
value of its own, and someone editing `pixel.rs:83` reads it as "this is the same
number as the one place", edits one of the two, and has no way to notice the
other. A dead reference in a comment is worse than no comment: it reads as a
guarantee.

## What to look for elsewhere

The question is not "is the constant duplicated" but "does more than one site
decide the same refusal". A copy that no path reaches is a smaller problem than
two that both do. The check is the one this branch already runs: take the guard
out and see which one answers. If the answer is a different sentence rather than
a decoded file, there are two.

And the inventory this asks for has to read the value, not the name: `MAX_DEPTH`
has four definitions and three of them are different concepts, so an inventory by
name raises false alarms and, worse, hides the real pairs behind them. Two
constants with the same value and the same job are one finding; two with the same
name and different jobs are none.
