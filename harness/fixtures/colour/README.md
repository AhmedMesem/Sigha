# The colour fixtures

Three one-frame H.264 files, made by `make.sh` from ffmpeg's own test source.
`harness/src/bin/color_probe.rs` measures them, and pins their sha256, so a byte
that moves fails a test instead of moving a number quietly.

| file | size | what its VUI declares |
| --- | --- | --- |
| `untagged-720p.mp4` | 1280x720 | nothing: no matrix, no range |
| `untagged-480p.mp4` | 640x480 | nothing: no matrix, no range |
| `tagged-720p-bt709.mp4` | 1280x720 | BT.709 matrix, limited range |

## The oracle

ffmpeg's RGB of the same file, made with the matrix and range forced:

    ffmpeg -i <file> -vf "scale=in_color_matrix=bt709:in_range=tv,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 <oracle.rgb>

`color_probe` prints that command, filled in for the file it was given. The
forcing is the point. Left to its own guess, ffmpeg reads an untagged 720-line
file as BT.601 where this tree reads BT.709, and the comparison then reports the
disagreement between two guesses as if it were a defect in the conversion: 43
code values, against 3 when both sides are told the same matrix and range.

## Measured, ffmpeg 8.1.3, 2026-12-08

| file | believed | pixels differing | mean error | worst |
| --- | --- | --- | --- | --- |
| `untagged-720p.mp4` | BT.709, limited | 919547 of 921600 | 0.519 | 3 |
| `untagged-480p.mp4` | BT.601, limited | 301515 of 307200 | 0.618 | 3 |
| `tagged-720p-bt709.mp4` | BT.709, limited, declared | 917174 of 921600 | 0.597 | 3 |

The three code values are not a tolerance chosen to fit: they are where an
integer conversion carrying Kr and Kb at three decimals lands against one
carrying them exactly. `ROUNDING_CEILING` in the probe fails the run above it.
