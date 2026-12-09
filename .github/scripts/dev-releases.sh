#!/usr/bin/env bash
# Which dev pre-releases a landing may delete.
#
# Reads the JSON from `gh release list --json tagName,isPrerelease` on stdin and prints
# one tag per line: pre-releases whose tag starts with `dev-`, minus the one just
# published and minus `dev-base`, which is a tag holding the previous landing's commit
# and never a release.
#
# Scoped twice on purpose. A stable release (`v1.0.0`) fails the isPrerelease test; a
# pre-release that is not a dev build (`v2.0.0-rc1`) fails the dev- test. Neither can be
# deleted by the caller even if the page is having a bad day.
#
#   ... | gh release list --json tagName,isPrerelease | .github/scripts/dev-releases.sh "$TAG"
#   .github/scripts/dev-releases.sh --self-test
set -euo pipefail

filter() {
  local keep=${1:-}
  jq -r --arg keep "$keep" '
    .[]
    | select(.isPrerelease)
    | .tagName
    | select(startswith("dev-"))
    | select(. != $keep)
    | select(. != "dev-base")
  '
}

self_test() {
  local fixture out failed=0
  fixture='[
    {"tagName":"v1.0.0","isPrerelease":false},
    {"tagName":"v2.0.0-rc1","isPrerelease":true},
    {"tagName":"dev-20261209-5418bb5","isPrerelease":true},
    {"tagName":"dev-20261208-819f277","isPrerelease":true},
    {"tagName":"dev-base","isPrerelease":true},
    {"tagName":"notes-only","isPrerelease":false}
  ]'

  check() {
    local what=$1 want=$2 keep=$3 got
    got=$(printf '%s' "$fixture" | filter "$keep")
    if [ "$got" = "$want" ]; then
      echo "ok: $what"
    else
      echo "FAIL: $what" >&2
      echo "  want: [$want]" >&2
      echo "  got:  [$got]" >&2
      failed=1
    fi
  }

  check "the older dev release is the only one selected" "dev-20261208-819f277" "dev-20261209-5418bb5"
  check "the release just published is never selected" "dev-20261209-5418bb5" "dev-20261208-819f277"

  # the negative cases, spelled out, because they are the whole point of the filter
  out=$(printf '%s' "$fixture" | filter "dev-20261209-5418bb5")
  case "$out" in
    *v1.0.0*)    echo "FAIL: a stable release was selected" >&2; failed=1 ;;
    *v2.0.0-rc1*) echo "FAIL: a pre-release that is not a dev build was selected" >&2; failed=1 ;;
    *dev-base*)  echo "FAIL: dev-base was selected" >&2; failed=1 ;;
  esac
  [ "$failed" -eq 0 ] && echo "ok: v1.0.0, v2.0.0-rc1 and dev-base are never selected"

  # an empty list is not an error: a fresh repository has no dev releases to delete
  got=$(printf '[]' | filter "dev-20261209-5418bb5")
  if [ "$got" = "" ]; then echo "ok: an empty release list selects nothing"; else echo "FAIL: empty list gave [$got]" >&2; failed=1; fi

  return "$failed"
}

case "${1:-}" in
  --self-test) self_test ;;
  *) filter "${1:-}" ;;
esac
