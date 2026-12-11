# A force-push needs to know what it is pushing

`--force-with-lease` protects a branch from someone else's change. It does not
protect the branch from yours: the lease names the commit the branch should be
on, and if that is right, the push goes through with whatever `HEAD` happens to
be. On 11 December, three pull requests were closed by a push that satisfied
every guard we had.

## What happened

A script rebased and merged a stack of pull requests in a loop:

    git checkout -q -B work origin/$branch
    git rebase origin/main
    git push --force-with-lease=refs/heads/$branch:$old origin HEAD:$branch

One iteration began with an unfinished rebase in the index, so
`git checkout -q` failed. `-q` swallowed the message, the loop did not check the
exit code, and `HEAD` was still `main` from the iteration before. `git rebase`
then had nothing to do, and the push sent main's tip to the pull request's
branch. The lease was satisfied - the branch really was on `$old` - and GitHub
closed the pull request because its branch no longer carried a commit main did
not have.

Three pull requests in sixteen seconds, `#157`, `#159`, `#161`. The trees were
recovered because the commits were still in the object store, but that was luck
and not design: a branch that is force-pushed to main's tip and garbage-collected
is a branch whose content is gone.

## The guard

Before a push, the branch is the branch and the commit is not main:

    set -euo pipefail

    branch=$(git rev-parse --abbrev-ref HEAD)
    case "$branch" in
      lane/*) ;;
      *) echo "refusing: on $branch, not a lane"; exit 1 ;;
    esac

    if [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ]; then
      echo "refusing: HEAD is origin/main, so this push would empty the branch"
      exit 1
    fi

    if [ -n "$(git status --porcelain)" ]; then
      echo "refusing: the tree has uncommitted changes"
      exit 1
    fi

    git push --force-with-lease=refs/heads/"$branch":"$old" origin HEAD:"$branch"

And between iterations, no state carries over:

    git rebase --abort 2>/dev/null || true
    git reset --hard
    git clean -fd

`set -euo pipefail` alone would have caught the failed `checkout`. The check that
`HEAD` is not `origin/main` is the one that catches the shape of the mistake
rather than the instance: a push that would make a branch equal to main closes a
pull request, and that is never what a script meant to do.

A rebase that fails is not a rebase with nothing to do, and a loop that cannot
tell the two apart will eventually push the wrong one.

## A force-push can also delete work that is not yours

The lease protects the branch from a change you did not see. It does not stop you
aiming at a commit that is not your last push: if the sha read from the remote is
someone else's rebase, the lease is satisfied and the push deletes it.

On 11 December at 18:51 a lane branch was force-pushed that way. The remote sha
was read, the lease was bound to it, and the push went through - over the
builder's rebase of the same lane, which had landed two minutes earlier and
carried a commit that was not mine. It came back because the object was still in
the local store, but that was luck twice over: the ref pointing at it had been
the only ref.

The check is a diff, not a fetch:

    if [ -n "$(git log --oneline "$remote_sha" ^"$old_head")" ]; then
      echo "refusing: the remote carries commits that are not in my history"
      git log --oneline "$remote_sha" ^"$old_head"
      exit 1
    fi

`$old_head` is the commit this clone pushed the branch as, the last time it
pushed it. The remote is not assumed to be that commit: a lane branch is shared
with whoever rebases it, and "the remote is my last push" is a guess that a
force-push turns into a deletion.
