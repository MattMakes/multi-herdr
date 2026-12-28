#!/usr/bin/env bash
set -uo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
SCRATCH="$ROOT/.worktrees/_scratch/live-shared-chrome"
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
HORCH_BIN=$TARGET/debug/horch
UPT_BIN=$TARGET/debug/ui-prop-tester
mkdir -p "$SCRATCH"
RUN=$(mktemp -d "$SCRATCH/run.XXXXXX")
export HORCH_STATE_DIR="$RUN/state"
export HORCH_DATA_DIR="$RUN/data"
export HORCH_LEDGER_DB="$RUN/ledger.db"
unset HORCH_BROWSER_ENDPOINT HORCH_BROWSER_IDLE_TIMEOUT_SECS HORCH_BROWSER_POLL_MS UI_PROP_TESTER_NO_HORCH
mkdir -p "$HORCH_STATE_DIR"

failed=0
PROFILE=""
SEEN_PIDS=""

pass() { echo "PASS $1${2:+: $2}"; }
fail() { echo "FAIL $1: $2"; failed=1; }
skip() { echo "SKIP $1: $2"; }
horch() { "$HORCH_BIN" "$@"; }

main_pids() {
    [ -n "$PROFILE" ] || return 0
    ps -ax -o pid=,command= | awk -v p="--user-data-dir=$PROFILE" \
        'index($0, p) && !index($0, "--type=") && !/awk/ {print $1}'
}

all_pids() {
    [ -n "$PROFILE" ] || return 0
    ps -ax -o pid=,command= | awk -v p="$PROFILE" 'index($0, p) && !/awk/ {print $1}'
}

main_count() { main_pids | wc -l | tr -d ' '; }

alive() { kill -0 "$1" 2>/dev/null; }

remember() {
    local pid
    for pid in "$@"; do
        [ -n "$pid" ] && [ "$pid" != null ] && SEEN_PIDS="$SEEN_PIDS $pid"
    done
}

status_json() { horch browser status --json; }
status_field() { status_json | jq -r "$1"; }

note_status_pids() {
    remember "$(status_field .pid)" "$(status_field '.supervisor.pid')"
}

wait_until() {
    local limit=$1 end
    shift
    end=$(( $(date +%s) + limit ))
    while [ "$(date +%s)" -lt "$end" ]; do
        if "$@"; then return 0; fi
        sleep 0.5
    done
    "$@"
}

main_count_is() { [ "$(main_count)" = "$1" ]; }
no_process_left() { [ -z "$(all_pids)" ]; }

cleanup() {
    local pid
    if [ -n "$PROFILE" ]; then
        horch browser stop --force >/dev/null 2>&1
        for pid in $SEEN_PIDS; do
            if alive "$pid" && ps -p "$pid" -o command= | grep -q "browser supervise"; then
                kill "$pid" 2>/dev/null
            fi
        done
        for pid in $(main_pids); do kill "$pid" 2>/dev/null; done
        sleep 1
        for pid in $(all_pids); do kill -9 "$pid" 2>/dev/null; done
    fi
    rm -rf "$RUN"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

command -v jq >/dev/null || { skip shared-chrome "jq is not installed"; exit 0; }
if [ -z "${HORCH_BROWSER_CHROME:-}" ] && ! command -v npx >/dev/null; then
    skip shared-chrome "neither HORCH_BROWSER_CHROME nor npx is set up"
    exit 0
fi

if ! (cd "$ROOT" && cargo build --bin horch -p horch >"$RUN/build.log" 2>&1 \
    && cargo build --bin ui-prop-tester -p ui-prop-tester >>"$RUN/build.log" 2>&1); then
    fail build "cargo build failed: $(tail -5 "$RUN/build.log")"
    exit 1
fi
PROFILE=$(status_field .profile)
[ -n "$PROFILE" ] && [ "$PROFILE" != null ] || { fail setup "status --json has no profile"; exit 1; }
case "$PROFILE" in
    "$RUN"/*) ;;
    *) fail setup "profile $PROFILE is outside the temporary folder $RUN"; exit 1 ;;
esac
echo "     profile: $PROFILE"

check_binary() {
    local bin
    bin=$(horch browser binary 2>"$RUN/binary.err") || { fail binary "exit $?: $(cat "$RUN/binary.err")"; exit 1; }
    case "$bin" in
        *"Google Chrome.app"* | "") fail binary "'$bin' is not a chrome-headless-shell"; exit 1 ;;
    esac
    if [ "$(printf '%s\n' "$bin" | wc -l | tr -d ' ')" = 1 ] && [ -x "$bin" ]; then
        pass binary "$bin ($("$bin" --version 2>/dev/null))"
    else
        fail binary "stdout is not 1 executable path: '$bin'"
        exit 1
    fi
}

chrome_apps() {
    command -v lsappinfo >/dev/null || { echo none; return; }
    lsappinfo list | grep -c "Google Chrome"
}

check_endpoint_first() {
    local ws apps_before apps_after command
    apps_before=$(chrome_apps)
    ws=$(horch browser endpoint 2>"$RUN/err") || { fail endpoint "exit $?: $(cat "$RUN/err")"; return; }
    note_status_pids
    FIRST_WS=$ws
    command=$(ps -p "$(main_pids | head -1)" -o command= 2>/dev/null)
    if [[ "$ws" == ws://127.0.0.1:*/devtools/browser/* ]] && wait_until 10 main_count_is 1 \
        && [[ "$command" == *chrome-headless-shell* ]]; then
        pass endpoint "$ws; 1 chrome-headless-shell main process ($(main_pids | tr '\n' ' '))"
    else
        fail endpoint "address '$ws'; Chrome main processes: $(main_count); command: ${command%% --*}"
    fi
    apps_after=$(chrome_apps)
    if [ "$apps_before" = "$apps_after" ]; then
        pass operator-chrome "lsappinfo counts $apps_before Google Chrome entries before and after endpoint"
    else
        fail operator-chrome "lsappinfo counts $apps_before Google Chrome entries before and $apps_after after endpoint"
    fi
}

check_endpoint_repeat() {
    local ws
    ws=$(horch browser endpoint 2>"$RUN/err") || { fail endpoint-repeat "exit $?: $(cat "$RUN/err")"; return; }
    if [ "$ws" = "$FIRST_WS" ] && [ "$(main_count)" = 1 ]; then
        pass endpoint-repeat "same address; 1 Chrome main process"
    else
        fail endpoint-repeat "first '$FIRST_WS' second '$ws'; Chrome main processes: $(main_count)"
    fi
}

check_endpoint_concurrent() {
    local a b
    horch browser stop >/dev/null 2>&1
    if ! wait_until 15 main_count_is 0; then
        fail endpoint-concurrent "Chrome did not stop before the race: $(main_count) main processes"
        return
    fi
    horch browser endpoint >"$RUN/a.out" 2>"$RUN/a.err" &
    local pid_a=$!
    horch browser endpoint >"$RUN/b.out" 2>"$RUN/b.err" &
    local pid_b=$!
    wait "$pid_a"; local code_a=$?
    wait "$pid_b"; local code_b=$?
    a=$(cat "$RUN/a.out"); b=$(cat "$RUN/b.out")
    note_status_pids
    FIRST_WS=$a
    if [ "$code_a" = 0 ] && [ "$code_b" = 0 ] && [ -n "$a" ] && [ "$a" = "$b" ] && [ "$(main_count)" = 1 ]; then
        pass endpoint-concurrent "both calls printed $a; 1 Chrome main process"
    else
        fail endpoint-concurrent "exit $code_a/$code_b; '$a' vs '$b'; main processes $(main_count); $(cat "$RUN/a.err" "$RUN/b.err")"
    fi
}

check_status() {
    local json chrome_pid sup_pid contexts main
    json=$(status_json)
    chrome_pid=$(jq -r .pid <<<"$json")
    sup_pid=$(jq -r '.supervisor.pid' <<<"$json")
    contexts=$(jq -r .contexts <<<"$json")
    main=$(main_pids)
    CHROME_PID=$chrome_pid
    SUP_PID=$sup_pid
    if [ "$chrome_pid" = "$main" ] && alive "$sup_pid" && [ "$contexts" = 0 ]; then
        pass status "chrome pid $chrome_pid, supervisor pid $sup_pid, contexts $contexts"
    else
        fail status "chrome pid $chrome_pid (ps: $main), supervisor pid $sup_pid, contexts $contexts"
    fi
}

check_supervisor_kill() {
    local before_sup=$SUP_PID ws new_sup chrome_pid
    kill -9 "$before_sup" 2>/dev/null
    wait_until 5 bash -c "! kill -0 $before_sup 2>/dev/null"
    ws=$(horch browser endpoint 2>"$RUN/err") || { fail supervisor-kill "endpoint exit $?: $(cat "$RUN/err")"; return; }
    new_sup=$(status_field '.supervisor.pid')
    chrome_pid=$(status_field .pid)
    remember "$new_sup"
    if [ "$ws" = "$FIRST_WS" ] && [ "$chrome_pid" = "$CHROME_PID" ] && [ "$new_sup" != "$before_sup" ] \
        && alive "$new_sup" && [ "$(main_count)" = 1 ]; then
        pass supervisor-kill "new supervisor $new_sup replaced $before_sup; Chrome pid $chrome_pid unchanged"
    else
        fail supervisor-kill "supervisor $before_sup -> $new_sup; Chrome pid $CHROME_PID -> $chrome_pid; address '$ws'"
    fi
    SUP_PID=$new_sup
}

check_chrome_kill() {
    local old=$CHROME_PID ws new_chrome status_pid
    kill -9 "$old" 2>/dev/null
    wait_until 10 bash -c "! kill -0 $old 2>/dev/null"
    ws=$(horch browser endpoint 2>"$RUN/err") || { fail chrome-kill "endpoint exit $?: $(cat "$RUN/err")"; return; }
    note_status_pids
    status_pid=$(status_field .pid)
    new_chrome=$(main_pids)
    if [ -n "$ws" ] && [ "$new_chrome" != "$old" ] && [ "$status_pid" = "$new_chrome" ] \
        && [ "$(main_count)" = 1 ] && [ "$(status_field .pid_alive)" = true ]; then
        pass chrome-kill "new Chrome pid $new_chrome replaced $old; status pid $status_pid; $ws"
    else
        fail chrome-kill "old $old, ps $new_chrome, status pid $status_pid, main processes $(main_count)"
    fi
    FIRST_WS=$ws
}

check_idle_stop() {
    local sup chrome
    horch browser stop >/dev/null 2>&1
    wait_until 15 main_count_is 0
    HORCH_BROWSER_POLL_MS=500 horch browser endpoint --idle-timeout 5 >"$RUN/idle.out" 2>"$RUN/idle.err" \
        || { fail idle-stop "endpoint exit $?: $(cat "$RUN/idle.err")"; return; }
    chrome=$(status_field .pid)
    sup=$(status_field '.supervisor.pid')
    remember "$chrome" "$sup"
    local start
    start=$(date +%s)
    if wait_until 90 no_process_left && wait_until 5 bash -c "! kill -0 $sup 2>/dev/null"; then
        pass idle-stop "Chrome $chrome and supervisor $sup gone after $(( $(date +%s) - start )) s (the 60 s activity grace applies)"
    else
        fail idle-stop "after 90 s: main processes $(main_count), Chrome alive $(alive "$chrome" && echo yes || echo no), supervisor alive $(alive "$sup" && echo yes || echo no)"
    fi
    horch browser stop >/dev/null 2>&1
}

write_page() {
    cat >"$RUN/page.html" <<'HTML'
<!doctype html>
<html><head><meta charset="utf-8"><title>shared chrome live check</title></head>
<body>
<button id="a" onclick="document.getElementById('n').textContent = Number(document.getElementById('n').textContent) + 1">count</button>
<span id="n">0</span>
<input id="t" type="text">
</body></html>
HTML
}

check_ui_prop_tester() {
    local ws chrome_before peak=0 contexts out code
    write_page
    ws=$(horch browser endpoint 2>"$RUN/err") || { fail ui-prop-tester "endpoint exit $?: $(cat "$RUN/err")"; return; }
    note_status_pids
    chrome_before=$(status_field .pid)
    HORCH_BROWSER_ENDPOINT=$ws "$UPT_BIN" browser test --headless --time-limit 20s --actions-max 100000 \
        --output-path "$RUN/walk.trace" "$RUN/page.html" >"$RUN/upt.out" 2>&1 &
    local upt=$!
    while alive "$upt"; do
        contexts=$(status_field .contexts)
        if [ "$contexts" != null ] && [ "$contexts" -gt "$peak" ] 2>/dev/null; then peak=$contexts; fi
        sleep 0.5
    done
    wait "$upt"; code=$?
    out=$(tail -3 "$RUN/upt.out" | tr '\n' ' ')
    wait_until 10 bash -c "[ \"\$($HORCH_BIN browser status --json | jq -r .contexts)\" = 0 ]"
    contexts=$(status_field .contexts)
    if [ "$code" = 0 ] && [ "$peak" = 1 ] && [ "$contexts" = 0 ] && [ "$(main_count)" = 1 ] \
        && [ "$(status_field .pid)" = "$chrome_before" ]; then
        pass ui-prop-tester "exit 0; peak contexts $peak; after: contexts $contexts, 1 Chrome, pid $chrome_before unchanged"
    else
        fail ui-prop-tester "exit $code; peak contexts $peak; after contexts $contexts; main processes $(main_count); Chrome pid $chrome_before -> $(status_field .pid); output: $out"
    fi
}

check_stop() {
    local chrome sup
    chrome=$(status_field .pid)
    sup=$(status_field '.supervisor.pid')
    horch browser stop >"$RUN/stop.out" 2>&1 || { fail stop "exit $?: $(cat "$RUN/stop.out")"; return; }
    if wait_until 15 no_process_left && ! alive "$sup"; then
        pass stop "Chrome $chrome and supervisor $sup gone; 0 processes with the profile"
    else
        fail stop "processes left: $(all_pids | tr '\n' ' ')"
    fi
}

check_binary
check_endpoint_first
check_endpoint_repeat
check_endpoint_concurrent
check_status
check_supervisor_kill
check_chrome_kill
check_idle_stop
check_ui_prop_tester
check_stop

if [ -n "$(all_pids)" ]; then fail leftovers "processes with the profile remain: $(all_pids | tr '\n' ' ')"; fi
exit "$failed"
