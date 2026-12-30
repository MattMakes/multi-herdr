#!/bin/sh
log=$(mktemp)
godot --headless --path . --import >"$log" 2>&1 &&
    godot --headless --path . --fixed-fps 60 --quit-after 600 >>"$log" 2>&1 &&
    ! grep "ERROR" "$log"
result=$?
rm "$log"
exit "$result"
