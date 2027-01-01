#!/usr/bin/env bash

export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
ENGINE="${UE_ENGINE:-/Users/Shared/Epic Games/UE_5.9}/Engine"
EDITOR="$ENGINE/Binaries/Mac/UnrealEditor-Cmd"
BUILD_LIMIT=3600
EDITOR_LIMIT=1200
EXIT_LIMIT=120

build_editor() {
    bounded "$BUILD_LIMIT" "$ENGINE/Build/BatchFiles/Mac/Build.sh" TinyPickupEditor Mac Development -Project="$1"
}

run_editor() {
    local game=$1
    shift
    bounded "$EDITOR_LIMIT" env ORACLE_EDITOR="$WORK" "$EDITOR" "$game" -unattended -nullrhi -nosplash -stdout "$@"
    local code=$?
    wait_for_editor_helpers
    return "$code"
}

wait_for_editor_helpers() {
    local all waited=0
    while [ "$waited" -lt "$EXIT_LIMIT" ]; do
        all=$(ps axeww -o command=)
        grep -qF "ORACLE_EDITOR=$WORK" <<<"$all" || return 0
        sleep 1
        waited=$((waited + 1))
    done
}
