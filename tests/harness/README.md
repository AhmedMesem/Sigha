# The harnesses

Development instruments: encoders, decoders, and the measurement programs a lane
needs to answer a question about a number. None of this ships, and the gate's
fuzz step runs `src/bin/fuzz.rs` rather than anything here.

## Measuring an allocation: read `VmPeak`, not `VmRSS`

A `Vec::with_capacity` over 128 kB is served by `mmap`, and the pages are not
touched until they are written. An untouched reservation costs nothing in RSS, so
`VmRSS` and `VmHWM` both stay flat while the reservation is real and sized by the
file being parsed. Measuring allocation with RSS reads as "nothing was reserved"
on exactly the allocations worth finding.

Read `VmPeak` (peak virtual size) from `/proc/self/status`, which moves the moment
the reservation is made. Read `VmRSS` only to tell a reservation apart from an
allocation that was actually filled in: a `Vec` that was pushed into shows up in
both, one that was only sized shows up in `VmPeak` alone.

Measured on rustc/cargo 1.100.1 (20ddd0171 2026-11-25), debug build, unoptimised
- the numbers are allocation sizes, not speeds:

- `stco` entry count patched to 10,000,000 in a 2,503-byte mp4: `VmPeak` 3,468 kB
  -> 81,596 kB across the `with_capacity` line (+78,128 kB = 80,000,000 bytes,
  10,000,000 x 8), `VmRSS` 2,148 kB -> 2,152 kB, and the next entry read refused
  the file. The reservation came first and left no trace in RSS.
- the same file's sample sizes summing to 40,000,000: `VmPeak` +39,064 kB,
  `VmRSS` flat.

The consequence for a reader that sizes a `Vec` from a field: the cost of the
reservation is invisible in RSS, so a bound that is missing looks harmless in
every profile that measures RSS. And a request larger than the address space does
not show up as a slow path at all - `alloc` returns null, `handle_alloc_error`
aborts the process, and the message is `memory allocation of <n> bytes failed`.

## Which gate decides, and what it permits

A path usually carries more than one bound, and only one of them refuses. A
witness that names the wrong one proves the wrong thing. So each row here says
which guard refuses, which one only speaks, and - the part that took two rounds
to learn - what the guard permits at the moment it answers.

| witness | refuses | speaks only | permits, before it answers |
| --- | --- | --- | --- |
| `tests/pdf_ascii85_stream_budget.rs` | the in-loop checks in `ascii_85` | the check after every filter, which used to be the one that refused | 64 MiB exactly, since `8dfbaa2` |
| `tests/pdf_array_item_budget.rs` | the item comparison in `parse_object`, in front of the parse | the same comparison, which used to run after the push | 1,000,000 items, 50,331,648 bytes of `Obj` |
| `tests/pdf_flate_stream_budget.rs` (old lane) | the inflate's own ceiling through `check_limit` | the same number asked again after every filter | 64 MiB, refused before the buffer is filled |

The instrument for both pdf rows here is a counting global allocator, not
`VmPeak`: the claim is about where a buffer stops, and a buffer that stops at a
ceiling and one that doubles past it differ by a factor of two in a single
allocation, which the allocator reads exactly and the peak only suggests.

`VmPeak` still needs one measurement per process, because it is per process and
never comes back down: two measurements in one binary are one observation.

Two more rules this branch paid for:

- **the size in a ticket is a guess.** A ticket said "a 33-byte png" and the
  smallest file that reaches the guard is 45 bytes; another said "a five-byte
  header" and five bytes reserves nothing. What goes in the test is the size that
  reaches the guard, found by building the small twin the reader itself decodes.
- **a fixture must be able to fail.** A black-on-white picture passes a channel
  swap, and a witness that never reddens is decor.
## One measurement per process

`VmPeak` is per process and never comes back down, so two reservations of the
same size in one process are one observation: the second reuses the range the
first gave back and the peak does not move. Five reservation witnesses in one
test binary therefore means four of them pass without measuring anything at all.
Each witness is its own file, and so its own process, with one measurement in it:
`crates/sigha-codecs/tests/common/mod.rs` holds the reads they share, and the five
witnesses beside it are one test each.

## Which gate decides

A path usually carries more than one bound, and only one of them refuses. So the
table below has two columns for it, and every row fills both: `refuses` is the
guard whose removal lets the allocation through, `speaks only` is the guard that
would still refuse the same file and only changes the sentence. A `-` in the
second column is a claim: nobody found a second one, not that there is none.

| budget | asked in | asked before | refuses | speaks only | witness |
| --- | --- | --- | --- | --- | --- |
| gif frame | `src/video.rs:223` | the frame buffers | `:224`, the only bound that sees count times picture | - | `tests/video_gif_frame_budget.rs` |
| one picture | `src/pdf_raster.rs:843` | `decode_image_with_key` | the decoder's own 80 megapixel limit, 240 MB, asked inside the decode | `fits_budget` at `:843`, which is 1 GiB and would answer first if it were ever reached | `tests/pdf_raster_picture_budget.rs` |
| page raster | `src/pdf_raster.rs:2214` | `vec![255u8; needed]` | `:2214`, nothing downstream | - | `tests/pdf_page_raster_budget.rs` |
| zero accessor | `crates/sigha-scene/src/mesh/gltf.rs:139` | `vec![0.0; cap]` | `:139`, the vertex limit comes after the vector exists | - | `tests/gltf_zero_accessor_budget.rs` |
| declared area | `src/pdf_read.rs:236` | the first `decode_image` | the canvas at `:303`, when the pictures are side by side | `:236`, which decides only for pictures that overlap | `tests/pdf_declared_area_budget.rs` |
| canvas | `src/pdf_read.rs:303` | `Rgb8::from_pixel` | `:303`, in the ordinary case | - | `tests/pdf_canvas_budget.rs` |
| decoded stream | `crates/sigha-codecs/src/media/video/source.rs:64` | the decoder session | `:66` | - | `tests/h264_decoded_size_guard.rs` |
| png declared size | `src/png_read.rs:238` | `unzlib_within(&idat, most)`, `:254` | `check_pixels` at `:238`; with it out, the scanline check answers after 480,935,936 bytes are reserved | - | `tests/png_declared_size_budget.rs` |
| icc profile | `src/meta.rs:288` | the inflate of the iCCP chunk | `ICC_MAX` at `:288`, asked before the inflate | the declared-size check at `:63`, which is the second question and not the one that stops a bomb | `tests/icc_profile_budget.rs` |
| vp8l declared size | `src/webp/lossless.rs:37`, and again at `:72` | `read_pixels`'s `vec![0u32; w * height]`, `:417` | `:72`, the same check inside `stream` | `:37`, which picks the sentence and refuses nothing `:72` would not: with it out the file is still refused, by the sub-image wording | `tests/vp8l_declared_size_budget.rs` |
| decoded pdf stream | `crates/sigha-formats/src/pdf.rs:1236` | the `inflate` of a `FlateDecode` stream | the inflate's own ceiling, `MAX_STREAM` sixty four megabytes at `:8`, through `check_limit` at `inflate.rs:471` | the same number asked again at `:1274`, after the buffer exists, which the Flate arm can never reach; it is the guard the ASCII85 arm leans on | `tests/pdf_flate_stream_budget.rs` |
| ascii85 stream | `crates/sigha-formats/src/pdf.rs:1489` | each group, before it is appended | `:1489` itself, in front of the write since `67d4302` | `:1274`, the same `MAX_STREAM` after every filter, which is the second net now: with the in-loop checks out the stream is still refused there, so the counting allocator is what tells the two shapes apart | `tests/pdf_ascii85_stream_budget.rs` |

A guard whose removal leaves the witness green is in the other doc,
`docs/limits-that-do-not-limit.md`: it has a number and does not refuse.

Two rows carry two gates, and both are named: a row with one name in it is a row
where nobody looked. The column to fill in first is `refuses`, because a witness
that asserts the other one's sentence proves the wrong thing - the first canvas
fixture did exactly that.

The two `pdf_read` rows sit on a cut path: `extract_embedded_images` has no
caller in the binary, and the fuzz harness is the only thing that reaches it. A
gate on a path no user can reach is still a gate, and it is not a defence.

`VmPeak` growth of zero means no allocation above the peak the process had
already reached, not that nothing was allocated: a sixteen megabyte decode under
a 143 MB peak does not move it. The refusal's message is what proves the order;
the peak corroborates it only for sizes well above the baseline.

## Is the green witness sound?

`VmPeak` growth of zero says nothing was allocated above the peak the process had
already reached. So a witness proves the check came before the allocation only
when the allocation it prevents is bigger than that peak. The rule here: write
down the expected allocation, the peak the process stands on before the
measurement, and the ratio between them. Under a tenth is not evidence, whatever
the refusal says.

The fixture is part of the peak. A document built in memory to reach a check
raises `VmPeak` itself, and a fixture that raises it above the allocation being
measured turns a sound witness into a decorative one without touching the code
under test. So every witness records three peaks: the process floor before the
fixture is built, the peak after it, and what the fixture cost. If the fixture
costs more than the allocation the check prevents, the witness is void.

The declared-area witness, as an example of the arithmetic: floor 143,675,392,
after the fixture 189,157,376, so the fixture costs 45,481,984 - fifteen percent
of the 300,160,000 it is measured against, and the peak stays below it. The first
version of that same fixture was built as a `String` through `from_utf8_lossy`,
which writes three bytes for every sample that is not UTF-8: 28 MB of samples
became 84 MB, the peak stood at 367,210,496 before the measurement started, and
the witness proved nothing.

| witness | prevents | peak before | ratio | sound? |
| --- | --- | --- | --- | --- |
| `tests/video_gif_frame_budget.rs` | 11,664,000,000 | 143,675,392 | 81 | yes |
| `tests/pdf_raster_picture_budget.rs` | 30,000,000,000 by the budget, 240,000,000 by the decoder limit that decides | 148,262,912 | 202, 1.6 | yes, and the 1.6 is the row that matters |
| `tests/pdf_page_raster_budget.rs` | 120,000,000,000 | 148,258,816 | 809 | yes |
| `tests/gltf_zero_accessor_budget.rs` | 2,400,000,000, plus 800,000,000 for the index list | 140,976,128 | 17, 23 | yes |
| `tests/pdf_declared_area_budget.rs` | 300,160,000 | 189,157,376 | 1.6 | yes, after the fixture was enlarged |
| `tests/pdf_canvas_budget.rs` | 768,000,000 | 143,675,392 | 5.3 | yes |
| `crates/sigha-codecs/tests/mp4_chunk_count_reservation.rs` | 34,292,645,888 | 140,394,496 | 244 | yes, re-measured one process each |
| `crates/sigha-codecs/tests/mp4_stsc_count_reservation.rs` | 34,292,645,888 | 140,394,496 | 244 | yes |
| `crates/sigha-codecs/tests/mp4_sample_sizes_reservation.rs` | 4,227,874,816 | 140,402,688 | 30 | yes |
| `crates/sigha-codecs/tests/mkv_block_sizes_reservation.rs` | 4,227,874,816 | 140,406,784 | 30 | yes |
| `crates/sigha-codecs/tests/mp4_stsz_count_reservation.rs` | 200,005,120: 40,000,000 of sizes and 160,000,000 of packets | 140,390,400 | 1.4 | yes, and a counting allocator reads 2,071 bytes green against 200,005,120 red |
| `tests/h264_decoded_size_guard.rs` | 537,358,464 | 143,687,680 | 3.7, and the peak is not the instrument | yes, measured with a counting allocator: see below |
| `tests/png_declared_size_budget.rs` | 361,200,001, and 480,935,936 measured with the guard out | 140,832,768 | 2.6 | yes, and the fixture costs nothing: 2,275,066 bytes built under a peak that was already 140 MB |
| `tests/icc_profile_budget.rs` | 619,200,001, and 1,022,300,160 measured with the ceiling back at a gigabyte | 140,898,304 | 4.4 | yes, and the green run moves the peak by nothing at all: the fixture is 3.9 MB and the ceiling stops the buffer at eight |
| `tests/vp8l_declared_size_budget.rs` | 320,077,824 of pixels and another 320,077,824 of rgba, 573,067,264 measured | 140,959,744 | 2.3, 4.1 measured | yes, and the file is 28 bytes |
| `tests/pdf_flate_stream_budget.rs` | 1,073,742,079, and 2,093,920,256 measured with the ceiling out | 141,160,448 | 79, 14.8 measured | yes, and the fixture costs nothing: 6.76 MB of deflate built under a peak that was already 141 MB |
| `tests/pdf_ascii85_stream_budget.rs` | nothing by peak: the buffer is meant to reach the ceiling | 157,634,560 | - | not applicable, and the instrument is the counting allocator instead: the largest single allocation is 67,108,864 with the guard and 134,217,728 without it |

What the table caught: the declared-area witness first carried 48 megapixels of
pictures, 48,000,000 bytes against a 143 MB peak, a ratio of a third. The
pictures could have been decoded and the peak would not have moved - the message
was the only thing the witness proved. It carries four 7504 by 10000 pictures
now.

Where the peak cannot see the allocation, the allocator can. The decoded-stream
ceiling is a claim about order - the guard is asked before anything is allocated
- and its red state allocates nothing at all, because the stream carries no
slices, so there is no peak to read. That witness counts instead: during the
whole call from `to_gif` to the refusal, 5,140 bytes are allocated and the
largest single allocation is 2,048 bytes, against one picture's 488,064. Put one
picture buffer in front of the guard and the same test fails, at 493,204 bytes
allocated and 488,064 in one request.

A one bit picture's row is padded to a whole byte, and the decoder answers "no
picture" for a stream that is one row short: 7500 by 10000 at one bit wants 938
bytes a row and 9,380,000 in all, not 9,375,000, and what comes back is a
refusal about the pictures ("none carries an image this reader can extract"),
not about the row. 7504 divides by eight. This cost a round here: the enlarged
fixture failed to decode and it read as a third gate in the way.

## The size in the ticket is a guess

A ticket says "a 33-byte png" or "a five-byte header". That number came from
reading the format, not from running the reader, and twice now it has been wrong
in the same direction - too small, so the file it describes stops before the code
it is meant to test:

- the png witness was ticketed at 33 bytes. A 33-byte png is refused by the
  signature and the chunk walk, and `check_pixels` is never asked; 45 bytes is
  the smallest file that reaches it with a header claiming ten billion pixels.
- the vp8l witness was ticketed at five bytes. With the megapixel limit taken
  out, a five-byte header is refused by the bitstream being one bit short of the
  size it promises, and reserves nothing; reaching the allocation took a 28-byte
  file whose stream decodes to a flat picture.

So the number written in the test is not the ticket's number: it is the size that
reaches the guard, and the ticket's number is a hypothesis to be measured. The
rule that follows from it, and it is the cheap half of every witness:

**build the small twin first.** Before the fixture that is meant to be refused,
build the smallest version the reader accepts and watch the reader decode it -
same generator, same writer, one step down in size. A generator that writes the
wrong signature, or MSB-first where the reader reads LSB-first, produces a file
the reader refuses for a reason that has nothing to do with the guard, and the
witness then passes green while proving the generator's mistake. Both of the
above were found that way, and the vp8l one only after the header came out as
`0xf4` where the format wants `0x2f`.

The pdf stream witness is the same lesson a third time, with the bit order of a
different format: deflate packs its stream low bit first, its Huffman codes most
significant bit first, and its two header fields least significant bit first, so
one writer has to do all three. Its twin is three copies of a 258-byte match,
which the same `inflate` the reader calls must decode into 775 zero bytes - the
count and the bytes, not just "it decoded".

## A ceiling that comes from the file is not a ceiling

Every `with_capacity(n)` and every `unzlib(.., n)` whose `n` was read out of the
document is asking the document how much memory it may have. The number looks
like a bound and is not one: it is a description of what the file says it is, and
a file that says it is forty gigabytes gets forty gigabytes.

So the rule here is that a cap computed from document bytes has to pass a fixed
gate before it is used. Two sites were found on one night of looking, and both
are in this branch's history:

- `src/meta.rs:288` inflated a png's colour profile under `crate::zlib::unzlib`,
  which hands every caller a gigabyte whatever it is decompressing. A 3.9 MB png
  held 1,022,300,160 bytes. Fixed in `ecf42e1`: `ICC_MAX`, four megabytes, asked
  before the inflate, plus the profile's own declared size as the second check.
- `crates/sigha-squashfs/src/lib.rs:327` and `:379` hand `zlib_inflate` a cap of
  `superblock.block_size`, a `u32` read from the image header at `:109`. The only
  check on it is `:129`: not zero and a power of two. `2^31` passes both, so the
  inflate takes a two gigabyte cap, and `out` is never compared against the
  file's declared `file_size`. Not fixed: the crate has no caller in the binary
  (`rg squashfs src/` is empty), so it is shipped code on an unreachable path,
  which is a ticket rather than a defence.

A cap that comes from the file is worse than a cap that is merely too large: a
too-large constant is wrong in one place and can be measured, while a cap read
from the document is different for every file and never shows up in a test that
uses a well-formed one.

## Taking the guard out

A green witness can read the guard or read the message the guard writes. The test
that tells them apart: remove the guard, run the witness, put the guard back. A
witness that goes red without its guard reads the guard.

Each of the nineteen was done that way, one at a time, with the source restored
from a copy before the next one and `git status` empty after each.

| witness | the guard, removed | what the witness did |
| --- | --- | --- |
| `tests/video_gif_frame_budget.rs` | `if pixels > GIF_MAX_FRAME_BYTES`, `src/video.rs:224` | killed: SIGKILL |
| `tests/pdf_raster_picture_budget.rs` | `fits_budget` made to return true | wrong refusal: the decoder's own limit answers instead of the budget |
| `tests/pdf_page_raster_budget.rs` | `.filter(|n| *n <= MAX_RENDER_BYTES)`, `src/pdf_raster.rs:2218` | killed: SIGKILL |
| `tests/gltf_zero_accessor_budget.rs` | the `filter` on the element count, `gltf.rs:189` | wrong refusal: "index count 100000000 is not a multiple of 3" |
| `tests/pdf_declared_area_budget.rs` | `if declared > MAX_DECODED_PIXELS`, `src/pdf_read.rs:236` | decoded the page: four pictures, canvas composed, `page-001.png` written, 23.1 s |
| `tests/pdf_canvas_budget.rs` | `if total > MAX_CANVAS_PIXELS`, `src/pdf_read.rs:303` | killed: SIGKILL |
| `tests/h264_decoded_size_guard.rs` | `if needed > MAX_DECODED_BYTES`, `source.rs:66` | wrong refusal: "this clip has no frames to show" |
| `crates/sigha-codecs/tests/mp4_chunk_count_reservation.rs` | `if nchunks > d.len().saturating_sub(base) / entry` | "the refusal reserved 34,292,645,888 bytes before refusing" |
| `crates/sigha-codecs/tests/mp4_stsc_count_reservation.rs` | `if nent > d.len().saturating_sub(base) / 12` | "the refusal reserved 34,292,645,888 bytes before refusing" |
| `crates/sigha-codecs/tests/mp4_sample_sizes_reservation.rs` | `if total > d.len() as u64` in `extract` | "the refusal reserved 4,227,874,816 bytes before refusing" |
| `crates/sigha-codecs/tests/mkv_block_sizes_reservation.rs` | `if total > d.len() as u64` | "the refusal reserved 4,227,874,816 bytes before refusing" |
| `crates/sigha-codecs/tests/mp4_stsz_count_reservation.rs` | `} else if count > d.len()`, `mp4.rs:174` | read as a track: "a 2503 byte file claiming 10000000 samples was read as 1 track(s)" |
| `tests/png_declared_size_budget.rs` | `crate::util::check_pixels("png", ih.width, ih.height)?`, `src/png_read.rs:238` | "the refusal reserved 480,935,936 bytes before refusing", and the message became the scanline check's |
| `tests/icc_profile_budget.rs` | `ICC_MAX` put back to `1 << 30`, the gigabyte `unzlib` used to hand every caller | "the refusal reserved 1,022,300,160 bytes before refusing", and the refusal became the declared-size one |
| `tests/icc_profile_budget.rs` | the declared-size check in `profile`, `src/meta.rs:63` | kept a profile that declares 500 bytes and holds 200 |
| `tests/vp8l_declared_size_budget.rs` | both `MAX_PIXELS` checks, `src/webp/lossless.rs:37` and `:72` | decoded it: 16384 by 4884, 320,077,824 bytes of rgba, and the peak grew 573,067,264 |
| `tests/vp8l_declared_size_budget.rs` | the header check at `:37` alone | still refused, by the identical check inside `stream`, so the witness reddened on the sentence rather than on the allocation |
| `tests/pdf_flate_stream_budget.rs` | the ceiling on the Flate arm, `inflate::inflate(body, MAX_STREAM)` made `usize::MAX`, `pdf.rs:1236` | "the refusal reserved 2,093,920,256 bytes of a 1,073,742,079 byte stream before refusing", in 2.97 s |
| `tests/pdf_ascii85_stream_budget.rs` | the three in-loop checks in `ascii_85`, `pdf.rs:1489` | "one allocation of 134217728 bytes, past the 67108864 byte ceiling the buffer should stop at" |
| `tests/pdf_ascii85_stream_budget.rs` | `decode_stream`'s own check, `if data.len() > MAX_STREAM`, `pdf.rs:1274` | stayed green: the in-loop check refuses first now, so `:1274` is the second net and not the one that decides |

The four numbers are the four numbers the soundness table lists under
"prevents", now measured rather than derived: removing the check lets the same
arithmetic through to the allocator, and the reservation the guard was there to
stop is the reservation that happens.

Three witnesses do not fail with a message. The gif frame, the page raster and
the canvas prevent allocations larger than this machine, so the red state is the
process being killed - which is what the guard prevents, and why those three
cannot be measured by the peak either.

The decoded-stream witness fails on its message and not on its allocator bound:
with the guard gone the call returns a different refusal before the bound is
reached. The bound would catch a guard moved to after the allocation; it does
not fire here.

One limit on what this shows. The mutation proves the witness reads the guard,
not that a user reaches the path: the declared-area and canvas rows still sit
behind `extract_embedded_images`, which has no caller in the binary.

The pass also found a guard with no witness, which is what the method is for. The
first mutation tried on the sample-sizes row was the wrong check: `extract`'s
total is not the parser's. The fixed-size branch of `stsz` refuses a count larger
than the file at `crates/sigha-codecs/src/media/container/mp4.rs:174`, and
removing it left every witness green, because the sample-sizes witness hands
`extract` a packet list of its own and never parses a table.

`mp4_stsz_count_reservation.rs` is the input that parses one: the real 64x48
fixture with two fields in `stsz` changed, its sample size and its count, so the
count is what the reader acts on and no box length bounds it. The branch is the
ordinary one and not a corner: the fixture as shipped carries a sample size of
1672 and a count of 1, so every fixed-size file is read here. Green, 2,071 bytes
allocated in all and the largest request 256 bytes, peak growth 0. Red, guard
removed: 200,005,120 bytes in all, 160,000,000 in one request, peak 140,390,400
-> 273,297,408, and the file is read as a track with one packet.

## Files from other writers

The same question as the mutation pass, asked of the corpus rather than of the
guards: a reader checked only against this tree's own writer agrees with it by
construction, including where both are wrong. `fixtures/foreign` holds files
produced by programs that have never seen the tree - ffmpeg, a browser's print
pipeline, LibreOffice's icon theme, pdfTeX, qpdf, ghostscript - and beside each
one that program's own decode of it. `tests/foreign_files.rs` compares what our reader makes of the
file against what the producer says the file holds, and each row has a fault
recorded against it that reddens it:

| witness | the fault put in the reader | what happened |
| --- | --- | --- |
| `a_jpeg_from_another_encoder_...` | `ycbcr_to_rgb` returns blue, green, red | the jpeg row fails, and nothing else |
| `a_gif_from_another_encoder_...` | the colour table is read backwards | the gif row fails |
| `a_bmp_from_another_encoder_...` | a 24-bit row is read forward, so BGR stays BGR | the bmp row fails |
| `a_tiff_from_another_encoder_...` | the three samples are assembled backwards | the tiff row fails |
| `a_webp_from_another_encoder_...` | `to_pix` emits blue, green, red | the webp row fails |
| `an_svg_from_another_writer_...` | `render` ignores the scale it is handed | the svg row fails on the size |
| `an_flv_from_another_muxer_...` | a picture tag's data starts one byte early | the flv row fails on the samples |
| `a_pdf_encrypted_by_another_writer_...` | the key derivation reads its selector `% 2` where the format says `% 3` | the decrypt row fails: the words are not the producer's |
| `a_pdf_that_needs_a_password_...` | the encryption check falls through to "not encrypted" | the refusal row fails: the file opens, or says something other than that it needs a password |
| `a_pdf_whose_fonts_are_type_1c_draws_...` | `sigha_text::cff::Program::parse` returns nothing | the type 1c picture row fails on the mean, 6 against 4, and the pixels past 128 go from 457 to 10,648 |

Two things the fixtures had to learn. The first photo was black text on white,
and a channel swap went through it untouched - the fixture could not fail - so
every picture row now asserts the file is colourful before comparing it. And
the first SVG was an icon whose ring is a gradient stroke, which this renderer
does not draw: the comparison would have been measuring a known gap rather than
the reader, so the fixture is one with two solid fills and no gradients.

A third thing the fixtures had to learn, and the sharpest: a page whose fonts
are Type 1C does not need the CFF program to give up its text. With both CFF
parsers in this tree disabled the words still come out identical, because a page
whose fonts carry an encoding never consults the program to read its text. So
the type 1c words row is not a witness of the CFF reader; it is the first entry
under "A row that stays green" below. The picture row is the witness, and it is
compared against ghostscript's raster rather than against ink, because a
substituted face can carry nearly the same amount of ink and different glyphs -
19,864 pixels to 20,604 on the CID-keyed page of the same document. That
substitution is written up as a ticket in `docs/pdf-render-silence-sites.md`; it
is not fixed here.

What is still missing, and is a different kind of gap: nothing here exercises
the Wavefront OBJ, STL, PLY or glTF readers (the only models in the tree are the
harness's own), or the GGUF reader (no model file). Those readers have never
decoded a file that was not produced by this tree.

## A row that stays green

A test that passes with the reader it is named after taken out is not evidence
about that reader. It is still worth keeping when it pins a fact a later change
could break, but it belongs here and not in the table above, so that nobody
reads it as proof of something it never measured.

| row | what it proves | what it does not prove |
| --- | --- | --- |
| `a_pdf_whose_fonts_are_type_1c_gives_the_words_its_producer_does` | a pdf from another writer whose fonts are Type 1C gives up its text to us letter for letter - 1085 letters against poppler's `pdftotext` | nothing about the CFF program. With `pdf_cff::parse` returning nothing, and with `sigha_text::cff::Program::parse` returning nothing, the row is still green: the page's fonts carry an encoding, so reading its text never consults the program. The picture row above is the CFF witness. |
