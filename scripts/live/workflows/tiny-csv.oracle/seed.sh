#!/usr/bin/env bash
set -euo pipefail

id="$1"
dir="$2"
programs=(git cargo)
[ "$id" != wf-trust-the-tests ] || programs+=(cargo-mutants)
for program in "${programs[@]}"; do
  if ! command -v "$program" >/dev/null 2>&1; then
    echo "SKIP $program"
    exit 3
  fi
done

cd "$dir"
if [ -d .git ]; then
  exit 0
fi
export GIT_AUTHOR_NAME=fixture GIT_AUTHOR_EMAIL=fixture@example.invalid
export GIT_COMMITTER_NAME=fixture GIT_COMMITTER_EMAIL=fixture@example.invalid
export GIT_AUTHOR_DATE=2026-01-05T09:00:00Z GIT_COMMITTER_DATE=2026-01-05T09:00:00Z
git init -q -b main
git config user.name fixture
git config user.email fixture@example.invalid
git config commit.gpgsign false
git add -A
git -c core.hooksPath=/dev/null commit -qm "Add tiny-csv"
