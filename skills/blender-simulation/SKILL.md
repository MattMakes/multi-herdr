---
name: blender-simulation
description: Physics in Blender 5.2 - rigid bodies (density mass, shapes, bake to keys), classic cloth presets and pinning, new node-based Cloth/Hair Dynamics (XPBD, Collider, effectors), Mantaflow fluids, hair curves, GN simulation zones, headless baking. Use for destruction, drapes, flags, falling objects, liquids, smoke, hair motion.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Simulation

Goal: pick the solver for the physics the brief asks for, set it up, bake it, and prove with numbers and a picture that the motion is right.

Done when: the bake covers the whole frame range, the checks under Verify pass, the result is saved or exported, and the report of Finish is written.

You decide the solver and the tuning values. The brief decides what the motion must show. If the brief leaves that open, ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue with your recommendation.

The execution model is in `blender-core`. Procedural sim zones are in `blender-geometry-nodes`. GN = Geometry Nodes. XPBD = the position-based solver behind the node-based dynamics.

## One call
Run headless as `blender -b scene.blend -P scripts/sim_setup.py -- <flags>` (or through `blender-core/scripts/run_in_blender.py`). The script acts on the objects of `scene.blend` and prints one line `@@JSON@@{...}`. Check: `ok` is `true`. `ok: false` comes with `error`: see When it fails.
```
blender -b scene.blend -P scripts/sim_setup.py -- --rigid --active Crate1 Crate2 --passive Floor --density 500 --frames 1 120 --bake --to-keys --save out.blend
blender -b scene.blend -P scripts/sim_setup.py -- --cloth Flag --preset cotton --pin Pin --colliders Pole --bake --save out.blend
blender -b scene.blend -P scripts/sim_setup.py -- --gn-cloth Sheet --colliders Table --set Bendiness=0.5 Stretchiness=0.1 "Pin Group=@pin" --bake --save out.blend
```
`--bake` steps through every frame in order (this works headless for point caches **and** GN simulation zones) and reports final positions and `min_z`, so you can verify contact. `--to-keys` turns rigid-body motion into keyframes for engines. It needs `--rigid` and `--bake`, or the script raises `ValueError`. `--rigid` uses only the objects you name with `--active` and `--passive`.
Other flags: `--friction` (0.5) and `--bounce` (0.1) for rigid bodies, `--shape` (`CONVEX_HULL`, `MESH`, `BOX`, `SPHERE`, `CAPSULE`, `CYLINDER`, `CONE`, `COMPOUND`), and `--set Name=@attr`, which binds a GN cloth input to the mesh attribute `attr` (for GN cloth, `--pin G` is the same as `--set "Pin Group=@G"`). `--shape` applies to every named object; with the default, a passive object of more than 6 faces becomes `MESH` automatically. From Python: `import sim_setup; sim_setup.run(rigid=True, active=[...], passive=[...], bake=True)`, with the flag names as keywords.

## Choose the solver
| Need | Use |
|---|---|
| Falling/stacking/destruction | Rigid Body (Bullet). Pre-fracture with Cell Fracture (extension) or GN Voronoi |
| Clothing, flags, drapes (production-proven) | Classic **Cloth** modifier + Collision modifiers |
| New node-based cloth/hair, custom forces, procedural setups | **Cloth Dynamics (Experimental)** / **Hair Dynamics** assets (5.2, XPBD) |
| Liquids, smoke, fire | Mantaflow fluid domain + flow/effector (`fluid.bake_all`) |
| Hair grooms | Curves objects + hair node assets (`procedural_hair_node_assets`), Hair Dynamics for motion |
| Growth, trails, custom per-frame logic | GN Simulation zone |
| Soft jiggle for games | bones with spring/jiggle in-engine, or Wiggle-style constraints baked to keys |

## Rigid bodies
- Real scale and real mass matter: mass = volume × density (wood 500–700, concrete 2400, steel 7850, plastic 950 kg/m³). The script computes it.
- Collision shape: `CONVEX_HULL` for dynamic objects (fast, stable), `MESH` only for **passive** concave colliders, and primitives (`BOX`, `SPHERE`, `CAPSULE`) when they fit.
- Stability: the script sets substeps 10, iterations 10 and a 1 mm collision margin. These are starting points for stable stacks at real scale: raise them when objects tunnel. Avoid objects starting interpenetrated.
- Export: bake to keyframes (`--to-keys`; the built-in `rigidbody.bake_to_keyframes` needs a UI, so the script samples `matrix_world` itself), then export the actions (`blender-export-pipelines`).

## Classic cloth
- Presets (from Blender's): cotton, denim, leather, rubber, silk. A preset is a starting point: pick the nearest material, then tune. The mesh needs even quad density (2–5 cm edges for clothing). Use a subdivided plane or retopologized garment, never ngons.
- **Pinning**: vertex group with weight 1 = pinned (`settings.vertex_group_mass`). Animate pinned verts with hooks/armature.
- Collisions: colliders get a `COLLISION` modifier, plus self-collision for folds. The script adds the modifier with the default outer thickness (20 mm in 5.2): set `collision.thickness_outer` to 1–5 mm yourself. If the cloth tunnels, raise it again (see Gotchas). Raise `quality` (steps) for fast motion.
- Apply cloth as a shape (`modifier_apply_as_shapekey`) or bake to an Alembic/point cache for render. Games: bake to bones, or apply a static drape.

## Node-based dynamics (5.2, experimental)
The goal: attach the shipped cloth asset, feed it a pin attribute and a collider collection, then tune stiffness. Every name in this section is a snapshot of 5.2. The source of truth is your build: `blender --version` for the version, and for the inputs the interface of the appended node group, `[i.name for i in mod.node_group.interface.items_tree if getattr(i, "in_out", "") == "INPUT"]`. Use the names that it lists.
- Assets (as of 5.2) live in `datafiles/assets/nodes/geometry_nodes_dynamics_assets.blend`: `Cloth Dynamics (Experimental)`, `Hair Dynamics`, `Collider`, `Set Effector`, `Custom Force`, `Custom Effector`. The script appends the cloth and collider assets.
- Cloth inputs (as of 5.2, defaults in brackets) include `Pin Group` (attribute), `Stretchiness`, `Bendiness`, `Substeps` (5), `Constraint Steps` (15), `Mass`, `Friction`, `Collision Radius`, `Linear Damping`, `Gravity`, `Tearing` (+ mode/threshold), `Effectors Collection`, `Effectors` (bundle).
- Colliders: put a `Collider` modifier on each collider object and add those objects to the collection fed into `Effectors Collection` (the script does both).
- Hair: Add → Empty Hair (`object.curves_empty_hair_add`, see `blender-hair-grooming`) sets up the surface + `Capture Rest Geometry`. Hair Dynamics reads the rest/deformed surface through geometry bundles.
- Limits (5.2): no self-collision yet, no built-in wind/turbulence (build a `Custom Force`). Interfaces may change, so pin the Blender version in production and name it in your report.
- The solver itself (`GeometryNodeXPBDSolver`) takes a `World` bundle, `Delta Time`, `Substeps`, `Constraint Iterations`. Building directly on it is advanced; start from the assets.

## Fluids (Mantaflow) quick setup
`sim_setup.py` does not set up fluids: write the setup yourself, in this order. The property names are as of 5.2. Confirm each against your build with `bl_rna.properties` of the settings object (`blender-core`).
1. Domain: add a `FLUID` modifier with `fluid_type="DOMAIN"` and `domain_type="LIQUID"|"GAS"`. Check: the modifier has `domain_settings`.
2. Resolution: 64 for the first bake, 128–256 for the final one. Baking is slow, so get the motion right at 64 first.
3. Cache: set the cache directory and `cache_type="ALL"` (needed headless). Check: the directory is writable.
4. Flow objects: `fluid_type="FLOW"` (`flow_type` LIQUID/SMOKE/FIRE, `flow_behavior` INFLOW/GEOMETRY). Obstacles: `EFFECTOR`. Check: each object carries its `FLUID` modifier with that type.
5. Bake with the domain active: `with bpy.context.temp_override(object=dom, active_object=dom, selected_objects=[dom]): bpy.ops.fluid.bake_all()`. Check: the result is `{'FINISHED'}`.
6. Check: the cache directory holds files for every frame of the range, and at the last frame the domain's evaluated mesh has vertices (liquid) or `domain_settings.density_grid` has values above 0 (gas).

## Hair Dynamics check
`sim_setup.py` does not set up hair: build the groom with `blender-hair-grooming`, whose Add Empty Hair step adds the Hair Dynamics modifier. Then step the frames in order from `frame_start` and compare the curve points at the last frame with the rest positions. Check: the points moved, no coordinate is NaN, and the roots stay on the surface (distance below the collision radius).

## Rules
- Simulations are frame-rate and scale dependent. Set `scene.render.fps` and the scale before tuning.
- Always bake before rendering/exporting, and never rely on viewport playback order.
- GN simulation zones: bake per modifier (`mod.bakes`, `object.geometry_node_bake_single`), or step frames sequentially (script) in background.
- Point caches in background: stepping frames from `frame_start` fills the cache. `ptcache.bake_all(bake=True)` needs a valid context.

## Verify
1. Numbers: `min_z` ≈ the collider top = contact. A `min_z` below the collider top = tunnelling.
2. Picture. In a live Blender session driven over MCP, capture frames with the `look` tool of `blender-core`: `look(mode="frames")`. Headless, call both APIs in one background Python run, `sim_setup.run(..., bake=True)` and then `review_shots.run(out=...)` (`blender-asset-qa/scripts/review_shots.py`), so the shot shows the last baked frame.
3. In the picture look for: nothing passes through a collider, nothing jitters or explodes, the material reads as what the brief asked for (silk hangs, denim holds a fold), and the motion has settled by the last frame unless the brief wants it moving.

The look is yours to tune (density, friction, bounce, preset, stiffness). Change one value at a time, re-bake and run the checks again. Stop when the brief is met and the checks pass.

## When it fails
Read `ok` and `error` in the JSON first.
- `KeyError: objects not found: [...]`, or a bare `KeyError` with an object name: list the names with `[o.name for o in bpy.data.objects]` and retry with the right one.
- A bare `KeyError` with a `--set` input name: read the input names of the node group (Node-based dynamics) and retry.
- `RuntimeError: asset ... not found ... (needs Blender 5.2+)`, or an `OSError` on `geometry_nodes_dynamics_assets.blend`: the build has no node-based dynamics. Fall back to classic cloth and say so in the report.
- `ValueError`: the flags do not fit together. The message names the missing flag.
- Tunnelling or explosion in the bake: see Gotchas.

Stop after 3 re-bakes that leave the same symptom, or when the same error returns after one correction. Report to whoever gave you the task: the command, the `error` or the `min_z` numbers, the picture, what you changed in each round and what you would try next.

## Finish
Save with `--save` (or `save_mainfile`). For an export, check the file: re-import an Alembic cache and compare its frame range and vertex count, count the shape keys after `modifier_apply_as_shapekey`, and count the keyframes of each baked action (one per frame for `--to-keys`). Report the saved path, the frame range, the final `min_z` per object, each exported file and each value you changed from a default, with its reason.

## Gotchas
- Objects tunnelling through colliders: thin colliders, too few substeps, or too-fast motion. Thicken, raise substeps/quality, or use a bigger collision distance.
- Exploding cloth at frame 1: starting interpenetration or a zero-area face. Run `blender-asset-qa`, offset the start.
- Rigid body world cache ranges are separate from the scene range (the script syncs them).
- Changing anything (frame range, settings) invalidates caches. Re-bake.
