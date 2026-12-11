# The change the suite is supposed to notice

Seven defects were found by eye on 2026-12-11, and they were one family: a guard
that exists and does not guard, a limit written in two places, a limit that does
not bound, a checker that stopped at `#[cfg(test)]`, a counter that read a log
instead of measuring, a list keyed by line number, and a document check that
matched a word and a number. Every one of them is a place where a change to a
number or a comparison would have left the suite green.

Mutation testing is the name for asking that question mechanically: change the
code on purpose, run the tests, and expect red. The change the suite does not
notice is the finding. `cargo xtask mutate` is this tree's version, and it is
deliberately not a general tool - five files, four mutators, no crate added.

## The four mutators

| mutator | what it does | the defect it names |
| --- | --- | --- |
| `const` | `MAX_X = N` becomes `N+1` | a limit that does not bound, a limit written in two places |
| `cmp` | `>` becomes `>=` and `<` becomes `<=` | a bound that allows one more than it says |
| `guard` | a validation call standing alone becomes `()` | a guard nothing is wired through |
| `list` | one row leaves a `gates/laws/*.txt` list | a list nothing checks |

The list mutator is checked by `cargo xtask laws --check` running in process, not
by a test: the law lists are the control, and the control has to be able to fail.

## What a run says

```
xtask mutate: 48 mutants: 7 killed, 0 unviable, 41 survived, 0 timed out, 50s
```

`unviable` is its own verdict on purpose. A mutant that does not compile has
measured the compiler, not the tests, and counting it as killed is a green tick
over a test that never ran.

A survivor's name is `file|mutator|function|line text`. The line number is left
out: a limit does not stop being the same limit when the file above it grows a
line, and a list keyed by line number is one of the defects this exists to catch.
The function is in the name because two identical calls in two builders are two
places.

## The first run, and what it says about the tree

On tree 6765821: 41 of 48 mutants survived. The number is not a failure of the
step; it is the measurement of what the suite does not drive. Three of them are
worth naming here:

- **`note_entry` in `pdf.rs`.** The guard added the same night - the object map
  is refused as it is built, not after - is called from two builders, and
  replacing either call with `()` leaves the suite green. The unit test that
  landed with it calls `note_entry` directly, so the helper is tested and the
  wiring is not. This is the defect family's own shape, found by the step the
  same night it was named.
- **`MAX_DEPTH` and `MAX_STREAM` in `pdf.rs`.** Three depth comparisons and two
  stream comparisons move without a test noticing.
- **`check_limit` in `sigha-base/src/deflate/inflate.rs`.** Three output-limit
  guards, none of them driven.

The root crate's `tests/pdf_*.rs` were run by hand against the `note_entry`
mutant: they stay green too, so the survivor is not an artifact of the command
the step chose.

## What it does not cover

- One mutation at a time. Two changes that only fail together are not found.
- Five files. A limit outside them is not mutated, and the table is the record of
  what is in scope.
- The command per file, not every target. `sigha-formats` keeps its unit
  witnesses in the modules and its zip corpus test in `tests/` at 17 s, so the
  lib tests are what runs, and every survivor line prints the command that was
  supposed to notice it.
- A survivor is not a bug. It is a limit no test drives, which is a reason to
  write the test, not proof the limit is wrong.
