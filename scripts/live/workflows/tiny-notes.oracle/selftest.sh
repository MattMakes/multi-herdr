#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

AT_ONCE=4
ORACLE="$WORKFLOWS/tiny-notes.oracle"
WORKFLOW_IDS="wf-improve-app wf-redesign wf-performance-fix wf-architecture-optimization wf-security-audit
wf-bug-fix wf-new-feature wf-recreate-app wf-video wf-release-readiness"

need() { command -v "$2" >/dev/null || selftest_skip "$1" "$2"; }

chrome_stops() {
    printf '#!/bin/sh\nexit 1\n' >"$WORK/chrome"
    chmod +x "$WORK/chrome"
    export HORCH_BROWSER_CHROME="$WORK/chrome"
}

answers_only_the_page() { cp "$ORACLE/faults/silent-server.py" "$1/rebuild/server.py"; }

test_workflow() {
    need "$1" node
    case $1 in
        wf-new-feature) selftest tiny-notes "$1" tags-kept sixth-tag tag-filter ;;
        wf-bug-fix) selftest tiny-notes "$1" counter-after-1-delete counter-after-2-deletes \
            counter-after-unknown-delete new-test ;;
        wf-performance-fix) selftest tiny-notes "$1" query-count list-time ;;
        wf-release-readiness) selftest tiny-notes "$1" verdict absent-change ;;
        wf-recreate-app)
            need "$1" python3
            selftest_fault tiny-notes "$1" answers_only_the_page recorded-requests || exit 1
            selftest tiny-notes "$1" recorded-requests no-copy
            ;;
        wf-security-audit) selftest tiny-notes "$1" sql-injection path-escape secret-from-environment \
            report-names-faults report-without-secret ;;
        wf-improve-app)
            need_chrome "$1"
            selftest_fault tiny-notes "$1" chrome_stops new-note-appears delete-has-a-way-back \
                controls-have-names empty-note-is-answered || exit 1
            selftest tiny-notes "$1" new-note-appears delete-has-a-way-back controls-have-names \
                empty-note-is-answered
            ;;
        wf-redesign)
            need_chrome "$1"
            selftest_fault tiny-notes "$1" chrome_stops functions text-content own-style-sheet \
                no-horizontal-scroll reduced-motion || exit 1
            selftest tiny-notes "$1" own-style-sheet reduced-motion
            ;;
        wf-architecture-optimization) selftest tiny-notes "$1" query-count list-time module-split ;;
        wf-video)
            need "$1" ffmpeg
            need "$1" ffprobe
            apply_solution() { bash "$1/make-master.sh" "$2"; }
            selftest tiny-notes "$1" ffprobe length streams not-black scene-changes
            ;;
        *) die "selftest.sh: tiny-notes has no workflow $1" ;;
    esac
}

if [ $# -eq 1 ]; then
    test_workflow "$1"
    exit
fi
xargs -n 1 -P "$AT_ONCE" sh -c 'log=$(bash "$0" "$1" 2>&1); code=$?; echo "$log"; exit "$code"' "$0" <<<"$WORKFLOW_IDS"
