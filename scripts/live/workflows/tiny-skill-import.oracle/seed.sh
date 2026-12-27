#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

SKILL=regex-from-examples
MAIN=refs/remotes/origin/main

clone_without_a_remote() {
    local dir=$1
    seed_git "$ROOT" clone --quiet --no-hardlinks "$ROOT" "$dir" || die "seed.sh: git clone failed"
    seed_git "$dir" remote remove origin
    seed_git "$dir" checkout --quiet -B main
}

hide_the_answer() {
    local dir=$1
    seed_git "$dir" rm -r --quiet --ignore-unmatch scripts/live/workflows/tiny-skill-import.oracle
    seed_commit "$dir" "Start the project"
    seed_git "$dir" update-ref "$MAIN" HEAD
    seed_git "$dir" tag -f seed >/dev/null
}

[ "$1" = wf-import-skill ] || die "seed.sh: tiny-skill-import has no workflow $1"
[ ! -d "$2/.git" ] || exit 0
PROJECT=$(cd "$2" && pwd) || exit 1
copy_tree "$PROJECT/$SKILL" "$(dirname "$PROJECT")/tiny-skill-import-source/$SKILL"
rm -r "${PROJECT:?}/$SKILL" "$PROJECT/README.md"
clone_without_a_remote "$PROJECT"
hide_the_answer "$PROJECT"
