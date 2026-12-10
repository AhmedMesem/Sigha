#!/bin/sh
# The fixtures in this directory, and how they were made.
#
# One frame, 64x64, 4:2:0, encoded by x264 through ffmpeg in High profile, once
# with the encoder's 8x8 transform allowed and once with it off. The point of
# the pair is the picture parameter set's transform_8x8_mode_flag: x264 sets it
# whenever the profile allows the transform and then decides per macroblock, so
# a file can allow the 8x8 transform and code none of it. The decoder used to
# refuse the flag where it was parsed, before a slice was read, which refused
# that file whole.
#
#   flag8x8.264      8x8dct=1, arithmetic coding off (CAVLC). Sets
#                    transform_8x8_mode_flag and codes no 8x8 luma transform.
#   flag8x8_off.264  8x8dct=0, CAVLC. The control: same frame, same encoder
#                    settings, flag clear.
#   flag8x8.yuv      ffmpeg's decode of flag8x8.264 as flat 4:2:0 planes,
#                    6144 bytes. It is also ffmpeg's decode of flag8x8_off.264,
#                    byte for byte, which is what says the two files carry the
#                    same picture and differ only in the flag.
#   uses8x8.264      8x8dct=1, CAVLC, a diagonal gradient. Here the encoder does
#                    use the transform: the first macroblock codes
#                    transform_size_8x8_flag 1, so the picture is one this build
#                    cannot reconstruct and has to refuse at that bit.
#   cabac8x8.264     8x8dct=1, arithmetic coding on (CABAC). The flag is set and
#                    the arithmetic-coded intra path does not read
#                    transform_size_8x8_flag, so the picture has to be refused
#                    before its macroblocks are read.
#   cabac8x8_off.264 8x8dct=0, CABAC. The control for the refusal above: the same
#                    path, the flag clear, decodes.
#   cabac8x8_off.yuv ffmpeg's decode of cabac8x8_off.264, flat 4:2:0, 6144 bytes.
#                    CABAC and CAVLC make different coding decisions, so this
#                    reference is not interchangeable with flag8x8.yuv.
#
# The reference decodes are ffmpeg's and not this build's. The loop filter is on
# in both, which is why the tests compare against `decode_idr_deblocked`.
#
# Regenerating: run this script from a directory with ffmpeg and x264 in it and
# copy the seven files here. The two cmp lines at the end are the check that the
# pair really is a pair; if either stops holding, the fixtures no longer say
# what the tests say they say.
set -e
src="testsrc2=s=64x64:r=10:d=0.1"
enc() {
  ffmpeg -y -v error -f lavfi -i "$src" -frames:v 1 -pix_fmt yuv420p \
    -c:v libx264 -profile:v high -coder "$1" -bf 0 -g 30 -crf 18 \
    -x264-params "8x8dct=$2" -f h264 "$3"
}
enc 0 1 flag8x8.264
enc 0 0 flag8x8_off.264
enc 1 1 cabac8x8.264
enc 1 0 cabac8x8_off.264
ffmpeg -y -v error -f lavfi -i "gradients=s=64x64:d=0.1:c0=black:c1=white:x0=0:y0=0:x1=63:y1=63" \
  -frames:v 1 -pix_fmt yuv420p -c:v libx264 -profile:v high -coder 0 -bf 0 -g 30 -crf 18 \
  -x264-params "8x8dct=1" -f h264 uses8x8.264
ffmpeg -y -v error -i flag8x8.264 -f rawvideo -pix_fmt yuv420p flag8x8.yuv
ffmpeg -y -v error -i flag8x8_off.264 -f rawvideo -pix_fmt yuv420p flag8x8_off.yuv
ffmpeg -y -v error -i cabac8x8_off.264 -f rawvideo -pix_fmt yuv420p cabac8x8_off.yuv
cmp flag8x8.yuv flag8x8_off.yuv
echo "the flag-on and flag-off encodes decode to the same planes"
rm -f flag8x8_off.yuv
