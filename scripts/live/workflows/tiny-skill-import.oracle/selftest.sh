#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v cargo >/dev/null || selftest_skip wf-import-skill cargo
history_hides_the_solution() (
    make_work
    seed_project tiny-skill-import wf-import-skill "$WORK/project"
    while read -r answer; do
        ! seed_git "$WORK/project" cat-file -e "$(git hash-object "$answer")" 2>/dev/null ||
            selftest_stop wf-import-skill "the seed has the content of $answer"
    done < <(find "$WORKFLOWS/tiny-skill-import.oracle/solution" -type f)
    echo "SELFTEST wf-import-skill hides the solution: pass"
)

history_hides_the_solution || exit 1
selftest tiny-skill-import wf-import-skill in-catalog skill-graph evaluation-record no-copied-line
