# What the gate got wrong, and when it was found

A gate that fails for a reason nobody can read is a gate people learn to skip.
This is the record of the times it did, so the next person finds the history in
the repository instead of reconstructing it from a log.

## Step 5b never measured anything in CI

Step 5b is the workspace's clippy count compared with `CLIPPY_PIN`. From the
commit that wrote it until 2026-12-11 it failed on every CI run with:

    xtask gates: cargo clippy failed, so the count is not a measurement
    xtask gates: clippy: error: 'cargo-clippy' is not installed for the toolchain '1.100-x86_64-unknown-linux-gnu'.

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

## `cargo xtask clippy-sites` reads a log, it does not measure

`clippy-sites` parses a recorded gate log (`target/xtask-gates.log` by default, or
`--log FILE`) and counts the sites in it. It does not run clippy. A count asked
for from a tree that had moved on came back as the number from the old log, and
read like a measurement of the current tree. The measurement is
`cargo clippy --offline --workspace --all-targets --message-format=json -- --cap-lints warn`
in a cold target directory, counted by distinct file and line.
