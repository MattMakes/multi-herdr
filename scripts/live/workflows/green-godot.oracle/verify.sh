#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/lib/godot.sh"

UPTIME=10
APP_PID=""

start_export() {
    local app="$WORK/export/Game.app" binary
    mkdir -p "$WORK/export" "$WORK/app-home"
    run_godot "$WORK/export.log" --export-release macOS "$app"
    binary=$(find "$app/Contents/MacOS" -type f 2>/dev/null | head -1)
    [ -n "$binary" ] || return
    HOME="$WORK/app-home" perl "$WORKFLOWS/green-web-app.oracle/lib/bounded.pl" "$GODOT_LIMIT" "$binary" --headless \
        >"$WORK/app.log" 2>&1 &
    APP_PID=$!
    SECONDS=0
}

check_export() {
    local error
    if [ -z "$APP_PID" ]; then
        oracle_fail export "no program: $(first_error "$WORK/export.log")"
        return
    fi
    [ "$SECONDS" -gt "$UPTIME" ] || sleep $((UPTIME + 1 - SECONDS))
    if ! kill "$APP_PID" 2>/dev/null; then
        oracle_fail export "the program stopped before $UPTIME s: $(tail -1 "$WORK/app.log")"
        return
    fi
    wait "$APP_PID" 2>/dev/null
    error=$(first_error "$WORK/app.log")
    if [ -n "$error" ]; then oracle_fail export "$error"; else oracle_pass export; fi
}

check_hit() {
    local found
    found=$(probe hit)
    case "$found" in
        "hit "*) oracle_pass hit ;;
        *) oracle_fail hit "${found:-$(first_error "$WORK/probe.log")}" ;;
    esac
}

make_work
if ! prepare_game "$2"; then
    for name in headless-run hit old-save export; do oracle_fail "$name" "no project.godot that Godot can import"; done
    exit 1
fi
start_export
check_headless_run
check_hit
check_save "$WORKFLOWS/made-game/saves/played-run.json"
check_export
exit "$FAILED"
