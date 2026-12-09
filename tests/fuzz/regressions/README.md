# Regressions

Every crash the fuzz harness has ever found, one file per crash, named
`<reader>--<case>.bin`. The gate replays all of them on every run and fails if
one of them crashes again: a crash that was fixed stays fixed.

A file here is the exact bytes that crashed, so it is a fixture in the sense
the rest of the tree uses the word: something a reader has to refuse, kept
because it once was not refused.

One file so far: audio--97.bin, a FLAC whose LPC predictor multiplies
past 64 bits.
