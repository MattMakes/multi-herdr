#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v godot >/dev/null || selftest_skip wf-game-overhaul godot
export HORCH_FIRE_SNAPSHOTS="$WORKFLOWS/green-godot.oracle/solution"
project_has_no_seed_tag() { seed_git "$1" tag -d seed; }

selftest_fault made-game wf-game-overhaul project_has_no_seed_tag new-enemy || exit 1
selftest made-game wf-game-overhaul new-enemy
