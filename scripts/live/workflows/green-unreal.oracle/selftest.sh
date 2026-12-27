#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

[ -x "${UE_ENGINE:-/Users/Shared/Epic Games/UE_5.8}/Engine/Binaries/Mac/UnrealEditor-Cmd" ] ||
    selftest_skip wf-unreal-game unreal
selftest green-unreal wf-unreal-game pickup-test
