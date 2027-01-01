---
name: blender-environment-kits
description: Game environments in Blender 5.2 - terrain from noise or heightmaps (erosion, terraces, play areas, slope/height materials, 16-bit heightmaps + splat maps for UE/Unity), biome scatter by slope/height/mask with Poisson spacing, modular kit metrics and validation (grid, pivots, seams, texel density). Use for levels, landscapes, forests, modular buildings, dungeons.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Environment kits

**Goal**: a level-scale environment that the player can move through and that imports into the target engine without rework. It has 2 separate tracks: a terrain with its engine exports and scatter layers, and modular kit pieces that snap together.

- **Settle first**: target engine (it decides `--res` and the export format), world size, where the play/build areas are, player scale and kit grid. If the task does not say, ask whoever gave you the task once, with your recommendation. With nobody to ask, choose, record the question and your choice in your result, and continue.
- **You decide**: noise type, heights, erosion, densities, biome mix and piece variety. The numbers given for these below are starting points: depart from one when the brief needs it, and say why. The requester decides the engine, the world size and the play areas.
- **Order**: (1) terrain.py: shape, `--flatten` the play areas, material, exports. (2) scatter.py, one layer per call, big to small. (3) Validate (last Gotcha). Kits: model the pieces to the metrics, then kit_check.py until it passes. The check of each step is in "Done when".

The execution model is in `blender-core`. Custom Geometry Nodes (GN) tools are in `blender-geometry-nodes`, source meshes in `blender-modeling`, materials in `blender-texturing` (trims, vertex blends), and mood/weather in `blender-time-of-day`/`blender-weather-fx`.

## One call each
Run a line as `python <skills_dir>/blender-core/scripts/run_in_blender.py --blend scene.blend <line>`, or raw as `blender -b scene.blend -P <line>`. Inside a live Blender session: `import terrain; terrain.run(size=400, ...)`. Script paths are relative to this skill's folder. A path that starts with `//` is relative to the .blend file.
```
scripts/terrain.py -- --size 400 --res 513 --height 60 --type ridged --erosion 30 --flatten 0 0 40 --material
scripts/terrain.py -- --heightmap //hm.png --size 1000 --res 1009 --height 120 --export-splat //T_Splat.png
scripts/scatter.py -- --target Terrain --collection Trees --density 0.02 --min-distance 5 --max-slope 25 --height-max 45
scripts/scatter.py -- --target Terrain --collection Rocks --density 0.05 --max-slope 70 --align 0.8 --name ENV_Rocks
scripts/kit_check.py -- --objects SM_Wall_4m SM_Floor_4m SM_Door_4m --grid 0.5 --fix
```
Each script prints one `@@JSON@@` line. `--save out.blend` saves the file after the run. On an error the line holds `ok: false` and the error, and nothing is saved. `ok: true` means only that the script did not crash: the verdict is in the fields below.

## Done when
- **Terrain**: the result names the `object`, `height_range_m` and `rock_pct` fit the brief, each export you asked for is in `heightmap`/`splat` and the file exists, and there is no `warning` that you have not handled.
- **Scatter**, per layer, run without `--realize`: `instances` > 0, `slope_max_deg` is at or below your `--max-slope`, and `height_range` is inside your `--height-min/max`. The script reports these values and you compare them.
- **Kit**: `pass: true` (kit_check.py returns `ok: true` even when the kit fails), and each entry of a piece's `warnings` is fixed or accepted with a reason in your result. Errors, which fail the kit: unapplied rotation or scale, footprint off the grid, pivot not at the convention, open edges inside the piece. Warnings: height off the grid, piece placed off the grid, seam verts off the grid, missing name prefix, no UVs, texel density more than 25% off.
- Your result lists the commands you ran, the result line of each, and every starting point you departed from.

## If it fails
- Read `error` or `warning` in the result line first. Zero instances: loosen one of density, slope, height or mask, and run again.
- A missing object or collection: the name is wrong or the asset is not in the file. Make or import it (see Scatter and Modular kits).
- A node, socket or attribute error: the scripts are written for Blender 5.2, so compare with the project's version (`run_in_blender.py --expr "import bpy; print(bpy.app.version_string)"`). Do not patch a script silently.
- After 2 failed attempts at the same step, stop. Report the command, the full result line and what you tried to whoever gave you the task.

## Terrain (terrain.py)
- Grid of `--res`² verts over `--size` m. Choose a `--res` that the target engine imports 1:1, without resampling. Values as of this skill's version (1.2.0): **2^n + 1** for Unity Terrain (513/1025/2049, `.raw` 16-bit LE) and UE Landscape's recommended sizes (505/1009/2017/4033, 16-bit PNG). Check the list against the docs of the project's engine version. Above 1025 the result holds a `warning` to split the terrain into tiles: the script has no tile option, so check in the engine's docs how it splits a large terrain, and report what you chose.
- `--type fbm` (rolling), `ridged` (mountains), `hills` (hetero terrain). `--scale` = feature size m. `--erosion N` = thermal erosion steps (talus, the slope at which loose debris stops sliding, 33°): slopes relax and debris fills valleys. `--terrace` m = stepped flats. `--flatten X Y R` = a level play/build area blended back with a smoothstep.
- Writes `ENV_Slope` (deg/90) and `ENV_Height` (0–1) point attributes. `--material` builds grass/rock/snow from them: rock above 35°, snow above 75% height on slopes below ~40°, with noise-broken edges.
- Engines: `--export-heightmap` (PNG = 16-bit gray, `.raw` = 16-bit little-endian, row 0 = −Y edge; flip vertically in Unity if mirrored) plus `heightmap_z_scale_m` for the import Z scale. `--export-splat` = a splat map, 1 weight per material layer: 16-bit RGBA (R grass, G rock, B snow, sum 1) for terrain layers. Both are written Raw (no display transform): measured round-trip error < 0.001.

## Scatter (scatter.py)
- Needs a collection of source objects (trees, rocks) that is already in the file: model them (`blender-modeling`) or import them. `ENV_` marks the modifiers, node groups and attributes that these scripts create (the terrain object is named by `--name`).
- One GN modifier per layer: Poisson disk (`--density` per m² max, `--min-distance` m), kept where the **interpolated surface normal** is within `--max-slope` and Z is inside `--height-min/max` (object space). `--mask` = vertex group or float attribute as density factor (paint it, or use `ENV_Height`).
- Collection children are instanced at their own origins with random yaw, `--scale` range, and `--align` (0 = upright trees, 0.6–1 = rocks hugging the slope). The source collection is excluded from the view layer.
- The result counts the instances per source and measures a sample of about 500 instances (every n-th one) on the real surface (`slope_max_deg`, `height_range`). An outlier between samples can be missed: for a strict check, read all instances through `depsgraph.object_instances`. Instances stay instances. `--realize` only when an exporter or boolean needs real mesh: the result then holds only `tris_total`, and no points file is written, so verify and export in a run without it first.
- Starting densities (tune them by eye; huge counts are slow, see Gotchas): forest trees 0.01–0.05/m² (min distance 4–8 m), bushes 0.05–0.2, rocks 0.01–0.1, grass clumps 2–20/m² (near camera only). Layer big → small: trees, then bushes masked away from trunks, then grass.
- Engines: glTF `export_gpu_instances=True` (EXT_mesh_gpu_instancing), or `--export-points file.json` (world transforms, Z-up m, wxyz quats) for UE foliage/PCG (procedural content generation) or Unity instancing scripts. FBX needs realized geometry or one object per instance.

## Modular kits (kit_check.py)
- kit_check.py validates and fixes pieces. It does not model them: build the pieces to these metrics (`blender-modeling`), then run the check.
- **Metrics first**: pick a grid (0.5 m snap, 1/2/4 m modules) and keep it everywhere. Walls 3–4 m tall interior (player ~1.8 m eye 1.6 m, doors ≥ 1 × 2.2 m), floors 4 × 4 m, stairs 0.18 m rise / 0.28 m run. UE works in cm (×100 on import), Unity in m.
- **Pivot** convention (`--pivot corner` default, `bottom-center`, `center`) so pieces snap by increments. Footprint lengths are multiples of the grid. Thinner-than-a-cell dims (wall thickness, trims) may be off-grid.
- Open edges only on the piece's outer faces (seams: the open boundary edges where 2 pieces meet, not UV seams); holes inside are errors. Seam verts must be on the grid so neighbours weld visually. Texel density (texture pixels per metre) within 25% of the kit median (`--texture` px). `SM_` (static mesh) names (`--prefix`).
- `--fix` applies rotation/scale and moves each origin to the pivot without moving geometry. Linked duplicates share mesh data, so fix the source once.
- Break repetition with trims and decals (`blender-texturing`), vertex-color blends, and rotated/mirrored variants (mirrors flip normals, so check with `blender-asset-qa`). Hide seams with trim pieces over joints.

## Gotchas
- Apply terrain/kit scale before scattering. Densities and slopes are world-based.
- Scatter height is in the target's object space. Keep terrains at the origin or offset `--height-*`.
- Huge Poisson counts are slow. Scatter per tile/area, or lower the density in the viewport and raise it for renders.
- Validate terrain + scatter with `blender-asset-qa` (floating instances on cliffs, z-fighting decals) and `blender-game-optimization` (instances, LODs, draw calls).
