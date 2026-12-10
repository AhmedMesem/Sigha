#!/usr/bin/env bash
# Land a pull request as the artefact the gate passed.
#
# The proof used to be the commit: main was fast-forwarded to the sha the gate had
# run on, so the sha on main and the sha that passed were the same object. That
# works only while a direct push is allowed. With a pull_request rule on main, the
# landing is a merge, and a merge produces a commit nobody gated. So the proof moves
# to the tree: the gate records its verdict per tree, and this script refuses to
# land unless the tree on main after the merge is the tree the gate passed.
#
# That is a stronger property than the fast-forward, not a weaker one: it survives
# a rebase, and it cannot be satisfied by a merge that brought in anything else.
#
# THE RACE, named because it is real and it will happen: GitHub fires auto-merge
# when the required checks pass, and main can move between this script's base check
# and that moment. A rebase merge then replays the branch onto a newer tip, and the
# resulting tree differs from the gated one by someone else's commits - a correct
# UNEQUAL, for a reason that is not this patch's fault. The answer is to run this
# again (which will refuse until the tree is re-gated on the new tip), never to
# loosen the comparison. When it reads unequal the script prints the commits main
# gained, so the failure says "main moved" rather than "the patch is wrong".
#
# Usage: tools/land.sh <pr-number> <gated-tree>
#
# Exit codes: 0 landed and equal; 1 refused before merging; 2 merged but unequal.

set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: $0 <pr-number> <gated-tree>" >&2
  exit 1
fi
pr="$1"
gated="$2"

command -v gh >/dev/null || { echo "land: gh is not installed" >&2; exit 1; }

git fetch --quiet origin main
main_before="$(git rev-parse origin/main)"

# THE PRECONDITION: main's own CI has to be green before anything lands on top of it.
# A landing on top of a red main stacks a second unknown on the first, and the run
# that would say which is which is already red. Three refusals, named separately
# because they need different answers: red (fix that job), unfinished (wait), and
# unreadable (the API is down or the head has no checks, so nothing is verified).
ci="$(gh api "repos/{owner}/{repo}/commits/$main_before/check-runs?per_page=100" 2>/dev/null || true)"
if [ -z "$ci" ]; then
  echo "land: REFUSED - main's CI could not be read for $main_before: the API is unavailable or returned nothing, so nothing is verified." >&2
  exit 1
fi
ci_count="$(printf '%s' "$ci" | jq -r '.check_runs | length' 2>/dev/null || echo "")"
if [ -z "$ci_count" ] || [ "$ci_count" = "0" ]; then
  echo "land: REFUSED - main $main_before has no checks recorded. Nothing lands on a head whose CI has not run." >&2
  exit 1
fi
ci_bad="$(printf '%s' "$ci" | jq -r '[.check_runs[] | select(.conclusion != null and .conclusion != "success" and .conclusion != "skipped" and .conclusion != "neutral") | "\(.name)=\(.conclusion)"] | join(", ")')"
ci_open="$(printf '%s' "$ci" | jq -r '[.check_runs[] | select(.status != "completed") | .name] | join(", ")')"
if [ -n "$ci_bad" ]; then
  echo "land: REFUSED - main $main_before is red: $ci_bad. Fix that job first; nothing lands on top of it." >&2
  exit 1
fi
if [ -n "$ci_open" ]; then
  echo "land: REFUSED - main $main_before still has checks running: $ci_open. Wait for them; a landing on an unfinished head is a guess." >&2
  exit 1
fi
echo "land: main CI green, $ci_count checks on $main_before"

head_sha="$(gh pr view "$pr" --json headRefOid --jq .headRefOid)"
head_tree="$(gh api "repos/{owner}/{repo}/commits/$head_sha" --jq .commit.tree.sha)"
echo "land: PR #$pr head $head_sha tree $head_tree"
echo "land: gated tree          $gated"
echo "land: main before         $main_before"

if [ "$head_tree" != "$gated" ]; then
  echo "land: REFUSED - the head is not the tree the gate passed. Push the gated commit, or gate this one." >&2
  exit 1
fi

# The base has to be the tip, or the merge is a replay onto something else and the
# tree it produces cannot equal the gated one. A branch behind main is rebased by
# hand and re-checked, because the tree after a rebase is a different tree and only
# the gate can say whether it passes.
if ! git merge-base --is-ancestor "$main_before" "$head_sha"; then
  echo "land: REFUSED - the branch is behind main. Rebase onto $main_before, confirm the tree is still $gated, then run this again." >&2
  exit 1
fi

echo "land: enabling rebase auto-merge"
gh pr merge "$pr" --rebase --auto

for _ in $(seq 1 120); do
  state="$(gh pr view "$pr" --json state,mergedAt --jq '.state + " " + (.mergedAt // "")')"
  case "$state" in
    "MERGED "*) break ;;
  esac
  sleep 10
done
case "$state" in
  "MERGED "*) ;;
  *) echo "land: the PR did not merge inside the wait; it is still $state" >&2; exit 1 ;;
esac

git fetch --quiet origin main
main_after="$(git rev-parse origin/main)"
tree_after="$(git rev-parse "$main_after^{tree}")"
echo "land: main after          $main_after"
echo "land: tree after          $tree_after"

if [ "$tree_after" = "$gated" ]; then
  echo "land: LANDED - main's tree is the tree the gate passed ($gated)"
  echo "land: sha note - gated on $head_sha, merged as $main_after; the sha is a consequence of the merge, the tree is the proof"
  exit 0
fi

echo "land: UNEQUAL - main's tree is not the tree the gate passed." >&2
echo "land: commits main gained since the base check:" >&2
git log --oneline "$main_before..$main_after" >&2 || true
echo "land: if that list is not empty, main moved during the landing. Rebase onto the new tip, re-gate, and run this again." >&2
exit 2
