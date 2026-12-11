# Limits that do not limit

A limit that cannot fail is not a limit: it reads like a guard, it costs a branch,
and it decides nothing. This file records them one line each, with the evidence
that settled it.

- **A third column in `gates/laws/*.txt` is written and ignored.** `read_list`
  (`crates/xtask/src/laws.rs:1433`), `count_status` (`:1447`) and `unwitnessed`
  (`:1458`) all read column two and nothing after it, so any extra column is
  silently dropped and the gate stays green whatever it says. A law about several
  sites at once needs its own file (`limits-shared.txt`), not another column here.
