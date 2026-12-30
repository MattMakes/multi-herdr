#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

ENGINE="${UE_ENGINE:-/Users/Shared/Epic Games/UE_5.8}/Engine"
EDITOR="$ENGINE/Binaries/Mac/UnrealEditor-Cmd"
BUILD_LIMIT=3600
EDITOR_LIMIT=1200

check_pickup() {
    local game="$WORK/project/TinyPickup.uproject" report="$WORK/report" found
    if ! bounded "$BUILD_LIMIT" "$ENGINE/Build/BatchFiles/Mac/Build.sh" TinyPickupEditor Mac Development \
        -Project="$game" >"$WORK/build.log" 2>&1; then
        oracle_fail pickup-test "the build fails: $(grep -m 1 'error' "$WORK/build.log")"
        return
    fi
    bounded "$EDITOR_LIMIT" "$EDITOR" "$game" -unattended -nullrhi -nosplash -stdout \
        -ExecCmds="Automation RunTest TinyPickup.Pickup;Quit" -ReportExportPath="$report" >"$WORK/run.log" 2>&1
    if [ ! -f "$report/index.json" ]; then
        oracle_fail pickup-test "no automation report. No test name starts with TinyPickup.Pickup."
    elif found=$(python3 "$WORKFLOWS/green-unreal.oracle/count_tests.py" "$report/index.json"); then
        oracle_pass pickup-test
    else
        oracle_fail pickup-test "$found"
    fi
}

make_work
if [ ! -x "$EDITOR" ]; then
    oracle_fail pickup-test "no Unreal Engine at $ENGINE"
elif [ ! -f "$2/TinyPickup.uproject" ]; then
    oracle_fail pickup-test "no TinyPickup.uproject"
else
    copy_tree "$2" "$WORK/project"
    check_pickup
fi
exit "$FAILED"
