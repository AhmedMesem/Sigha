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
| the six checks that read the tree against a committed list: the source-shape laws under `gates/laws/`, the claims matrix and the evidence each cell names, every declared format's fixture, every `--check` and the workflow that runs it, the generated lane page, and the files that are a function of the tree | `cargo xtask tables --check` |
| the clippy count against `CLIPPY_PIN`, the proven narrowing casts in `gates/laws/casts.txt`, and the documents that must not restate the count | `cargo xtask clippy --check` |
| the mutation run: five deliberate changes, and the mutants the suite missed (nightly on `main`, and on a pull request that carries the `mutate` label) | `cargo xtask mutate --check` |
| every reader fed files that lie, and every crash ever found replayed | `cargo xtask fuzz` |
| the root crate's slow corpus targets | `cargo xtask sweeps` |
| the harness binaries, which are programs and not `#[test]` cases | `cargo xtask harness-checks` |
| distinct warnings across every target, against `WARNING_PIN` | `cargo xtask warnings` |
| the trailers on the commits ahead of main | `cargo xtask git-identity --trailers` |
| the edge list parses, and `MEMORY.md` matches it | `cargo xtask memory-graph --check` |
| the real corpus through the real pipeline | `cargo xtask ra-real --fail-on-errors` |

### Two commands, nine checks

Six of the checks above are the same shape - walk the tree, compare what it
found with a file in git, refuse a disagreement in either direction - and they
cost the same order of time. Measured on one core on 12 December 2026 on
`27bf695`: laws 18.0 s, matrix 3.4 s, fixtures 2.3 s, checks-wired 0.9 s, lanes
0.9 s, generated 0.8 s. They are one command, `cargo xtask tables --check`, and
they were already paying that time one after another inside one workflow step.

Three more read clippy. `clippy-sites` counts the sites against `CLIPPY_PIN`,
`casts` checks the proven narrowings against `gates/laws/casts.txt`, and
| the functions in the input surface with neither a claim nor a reason, against `CLAIM_PIN` | `cargo xtask claims` |
`clippy-pin-scan` reads the documents. `casts` needs
`-W clippy::cast_possible_truncation` and a run without it finds none of them, so
the two compiles were two full passes over the same workspace. They are one pass
now: `cargo xtask clippy --check` removes that lint's rows before comparing the
count with the pin, which is the same set the default run produces - measured on
`27bf695`, the stream with the cast rows removed is the pin, site for site.

What is not merged: nothing that costs minutes. `mutate` (181 s), `fuzz`,
`harness-checks` and `warnings` stay commands of their own, and so does
`sweeps`. Each check still prints its own lines under its own name and still
exits with its own code; both commands write one verdict line per check to
`$GITHUB_STEP_SUMMARY`, so a red one names itself in the run's summary the way a
red step used to. `cargo xtask checks-wired --check` reads the calls between
these commands, so a check that only another command runs still counts as
reached rather than as a sentence.

### The laws

`castwrite` is a narrowing cast written straight into an output buffer. `catchall`
is a catch-all match arm that answers `Ok` or `None` for a shape it does not
handle; `lzw` is a call into the one LZW decoder; `halfmb` is a write to the
macroblock being parsed that lands after a helper which reads it; `kinds` is a
defect the kind table is known for. Each law prints the number of sites it
checked and how the tree disagrees with its record, and both directions fail: a
site with no declaration is a decision nobody wrote down, and a declaration with
no site is a record that stopped being true, so deleting the code cannot shrink
the law.

Four of them are declared where the site is, and their lists are gone with the
rows they held - `catchall.txt` 120, `lzw.txt` 3, `halfmb.txt` 1, `kinds.txt` 1:

    _ => { sigha_base::law!(catchall); Ok(None) }            // at the arm
    sigha_base::law!(lzw);                                  // in the calling function
    sigha_base::law!(halfmb, "the write is loop-carried and comes after the call");
    sigha_base::law!(kinds, "kinds: Matroska is named as Matroska audio by its own probe");

`halfmb` and `kinds` carry the sentence the gate computes at the site, so a
declaration whose sentence no site computes is refused, and a reason cannot drift
away from the code it is about. `lzw` is declared by position: the functions that
call the decoder are what that law is.

Why a row could not do this job, measured on 12 December 2026. On the tree at
`5cfd1a5`, inserting one comment line above a `match` that carries a catch-all
arm - changing no decision - printed

    xtask laws: catchall: 120 sites checked, 2 not in the list, 2 dead entries

and exited 1, because the two rows were keyed to the lines the comment moved and
both arms were still there. The same insertion on a tree where the arms carry
`law!(catchall)` prints

    xtask laws: catchall: 120 sites checked, 0 with an arm that carries no declaration, 0 declarations where no such arm is

and exits 0.

The rest are still lists in `gates/laws/` - `limits`, `readers`, `limits-shared` -
and `cargo xtask laws --list limits` prints one. `limits.txt` is 606 keys and
nothing else: the class of a limit is written in `limits-classes.txt` and nowhere
else, because a site with two columns in two files is a site with two answers. `casts.txt` is a list too, for the
reason written in it: it is generated, and 1,772 of its 1,842 rows are unexamined.

`limits-classes` is read as well, and it is the one list whose rows are not a
whitelist: each row names a site the limits walk prints and the class that decides
what that guard still needs - for all 606 sites the limits list names, not only
the readers - `certified`, `provable`, `chain`, `witness`,
`not-a-limit`, `saturation`, and `certificate hypothesis` for a site that is
provable once the bound it assumes is written down. `provable` is not `proven`, and
`provable with the bridge` is not either; that difference is why the file exists.

A limit's class is moving to the site, one crate at a time. `law!(limits, witness,
"the witness must name the input")` above the statement the limit is in is the same
row the file held, written where the code is; `law!(limits, unclassified)` says the
site has been found and not yet read. While the move is under way a site has one
record and not two - a row in the file or a declaration beside the code - and a site
that has both is refused, because two records of one decision is the thing this is
removing. `sigha-squashfs` is converted: 9 sites, 3 classified and 6 `unclassified`.

The counts as they stand on 12 December, for a reader and not for the gate: 111
rows, 109 of them keyed to a site the walk finds, 20 `untestable`, 23
`not-a-limit`, and 494 of the 606 sites with no class at all. Only the last is a
pin. The two class counts are written here rather than pinned because a site moving
from `untestable` to `witness` is a reclassification and not a regression, and a pin
per word would demand a rebaseline for the change that is the work.

A row whose guard the walk cannot see says `off-walk` and is counted against a pin
that only goes down. Two rows are there today: `pdf.rs`'s object map, whose limit
is compared inside `ObjectMap::write` where the walk sees a call rather than a
comparison, and `webp/lossy.rs`, whose guard is a `let` with a saturating add. The
walk does not read a `let`-bound guard yet; that is work still to do, not a thing
this file can fix.

### The fixtures

`cargo xtask fixtures --check` fails when a format this build reads or writes
has no real fixture in the tree. A real fixture is a file git has, whose bytes
are the bytes `fixtures/SHA256SUMS` records, that is long enough to be a sample,
and whose bytes name the format when the tree's own table can name it from
bytes. The formats with none are in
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

Every commit needs a `Gates:` trailer unless it was written before the rule
landed: the rule starts at the commit that added it (`RULE_LANDED` in
`crates/xtask/src/git_identity.rs`), and a commit that does not descend from that
one predates it. A commit rebased onto `main` becomes a descendant, so the rule
reaches it. The list of commits this used to be - 91 shas of the pull requests that
were open that night, in `gates/gates-trailer-legacy.txt` - was a copy of what git
already holds, and it only shrank as those shas stopped matching.

**Every lane commit names the main it was built on.** `Base: <sha>` is the tip of
main at the moment the commit was written, and `cargo xtask push` refuses a commit
whose `Base:` is not the tip main has now, before it runs a gate:

    prepush: 9621cba says `Base: cbd5d29...` and main is <sha> now - rebase onto
    <sha>, write that sha in the trailer, and the run is spent on the tree that lands

The queue only finds a moved base at apply time, which is after the pull request's
CI run has been paid for: on 12 December that was #271, #274 and #156, at about
four minutes of a run each. The rule is `crates/xtask/src/prepush.rs`, and
`cargo xtask prepush --check` is the same check on its own, with nothing compiled.

A commit that carries `Lane:` or `Checked-by:` and no `Gates:` is refused by the
same command. That is the `git-identity --trailers` rule, moved to the point where
refusing it saves the run instead of reporting it after the run has been spent.

Both are grandfathered by the tree and not by a sha. `RULE_LANDED` can name the
commit that added the `Gates:` rule because that commit already existed when it was
written; the boundary for this one is the commit that adds it, and a commit cannot
name its own sha. So a commit whose tree does not have
`crates/xtask/src/prepush.rs` was written before the rule existed and is passed,
and every run prints how many it passed, so a rule that stopped judging says so
instead of passing quietly. A commit rebased onto a main that has the file is this
rule's business: its base really did change.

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

It is the one check in the list that is not paid per merge: 181 s of the 279 s
`the checks` step took in run 48925390422, and its verdict cannot differ between
a pull request and the push that follows it, because the tree is the same tree.
It runs nightly at 02:17 UTC in `.github/workflows/mutate.yml`, and on a pull
request that carries the `mutate` label - the decision there is
`.github/scripts/label-gated.sh`, which runs the check whenever it cannot read
the event or the label list, so the failure mode is a check that runs when it did
not have to rather than a check that did not run. A mutant therefore lives at
most until the next nightly, and a pull request that touches a limit asks for the
verdict now instead of waiting for it.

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
| the functions in the input surface with neither a claim nor a reason, against `CLAIM_PIN` | `cargo xtask claims` |
`cargo xtask clippy-pin-scan` fails if a document states a count of its own. The
pin is checked in both directions: a count above it fails, and a count below it
fails too, with the message naming the lower number, because a stale pin is a pin
that has stopped measuring anything.

### The claim pin

Every function in the input surface, which is the code that takes bytes from
outside: the format readers and writers, the decoders, the parsers and the
containers. The list of crates is in `crates/xtask/src/claims.rs` with the reason
each one is in it, and the window, the demo and the build tooling are not on it.

The crate list is checked against the workspace rather than kept by hand: every
member of the root `Cargo.toml` has a row saying in or out with the reason, a
member with no row fails, and a row for a crate the workspace no longer has
fails too.

A function there says one of two things. It carries `claim!(...)`, the macro from
`crates/sigha-claims`, or a doc line `no-claim: <the specific reason>` above it,
for a function that has no claim to make yet. A function with neither fails
`cargo xtask claims`, and so does a marker whose reason is a placeholder: the
reason has to say what would have to be known first, in a sentence a reader can
check. The count of functions with neither is `CLAIM_PIN`, checked in both
directions like the clippy pin, so it may only go down.

What the pin cannot see is a swap. Delete one silent function, add another, and
the count is unchanged, so the gate stays green. A row per function would catch
it and would grow with the repository, which is the debt the marker exists to
avoid paying twice; the count is the trade, and it catches a net addition, which
is what new code is.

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

Three more trailers are read where the commit is read: `Lane:` names the lane,
`Files:` names every path the commit touches, and `Lane-note:` is the optional
sentence the generated page prints beside the row (rule 5).

The trailer is the mechanism, not the prose: a sentence in the body is a claim
nobody can grep. Every commit is authored as the same identity, the owner's, so
the author line no longer distinguishes lanes and the trailer is the only record
of which one did the work. What makes it worth having is that a false trailer is checkable against the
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
`target/lanes/LANES.md`; the rows written by hand before that command existed are in
git history. The workflow
that runs `cargo xtask lanes --check` publishes the page with the run that made it,
and no pull request touches it, so none can conflict on it. It stayed committed for
a night after that paragraph was written and the conflicts did not stop: measured on
12 December, 47 of the 50 open pull requests conflicted on it, and taking it and the
two generated matrix files out of git took the clean rebases from 1 to 14.

`docs/lanes.md` kept those hand-written rows for a night and is gone: a file that
copies what git already holds is a file to maintain for nothing, and the history it
held is in the history. `cargo xtask generated --check` fails if it comes back,
along with the other files that are a function of the tree, so the copy cannot
quietly return. What those rows carried that the generated page did not is the
prose in the parentheses - why the lane exists, what it decided - and that has a
home in the commit: an optional `Lane-note:` trailer, printed in the row it belongs
to.

```
Lane: burhan-tiff-claims
Lane-note: the arithmetic a TIFF strip is sized by, from divmod_eq and divmod_lt; no rule added
```

The note is one line, because the table is one line per row, and it cannot hold a
`|`. A commit with no note prints its row without one, which is what every commit
before this trailer does.

The matrix's cells are not a file: each one is a `cell!` declaration in
`crates/burhan/src`, beside the theorem it is about, so a pull request that proves
something edits the file it already edits and the 66 cells no longer meet in one
tsv. Measured on 12 December, every merge conflict across the 34 open pull requests
was in a shared data file - `gates/matrix/burhan.tsv`, `gates/laws/*.txt`,
`docs/lanes.md` - and none was in code. The two lists beside the cells
(`unclaimed.tsv`, `unbound-tests.tsv`) and the records of what a proof corrected
(`burhan-records.tsv`) stay in git, because a person writes them. The page and the
statements file `cargo xtask matrix` derives from all of it are written to
`target/matrix/` and published the same way.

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
