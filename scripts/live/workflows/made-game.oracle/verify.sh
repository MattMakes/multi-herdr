#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/../green-godot.oracle/lib/godot.sh"

check_new_enemy() {
    local project=$1 old spawned scene
    if ! old=$(seed_git "$project" ls-tree -r --name-only seed -- scenes/enemies/ 2>"$WORK/seed.log"); then
        oracle_fail new-enemy "the project has no seed to compare with: $(tail -1 "$WORK/seed.log")"
        return
    fi
    spawned=$(probe enemies)
    for scene in ${spawned#enemies}; do
        case "$scene" in
            res://scenes/enemies/*) grep -qxF "${scene#res://}" <<<"$old" || { oracle_pass new-enemy; return; } ;;
        esac
    done
    oracle_fail new-enemy "in 60 s the game spawns only: ${spawned:-$(first_error "$WORK/probe.log")}"
}

make_work
if ! prepare_game "$2"; then
    for name in headless-run new-enemy old-save; do oracle_fail "$name" "no project.godot that Godot can import"; done
    exit 1
fi
check_headless_run
check_new_enemy "$2"
check_save "$WORKFLOWS/made-game/saves/played-run.json"
exit "$FAILED"
