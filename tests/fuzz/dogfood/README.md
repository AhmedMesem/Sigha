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
