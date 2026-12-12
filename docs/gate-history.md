# What the gate got wrong, and when it was found

A gate that fails for a reason nobody can read is a gate people learn to skip.
This is the record of the times it did, so the next person finds the history in
the repository instead of reconstructing it from a log.

## The count was measured in CI, and the pin is the CI number

Step 5b's pin was written from a developer machine's count. On 2026-12-11, after the component
was installed on the runner, the same step ran in CI and printed its number beside the pin, and
the two agreed. The number itself lives in `CLIPPY_PIN` and nowhere else, which is why it is not
written here. The cold `cargo clippy --workspace --all-targets` count on the same tree is
three lower than that, and this document does not say why; the number the gate compares is
the one CI measured, and that is the pin.

## Step 5b never measured anything in CI

Step 5b is the workspace's clippy count compared with `CLIPPY_PIN`. From the
commit that wrote it until 2026-12-11 it failed on every CI run with:

    xtask gates: cargo clippy failed, so the count is not a measurement
    xtask gates: clippy: error: 'cargo-clippy' is not installed for the toolchain

That second line ends by naming the toolchain the component was missing from, which is the
one `rust-toolchain.toml` pins. The name carries a version, and a version in a toolchain
name is not a count of anything; the scan that forbids a restated count reads it as one, so
it is not written here.

The component was not on the runner. The count the pin compares against was
measured on a developer machine and never in CI, so the pin was not enforced
anywhere except locally, and the failure line read like a tree full of clippy
errors. Two things came out of it:

- The `linux` job in `verify.yml` names the component before the gate runs, and
  `clippy_step` asks `cargo clippy --version` first, so a missing tool is
  reported as a missing tool.
- The tree's count was 654 against a pin of 617, measured on a worktree at the
  commit that wrote the pin: 37 sites were written after it, and the repair that
  removed them brought the count to 611, where the pin now sits.

## The limits law stopped at the first test module

The limits extractor cut every file at its first `#[cfg(test)]` and read nothing
after it. Twenty rows were invisible that way, in nine files, all of them shipped
code written above a test module. Found when moving a test module to the end of
`pixels.rs` made a comparison in `check_pixels` appear as new. `without_test_items`
blanks the test items and keeps the rest of the file.

## `cargo xtask clippy-sites` used to read a log instead of measuring

`clippy-sites` parsed a recorded gate log (`target/xtask-gates.log`, or
`--log FILE`) and counted the sites in it, without running clippy. A count asked
for from a tree that had moved on came back as the number from the old log, and
read like a measurement of the current tree.

It measures now. With no `--log` and no `--exclude` it runs
`cargo clippy --offline --workspace --all-targets --message-format=json -- --cap-lints warn`
itself, counts distinct file and line, and compares the total to `CLIPPY_PIN` in
both directions: above the pin is a site nobody wrote down, below it is a pin
that stayed while the tree moved. `--log` still counts a captured run, and is
not compared to the pin because it is a count of something other than the tree.

What is still missing is a refusal when the target directory is warm: clippy
reuses the cached units and the count is then of the units it re-ran. That is
PR #129, and this paragraph describes the tree after it.

## A clippy patch that removes a cast un-emits a real site

Step 5c counts the sites the laws extractor emits. On 2026-12-11 the clippy
burndown took castwrite from 169 emitted sites to 167 and limits from 581 to 577
while fixing nothing: the check got greener because sites were lost.

The castwrite case. `src/jpeg_write.rs` read `let tbl = c.tbl as usize;` earlier
in the function, and the extractor was taking `c.tbl`'s type from that cast
instead of from the component declaration. The burndown removed it, correctly, as
a cast to the type a value already has. `c.tbl` went back to its declared `u8`,
`c.tbl as u8` stopped being a narrowing, and two real sites stopped being emitted.
The defect is the extractor's: it reads a field's type off a neighbouring
expression when the declaration says otherwise.

The limits case. The law matches the text `x % n == 0`, so rewriting it to
`x.is_multiple_of(n)` removed three sites from the census. And
`checked_add(..).unwrap_or(usize::MAX)`, rewritten to `saturating_add(..)`,
removed a fourth: a saturating add on a line that names no bound is not a shape the
law counts. That row stays in the list and stays red. The extractor learning the
shape is the repair; deleting the row would only hide the gap, which is the shape
of the webp row's one-night deletion that this lane took back.

What to do with this. A falling site count is not progress until you know the
sites were fixed rather than lost. A patch that reduces the number of emitted
sites says so in its message, names the sites, and says why each one is no longer
a site. A row whose site stopped being emitted stays in its list and stays red;
deleting it is a decision somebody makes on purpose, with the coverage loss
written down.

## A check existed, and no workflow ran it

`cargo xtask matrix --check` reads the `cell!` declarations in `crates/burhan` - a
tsv in `gates/matrix/` until 12 December, declarations in the crate since - and
refuses one when a claim does not resolve. It was written, `CONTRIBUTING.md` listed it in the table of
checks, and no workflow invoked it. `verify.yml` ran laws, mutate, fuzz, sweeps,
harness-checks, warnings, memory-graph and git-identity.

On 2026-12-11 `#142` merged. The pull request's head carried a checker that reads
seven columns and data with seven columns. What landed was an older checker - six
columns - beside the newer data. Both files compile, so `cargo check` passed, and
the only command that reads one against the other was never run:

    matrix: 66 cells (22 proved, 25 unwritten, 19 undefined)
    matrix: theorem `divmod_identity` in divmod.rs: no cell names it
    matrix: theorem `divmod_total` in divmod.rs: no cell names it
    matrix: 2 failure(s)

`main` was red on its own gate for the length of one merge cycle, and nothing said
so, because the gate's green is the absence of a run rather than the presence of a
pass. The conflict was a symptom; the cause is that the command had never been in
a workflow.

The repair has two halves. `cargo xtask matrix --check` is in the workflow's check
step, and `cargo xtask checks-wired --check` is the gate on the class: it reads
every subcommand whose module takes `--check` and fails when one appears in no
workflow. A check that no workflow runs needs a row in `gates/wiring.tsv` with the
reason it cannot run in CI, and a row there whose check a workflow now runs fails,
so the list cannot outlive its reasons. On the day it was written it found two
more unwired checks than the one that caused this: `perf --check` and
`ra-baseline --check`, both of which need a machine a runner is not.

The rule: a gate is a command a workflow runs, and a command nothing runs is a
document that reads like a gate. The test of a new check is not that it fails on
the old state - it is that it fails on the old state *in CI*.

### The stamp was a commit, and it measured the wrong thing

The first repair stamped each data file with the commit it was measured on and
required the stamp to be the base. On a branch that is right. On `main` it is
impossible: `HEAD` is `origin/main`, the merge commit is written after the files
it merges, so the stamp can never equal it. Every merge turned the gate red for a
reason that had nothing to do with the crate, and a red that is not about the thing
it measures is the one people learn to skip.

The stamp is now a fingerprint of the crate the matrix measures - every file under
`crates/burhan/src` and `crates/burhan/tests`, by name and content, hashed - and
the check asks one question: was the data measured on this content? A merge that
touches nothing in the crate leaves it green; a comment added to `z.rs` turns it
red with both fingerprints printed. The commit is kept beside it as
`# measured at: <sha> (date)`, marked as not a condition.

Measured on 2026-12-11: with the fingerprint stamp, `README.md` edited gives 0
failures, a line added to `crates/burhan/src/z.rs` gives
`the data was measured on 9d845542bf703e41 and crates/burhan is 06ba48bf93e146f6`,
and reverting it returns to 0.
