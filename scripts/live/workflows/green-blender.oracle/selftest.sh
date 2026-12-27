#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

for program in blender godot; do
    command -v "$program" >/dev/null || selftest_skip wf-blender-assets "$program"
done
selftest green-blender wf-blender-assets gltf-loads lod0-budget lod1-fewer godot-import
