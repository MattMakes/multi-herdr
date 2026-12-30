#!/usr/bin/env bash

GODOT_LIMIT=300
GAME_HOME=""
GAME=""

prepare_game() {
    local templates="Library/Application Support/Godot/export_templates"
    [ -f "$1/project.godot" ] || return 1
    GAME_HOME="$WORK/home"
    GAME="$WORK/game"
    mkdir -p "$GAME_HOME/$(dirname "$templates")"
    ln -s "$HOME/$templates" "$GAME_HOME/$templates"
    copy_tree "$1" "$GAME"
    cp "$WORKFLOWS/green-godot.oracle/lib/probe.gd" "$GAME/oracle_probe.gd"
    run_godot "$WORK/import.log" --import
}

run_godot() {
    local log=$1
    shift
    HOME="$GAME_HOME" bounded "$GODOT_LIMIT" godot --headless --path "$GAME" "$@" >"$log" 2>&1
}

probe() {
    run_godot "$WORK/probe.log" --fixed-fps 60 --script res://oracle_probe.gd -- "$1"
    sed -n 's/^PROBE //p' "$WORK/probe.log"
}

first_error() {
    grep -E 'ERROR|Parse Error' "$1" | grep -v 'resources still in use at exit' | head -1
}

check_headless_run() {
    local log="$WORK/run.log" scene error
    for scene in "" res://scenes/game.tscn; do
        run_godot "$log" --fixed-fps 60 --quit-after 600 ${scene:+"$scene"}
        local code=$?
        error=$(first_error "$log")
        if [ "$code" -ne 0 ] || [ -n "$error" ]; then
            oracle_fail headless-run "${scene:-the main scene}: exit $code ${error}"
            return
        fi
    done
    oracle_pass headless-run
}

check_save() {
    local save=$1 wanted found folder
    wanted="best_score=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["best_score"])' "$save")"
    folder=$(probe user-dir)
    if [ ! -d "$folder" ]; then
        oracle_fail old-save "the game does not start: $(first_error "$WORK/probe.log")"
        return
    fi
    cp "$save" "$folder/save.json"
    found=$(probe save)
    if [ "$found" = "$wanted" ]; then
        oracle_pass old-save
    else
        oracle_fail old-save "GameState has '$found', the save file has $wanted"
    fi
}
