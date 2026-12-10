# Contributing

## Every push to main goes through the gate

`cargo xtask gates` runs on the exact tree that is about to land, and main moves
only when all seven steps pass. This is not a suggestion and it is not a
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

### The seven steps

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

Step 5 also runs **5b**, the clippy site count: `cargo clippy` over the workspace
with `--cap-lints warn`, counted by `cargo xtask clippy-sites` and compared
against `CLIPPY_PIN`, currently **798**. The pin is checked in both directions. A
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
