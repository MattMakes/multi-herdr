#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

JUDGE_A_CLONE=1

strict_typing() {
    printf '\n[debug]\n\ngdscript/warnings/untyped_declaration=2\n' >>"$1/project.godot"
}

strict_typing_without_a_hit() {
    strict_typing "$1" && perl -ni -e 'print unless /area_entered/' "$1/scripts/game.gd"
}

command -v godot >/dev/null || selftest_skip wf-godot-game godot
selftest green-godot wf-godot-game headless-run hit old-save export
selftest_good green-godot wf-godot-game strict_typing
selftest_fault green-godot wf-godot-game strict_typing_without_a_hit hit
