---
name: blender-retopology-uv
description: Retopology and UVs in Blender 5.2 - auto retopo (Quadriflow, Decimate, planar), deformation edge flow, seams, unwrap (Angle Based, Minimum Stretch, Smart), pixel-margin packing, texel density measure/set, lightmap UV2, UDIMs, mirrored UVs. Use to turn sculpts/scans/AI meshes into game meshes or prep UVs for texturing/baking.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Retopology & UVs

Goal: turn a dense sculpt, scan or AI mesh into a low-poly game mesh `<name>_low` within a triangle budget, with UVs ready for texturing or baking, saved to a .blend.

Run every script as `blender -b in.blend -P scripts/<script>.py -- <args> [--save out.blend]`. It prints one `@@JSON@@{...}` line with the result. The examples below show the script and the part after `--`. Details and the live-session form: `blender-core`.

**Done when**
- `auto_retopo.py` reports `tris_after` within the budget for each object. A deforming mesh also passes the topology check below, or each failed joint is reported.
- The `uv_pack.py` result has no `fallback` key. The key means the unwrap collapsed and smart projection replaced it: add seams and run again.
- `texel_density.py` reports `spread` ≤ 1.3 in a run without `--set` (with `--set`, `spread` is the value before the change), and `after.fits_0_1` is true when you used `--set`.
- `blender-asset-qa` reports 0 zero-area UV faces and 0% overlap (overlap is expected only for mirrored/stacked UVs or Roblox).
- The saved file passes the reopen check of UV step 7.

**When blocked**: a failed run prints `"ok": false` with an `error`. Fix the cause and run again. Quadriflow failure: set `--voxel` yourself or use `decimate`. After 2 failed attempts at the same step, stop and report the command, the error and what you tried to whoever gave you the task. That person is also who you ask: ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

**Who decides**: the requester sets the target platform and the triangle budget. You choose the method, the seam placement and the density inside those limits, and say why when you depart from a starting point given here.

## Retopology
**Automatic** (`auto_retopo.py -- --objects Sculpt --tris 8000 --method ...`) makes `<name>_low` and leaves the source hidden. Check: `tris_after` is within the budget, and `uvs_kept` tells you whether to unwrap again.
| Method | Use for | Notes |
|---|---|---|
| `quadriflow` | organic props, static characters, scans | clean quads. Voxel-remeshes first so the input is manifold; UVs are lost (re-unwrap) |
| `decimate` | background props, LODs, AI-generated meshes | keeps UVs/shape, gives triangles. Fast |
| `planar` | hard-surface CAD/boolean results | dissolves flat areas; keeps seams/sharp/material/UV borders |

**Manual** (hero characters, anything that deforms). Set up a new mesh object with a Shrinkwrap modifier (`PROJECT`, target = sculpt), snapping to `FACE_PROJECT` + `use_snap_project`, and the source in a different viewport color/x-ray. Auto retopo isn't good enough for deforming hero meshes, because the edge flow below matters.

No script here draws topology. If you cannot edit in a viewport: run `quadriflow` with `--symmetry` as a first pass, run the check below, and report each joint or ring that fails. Never call a mesh that fails the check done. Whoever gave you the task decides whether a person finishes it by hand from the set-up file or the auto result ships with that stated limit.

### Edge flow rules for deforming meshes
- Concentric loops around the eyes and mouth (≥3 rings). The nasolabial loop flows from the nose wing to the mouth corner.
- **3 loops** at every bending joint (elbow, knee, finger knuckles), plus a loop on each side to keep volume. The shoulder needs extra loops for raising the arm.
- Keep poles (3/5-edge verts) out of bending areas. Put them on flat, stiff regions (chest, back of skull).
- Distribute quads evenly, with density where deformation and silhouette need it. Use triangles only in hidden, non-deforming spots.
- Measure a manual retopo before you unwrap. Count poles (inner verts without 4 edges), n-gons and triangles:
  `blender -b f.blend --python-expr "import bpy, bmesh; bm=bmesh.new(); bm.from_mesh(bpy.data.objects['Body_low'].data); p=[v for v in bm.verts if not v.is_boundary and len(v.link_edges)!=4]; print({'poles': len(p), 'ngons': sum(len(f.verts)>4 for f in bm.faces), 'tris': sum(len(f.verts)==3 for f in bm.faces), 'pole_co': [tuple(round(c,3) for c in v.co) for v in p]})"`.
  Pass: 0 n-gons, and no pole coordinate sits at an elbow, knee, knuckle, shoulder or the mouth and eye rings. Then count the loops at each joint and ring on a wireframe sheet (`blender-asset-qa` `review_shots.py -- --objects Body_low --mode wire`): 3 loops per joint and 3 or more rings around the eyes and mouth.
- Character tri budgets are examples as of 2026, and the target platform's current limit wins: mobile 5–15k, Roblox body ≤ 10.7k total, console/PC third-person 30–80k, hero/cinematic 100k+. Check the target in `blender-game-optimization`.

## UVs
Steps 1, 2 and 4 are one run: `uv_pack.py -- --objects X_low --method seams --seams-from-sharp 60 --res 2048 --margin-px 8`. Step 3 is optional, separate work.
1. **Seams**: hide them (under arms, inner legs, back of the head, under parts), follow hard edges, cut cylinders on the back side. Rule for game meshes: every hard edge (>~60°, `sharp_edge`) **must** be a UV seam, or the normal map shows artifacts. `--seams-from-sharp 60` does this (`seams_marked` in the result). Mark a seam you place yourself with bmesh (`edge.seam = True` on the chosen edges) before the run.
2. **Unwrap**: `--method seams` (Angle Based with marked seams), `--method min_stretch` (SLIM, 4.3+, least distortion on organics), `--method smart` (hard-surface/auto, `--angle 66`).
3. **Straighten** rectangular islands (Follow Active Quads) so trims and pixel grids line up. Make the active face a rectangle in UV first, because the operator copies its shape to the island. It also runs headless when bmesh sets the active face: in Edit Mode, select the island faces, set `bm.faces.active`, call `bmesh.update_edit_mesh(me)`, then `bpy.ops.uv.follow_active_quads(mode="LENGTH_AVERAGE")`. Check: every edge of the island runs along U or V. Pack again afterwards with `bpy.ops.uv.pack_islands`: a second `uv_pack.py` run unwraps again and undoes the straightening.
4. **Average island scale + pack** (the script does both) with the margin in pixels, so the padding survives mip-mapping. The margin scales with resolution; starting points are `--res 2048 --margin-px 8`, 4k → 16 px, mobile 1k → 4 px. `--shape CONCAVE` gives the tightest pack (slow headless). The default `AABB` is instant.
5. **Texel density** = texture pixels per metre of surface (`texel_density.py -- --res 2048`): keep `spread` (densest island / sparsest island) ≤ 1.3 within an asset. Set it with `--set <px/m>`; if `after.fits_0_1` is false (UVs left the 0–1 square), change res or density.
6. QA: `blender-asset-qa` reports zero-area UV faces and overlap %.
7. **Save**: every script takes `--save out.blend`. A headless run without it changes nothing on disk. Check: reopen `out.blend` in a new process and run `texel_density.py -- --objects <name>_low`; it reports no `no UV map` error and a `px_per_m` near the density you set. Export to an engine with `blender-export-pipelines`.

### Texel density targets (px/m; studio baselines, not laws)
| Context | px/m |
|---|---|
| First-person hero / weapons | 1024–2048 |
| First-person environment | 512–1024 |
| Third-person games | 512 (console/PC), 256 (mobile) |
| Top-down / strategy | 128–256 |
| Roblox | ~256–512 per texture: 5×5 studs → 256², 10×10 → 512², 20×20 → 1024² |
Everything in the same scene should share one density. The exception is hero assets, kept within 2x.

## Special cases
- **Mirrored/stacked UVs** save space but break unique bakes. Move the duplicate islands exactly +1 U (outside 0–1) during baking, then move them back. Their normal maps must be mirror-safe (tangent space handles it in engines with MikkTSpace).
- **Lightmap UV2** (`--lightmap`, gives `UVMap_Lightmap`): no overlaps, every island inside 0–1, generous margin. Unreal/Unity can generate their own; ship one only if the engine pipeline wants it. Keep UV0 active for texturing.
- **UDIMs** (film/hero): islands in tiles 1001+ (U offset 1 per tile). Texture node image `source="TILED"`. Game engines mostly don't support UDIMs.
- **Trim sheets**: unwrap the strips, then scale/move the islands onto the trim rows (V positions from the trim layout). Islands may exceed 0–1 in U for tiling.
- **Roblox**: exactly one UV set, all inside 0–1. Overlaps are allowed.

## Gotchas
Version notes are for Blender 5.2. Check yours with `blender --version`, and an operator's arguments in the Python API docs of that version.
- 5.0+: UV selection is shared across UV maps (`.uv_select_*` attributes). Old `BMLoopUV.select` code fails.
- `uv.*` operators run in Edit Mode and act on selected faces. Select everything first (scripts handle this).
- Headless `uv.pack_islands` with `CONCAVE`/`CONVEX` + rotation can take 2–25 s even on tiny meshes. Use `AABB` while iterating.
- Unwrap warning "failed to solve island": the island has no seams (closed shape). Add seams.
- The scripts measure texel density in world space, so object scale is already counted. Apply scale before you measure with another tool.
