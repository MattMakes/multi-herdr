#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

SKILL=regex-from-examples
MAIN=refs/remotes/origin/main

copy_without_the_answer() {
    local dir=$1
    seed_git "$ROOT" archive HEAD -- . ':(exclude)scripts/live/workflows/tiny-skill-import' \
        ':(exclude)scripts/live/workflows/tiny-skill-import.oracle' |
        tar -C "$dir" -xf - || die "seed.sh: git archive failed"
}

start_the_history() {
    local dir=$1
    seed_git "$dir" init -q -b main
    seed_git "$dir" add -A -f
    seed_commit "$dir" "Start the project"
    seed_git "$dir" update-ref "$MAIN" HEAD
    seed_git "$dir" tag -f seed >/dev/null
}

[ "$1" = wf-import-skill ] || die "seed.sh: tiny-skill-import has no workflow $1"
[ ! -d "$2/.git" ] || exit 0
PROJECT=$(cd "$2" && pwd) || exit 1
copy_tree "$PROJECT/$SKILL" "$(dirname "$PROJECT")/tiny-skill-import-source/$SKILL"
rm -r "${PROJECT:?}/$SKILL" "$PROJECT/README.md"
copy_without_the_answer "$PROJECT"
start_the_history "$PROJECT"
