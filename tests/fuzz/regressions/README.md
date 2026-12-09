# Regressions

Every crash the fuzz harness has ever found, one file per crash, named
`<reader>--<case>.bin`. The gate replays all of them on every run and fails if
one of them crashes again: a crash that was fixed stays fixed.

A file here is the exact bytes that crashed, so it is a fixture in the sense
the rest of the tree uses the word: something a reader has to refuse, kept
because it once was not refused.

So far:

- audio--97.bin, a FLAC whose LPC predictor multiplies past 64 bits.
- container--923.bin, a Matroska file whose Duration element declares an end
  behind its own body; the length subtraction underflowed and panicked.
- container--1679.bin and container--2915.bin, Matroska files whose cluster
  timestamp times the timecode scale overflows a nanosecond count.

The three container files come from the structure-aware generator in the fuzz
harness, which builds elements from the spec rather than flipping bits in a
real file. Both of the defects they found are arithmetic on numbers the file
declares, and the fix refuses each by name rather than saturating.
