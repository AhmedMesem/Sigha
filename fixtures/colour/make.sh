#!/bin/sh
# The colour fixtures, and the exact commands that make them.
#
#   untagged-720p.mp4      1280x720 H.264, no colour metadata in the VUI at all
#   untagged-480p.mp4      640x480 H.264, no colour metadata in the VUI at all
#   tagged-720p-bt709.mp4  1280x720 H.264, BT.709 matrix and limited range declared
#
# The picture is ffmpeg's own testsrc2, one frame, so nothing here is anyone's
# footage. `-bitexact` on the input and on the output keeps the muxer's version
# string and its timestamps out of the file: two runs of this script write the
# same bytes, which is what lets color_probe pin their sha256.
#
# The oracle is not made here, because it has to be made under the assumption the
# comparison uses. color_probe prints the command for it, with the matrix and
# range forced, for whichever file it was given.

set -eu
here=$(cd "$(dirname "$0")" && pwd)

ffmpeg -y -loglevel error -fflags +bitexact \
    -f lavfi -i "testsrc2=size=1280x720:rate=1" -frames:v 1 \
    -c:v libx264 -profile:v baseline -pix_fmt yuv420p \
    -x264-params "keyint=1:min-keyint=1:cabac=0" -flags +bitexact \
    "$here/untagged-720p.mp4"

ffmpeg -y -loglevel error -fflags +bitexact \
    -f lavfi -i "testsrc2=size=640x480:rate=1" -frames:v 1 \
    -c:v libx264 -profile:v baseline -pix_fmt yuv420p \
    -x264-params "keyint=1:min-keyint=1:cabac=0" -flags +bitexact \
    "$here/untagged-480p.mp4"

ffmpeg -y -loglevel error -fflags +bitexact \
    -f lavfi -i "testsrc2=size=1280x720:rate=1" -frames:v 1 \
    -c:v libx264 -profile:v baseline -pix_fmt yuv420p \
    -color_primaries bt709 -color_trc bt709 -colorspace bt709 \
    -x264-params "keyint=1:min-keyint=1:cabac=0" -flags +bitexact \
    "$here/tagged-720p-bt709.mp4"

sha256sum "$here"/untagged-720p.mp4 "$here"/untagged-480p.mp4 "$here"/tagged-720p-bt709.mp4
