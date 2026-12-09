# Commit identity

Every commit on `main` is authored and committed as:

    ahmed mesem <ahmedabdulrasul777@gmail.com>

A landing workflow sets the same identity in its `env:` block, so a runner cannot fall
back to a placeholder. Anything that commits here - a script, an agent, a patch applied
with `git am` - uses it too, and a patch's own author line is reset with
`git commit --amend --reset-author` rather than imported.

History was rewritten on 2026-12-09 to remove a placeholder identity (`x <x@x>`) and the
agent identity that replaced it; `refs/backup/pre-rewrite-<sha>` on the remote holds the
history exactly as it was before that rewrite.
