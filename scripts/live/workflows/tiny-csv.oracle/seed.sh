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

dir="$(cd "$dir" && pwd -P)"
temp="$(cd "${TMPDIR:-/tmp}" && pwd -P)"
case "$dir/" in
  */.worktrees/_scratch/*/ | "$temp"/*) ;;
  *)
    echo "seed.sh: $dir is not below a scratch folder" >&2
    exit 1
    ;;
esac
if [ -d "$dir/.git" ]; then
  exit 0
fi
export GIT_AUTHOR_NAME=fixture GIT_AUTHOR_EMAIL=fixture@example.invalid
export GIT_COMMITTER_NAME=fixture GIT_COMMITTER_EMAIL=fixture@example.invalid
export GIT_AUTHOR_DATE=2026-01-05T09:00:00Z GIT_COMMITTER_DATE=2026-01-05T09:00:00Z
git -C "$dir" init -q -b main
git -C "$dir" add -A
git -C "$dir" -c core.hooksPath=/dev/null -c commit.gpgsign=false commit -qm "Add tiny-csv"
