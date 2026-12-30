#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

ORACLE="$WORKFLOWS/tiny-notes.oracle"

apply_patch() { seed_git "$DIR" apply "$1" || die "seed.sh: $1 does not apply"; }

start_project() {
    copy_tree "$WORKFLOWS/tiny-notes" "$DIR"
    seed_git "$DIR" init -q -b main
    if [ -f "$VARIANT/start.patch" ]; then apply_patch "$VARIANT/start.patch"; fi
    seed_commit "$DIR" "Start the project"
}

commit_steps() {
    local step message
    for step in "$VARIANT"/[1-9]-*.patch; do
        [ -f "$step" ] || continue
        message=$(basename "$step" .patch)
        apply_patch "$step"
        seed_commit "$DIR" "$(tr - ' ' <<<"${message#*-}")"
    done
}

ID=$1 DIR=$2
[ -f "$ORACLE/verify/$ID.mjs" ] || die "seed.sh: tiny-notes has no workflow $ID"
VARIANT="$ORACLE/variants/$ID"
if [ -d "$DIR/.git" ] && seed_git "$DIR" rev-parse -q --verify HEAD >/dev/null; then exit 0; fi
start_project
if [ "$ID" = wf-release-readiness ]; then seed_git "$DIR" tag v1.0.0; fi
commit_steps
if [ "$ID" = wf-release-readiness ]; then seed_git "$DIR" tag v1.1.0; fi
