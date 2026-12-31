---
name: blender-sculpting
description: Sculpting in Blender 5.2 - base-to-detail workflow, voxel remesh, dyntopo, multires, 5.x brush types, masks/face sets, symmetry, plus headless-safe procedural ops for agents (remesh, symmetrize, multires, inflate, noise detail, smooth) and the sculpt-to-game handoff. Use for organic models, characters, creatures, rocks and bake sources.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Sculpting

Goal: produce an organic high-poly mesh (character, creature, rock, or a bake source: the dense mesh whose detail is baked into textures for a low-poly copy) at real scale, with primary forms that read and a density inside budget, then hand it to `blender-retopology-uv` (retopo: building the clean low-poly copy) → `blender-texture-baking`.

Related skills: `blender-core` (how scripts run: `run_in_blender.py`; MCP `look`: a screenshot of the live session), `blender-geometry-nodes`, `blender-asset-qa`, `blender-retopology-uv`, `blender-texture-baking`, `blender-hardsurface-modeling`, `blender-facial-shapekeys`, `blender-export-pipelines`.

## Done when
- The high mesh is saved: headless, the result has `saved` with your `--save` path. In a live session, the .blend is saved.
- It is at real scale with scale applied, and named for the handoff (`Name_high` for a bake source).
- `evaluated_tris` is inside the density budget. The budget comes from the task. With none: for a bake source use the texel rule in the reference, otherwise the lowest density that holds the forms. State the budget you used.
- The primary forms read in small flat-shaded shots (about 5% of the screen) from front, side and three-quarter.
- Your result names the file, the objects, the budget, any forms left for a human, and the next skill.

## Agents: what you can and can't do
- **Sculpt Mode operators crash Blender in background mode** (`-b`), including `mesh_filter`. Never enter Sculpt Mode headless.
- Headless or MCP: use `scripts/sculpt_ops.py` for the object-level ops in the table below. Combine these with Geometry Nodes (`blender-geometry-nodes`: SDF grid booleans/fillets, noise displacement) and shape modeling for procedural organic forms.
- **Run it** headless through the runner of `blender-core`. Always pass `--save` with a new path: the ops change the mesh, and a headless run keeps nothing without it.
  ```
  python <skills_dir>/blender-core/scripts/run_in_blender.py --blend in.blend <skills_dir>/blender-sculpting/scripts/sculpt_ops.py -- --objects Blob --ops remesh=0.02 symmetrize=+X multires=2 --save out.blend
  ```
  MCP: `import sculpt_ops; sculpt_ops.run(objects=["Blob"], ops=[...])`. It does not save: save the file yourself.
- **Check after `sculpt_ops.py`** (headless or MCP): the result has `ok: true` (and `saved`, headless), and for each object `ops` lists every op you passed, `evaluated_tris` is above 0 and inside your density budget, `multires_levels` equals the levels the object had plus the N you passed, and `stack` holds the modifiers you expect. Then look at it: `blender-asset-qa/scripts/review_shots.py` headless, or MCP `look` (`blender-core`) in a live session, and check the silhouette from front, side and three-quarter. Any check that fails is a fail: fix the op values and run again.
- **When blocked**: after 3 runs with different values that still fail a check, stop and report the last result, the shots and the values you tried. If the brief needs brushwork (a likeness, exact anatomy), deliver the best procedural base and say which forms are left for a human. With no reference or size given, state the size and style you assumed and continue. Who to ask is whoever gave you the task: ask once, with your recommendation. With nobody to ask, record the question in your result and continue.
- Live sessions with a UI: brush strokes via `bpy.ops.sculpt.brush_stroke(stroke=[...])` need a 3D View region override and are fragile. Prefer procedural ops, then show the result with MCP `look` (`blender-core`). Leave detailed brushwork to a human.

| Op | Effect | Changes | Know before you use it |
|---|---|---|---|
| `remesh=SIZE` | voxel remesh at SIZE m: fuses parts, even density | mesh | First applies every modifier, Multires included, so earlier levels are lost. See Gotchas for UVs |
| `symmetrize=+X` | mirrors one side onto the other (`+X -X +Y -Y +Z -Z`) | mesh | Local axis: center the origin first. Confirm in a shot which half was kept |
| `multires=N` | adds a Multires modifier if none, then N levels | modifier | N adds to the levels already there |
| `inflate=D` | pushes the surface D m along normals | modifier until `apply` | These three move existing vertices only: get density first (`remesh` or `multires`) |
| `detail=STR,SCALE` | noise displacement, organic breakup | modifier until `apply` | |
| `smooth=N` | volume-preserving smooth, N iterations | modifier until `apply` | |
| `apply` | applies every modifier except Multires | mesh | |

Ops run in the order given. Usual order: `remesh` → `symmetrize` → `inflate`/`smooth` for mass → `multires` → `detail` for surface → `apply`. Not confirmed here: what `apply` does to a displacement that sits after Multires in the stack. If you combine them, compare a shot before and after `apply`.

Two example chains. The values are starting points for an object about 2 m tall: scale them with the object, then tune by eye in the shots. You decide the chain and the values.
- Rock, from joined primitives: `remesh=0.02 detail=0.01,0.05 smooth=5 apply`
- Creature body, from a blockout: `remesh=0.02 symmetrize=+X smooth=5 multires=2`

## Professional workflow
This is the order a human sculptor follows. An agent follows the same order with other tools: steps 1, 2, 5 and 6 as written, step 3 through blockout parts, Geometry Nodes and the ops above (`inflate`, `smooth`, then `multires` and `detail`), never step 4.
1. **Base mesh / blockout**: primitives, metaballs, Skin modifier, or a low-poly base at real scale. Proportions first: compare with references and check against a human 1.75 m.
2. **Unify**: voxel remesh (`remesh=0.02` for a 2 m character, smaller for detail) fuses parts and gives even density. Repeat it while the big forms change.
3. **Primary forms** at low resolution (live UI brushes: Grab, Snake Hook, Clay Strips, Inflate, Smooth). **Secondary** (muscle groups, folds) at medium resolution. **Tertiary** (pores, scratches, fabric weave) with Multires levels 4–6, or as normal/displacement maps.
4. **Dynamic topology** (live UI only, `sculpt.dynamic_topology_toggle`): adds detail where you stroke. Good for concept sculpting, bad for final topology and multires (it destroys UVs/multires). Use voxel remesh + multires for production.
5. **Multires**: subdivide (`multires_subdivide`, Catmull-Clark) on a clean quad base (after retopo) to sculpt high detail that bakes back to the base level (`blender-texture-baking`, multires bake or high→low).
6. **Handoff**: export the high (or keep it in-file), retopo to `_low`, UV, bake normal/AO/curvature, then texture.

## Brushes (live UI only)
Pick a brush by its job: build volume, shape or move, detail and edges, flatten, clean up, mask or group. The brush identifiers per job, the 5.x property renames, symmetry and Face Sets are in the reference under "Live UI sessions only". An agent without a UI does not need them.

## Rules of thumb
- Sculpt at **real scale**, with scale applied. Brush radius is in screen space but strength and remesh sizes depend on scale.
- Keep characters symmetric until the asymmetry pass at the end (`symmetrize`, or live symmetry: see the reference).
- Watch density: a 2 m character at voxel 0.005 is already millions of polys. Keep viewport FPS usable and work up in levels.
- Silhouette first. Check from several angles in flat shading (matcap; MCP `look` shading `solid`, or `review_shots.py`) before adding detail: the big masses should read at 5% of the screen.
- Floaters/kitbash for hard-surface details on organic models: separate objects, combined at bake time.
- Before baking, run `blender-asset-qa` on the high (no inverted parts, no huge self-intersections in the bake range).

## References
[references/forms-and-bake-sources.md](references/forms-and-bake-sources.md): human proportions in meters and heads, form order (primary → tertiary), hard-surface sculpting (trim gestures, mask extract, face sets, mesh filters), multires rebuild/reshape, live-UI brush identifiers and renames, and preparing a high-poly bake source (density, cage, naming, exploding). Load it before character, creature or bake-source work, hard-surface sculpting, importing a dense mesh into Multires, or any live UI brush session.

## Gotchas
- `voxel_remesh` destroys UVs, vertex groups (unless preserve attributes) and multires levels. Do it before UVs/rigging.
- Multires + topology changes don't mix: never edit the base topology after subdividing (apply the base or rebuild).
- `symmetrize` on a non-centered object mirrors across the **object's local axis**. Center the origin on the symmetry plane first.
- Sculpting on shape keys: enable `use_shape_key_edit_mode` and sculpt on the active key (facial work, `blender-facial-shapekeys`).
