#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v godot >/dev/null || selftest_skip wf-game-overhaul godot
export HORCH_FIRE_SNAPSHOTS="$WORKFLOWS/green-godot.oracle/solution"
selftest made-game wf-game-overhaul new-enemy
