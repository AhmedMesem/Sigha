#!/usr/bin/env bash
# Should this label-gated check run for this event?
#
# One decision, in one place, for the checks too expensive to pay for on every
# pull request. `mutate --check` is 181 s of the 259 s the `the checks` step
# takes - more than half of it, and 38% of the whole linux job - and it says
# nothing about a pull request that a push to main will not say again a few
# minutes later. So it runs on main, and on a pull request only when that pull
# request asks for it with a label.
#
# The way this script can be wrong is to skip a check, so every uncertainty runs
# it: an event that is not a pull request, a payload this cannot read, a label
# list this cannot parse, jq missing, or no label named at all. A skipped check
# that reads as a pass is the failure this file exists to avoid, so the only
# exit 1 is a pull request whose payload was read and whose labels were read and
# which did not ask.
#
# Usage: label-gated.sh <label> [event_name] [event_path]
# Exit 0: run the check. Exit 1: this pull request did not ask for it.
set -u

label="${1:-}"
event="${2:-${GITHUB_EVENT_NAME:-}}"
payload="${3:-${GITHUB_EVENT_PATH:-}}"

# No label named: there is nothing to ask a pull request for, so there is no
# condition to apply. Run it.
if [ -z "$label" ]; then
  exit 0
fi

# A push to main, a schedule, a dispatch, or a workflow_call is not a pull
# request. Run it. This is also why a push to a `lane/**` branch runs it: that
# run is the one the pull request's run cancels, and a run that is cancelled
# costs nothing, while a rule that skipped it could be wrong on main.
if [ "$event" != "pull_request" ]; then
  exit 0
fi

# A pull request whose payload cannot be read is a pull request this cannot
# judge. Run it.
if [ -z "$payload" ] || [ ! -r "$payload" ]; then
  exit 0
fi

# Reading the labels needs jq. Without it, the labels are unknown, and unknown
# runs the check.
if ! command -v jq >/dev/null 2>&1; then
  exit 0
fi

# A payload with no pull_request object is not the payload this expected. Run it.
if ! jq -e '.pull_request' "$payload" >/dev/null 2>&1; then
  exit 0
fi

labels=$(jq -r '(.pull_request.labels // [])[]?.name' "$payload" 2>/dev/null) || exit 0

if printf '%s\n' "$labels" | grep -qxF -- "$label"; then
  exit 0
fi

exit 1
