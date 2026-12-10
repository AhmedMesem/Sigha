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
first gave back and the peak does not move. Four reservation witnesses in one
test binary therefore means three of them pass without measuring anything at all.
Each witness is its own file, and so its own process, with one measurement in it:
`crates/sigha-codecs/tests/common/mod.rs` holds the reads they share, and the four
witnesses beside it are one test each.

## Which gate decides

A path usually carries more than one bound, and only one of them refuses. A
witness that names the wrong one proves the wrong thing: a first canvas fixture
put two pictures side by side, and the refusal it produced was the declared-area
check's, not the canvas's. The order each budget is asked in, and which one
actually decides:

| budget | asked in | asked before | decides? | witness |
| --- | --- | --- | --- | --- |
| gif frame | `src/video.rs:223` | the frame buffers | yes: the only bound that sees count times picture | `tests/video_gif_frame_budget.rs` |
| one picture | `src/pdf_raster.rs:843` | `decode_image_with_key` | no: the decoder's own 80 megapixel limit is 240 MB and this is 1 GiB, so this one picks the message | `tests/pdf_raster_picture_budget.rs` |
| page raster | `src/pdf_raster.rs:2214` | `vec![255u8; needed]` | yes: nothing downstream | `tests/pdf_page_raster_budget.rs` |
| zero accessor | `crates/sigha-scene/src/mesh/gltf.rs:139` | `vec![0.0; cap]` | yes: the vertex limit comes after the vector exists | `tests/gltf_zero_accessor_budget.rs` |
| declared area | `src/pdf_read.rs:236` | the first `decode_image` | only for pictures that overlap; side by side, the canvas decides | `tests/pdf_declared_area_budget.rs` |
| canvas | `src/pdf_read.rs:303` | `Rgb8::from_pixel` | yes, in the ordinary case | `tests/pdf_canvas_budget.rs` |
| decoded stream | `crates/sigha-codecs/src/media/video/source.rs:64` | the decoder session | yes | `tests/h264_decoded_size_guard.rs` |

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

| witness | prevents | peak before | ratio | sound? |
| --- | --- | --- | --- | --- |
| `tests/video_gif_frame_budget.rs` | 11,664,000,000 | 143,675,392 | 81 | yes |
| `tests/pdf_raster_picture_budget.rs` | 30,000,000,000 by the budget, 240,000,000 by the decoder limit that decides | 148,262,912 | 202, 1.6 | yes, and the 1.6 is the row that matters |
| `tests/pdf_page_raster_budget.rs` | 120,000,000,000 | 148,258,816 | 809 | yes |
| `tests/gltf_zero_accessor_budget.rs` | 2,400,000,000, plus 800,000,000 for the index list | 140,976,128 | 17, 23 | yes |
| `tests/pdf_declared_area_budget.rs` | 300,160,000 | 189,157,376 | 1.6 | yes, after the fixture was enlarged |
| `tests/pdf_canvas_budget.rs` | 768,000,000 | 143,675,392 | 5.3 | yes |
| `tests/h264_decoded_size_guard.rs` | 537,358,464 | 143,675,392 | 3.7 | no: the red state allocates nothing, so the peak cannot corroborate. The order is proven by the call site - `decoded_size_guard` at `source.rs:489`, before the session is built - and by the guard's own message |

Two things this table caught:

A witness whose fixture is small enough to fit under the peak proves the message
and nothing about the allocation. The declared-area witness first carried 48
megapixels of pictures against a 143 MB peak, a ratio of a third: the pictures
could have been decoded and the peak would not have moved. It now carries four
7504 by 10000 pictures, 300,160,000 bytes against 189,157,376.

The fixture raises the peak too. Building that document as a `String` through
`from_utf8_lossy` tripled every sample that is not UTF-8 - 28 MB of samples
became 84 MB of replacement characters - and put the peak at 367 MB before the
measurement started. A fixture built that way turns a sound witness into a
decorative one without changing a line of the code under test.

The four reservation witnesses in `crates/sigha-codecs/tests/` are outside this
table and were not re-derived: they reserve 34,292,645,888 and 4,227,874,816
bytes, and their binaries carry no font assets, so their peak is far below the
bound they assert against.
