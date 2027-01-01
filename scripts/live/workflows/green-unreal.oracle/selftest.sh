#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"
source "$(dirname "$0")/editor.sh"

SOURCE="$WORKFLOWS/green-unreal/Source"

target_fault() {
    local class="${1}Target" file="$SOURCE/$1.Target.cs" line
    [ -f "$file" ] || { echo "no file Source/$1.Target.cs"; return; }
    for line in "public class $class : TargetRules" \
        "public $class(TargetInfo Target) : base(Target)" "Type = TargetType.$2;"; do
        sed 's/^[[:space:]]*//' "$file" | grep -Fxq "$line" ||
            { echo "Source/$1.Target.cs has no line '$line'"; return; }
    done
}

fault=$(target_fault TinyPickup Game; target_fault TinyPickupEditor Editor)
[ -z "$fault" ] || selftest_stop wf-unreal-game "${fault//$'\n'/, }"
[ "$(find "$SOURCE" -name '*.Target.cs' | wc -l)" -eq 2 ] ||
    selftest_stop wf-unreal-game "Source/ has a target file that is not TinyPickup or TinyPickupEditor"

score_does_not_grow() {
    local file="$1/Source/TinyPickup/Private/TinyScore.cpp"
    grep -q 'Score += Points;' "$file" && perl -pi -e 's/Score \+= Points;/Score += 0;/' "$file"
}

fixture_stays_clean() (
    make_work
    project="$WORK/project"
    seed_project green-unreal wf-unreal-game "$project"
    game="$project/TinyPickup.uproject"
    build_editor "$game" >"$WORK/build.log" 2>&1 || selftest_stop wf-unreal-game "the seed does not build"
    run_editor "$game" -ExecCmds="Automation RunTest TinyPickup;Quit" >"$WORK/run.log" 2>&1 ||
        selftest_stop wf-unreal-game "the editor does not end with 0"
    changed=$(seed_git "$project" status --porcelain)
    [ -z "$changed" ] || selftest_stop wf-unreal-game "1 editor start changes the fixture: ${changed//$'\n'/, }"
    echo "SELFTEST wf-unreal-game clean after an editor start: pass"
)

[ -x "$EDITOR" ] || selftest_skip wf-unreal-game unreal
fixture_stays_clean || exit 1
selftest green-unreal wf-unreal-game pickup-test
FAULT_LIMIT=$ORACLE_LIMIT
selftest_fault green-unreal wf-unreal-game score_does_not_grow pickup-test
