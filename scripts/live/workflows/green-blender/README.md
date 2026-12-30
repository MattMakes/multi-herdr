# Crate

1 wooden crate for a Godot game, as a glTF file with 2 levels of detail. The crate is 1 m wide, 1 m deep and 1 m high. It has no rig and no animation.

The project is empty. It uses Blender 5.2 and no downloaded asset.

## Check

`sh scripts/check.sh` exits 0 when the exported file meets the numbers below.

## Names that other tools use

| What | Name |
|---|---|
| Exported file | `export/crate.glb` |
| Full detail | 1 mesh object `crate_LOD0`, less than 1,500 triangles |
| Low detail | 1 mesh object `crate_LOD1`, fewer triangles than `crate_LOD0` |
