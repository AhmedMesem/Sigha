# Output paths and the channels that carry a loss

The question: which output paths can tell a person that something was lost, and
which cannot. Read from the convert arms in `src/lib.rs` (the `match (ik, ok)`
block in `convert_file`), the modules they call, and the channel code they feed.
A place is named by the item that lives there, not by a line: a line number is
true for one commit and reads as true for ever after.

## The channels that exist

1. **Route losses, before anything runs.** `routes(ik, ok)` in `src/lib.rs`
   names what a route costs (`LossKind`: Reencoded, PaletteLimited, TextOnly,
   RecognisedText, GeometryOnly, OneFrame, SoundOnly, Rasterised,
   StructureRebuilt). Shown in the app, in the route rows `crates/lawha/src/demo.rs`
   builds. This is a promise about the route, not a report about the file.
2. **`Warning`, one English sentence per event.** `crates/sigha-formats/src/warn.rs`:
   the variant carries the kind and the counts, and `Warning::text` builds the
   sentence from them. English only. The interface's own strings, in every language
   `Lang` lists, are in `crates/lawha/src/strings.rs`.
3. **A per-page note.** `drawn_note` in `src/pdf_read.rs` joins free-text
   facts about one rendered page. English only.
4. **A note on the result line.** `Written::line` (`src/imgconv.rs`),
   `video::to_gif` (`src/video.rs`), `mesh_report` panels.
5. **A repair note.** `RepairNote` when a damaged archive was repaired into a
   copy (`src/lib.rs`).

## The paths

| path | channel | what a person sees when part of it fails |
| --- | --- | --- |
| pdf → txt / md / html | `Warning` (12 variants reachable) + repair note | damaged streams and over-limit streams with counts, guessed text, glyphs the file declares empty, a substituted face, dropped header/footer lines, dropped comments, missing pictures |
| pdf → png / jpg, pdf → dir | per-page note (3 facts) + `PictureDropped`, `TextDropped` | "image not drawn: N (reason)", "text not drawn: N (reason)", "no /MediaBox". **A dropped content stream is not one of the facts**; see below |
| image → png / jpg / bmp / tiff / webp / gif | notes with numbers + `ImageIncomplete` | "transparent areas became white: N pixel(s)", ICC dropped, EXIF dropped or too large, 16-bit narrowed to 8, extra TIFF pages dropped (`src/imgconv.rs`) |
| image → txt / md / html (OCR) | refusal, and no file written | "this build carries no OCR reader: it cannot read text out of a picture, so nothing was written". The Qari engine in `crates/sigha-codecs/src/ocr/` is unverified: no model ships with this build, no test has ever run it, and no build has ever used it |
| video → gif | notes on the line | real fps against the fps asked for, the scale and the filter used, the encoder choice (`src/video.rs`) |
| video → dir, video → image | notes from the run (`Frames::Ours { notes }`) | the frames that failed, per run |
| video → video | note on the line | which engine ran (`Did::Ours` or `TOOL_RAN: why`). Nothing about what changed in resolution, fps or bitrate |
| audio → audio, video → audio | **none** | the line is `in -> out` (`src/audio_out.rs`). The AAC encoder picks 128 kbit/s for stereo and 96 for mono (`crates/sigha-codecs/src/media/audio/mod.rs`) and nobody says so |
| mesh → stl / obj / gltf / glb | `mesh_report` panels | losses, assumptions, and the things the format cannot announce, per side (`src/mesh_report.rs`) |
| pdf → xlsx | notes on the line + route losses | what the grid kept, and the route's declared TextOnly and StructureRebuilt |
| docx / odt / pdf / epub / rtf → document, pdf, md, html, txt | `Warning` + typed losses + repair note | the whole vocabulary of `warn.rs`, including alt-chunks, nested tables, flattened cell paragraphs, dropped pictures and dropped header/footer |

Every path above ends a hard failure the same way: a `Refusal` with a named
reason and no output written ("not implemented: .x -> .y: this build has no …
encoder, so nothing was written"; "could not move the page to …"; "the file is
damaged … and could not be repaired. Nothing was written"). No path aborts
silently. The silence is always in a **part** that failed while the rest of the
file was written.

## The measured gaps

**Rendering a page: 12 of 20 counters cannot be reported.** `pdf_raster::Stats`
(`src/pdf_raster.rs`) counts 20 things. Twelve of those names appear nowhere
outside `pdf_raster.rs`, so nothing can read them and no note can mention them:

    annotation_streams, annotation_streams_refused, annotation_refs_refused,
    ignored_ops, colour_refused, iccbased_alternate, iccbased_components,
    type3_loads, image_decodes, shadings, shading_refusals, clip_pixels

`drawn_note` can say three facts: image refusals, text refusals, and a defaulted
MediaBox. So a page that lost its annotation streams, or drew with refused
colours or refused shadings, or skipped operators it did not know, is reported
as a clean page.

**A content stream that fails to decode is counted and not read.** The page
reader catches the decode error and counts it in `Pdf::streams_lost`
(`crates/sigha-formats/src/pdf.rs`). The counter is read in
`pdf_text.rs` and becomes `Warning::StreamsDamaged` on the text path.
The render path never reads it: the two arms of the render match in `src/lib.rs`
collect only `o.pictures`, `o.text` and `o.note`, and `drawn_note` has no access
to the counter. A form XObject that fails is dropped by `is_ok()` in
`src/pdf_raster.rs`, with its reason thrown away.

**The PDF reader's own counters.** `Pdf` carries 8 counters. `adler_bad` and
`unfiltered_flate` appear nowhere outside `pdf.rs`, so no path can report them.
`streams_lost`, `streams_too_large`, `contents_unread` and `length_repaired` are
read only by `pdf_text.rs`, so they exist on the text path and nowhere else.

**Audio has no vocabulary at all.** `audio_out::convert` returns a line with two
paths and nothing else, and `crates/sigha-codecs` produces no `Warning`.

## Not yet checked

- Whether our own video encoder changes resolution or frame rate on transcode
  (`transcode_ours`), and what it would say if it did.
- Whether `convert_file_range` resamples: it writes at the source's rate
  (`mod.rs`), so today it does not, and the bitrate choice is the only
  silent cost.
- OCR: whether a page that failed to read is distinguishable from a page with no
  text.

## The product defect this inventory found

**A dropped content stream is silent on the render path.** Named as it should be
in a defects list: *the render path drops a stream that failed to decode and does
not say so*. The reader counts it (`Pdf::streams_lost`), the text path turns that
count into a warning, and the render path writes a page that is missing part of
its drawing and reports the page as clean. The guard that refuses the stream is
not the defect: it refuses correctly and with a reason. The channel is what is
cut, and it is cut in the same place for every decode failure on that path, not
only for this one.

## Three more defects found while confirming the two open questions

**1. A cut longer than the clip is truncated in silence.** `transcode_ours`
computes how much of the requested window the clip cannot cover
(`cut.short_by` in `transcode_ours`, `src/video.rs`) and prints it only when
`SIGHA_TRANSCODE_VERBOSE` is set. Without that variable a person
asks for ten seconds, gets seven, and the result line says nothing. This is lost
content, not missing prose: the decision is whether to refuse the longer window
or to cut and say so in words. It is not a warning to add quietly.

**2. The output frame rate is invented, not carried.** `transcode_ours` sets the
output rate from the gap between the first two frames,
`1 / (times[1] - times[0])` rounded, and 30 when there is no second frame
(`src/video.rs`). A variable-rate source therefore leaves as a
constant-rate file at a number the source never had, and the result line does
not say it. The number has to appear in the line, and it has to say it was
derived, because a derived number presented as a measured one is the failure
this file exists to catch.

**Dead fields.** A field that is always the same value is worse than a missing
one: it looks like a measurement, so a sentence built on it describes nothing.

| field | what it holds | written where | read where | rule |
| --- | --- | --- | --- | --- |
| `OcrOut::mean_conf` (`src/ocr.rs`) | `0.0`, always | `src/qari.rs` | nowhere | no confidence sentence until a real number exists |

A sentence about a number that is always zero describes nothing, which is the
same fault as a count that describes a different thing.

## Tickets opened from this inventory

**T1. Two paths, one concept, two numbers: nesting depth.** The text path stopped
following nested Form XObjects at 8 (`crates/sigha-formats/src/pdf_text.rs`,
`MAX_FORM_DEPTH`) and the render path at 16 (`src/pdf_raster.rs::draw_form`). A
document nested 9 to 16 deep therefore drew its picture and lost its text, and
neither path said anything.

Sample that shows it: chains of nested forms, one `Do` per level, the text on the
innermost one (`/tmp/nest/gen2.py`, 40 lines, writes `/tmp/nest/f-<depth>.pdf`).
Measured on the release build at `c4554ba`:

| nesting | text out (`txt`) | render out (`png`) |
| --- | --- | --- |
| 4, 8 | text extracted | drawn |
| 10, 12, 14 | "every page needs OCR - no page of it carries text that can be read" | drawn, and the bytes differ from depth to depth |

Both numbers are now one: `MAX_FORM_DEPTH = 256` in `sigha-formats`, read by the
render path too. Where the number comes from, measured rather than chosen: a
2 MiB thread stack (the window's preview threads get Rust's default, and nothing
in the tree sets a stack size) overflows between 1,060 nested forms (survives)
and 1,080 (aborts), an 8 MiB stack survives 2,048.

Above 256 the two paths now refuse at the same depth, and they refuse
differently. The render path says which operator it did not draw
("page 1: operator not drawn: Do", measured at nesting 1,080 on a 2 MiB stack,
exit 0, no abort). The text path says "every page needs OCR - no page of it
carries text that can be read", which blames the page for having no text when
the reader is the one that stopped following forms. That diagnosis is the
remaining defect, and closing it needs a warning kind (`form_nesting_refused`,
with a count), which touches the enum, its key, its English sentence, the
`from_text` round trip, the round-trip test and the key gate.

**T2. Four bytes decide that a file is an H.264 stream.** `annex_b_unit` in
`src/sniff.rs` reads the first NAL unit header and nothing else, so any file
that starts `00 00 01` followed by a byte in 1..=23 is named "H.264 elementary
stream" and sent to the video path. The comment on `is_h264_unit` already says
naming a stream from one unit is "a hint, not a proof". A text file whose first
bytes happen to match, or a truncated download, is mislabelled and then fails
inside the decoder with a message about a stream it never was. The check that
would settle it is a second unit header at a plausible offset, or a frame that
parses.
