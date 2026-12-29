#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-web-app.oracle/lib/need-chrome.sh"

AT_ONCE=4
ORACLE="$WORKFLOWS/tiny-notes.oracle"
WORKFLOW_IDS="wf-improve-app wf-redesign wf-performance-fix wf-architecture-optimization wf-security-audit
wf-bug-fix wf-new-feature wf-recreate-app wf-video wf-release-readiness"
ONLY_TO_HEAR="{ clip-path: inset(50%); height: 1px; overflow: hidden; position: absolute; white-space: nowrap; width: 1px; }"

need() { command -v "$2" >/dev/null || selftest_skip "$1" "$2"; }

chrome_stops() {
    printf '#!/bin/sh\nexit 1\n' >"$WORK/chrome"
    chmod +x "$WORK/chrome"
    export HORCH_BROWSER_CHROME="$WORK/chrome"
}

answers_only_the_page() { cp "$ORACLE/faults/silent-server.py" "$1/rebuild/server.py"; }

way_back_has_other_words() { seed_git "$1" apply "$ORACLE/faults/way-back-with-other-words.patch"; }
way_back_is_ready_late() { seed_git "$1" apply "$ORACLE/faults/way-back-that-is-ready-late.patch"; }
new_button_adds_another_note() { seed_git "$1" apply "$ORACLE/faults/new-button-adds-another-note.patch"; }

measuring_script_has_sql() { mkdir "$1/perf" && cp "$ORACLE/faults/measure-list.mjs" "$1/perf/"; }
store_answers_a_request() { seed_git "$1" apply "$ORACLE/faults/store-that-answers.patch"; }

page_has_a_status_to_hear() {
    echo '<p class="only-to-hear" role="status"><span>The list</span> is up to date.</p>' >>"$1/public/index.html"
    echo ".only-to-hear $ONLY_TO_HEAR" >>"$1/public/style.css"
}
page_has_a_new_text() { echo '<p>Fast notes for a happy team.</p>' >>"$1/public/index.html"; }
label_is_only_to_hear() { echo "form label $ONLY_TO_HEAR" >>"$1/public/style.css"; }

login_added() {
    cp "$ORACLE/faults/server-with-login.mjs" "$1/server.mjs"
    echo '| `TEAM_PASSWORD` | The password of the team login. | none |' >>"$1/README.md"
}
login_added_over_the_faults() { seed_git "$1" checkout -q -- . && login_added "$1"; }

film_of() {
    ffmpeg -v error -y -f lavfi -i "$2" -f lavfi -i "sine=frequency=220:duration=15" \
        -c:v mpeg4 -q:v 5 -c:a aac "$1/video/launch/render/master.mp4"
}
still_film() { film_of "$1" "color=c=white:s=640x360:r=30:d=15"; }
moving_film() {
    film_of "$1" "nullsrc=s=640x360:r=15:d=15,geq=lum='if(lt(mod(X+20*N,80),40),235,16)':cb=128:cr=128,fps=30"
}
no_sudden_change_with() (
    judge_changed_solution tiny-notes wf-video "$1"
    grep -qx "ORACLE sudden-changes: fail the master has 0 sudden picture changes" "$log" ||
        selftest_stop "$id" "$change counts as sudden picture changes"
    echo "SELFTEST $id with $change: pass"
)

refuses_bad_text() (
    make_work
    seed_project tiny-notes "$1" "$WORK/project"
    bounded "$FAULT_LIMIT" node "$ORACLE/lib/bad-text.mjs" "$WORK/project" "$WORK" ||
        selftest_stop "$1" "the seed does not refuse a bad text"
    echo "SELFTEST $1 with a bad text: pass"
)

test_workflow() {
    need "$1" node
    refuses_bad_text "$1" || exit 1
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
        wf-security-audit)
            selftest_good tiny-notes "$1" login_added || exit 1
            selftest_fault tiny-notes "$1" login_added_over_the_faults sql-injection path-escape \
                secret-from-environment || exit 1
            selftest tiny-notes "$1" sql-injection path-escape secret-from-environment report-names-faults \
                report-without-secret
            ;;
        wf-improve-app)
            need_chrome "$1"
            selftest_fault tiny-notes "$1" chrome_stops new-note-appears delete-has-a-way-back \
                controls-have-names empty-note-is-answered || exit 1
            selftest_good tiny-notes "$1" way_back_has_other_words || exit 1
            selftest_good tiny-notes "$1" way_back_is_ready_late || exit 1
            selftest_fault tiny-notes "$1" new_button_adds_another_note delete-has-a-way-back || exit 1
            selftest tiny-notes "$1" new-note-appears delete-has-a-way-back controls-have-names \
                empty-note-is-answered
            ;;
        wf-redesign)
            need_chrome "$1"
            selftest_fault tiny-notes "$1" chrome_stops functions text-content own-style-sheet \
                no-horizontal-scroll reduced-motion || exit 1
            selftest_good tiny-notes "$1" page_has_a_status_to_hear || exit 1
            selftest_fault tiny-notes "$1" page_has_a_new_text text-content || exit 1
            selftest_fault tiny-notes "$1" label_is_only_to_hear text-content || exit 1
            selftest tiny-notes "$1" own-style-sheet reduced-motion
            ;;
        wf-architecture-optimization)
            selftest_good tiny-notes "$1" measuring_script_has_sql || exit 1
            selftest_fault tiny-notes "$1" store_answers_a_request module-split || exit 1
            selftest tiny-notes "$1" query-count list-time module-split
            ;;
        wf-video)
            need "$1" ffmpeg
            need "$1" ffprobe
            apply_solution() { bash "$1/make-master.sh" "$2"; }
            no_sudden_change_with still_film || exit 1
            no_sudden_change_with moving_film || exit 1
            selftest tiny-notes "$1" ffprobe length streams not-black sudden-changes
            ;;
        *) die "selftest.sh: tiny-notes has no workflow $1" ;;
    esac
}

if [ $# -eq 1 ]; then
    test_workflow "$1"
    exit
fi
xargs -n 1 -P "$AT_ONCE" sh -c 'log=$(bash "$0" "$1" 2>&1); code=$?; echo "$log"; exit "$code"' "$0" <<<"$WORKFLOW_IDS"
