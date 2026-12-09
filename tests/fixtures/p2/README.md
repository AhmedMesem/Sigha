# MPEG-4 Part 2 fixtures

Four small files, all made here from the synthetic corpus material this lane
generates, so there is no third-party content in them: an MPEG-4 Part 2 stream
at 64x48 and 10 fps, written by ffmpeg from the same clip the other corpus files
come from.

- `src_avi_mp3.avi` - 20 pictures, MP3 sound. 35,306 bytes.
- `src_avi_aac.avi` - the same pictures, AAC sound. 36,830 bytes.
- `src_avi_silent.avi` - the same pictures, no sound. 12,792 bytes.
- `mkv_p2_from_avi.mkv` - `src_avi_mp3.avi` remuxed with `-c copy` into
  Matroska, so its codec private is empty and the layer header is at the start
  of the first block. 24,328 bytes.

Total 109,256 bytes.

Two of the AVIs carry a chunk of no length in their movi list (the slot the
writer reserved and never filled), which is what the empty-chunk fix in the AVI
reader is about; all three have 20 VOPs, `I P*11 I P*7`, with the second intra
picture at 1.3 s.

## What these tests can and cannot pin

The tests here pin what the tree can check without the external tool: the picture
count coming in, the time of the second intra picture, and, in
`crates/sigha-codecs/src/enc/mkv_write.rs`, the element-level rule that a body of
exactly 127 bytes states its size as 0x40 0x7F rather than 0xFF.

They cannot pin how another reader reads our output, and they must not try: a
gate that shells out to ffmpeg would depend on the tool this build exists to
replace, and would rot the day the tool is gone from a machine. The outside
reading is a measurement made by hand with the tool present, reported with the
command and the result, and the tree keeps pinning the part it can.
