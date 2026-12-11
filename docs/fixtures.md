# What a fixture is, and what a declared format owes it

`cargo xtask fixtures --check` fails when a format this build says it opens or
writes has no real fixture in the tree.

The reason is the one the size of this tree makes: a format with no file behind
it is code that has never been run on its own format. Nobody finds that by
reading, and the bug it hides is not a wrong branch, it is a reader that has
never met a file that came from another program.

## What counts as declared

A **format**, not a row and not a spelling.

- The names are read from `INPUT_EXTS` in `src/matrix.rs` and `TARGET_EXTS` in
  `src/lib.rs`. Nothing is listed a second time here.
- `jpg`/`jpeg` and `tif`/`tiff` are one format, and the alias map is parsed out
  of `canon_ext` in `src/lib.rs` rather than copied, so a new alias is picked up
  by the gate the day it is added.
- An input with **no reader** is not declared here. It is a name with no code
  behind it: `gates/caps/declared-but-unread.tsv` is where it lives, and its
  fixture arrives with the reader that needs it. Requiring a sample of code that
  does not exist would make the list 55 rows of files nothing opens. The count
  of unread extensions is printed on every run so the exclusion stays visible.

When this tree has the capabilities matrix (`gates/caps/rows.tsv`), its format
set is compared with this one and a disagreement fails. Two derivations of the
same two lists are allowed to exist; two different answers are not.

## What counts as a real fixture

A file under `fixtures/` whose extension names the format and which passes all
four of these.

**1. git has it.** `git ls-files` decides, not the directory walk. A file that
exists only in the working tree is a test that passes on one machine; the next
person's checkout has nothing to run.

**2. Its bytes are the recorded bytes.** The path is a line in
`fixtures/SHA256SUMS` and the digest of the file on disk is the digest the line
holds. The record already exists and the suite already checks it
(`tests/fixtures_are_what_was_committed.rs`); what this gate adds is that a
*format's only* sample is not one that a checkout can rewrite without anything
noticing.

**3. It is a sample and not a placeholder.** At least 16 bytes. The smallest
real sample in the tree is 53 bytes (an m3u8 playlist), so the floor filters a
file somebody `touch`ed and does not judge how much content a format needs.

**4. The bytes name the format**, when the tree's table can name it from bytes.
`sigha_kinds::sniff` is the table the sniffer, the matrix and the fuzz corpus
already read, so the question "what is this file" is answered by the build and
not by a second magic table written here. Two details:

- A signature is a **family**, not a row. Matroska audio (`mka`) and matroska
  video (`mkv`) are two rows over one signature and the first row wins the walk,
  so the test is that the sniffed row has the same signature as the format's row.
  Without that rule every `.mkv` in the tree read as a wrong file.
- A zip document is named by the part names `ZIP_PARTS` holds, because the
  bytes of a zip cannot say which document is inside it.
- A tag in front of the format is skipped the way `src/sniff.rs` skips it: a
  tagged MP3 is an MP3, and the table is applied to the frame.

### The six formats this cannot check

Six of the formats this tree reads have no signature at all: `dxf`, `html`,
`md`, `obj`, `tsv`, `txt`. Nothing in their bytes says which one they are, so
the gate accepts a sample of them by its extension. **That is a known weakness
and it is written here rather than left to be discovered:** a text file named
`.md` passes whether or not it is markdown, and a `.txt` renamed `.md` passes
too. The gate cannot see the difference and does not claim to.

What it does instead is count them apart on every run: `19 of the 25 are named
by their bytes, 6 by extension alone`, with the six named. The size of the hole
is a number rather than a surprise, and it cannot grow without the line saying
so. Closing it means a content rule per format - a markdown heading, an obj's
`v `/`f ` lines, a dxf `0\nSECTION` - which is a table of six rules nobody has
written yet.

## What this does not decide

Whether a test **opens** the file. That is a different question with a weaker
signal: a path can be built at run time and a corpus can be a directory scan, so
"no source names this file" is a heuristic, and a gate built on a heuristic is
the one people learn to skip. The number of covered formats whose sample no
source names is printed on every run for the next patch. Measured on the tree
that wrote this: one, **`fixtures/aac/chirp.aac`** (18,243 bytes, recorded in
`fixtures/SHA256SUMS`), which arrived with the aac reader and no test that
opens it. It is a real sample of a format with nothing reading it, and it is the
first line of the next patch, not a gap this gate hides.

## What this is not

`gates/laws/readers.txt` already records, per reader, whether its fixtures came
from another program (`foreign: fixtures/audio/ts_aac.ts`) or were written by
this tree (`gap: ... made by our own harness`), under its own ratchet. That is a
different question: this gate asks whether a declared format has a file at all,
and whether the file is the format it claims. A format can pass here and still
have only a sample this tree wrote, and `cargo xtask laws --check` is where that
shows.

## The list, and the ceiling

`gates/fixtures/no-real-fixture.tsv` holds the declared formats with no real
fixture, one line each with the reason: `absent`, `untracked`, `unrecorded`,
`changed`, `short`, `wrong-bytes`. The reasons are a closed set, so a row cannot
describe a gap in a way nothing checks.

It is checked in both directions. A declared format with no real fixture and no
row fails; a row whose format gained a real fixture fails. The count has a
ceiling, so the list can shrink and cannot grow: a format arrives with a sample,
or it arrives with a row somebody wrote on purpose. A row leaves the file when
the sample lands, and the ceiling goes down in the same patch.

A **zero measurement is a failure**, not a pass. Zero declared formats, zero
files under `fixtures/`, zero lines in the record, or an alias map that read as
empty all mean the command read nothing, and a check that read nothing has not
checked anything.

## Measured

On the tree this gate was written on (`4bc57ba2`, 11 December 2026):

    fixtures: 40 declared formats (40 with a reader, 22 written, 22 both) from 102 input extensions and 22 targets; 25 have a real fixture
    fixtures: 19 of the 25 are named by their bytes, 6 by extension alone; the table cannot name these from bytes: dxf, html, md, obj, tsv, txt
    fixtures: 227 files under fixtures/ (227 tracked, 226 recorded, 0 with a digest that disagrees)
    fixtures: 15 declared formats have no real fixture (15 absent), ceiling 15; 55 unread extensions are named and not counted
    fixtures: 1 of 25 covered formats have a sample no source names: aac
    fixtures: 0 failures

The 15 are `3g2`, `3gp`, `csv`, `epub`, `glb`, `gltf`, `m2ts`, `m4a`, `m4b`,
`m4v`, `mka`, `mov`, `pptx`, `rtf`, `stl`. The capabilities matrix, which counts
rows rather than formats, lists the same gaps as 20 of its 62 rows: five of
these formats are both read and written, and each direction is a row there.

The gate is wired the way the other checks are: `verify.yml` runs it,
`cargo xtask push` refuses on it, `checks-wired --check` fails if it stops being
in a workflow, and it has a row in the `CONTRIBUTING.md` table.
