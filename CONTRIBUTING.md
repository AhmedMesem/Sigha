# Contributing

## Nothing has to pass before a push

There is no gate. Until 11 December 2026 `cargo xtask gates` ran a list of steps
on the tree that was about to land, printed one line per step, and refused the
push over the first red one. It is gone. CI's required checks are the only
automatic barrier, and they run on the pushed commit rather than before it: a
commit that has not been through any check below still reaches main, and a red
check does not stop it. `cargo xtask gates` now prints that, and the commands
below, and exits 2.

Every check the gate ran is still here, one command each, reporting its own
verdict and its own exit code. Nothing runs them for you, so a claim about a
check names the command and the tree it ran on.

| what it checks | the command |
| --- | --- |
| the source-shape laws against `gates/laws/` | `cargo xtask laws --check` |
| the mutation run: five deliberate changes, and the mutants the suite missed (on `main`, and on a pull request that carries the `mutate` label) | `cargo xtask mutate --check` |
| every reader fed files that lie, and every crash ever found replayed | `cargo xtask fuzz` |
| the root crate's slow corpus targets | `cargo xtask sweeps` |
| the harness binaries, which are programs and not `#[test]` cases | `cargo xtask harness-checks` |
| distinct warnings across every target, against `WARNING_PIN` | `cargo xtask warnings` |
| the trailers on the commits ahead of main | `cargo xtask git-identity --trailers` |
| the edge list parses, and `MEMORY.md` matches it | `cargo xtask memory-graph --check` |
| the real corpus through the real pipeline | `cargo xtask ra-real --fail-on-errors` |
| the clippy count, against `CLIPPY_PIN` | `cargo xtask clippy-sites` |
| a document that states a clippy count of its own | `cargo xtask clippy-pin-scan` |

### The laws

`castwrite` is a narrowing cast written straight into an output buffer, and
`catchall` a catch-all match arm that answers `Ok` or `None` for a shape it does
not handle. Each law checks the tree against a baseline in `gates/laws/` and
prints the number of sites it checked and the number that are not in its list.
Both directions fail: a site the tree has and the baseline does not is a decision
nobody wrote down, and a baseline entry the tree no longer has is a list that
stopped being true, so deleting a file cannot shrink the law. `cargo xtask laws
--list castwrite` prints the current list.

### The fixtures

`cargo xtask fixtures --check` fails when a format this build reads or writes
has no real fixture in the tree. A real fixture is a file git has, whose bytes
are the bytes `fixtures/SHA256SUMS` records, that is long enough to be a sample,
and whose bytes name the format when the tree's own table can name it from
bytes. `docs/fixtures.md` is the argument. The formats with none are in
`gates/fixtures/no-real-fixture.tsv`, checked both ways and under a ceiling, and
the command prints the declared count, the covered count and the count decided
by extension alone on every run.

### Pushing: the gates run in the command, not in a hook

`cargo xtask push [git push arguments]` runs `laws --check`, `matrix --check`,
`fixtures --check`, `checks-wired --check` and `warnings`, refuses on any
failure, and pushes only when they pass. On success it prints the line a
`Gates:` trailer cites:

    Gates: laws,matrix,fixtures,checks-wired,warnings,casts

**A hook in this repository does not run for an agent.** `tools/hooks/pre-push`
holds the same five gates and `cargo xtask hooks install` puts it in
`.git/hooks`, but the environment the agents run in sets `GIT_CONFIG_PARAMETERS`
with `core.hookspath=/dev/null`, so git never calls it. Measured on 11 December:
a push that should have been gated went through in 1.8 seconds with no hook
output. The hook is worth installing on a machine that runs it; it is not the
protection. The protection is the command.

**A direct `git push` with the token skips every gate above.** Nothing refuses it and
nothing records it, so the gates are only as good as the path taken. It is not
forbidden - a sandbox that cannot run the gates is a reason to push past them - but
it is declared: if you pushed without `cargo xtask push`, say so in the pull request
and say why. Measured on 11 December: a `git push` with the token in the URL landed
on a lane branch while `cargo xtask push` refused the same tree, and nothing in the
repository shows which of the two happened.

**The gates and the push go in one line joined by `&&`, or in a script that opens
with `set -e`.** A `;` between them runs the push whatever the gate said, so a
refusal prevents nothing and the log reads as though it did. Measured on 11
December: `cargo xtask push --gates-only; git push` refused at `laws` and pushed
the same tree a moment later, with `exit 0` from the second command.

Every commit needs a `Gates:` trailer unless it is listed in
`gates/gates-trailer-legacy.txt`, which holds the commits that were already open
in a pull request when the rule landed. The list only shrinks: a commit that is
rebased gets a new sha, and the new one is not in it.

**A rebase that reports a conflict may have landed anyway.** `git rebase` prints
`CONFLICT` and "could not apply" for a commit it has already replayed, so that
line is not the state of `main`. Measured on 11 December: a lane rebased, read
the conflict line as a refusal, and the change was on `main` under a new sha
before the second attempt. Check `git log origin/main` for the change before
redoing it - a second replay of work that already landed is a duplicate the
reviewer has to catch.

### The one string that reads like a theorem and is not

A search for `collatz`, `syracuse` or `3n+1` in this tree finds three comments in
`crates/sigha-codecs/src/media/video/hevc/intra.rs` and
`tests/harness/src/bin/hevc_intra_refs.rs`. They say "3n+1 entries indexed at an
offset of n" about the size of a reference array. That is array geometry, not the
Collatz map, and the arithmetic is not in this repository by the owner's decision.

They are left as written: renaming them would hide what the array does to avoid a
string that matches by accident. This paragraph is here so the next person who runs
that search finds the answer instead of a violation.

### The mutation run

`cargo xtask mutate --check` makes one deliberate change at a time in five named
files: a limit constant moves by one, a comparison against a limit moves its
boundary by one, a guard call standing alone becomes `()`, and one row is deleted
from each law list. The tests that are supposed to notice are run between the
change and the restore. A mutant the suite does not notice is a survivor, and
`gates/mutants.txt` holds the ones this tree has, checked in both directions: a
new survivor is a limit a test stopped driving, and a row whose mutant now dies
is a list that stopped being true. It rewrites source files, so it refuses a
dirty tree.

It is the one check in the list that is not run on every pull request: 181 s of
the 259 s the `the checks` step takes, and its verdict on a pull request cannot
differ from the verdict the push to main gets minutes later, because the tree is
the same tree. It runs on every push to `main`, and on a pull request that
carries the `mutate` label. The decision is `.github/scripts/label-gated.sh`,
which runs the check whenever it cannot read the event or the label list, so the
failure mode is a check that runs when it did not have to rather than a check
that did not run.

### The harness binaries

The harness binaries are programs, not test cases, so `cargo test` never runs
them. `cargo xtask harness-checks` requires every binary in `harness/src/bin` to
be named in exactly one of the two lists in `crates/xtask/src/gates.rs`, the ones
to run and the ones that cannot be run, each with its reason, and then runs the
first list. A harness nobody listed is a harness that quietly stops checking
anything.

### The clippy pin

`cargo clippy` over the workspace with `--cap-lints warn`, counted by `cargo
xtask clippy-sites` and compared against `CLIPPY_PIN` in
`crates/xtask/src/gates.rs`, which is the only place the number is written down;
`cargo xtask clippy-pin-scan` fails if a document states a count of its own. The
pin is checked in both directions: a count above it fails, and a count below it
fails too, with the message naming the lower number, because a stale pin is a pin
that has stopped measuring anything.

### What these checks do not cover

They run on this machine, on Linux. CI runs the suite on Windows and macOS,
type-checks the Darwin paths, and runs the capture settles; none of that is here,
and a green `cargo xtask laws --check` is not a claim about it. When a fix is
platform-specific, the way to check it is to synthesise that platform's input so
the witness goes red on Linux, not to wait for the other platform's runner.

### A green test on one platform is not a test

A test that touches the filesystem, the clock or the order its cases run in is
decided by the platform that runs them differently, not by the one that happened
to pass. Measured on 11 December: two `stream_scan` tests shared one pid-named
`sample.rs` and ran on threads of one process; on Linux the order came out right
and the tests were green for dozens of runs while one test read the other's
source, and the first Windows run named both by name. The Windows failure was
not flakiness and the CI step says so in its own words - "that is the platform
break, not a flaky run" - so nobody could file it under "flaky" and move on.

The rule: when a test builds a path, waits, or depends on which case ran first,
the other platform is the judge, and a green run on one platform is not the
evidence.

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

### A negative test runs a binary that was built for it

"Ran it and it refused" is a claim about a binary, and the binary can be older
than the change it is supposed to test. On 11 December a validator was changed,
a four-gate trailer was pushed through it, and the run said the trailer was
fine - because `./target/debug/xtask` predated the edit. The test passed and
proved nothing.

- Followed: the run is preceded by a build, and the first line of its output
  names the binary and its digest (`xtask: <path> md5 <digest>`).
- Skipped: a result quoted from a binary nobody built in that step.

`xtask` refuses to answer at all when its own sources are newer than the binary,
so this is enforced rather than remembered - but the digest in the output is what
makes two runs comparable after the fact.

## 3. The writer is not the judge

Every patch names a checker that is not its author, and the command that checker
ran, as a trailer:

```
Checked-by: formats lane (cargo xtask laws --check, green on tree 0efbae6)
```

The trailer is the mechanism, not the prose: a sentence in the body is a claim
nobody can grep. Every commit is authored as the same identity, the owner's
(`.github/COMMIT-IDENTITY.md`), so the author line no longer distinguishes lanes and
the trailer is the only record of which one did the work. What makes it worth having is that a false trailer is checkable against the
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

Rule 5 says a path has one owner at a time, and the owner is the lane the commit
names. It used to be written down twice: once in the commit's `Lane:` trailer and
once by hand in `.github/LANES.md`, and every pull request edited that one file.
Measured on 11 December: 47 of the 59 open pull requests conflicted on it, and
every merge made the next conflict worse, so the queue spent its time on an
administrative file rather than on code.

The page is generated, and it is not in git. `cargo xtask lanes --write` writes
one row per commit from its `Lane:` trailer and the paths that commit touched, into
`target/lanes/LANES.md`; the hand-written rows are in `docs/lanes.md`. The workflow
that runs `cargo xtask lanes --check` publishes the page with the run that made it,
and no pull request touches it, so none can conflict on it. It stayed committed for
a night after that paragraph was written and the conflicts did not stop: measured on
12 December, 47 of the 50 open pull requests conflicted on it, and taking it and the
two generated matrix files out of git took the clean rebases from 1 to 14.

The three data files the matrix is read from - `gates/matrix/burhan.tsv`,
`unclaimed.tsv` and `unbound-tests.tsv` - stay in git, because a claim is written by
a person. The page and the statements file `cargo xtask matrix` derives from them
and from the crate are written to `target/matrix/` and published the same way.

The trailer is what a person needs, and it is checked: every commit a lane hands
over carries `Lane:` and `Checked-by:`. What the checker no longer does is compare
a commit's paths against a row, because that comparison could not fail in a way
that meant anything: 91 of the 273 paths the page named belonged to more than one
lane, and the row was a file the same pull request edited, so the commit and the
thing judging it moved together.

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

The queue applies each patch and refuses when the head is not a descendant of the
main it fetched. A commit that is already on main is never rewritten. It does not
run the checks: there is no gate, and a lane that says what it ran is the record
of what ran.

## One test binary at the root, and eight that stay their own

`cargo test` links one binary per file under `tests/`, and the root package had
seventy-one of them. They are one binary now: `tests/main.rs` holds one `mod` per
file, so a test that was `foo` in the binary `pdf_type3` is now
`pdf_type3::foo` in the binary `main`. Cargo.toml carries `autotests = false` and
one `[[test]]` block for `main`; both are needed and neither is enough on its
own.

Eight files stay their own binaries because they set environment variables,
change the working directory, or hold process-global state, and `cargo test` runs
one binary's tests on threads of one process. They are named in the same
`[[test]]` blocks, so a file added to `tests/` is not built until someone decides
which side it belongs on.

The rule for a move like this: every test that existed before exists after, under
`<old file>::<old name>`, with the same count and the same ignored flag. It was
checked with two throwaway scripts kept out of the tree — one listing every test
from `cargo test --no-run --message-format=json`, one comparing the before and
after lists — because a tool that runs four times and then stays in the repository
is a cost, not an asset. The measurement on the root package, `cargo clean -p
sigha` then `cargo test --no-run -p sigha --tests`: 40 s before, 24 s after.

A file added to `tests/` after this rule landed is not built until one of the two
names it: a `mod` line in `tests/main.rs` for the merged binary, or a `[[test]]`
block in `Cargo.toml` for a file that has to stay its own binary. `autotests =
false` makes a file that is neither **dead in silence** — it compiles nowhere and
no shard reports it — so `cargo xtask sweeps` refuses a file with a test or a
`main` that neither list carries, and names it.
