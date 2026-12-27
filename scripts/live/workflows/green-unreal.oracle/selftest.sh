#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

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

[ -x "${UE_ENGINE:-/Users/Shared/Epic Games/UE_5.8}/Engine/Binaries/Mac/UnrealEditor-Cmd" ] ||
    selftest_skip wf-unreal-game unreal
selftest green-unreal wf-unreal-game pickup-test
