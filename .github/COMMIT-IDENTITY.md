# Commit identity

From the rewrite on, every commit on `main` is authored and committed as:

    Instinct <agent@instinct.com>

A landing workflow sets the same identity in its `env:` block, so a runner cannot fall
back to a placeholder. Anything that commits here - a script, an agent, a patch applied
with `git am` - uses it too, and a patch's own author line is reset with
`git commit --amend --reset-author` rather than imported.

History was rewritten on 2026-12-09 to remove the placeholder identity `x <x@x>`, which no
longer appears in the log. The rewrite did not re-author the commits it kept, so they carry
the identity they were written with, and a reader who counts authors is not looking at a
mistake. The remote keeps no copy of the history from before that rewrite: `git ls-remote
origin` lists `refs/heads/main`, `refs/heads/state` and one `refs/tags/preview-<date>-<short>`
per landing still on the releases page, so the old history survives only in a clone or a fork
taken before that date.

This is the command that answers a question about the authors, and it is the answer:

```sh
git log --format='%an <%ae>' | sort | uniq -c | sort -rn
```

At 836d088 it lists seven identities, the largest `AhmedMesem
<54547158+AhmedMesem@users.noreply.github.com>`, which is the identity the oldest commits in
the log were written under. The counts move with every new commit, so this file gives the
command rather than the numbers.
