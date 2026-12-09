#!/bin/sh
# The fixtures in this directory, and how they were made.
#
# Both streams are one slice of vss.264, the standard's own test sequence, cut
# out with the sequence and picture parameter sets in front of them and with the
# SEI and every other slice removed. Start codes are preserved byte for byte:
#
#   vss-slice0.264   SPS + PPS + the first IDR slice (first_mb_in_slice 0)
#   vss-slice1.264   SPS + PPS + the second IDR slice (first_mb_in_slice 675)
#
# The traces are NOT this project's output. They were produced by the H.264
# reference decoder, built from source with its per-bin tracing enabled, decoding
# the whole of vss.264: for every bin it records the context state and
# MPS the bin was read against and codIRange and codIOffset after
# renormalisation. The trace was then split by slice. A bypass bin carries the
# range and offset the reference printed before reading it, where this decoder
# records them after, so the check compares bypass bins by their place in the
# sequence and not by those numbers.
#
# Format of a .bins file: the eight byte magic "SIGHABIN", a little endian u32
# count, then one little endian u32 per bin:
#
#   bits 0..6    context state
#   bit 6        MPS
#   bits 7..16   codIRange after renormalisation
#   bits 16..25  codIOffset after renormalisation
#   bit 25       bypass flag
#
# How much of each trace is kept, and why:
#
#   slice 0   18000 bins. The last divergence this decoder had while the CABAC
#             path was being fixed was at bin 14946, so a regression anywhere in
#             that work shows up inside this window. The full slice is 223871
#             bins and would be a megabyte of fixture for no extra reach.
#   slice 1   18000 bins, the same window as slice 0. Its divergences were at bin
#             69, where a neighbour in the previous slice was read as decoded
#             when it had not been decoded, and at bin 2058, where a chroma AC
#             block read one significance bin past its last coefficient. A
#             regression in either shows up inside this window. The whole slice
#             agrees today, all 137695 bins, so the window is a size choice and
#             not the point where agreement stops.
#
# These files are someone else's and carry no licence. They stay until our own
# encoder can write CABAC slices, because the traces are the only check on this
# path that is not ours on both sides; NOTICE item 7 says what replaces them and
# what that replacement cannot catch. Nothing here is regenerable on this machine:
# vss.264 is not in the tree and neither is the reference decoder.
#
# Regenerating: decode vss.264 with the reference decoder's per-bin tracing on,
# keep the lines for each slice's decoding environment, and pack the four
# numbers of each bin as above. `harness/src/bin/cabac_i_slice.rs` documents what
# the numbers mean and prints the first few differences when a decode disagrees.
