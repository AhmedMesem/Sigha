#!/usr/bin/env bash
# Does this change need a macOS run?
#
# One decision, in one place, for both workflows that make it: `verify.yml`'s
# macOS job and `macos.yml`'s full build. It exits 0 when macOS should run and 1
# when it should not, and it answers 0 whenever it cannot tell - a base this
# checkout cannot see, an empty diff, or an event that is not a pull request. The
# way this script can be wrong is to skip a check, so every uncertainty runs it.
#
# Usage: macos-changed.sh <base> <head> [event_name]
set -u

base="${1:-}"
head="${2:-HEAD}"
event="${3:-pull_request}"

# A push to main, a dispatch or a workflow_call is not a pull request: run it.
if [ "$event" != "pull_request" ]; then
  exit 0
fi

if [ -z "$base" ] || ! git cat-file -e "$base" 2>/dev/null; then
  exit 0
fi

files=$(git diff --name-only "$base" "$head" || true)
if [ -z "$files" ]; then
  exit 0
fi

# A path a macOS build can break: the window and platform layer, the app, the
# manifests that decide what is compiled, a build script, or either workflow.
if printf '%s\n' "$files" | grep -Eq '^(\.github/workflows/(macos|verify|macos-on-label)\.yml|Cargo\.toml|Cargo\.lock|build\.rs|crates/[^/]+/build\.rs|crates/lawha/|crates/sigha-cli/|crates/sigha-codecs/|crates/sigha-appimage/|src/|tests/)'; then
  exit 0
fi

# A crate outside that list can still break the build by moving a target
# condition. That is a change of a line rather than a change of a directory, so
# it is read from the diff.
if git diff -U0 "$base" "$head" | grep -Eq '^[+-].*cfg\((target_os|target_arch|target_pointer_width|unix|not\(windows)'; then
  exit 0
fi

exit 1
