# Contributing

## Every push to main goes through the gate

`cargo xtask gates` runs on the exact tree that is about to land, and main moves
only when all ten steps pass. This is not a suggestion and it is not a
review step: a commit that has not been through the gate on its own tree does not
go to main, and a red gate means the push does not happen.

The gate is one command because the alternative was a sequence a person has to
remember, and a sequence a person has to remember gets shortened on a bad night.

```sh
cargo xtask gates
```

It prints one line per step as it finishes, with the tree hash and the seconds
that step took, and appends the same line to `target/xtask-gates.log`. That log
is the record: a claim about a green gate names the tree it was green on.

### The ten steps

1. **`cargo build --offline --workspace`** - every crate and every binary
   builds. A workspace build is the only check that catches a binary nothing
   else exercises, and the offline flag keeps the build honest about the promise
   that nothing comes from the network.
2. **`cargo test`, one package per shard** - the workspace suite, run package by
   package so a slow package cannot hide behind a fast one and a failure names
   the package it came from.
3. **`ra-real --fail-on-errors`** - the bar a landing is measured by: the real
   corpus through the real pipeline, with errors counted rather than tolerated.
4. **The harness checks** - the harness binaries are programs, not test cases, so
   `cargo test` never runs them. Every harness binary must be named in exactly
   one list in `crates/xtask/src/gates.rs`; a harness nobody listed is a harness
   that quietly stops checking anything.
5. **`cargo check --all-targets`, distinct warnings** - every target, including
   tests and examples, with the count of distinct warnings compared against
   `WARNING_PIN`. The pin is **0** today: a warning is either fixed or allowed by
   name in the crate it is in, so the count cannot creep up one line at a time.
6. **The fuzz sweep** - every reader, and every crash ever found, replayed. This
   is the step that keeps a fixed crash fixed.
7. **The memory graph** - the edge list parses and `MEMORY.md` matches it, so the
   project's own account of itself cannot drift from the files.
8. **The trailers on the handover** - `cargo xtask git-identity --trailers`, run
   over what is ahead of main and nothing older: every commit a lane hands over
   carries `Checked-by:` and `Lane:`, which are rules 3 and 5 below. An empty
   range passes, a single commit is checked like any other, and a tree with no
   main to compare against fails rather than passing quietly. The test is a line
   scan of the body, not git's trailer block, and that is the right definition
   here: `Patch:` goes last by convention in this repo, so a body that carries a
   trailer block can never end with one. A trailer-block parser would call five
   commits in the known range missing that a person reading the body passes.

9. **The corpus sweeps** - the root crate's slow test targets, run on their own so
   they cannot hold every other shard behind them. A decoder change that regresses
   a corpus is exactly what they exist to catch.
10. **`cargo xtask mutate`** - one deliberate change at a time, in five named
   files: a limit constant moves by one, a comparison against a limit moves its
   boundary by one, a guard call standing alone becomes `()`, and one row is
   deleted from each law list. The tests that are supposed to notice are run
   between the change and the restore. A mutant the suite does not notice is a
   survivor, and `gates/mutants.txt` holds the ones this tree has, checked in both
   directions: a new survivor is a limit a test stopped driving, and a row whose
   mutant now dies is a list that stopped being true. It rewrites source files, so
   it refuses a dirty tree and is not on the landing path.

Step 5 also runs **5b**, the clippy site count: `cargo clippy` over the workspace
with `--cap-lints warn`, counted by `cargo xtask clippy-sites` and compared
against `CLIPPY_PIN` in `crates/xtask/src/gates.rs`, which is the only place the
number is written down; `cargo xtask clippy-pin-scan` fails if a document states
a count of its own. The pin is checked in both directions. A
count above the pin fails, and a count below it fails too, with the message
naming the lower number, because a stale pin is a pin that has stopped measuring
anything.

Step 5 also runs **5c**, two source-shape laws over the tree: `castwrite`, a
narrowing cast written straight into an output buffer, and `catchall`, a
catch-all match arm that answers `Ok` or `None` for a shape it does not handle.
Each law checks the tree against a baseline in `gates/laws/` and prints the
number of sites it checked and the number that are not in its list. Both
directions fail: a site the tree has and the baseline does not is a decision
nobody wrote down, and a baseline entry the tree no longer has is a list that
stopped being true, so deleting a file cannot shrink the law. `cargo xtask laws
--list castwrite` prints the current list; `cargo xtask laws --check` is what the
gate runs.

### What the gate does not cover

The gate runs on this machine, on Linux. CI runs the same suite on Windows and
macOS, type-checks the Darwin paths, and runs the capture settles; those are not
part of `cargo xtask gates` and a green gate is not a claim about them. When a
fix is platform-specific, the way to check it is to synthesise that platform's
input so the witness goes red on Linux, not to wait for the other platform's
runner.

### A patch lands with a witness

A behaviour fix arrives with a test that fails before it and passes after, and
the commit body says what the test printed when it was red. Where a witness
genuinely cannot exist - a dedupe, a delete, a rename - the commit body says so
in one line and says what was checked instead.

One patch changes one thing. If a commit body needs the word "also", it is two
commits. Every commit body states what it fixes and what it does not.

## The rules a patch meets

The rules below, each one written because it was broken at least once. Every rule
says what following it looks like and what skipping it looks like, so a reader
can check the patch instead of agreeing with the person who wrote it. The gate
above is the floor; these are the rest.

## 1. Every claim carries the command that produces it

A claim is a command and its output, or it is not in the patch.

- Followed: "`cargo test -p sigha-formats odt` prints 12 passed, 0 failed."
- Skipped: "the ODT writer is fine now."

A number is a claim too, and a timing is a claim about a build rather than about
the code: see rule 8.

## 2. A test that has never been red proves nothing

"A patch lands with a witness" above is the rule. This is the same rule stated as
something a reader can check on a patch that claims a fix.

- Followed: the commit quotes the failing run before the change, with the test
  name and the line that failed; or, for behaviour that is new, it says so and
  names the property the test would fail on.
- Skipped: a test added beside a fix that has only ever passed, with nothing
  saying what it would have caught.

## 3. The writer is not the judge

Every patch names a checker that is not its author, and the command that checker
ran, as a trailer:

```
Checked-by: formats lane (cargo xtask gates, green on tree 0efbae6)
```

The trailer is the mechanism, not the prose: a sentence in the body is a claim
nobody can grep. Every commit is authored as the same identity
(`.github/COMMIT-IDENTITY.md`), so the trailer records a claim rather than proving
one. What makes it worth having is that a false trailer is checkable against the
named lane's own log. It applies from the next patch and is not retrofitted
across history.

- Followed: `git log -1 --format=%B | grep -c '^Checked-by: '` prints 1, and the
  lane it names is not the lane that wrote the patch.
- Skipped: no trailer, or a trailer naming the author's own lane.

## 4. A commit message describes the patch, not the plan

The message has to still be true when it is read beside `git show --stat`.

Saying what a patch leaves out is good practice; describing the plan as the
change is not.

- Followed: the first line names the change, and the body describes what the
  diff does. A sentence about work outside the diff says so - "Not in this
  patch: ..." names what is missing instead of promising it.
- Skipped: "step 2 of the plan", "next we will", or a paragraph that reads as
  though work the diff does not contain has already happened.

## 5. One owner per path

A path has one owner at a time. A lane that needs a change to a path it does not
own asks the owner, and the night's order is written down before the work starts.

The lane goes in a trailer, the same way the checker does in rule 3:

```
Lane: formats
```

- Followed: the commit carries `Lane:` naming the lane that owns the paths it
  touches, and `.github/LANES.md` has that lane and those paths for the night.
- Skipped: two lanes editing the same file in the same night, and the second one
  finding out at the rebase.

Every commit is authored as the same identity (`.github/COMMIT-IDENTITY.md`), so
the trailer records a claim rather than proving one. What makes it checkable is
the order file: a `Lane:` that is not a lane in `.github/LANES.md`, or a path
that belongs to a different lane there, is visible in one read. It applies from
the next patch and is not retrofitted across history.

## 6. Every patch names its base and its hash

A patch without a base is a patch nobody can apply.

- Followed: "base 8a22a49, sha256 f502a4a7..." in the handover, and `git am`
  takes it clean.
- Skipped: "patch attached" with no base, and the queue guessing where it goes.

## 7. Prevent the class, not the instance

A correction comes with the check that would have caught it.

- Followed: the same commit adds the test, gate step or lint that fails on the
  old state.
- Skipped: a document corrected by hand, and the next reader free to write the
  same wrong sentence.

## 8. A number names the profile it was measured in

`cargo test` builds the test profile: unoptimised, debuginfo on. It answers what
a test asserts and it cannot time anything. A lane profiled the drawing backend
through `cargo test` and came back with a tidy set of numbers - a solid rectangle
at 255 ns a pixel, a ratio between three paths that held so neatly that none of
them looked wrong - and every one of them came from the test profile, twenty to
thirty-five times slower than the build that ships. The giveaway was the line
nobody read: ``Finished `test` profile [unoptimized + debuginfo]``.

- Followed: "`cargo build --release`, then the demo: 1.2 GB/s", or a number from
  a debug build with "unoptimised, so this compares shapes and not speeds"
  beside it.
- Skipped: a throughput or a per-pixel time with no profile named, or two
  implementations compared when one was measured under `cargo test` and the
  other in a release build.

Nothing checks this one: the profile is in the build's own last line, printed for
free, and reading it is the whole of the rule.

## 9. A number is predicted before it is measured

Write it as though solving an equation, so the result is known before it comes out:
derive the number, then write the code, then run it and confirm.

A patch whose body reports a number carries both lines:

```
Predicted: one frame per slice, from the shift moving out of the inner loop
Measured: every digest moved, and none of them matched
```

If they differ, the body says which was wrong, the derivation or the code, before
the patch lands. A patch that reports a measured number nobody predicted is
refused.

The rule is about the number being predicted, not about the prediction being
right. A derivation that comes out 1.6x wide and is corrected on the second line
is the rule working; a measurement with no prediction beside it is the rule not
applied at all. Read it as "never be wrong" and the predictions stop, which is the
failure it exists to prevent.

Why two lines are worth it: a lane moved a shift in the HEVC path, predicted it
would fix the frame, ran it, and every digest moved without matching. That cost a
minute and settled a question three arguments had not. The same lane had spent
hours adjusting level arithmetic with no predicted value in hand, and a decoder
reading a quarter of its input looked plausible the whole time.

- Followed: both lines in the body, and, when they differ, the sentence that says
  which one was wrong.
- Skipped: "the decoder reads the whole frame now, tests pass" with nothing
  predicted, or a prediction quietly replaced by the measured value after the run.

`git log -1 --format=%B | grep -c '^Predicted: '` shows whether the line is
there. Nothing can tell whether it was written before the run, so the order is
what a reader takes on trust, and rule 3 is what puts a second person on it.

## Landing

One lane pushes, and it pushes through the queue:

```sh
cargo xtask queue --order FILE [--batch N] [--dry-run] [--base SHA]
```

The queue applies each patch, runs the gate on the exact tree it is about to
push, and refuses when the head is not a descendant of the main it fetched. A
commit that is already on main is never rewritten. If the gate is red, the push
does not happen and the failing test and its output go back to the lane that
wrote the patch, not a summary of them.
