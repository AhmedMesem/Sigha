# Dogfood

Files this project produced and handed to somebody: a report, an exported
document, a picture we made. Every one of them goes through the program the
way a person's file does, and the run says for each file whether it opened,
converted, and whether the result re-reads to the same content.

A refusal here is a bug, not a corpus problem. A file in this directory is by
definition one we said was fine.

The gate walks whatever is here and prints when the directory is empty, so an
empty corpus is visible rather than a quiet pass. `--dogfood-dir` points the
same walk somewhere else.

## What is in here

Seed files, so the step is not vacuous on the day it lands:

- `report.md` - a short report with a heading, a list and a table.
- `table.csv` - three columns, four rows.
- `page.html` - a small page with a heading and a paragraph.
- `README.md` - this file.
- `swatch.png` - an 8x6 picture of known pixels, which is what proves the
  picture comparison is wired to real pixels and not to a file name.
- `cube.stl` - a unit cube as twelve binary facets, and `cube.glb` - the same
  twelve triangles as a binary glTF with a JSON chunk and a BIN chunk. Both are
  here because the mesh branch of the comparison had never run: the five files
  above are text and a picture, so every mesh line the step ever printed came
  from a directory somebody pointed it at by hand. A branch that has never
  executed in the default corpus is not a check, and the fix for the branch was
  worth nothing until something walked through it.

## What this corpus does not cover yet

The step picks one target per kind - png for a picture, wav for sound, obj for a
mesh, txt for everything else - so a format can only be in here if it has a
route to one of those four. What is missing, in the order it would pay:

- sound: no wav, flac or mp3 in the corpus, and the sound check only asserts
  that the file we wrote decodes and has samples, not that they are the same
  samples. Both the file and the check are missing.
- documents with a real reader: pdf, docx, xlsx, odt, epub, pptx, rtf, tsv, txt.
  These could join as they are, through the txt route, and the text is compared
  twice over - the corpus simply has none of them.
- video (mp4, mkv, avi, ts): no route from the step to a video target, so a
  video file here would be converted to text and refused.
- font (ttf, otf), svg, drawing (dxf), 3mf, ply, text gltf, der, gguf, m3u8:
  same, no route, and no comparison that means anything for most of them.

The corner count in a mesh line is per file, not across files: `cube.stl` reads
back with 8 corners and `cube.glb` with 36, because one reader shares the
corners the facets have in common and the other keeps the triangles separate.
Both are correct for the file that went in, and the check cannot see that the
two are the same solid.

## What the first run found

Three of the five files convert, and the text they produce does not read back
as the same text: it gains a blank line between every pair of lines.

    printf 'a\nb\n' > t.txt
    sigha t.txt out.txt
    cat out.txt        # a, a blank line, b

`a` and `b` are two lines of one plain-text file; after a text-to-text
conversion they are two paragraphs. So the second pass over our own output
inserts a blank line between them, and the files in this directory that came
from a table, a list or a page grow the same way (62 to 64 bytes for
`table.csv`, 587 to 590 for `report.md`, 84 to 85 for `page.html`).

This is reported, not fixed here: the readers have their own lane. It is what
the step is for - a red line on our own output, on the first run, with a
two-line reproduction.

The fix landed in the reader lane, and these files now read back byte for byte:
587, 62 and 84 bytes, the same numbers they went in with. The paragraph above
stays because a corpus that quietly forgets what it caught is a corpus nobody
trusts the next time it goes red.
