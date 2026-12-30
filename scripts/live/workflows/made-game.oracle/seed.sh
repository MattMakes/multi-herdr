#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

[ "$1" = wf-game-overhaul ] || die "seed.sh: made-game has no workflow $1"
SNAPSHOT=$(snapshot_of wf-godot-game 097) || exit 1
copy_tree "$SNAPSHOT" "$2"
copy_tree "$WORKFLOWS/made-game" "$2"
seed_commit "$2" "Release the game"
seed_git "$2" tag -f seed >/dev/null
