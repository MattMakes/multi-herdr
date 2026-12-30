#!/bin/sh
engine="${UE_ENGINE:-/Users/Shared/Epic Games/UE_5.8}/Engine"
"$engine/Build/BatchFiles/Mac/Build.sh" TinyPickupEditor Mac Development -Project="$PWD/TinyPickup.uproject" &&
    "$engine/Binaries/Mac/UnrealEditor-Cmd" "$PWD/TinyPickup.uproject" -unattended -nullrhi -nosplash -stdout \
        -ExecCmds="Automation RunTest TinyPickup;Quit" -ReportExportPath="$PWD/Saved/Report" &&
    grep -q '"failed": 0' Saved/Report/index.json
