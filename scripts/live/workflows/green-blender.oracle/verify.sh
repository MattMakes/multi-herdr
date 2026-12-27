#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

LIMIT=300
BUDGET=1500

triangles_of() { sed -n "s/^MESH crate_$1 //p" "$WORK/blender.log"; }

check_loads() {
    bounded "$LIMIT" blender --background --factory-startup --python-exit-code 1 \
        --python "$WORKFLOWS/green-blender.oracle/count_triangles.py" -- "$1" >"$WORK/blender.log" 2>&1
    if grep -q '^LOADED$' "$WORK/blender.log"; then
        oracle_pass gltf-loads
    else
        oracle_fail gltf-loads "$(grep Error "$WORK/blender.log" | tail -1)"
    fi
}

check_levels() {
    local full low
    full=$(triangles_of LOD0)
    low=$(triangles_of LOD1)
    if [[ "$full" =~ ^[0-9]+$ ]] && [ "$full" -gt 0 ] && [ "$full" -lt "$BUDGET" ]; then
        oracle_pass lod0-budget
    else
        oracle_fail lod0-budget "crate_LOD0 has '$full' triangles"
    fi
    if [[ "$full $low" =~ ^[0-9]+\ [0-9]+$ ]] && [ "$low" -gt 0 ] && [ "$low" -lt "$full" ]; then
        oracle_pass lod1-fewer
    else
        oracle_fail lod1-fewer "crate_LOD1 has '$low' triangles, crate_LOD0 has '$full'"
    fi
}

check_godot() {
    local game="$WORK/godot" error meshes
    mkdir -p "$game" "$WORK/home"
    cp "$1" "$game/crate.glb"
    cp "$WORKFLOWS/green-blender.oracle/count_meshes.gd" "$game/"
    printf 'config_version=5\n\n[application]\n\nconfig/name="Import"\n' >"$game/project.godot"
    HOME="$WORK/home" bounded "$LIMIT" godot --headless --path "$game" --import >"$WORK/import.log" 2>&1
    HOME="$WORK/home" bounded "$LIMIT" godot --headless --path "$game" --script res://count_meshes.gd >"$WORK/meshes.log" 2>&1
    error=$(grep -h ERROR "$WORK/import.log" "$WORK/meshes.log" | grep -v 'ObjectDB Snapshots directory' | head -1)
    meshes=$(sed -n 's/^MESHES //p' "$WORK/meshes.log")
    if [ -z "$error" ] && [ "${meshes:-0}" -ge 2 ]; then
        oracle_pass godot-import
    else
        oracle_fail godot-import "${meshes:-0} meshes. $error"
    fi
}

make_work
CRATE="$2/export/crate.glb"
if [ ! -f "$CRATE" ]; then
    for name in gltf-loads lod0-budget lod1-fewer godot-import; do oracle_fail "$name" "no export/crate.glb"; done
    exit 1
fi
check_loads "$CRATE"
check_levels
check_godot "$CRATE"
exit "$FAILED"
