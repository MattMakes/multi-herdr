#!/usr/bin/env bash
set -euo pipefail

run_id="$1"
max_attempts="${RELEASE_RETRY_MAX_ATTEMPTS:-5}"
poll="${RELEASE_RETRY_POLL_SECONDS:-30}"

jobs_without_a_runner() {
  gh api "repos/{owner}/{repo}/actions/runs/$run_id/attempts/$1/jobs?per_page=100" \
    --jq 'if any(.jobs[]; .conclusion == "failure") then "" else [.jobs[] | select(.conclusion == "cancelled" and .runner_id == 0) | .name] | join(", ") end'
}

conclusion_of_attempt() {
  local state
  while :; do
    state=$(gh run view "$run_id" --json attempt,status,conclusion --jq '"\(.attempt) \(.status) \(.conclusion)"')
    case "$state" in
      "$1 completed "*)
        echo "${state##* }"
        return
        ;;
    esac
    sleep "$poll"
  done
}

attempt=1
while :; do
  starved=$(jobs_without_a_runner "$attempt")
  if [ -z "$starved" ]; then
    echo "attempt $attempt of run $run_id failed, and not for a missing runner; it is not re-run"
    exit 1
  fi
  if [ "$attempt" -ge "$max_attempts" ]; then
    echo "::error::no runner took '$starved' in $attempt attempts of run $run_id; start it again with: gh run rerun $run_id --failed"
    exit 1
  fi
  echo "::notice::no runner took '$starved' in attempt $attempt of run $run_id; re-running the failed jobs"
  gh run rerun "$run_id" --failed
  attempt=$((attempt + 1))
  conclusion=$(conclusion_of_attempt "$attempt")
  if [ "$conclusion" != failure ]; then
    echo "attempt $attempt of run $run_id ended with '$conclusion'"
    [ "$conclusion" = success ]
    exit
  fi
done
