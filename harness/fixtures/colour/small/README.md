# The small colour corpus

Five one-frame H.264 files and the RGB of each frame, small enough to commit and
made so that a build with no external tool can still prove the colour path.
`tests/colour_corpus_without_the_external_tool.rs` is what proves it: it reads
each file, checks the matrix and range the tree decides on, converts the frame,
and compares against the committed RGB. Nothing in that test starts another
program.

The full-page comparison stays in `harness/src/bin/color_probe.rs`, which needs
the external tool on the machine. This corpus is the part CI can run.

| file | size | its VUI declares | the tree believes | the person is told | worst |
| --- | --- | --- | --- | --- | --- |
| `a-untagged-64x48.mp4` | 64x48 | nothing | BT.601, limited (guessed) | "assumed BT.601 and limited range for an SD frame with no colour metadata" | 3 |
| `b-tagged-709-64x48.mp4` | 64x48 | BT.709, limited | BT.709, limited | nothing | 3 |
| `c-tagged-601-64x48.mp4` | 64x48 | BT.601, limited | BT.601, limited | nothing | 3 |
| `d-tagged-709-pc-64x48.mp4` | 64x48 | BT.709, full range | BT.709, full | nothing | 2 |
| `e-untagged-64x720.mp4` | 64x720 | nothing | BT.709, limited (guessed) | "assumed BT.709 and limited range for an HD frame with no colour metadata" | 3 |

`c` exists because the height rule would have said BT.709 for a file this size if
it had said nothing, and it says BT.601 instead. `e` exists because the 709 guess
only happens at 720 lines and above, so the rule cannot be exercised smaller.
`a` and `c` share their RGB: the two files hold the same coded pictures and
differ only in what the VUI declares, which is exactly the difference the case is
for.

## How they were made

Generated once, on 2026-12-09, with the external tool at version 8.1.3. One
frame of its own test source, baseline profile, 4:2:0, and `-bitexact` on both
sides so two runs write the same bytes.

    X="-c:v libx264 -profile:v baseline -pix_fmt yuv420p \
       -x264-params keyint=1:min-keyint=1:cabac=0 -flags +bitexact"

    ffmpeg -y -loglevel error -fflags +bitexact -f lavfi \
        -i "testsrc2=size=64x48:rate=1" -frames:v 1 $X \
        a-untagged-64x48.mp4

    ffmpeg -y -loglevel error -fflags +bitexact -f lavfi \
        -i "testsrc2=size=64x48:rate=1" -frames:v 1 $X \
        -color_primaries bt709 -color_trc bt709 -colorspace bt709 \
        b-tagged-709-64x48.mp4

    ffmpeg -y -loglevel error -fflags +bitexact -f lavfi \
        -i "testsrc2=size=64x48:rate=1" -frames:v 1 $X \
        -color_primaries bt470bg -color_trc smpte170m -colorspace smpte170m \
        c-tagged-601-64x48.mp4

    ffmpeg -y -loglevel error -fflags +bitexact -f lavfi \
        -i "testsrc2=size=64x48:rate=1" -frames:v 1 $X \
        -color_primaries bt709 -color_trc bt709 -colorspace bt709 -color_range pc \
        d-tagged-709-pc-64x48.mp4

    ffmpeg -y -loglevel error -fflags +bitexact -f lavfi \
        -i "testsrc2=size=64x720:rate=1" -frames:v 1 $X \
        e-untagged-64x720.mp4

## The RGB beside each file

The matrix and range forced to what the tree believes, which is what
`color_probe` prints for a file it is given:

    ffmpeg -y -loglevel error -i a-untagged-64x48.mp4 \
        -vf "scale=in_color_matrix=bt601:in_range=tv,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 a-untagged-64x48.rgb

    ffmpeg -y -loglevel error -i b-tagged-709-64x48.mp4 \
        -vf "scale=in_color_matrix=bt709:in_range=tv,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 b-tagged-709-64x48.rgb

    ffmpeg -y -loglevel error -i c-tagged-601-64x48.mp4 \
        -vf "scale=in_color_matrix=bt601:in_range=tv,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 c-tagged-601-64x48.rgb

    ffmpeg -y -loglevel error -i d-tagged-709-pc-64x48.mp4 \
        -vf "scale=in_color_matrix=bt709:in_range=pc,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 d-tagged-709-pc-64x48.rgb

    ffmpeg -y -loglevel error -i e-untagged-64x720.mp4 \
        -vf "scale=in_color_matrix=bt709:in_range=tv,format=rgb24" \
        -f rawvideo -pix_fmt rgb24 e-untagged-64x720.rgb

Forcing the belief is the point: left to its own guess on an untagged file, the
tool reads a 720-line frame as BT.601 where this tree reads BT.709, and the
comparison then reports the disagreement between two guesses as a defect in the
conversion.

## The bytes are pinned

The test pins the sha256 of every file above, so a byte that moves fails instead
of moving a number quietly:

    cd61a95978b2c2f12d973cff122b227202e0017478de9ba2ee75744d9795ec81  a-untagged-64x48.mp4
    1e67b36e2117bb16e0aaae24e028944dc9ca2cf5d1daa2c3dc2a726097c62011  a-untagged-64x48.rgb
    2ebd8aac3b513dd57a465c836cbfa79f01dbd613633adbcd9a3a345d6ee3c86e  b-tagged-709-64x48.mp4
    23eac90fdeb4d4c7e02ddc74ee2d46d7d4fc49e66da43d1f499eca7b95deec40  b-tagged-709-64x48.rgb
    0f40f724a99534ffaab85a70c04410a2e5d65952369df07ab16aef3bcb954a58  c-tagged-601-64x48.mp4
    1e67b36e2117bb16e0aaae24e028944dc9ca2cf5d1daa2c3dc2a726097c62011  c-tagged-601-64x48.rgb
    b3fcbc58a4d9c6acefb6e964825c845ac291e3e9f3fcb5a08b8c053f371f4aea  d-tagged-709-pc-64x48.mp4
    088c549dc41acb52240ff73ba40331b94df03356ca94b70bab16bfd6db1a9622  d-tagged-709-pc-64x48.rgb
    687c2617278e3378a53809b9dec90279a7d9865ab6cd7f235a14ea67aeba5133  e-untagged-64x720.mp4
    3962307e338b65b69508a90a98474e64a375ad5931e9410fecb1812aadff4224  e-untagged-64x720.rgb

The whole directory is 212 KB.
