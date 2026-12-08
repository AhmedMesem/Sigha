# Rules

- No third-party library or program names in code, logs, UI, messages or commits.
- All Rust. No Python.
- No new markdown files in the tree beyond this one.
- No hand-editing the application's `src/main.rs`. The CLI crate's own `src/main.rs` declares its subcommands and flags.
- No environment-variable-guarded traces in shipped code.
- Every patch carries `base-commit:` and `tree:` in its header. A patch without them is rejected unapplied.
- Only the gate and integrator 2 push.
- Every commit on main builds.
- Every number states the command that produced it and the commit it was measured on.
- Suite counts come from one `cargo test --workspace` run, never a sum of per-package runs.
- Report passed, failed and skipped as three separate numbers.
- A patch that fails the gate goes back to its author. Do not fix it here.
- The gate sets the author line. Lanes do not re-cut for it.
- Never force-push. A red commit is fixed by a commit after it.
- Every source archive is `git archive` of a named commit, and the commit is named in the same message.
- After a killed or timed-out run, touch the tree before the gate, and suspect the target directory before the code.
- Report the tree hash before the sha.
