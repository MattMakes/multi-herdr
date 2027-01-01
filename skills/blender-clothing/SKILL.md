---
name: blender-clothing
description: Game clothing in Blender 5.2 - garments from body regions (ease offset, thickness), skin-weight transfer, hiding covered body faces, cloth-sim draping for folds, body-morph shape keys on garments, layered clothing, pose-aware poke-through checks, sim-to-game-mesh cleanup. Use for shirts, pants, armor, outfits, layered or swappable clothing.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Clothing

Goal: clothing that follows the body's rig, hides the body faces it covers and shows no body poke-through in any stress pose, saved, exported and reported with its poke numbers.

**Done when:**
- every build result has `ok: true`, `vertex_groups` and `armature`
- `poke_verts` is 0 in the rest pose and in every stress pose (masked body faces don't count: the check respects the masks)
- `blender-asset-qa` passes and the tris fit the budget (Gotchas)
- the file is saved, the exports re-import correctly and the report is sent (Finish)

The execution model is in `blender-core`. The rig and weights are in `blender-character-rigging`, classic cloth settings in `blender-simulation`, and Roblox layered clothing cages in `blender-export-pipelines` (references/roblox.md).

## Before you start
- The body is a mesh with skin weights (vertex groups) and an Armature modifier that points at the rig. Without them `garment.py` still returns `ok: true`, but it skips the weights or the rig and the garment does not deform.
- The body's scale is applied. Offsets and thickness are in meters.
- The rig is in its rest pose (A-pose or T-pose) for every build, `--drape` and `--morphs`. Pose it only for `--check`.

## One call each
```
scripts/garment.py -- --body Body --group Torso --name Shirt --hide-body
scripts/garment.py -- --body Body --zmin 0.45 --zmax 1.05 --name Pants --offset 0.01 --drape 40 --morphs
scripts/garment.py -- --body Body --group Torso --name Armor --offset 0.02 --thickness 0.008
scripts/garment.py -- --check Shirt --body Body          # pose the rig first: checks the current pose
```
Other flags: `--subdiv N` adds a Subdivision modifier to the shell, `--max-influences` (4) limits the weights, and `--save out.blend` saves the file after the run.

- **How to run**: headless, `blender -b f.blend -P scripts/garment.py -- <flags>` (or the `run_in_blender.py` runner of `blender-core`). In a live Blender Python session (the blender-mcp server), `import garment; print(garment.run(body="Body", zmin=1.0, zmax=1.5, name="Shirt", hide_body=True))`.
- **What persists**: in a live session, objects and the pose persist between calls. Headless, every call is a new process that starts from the file on disk: pass `--save` on each call and open that file in the next. `--check` has no frame flag: it measures the pose the scene is in. Headless, put the pose in the file you open, and first confirm on a pose with a known result that the check sees it.
- **After a build**, confirm the result has `vertex_groups` and `armature`. If either is missing, the garment is not skinned: fix the body (Before you start) and rebuild.
- **To rebuild** with new values, delete the garment first (or reload the file from before the build), then run again. `garment.py` reuses an object of the same name and adds its modifiers a second time.

## How pros build game clothing
1. **Shape**: start from the body (extract + offset) for fitted clothes, or from flat patterns sewn by cloth sim (Marvelous Designer or Blender cloth with sewing springs) for loose ones. Simulate on the body in its **rest pose** (A/T).
2. **Game mesh**: retopo the high/sim result to clean, even quads with loops at the joints (elbows, knees, shoulders get 3 loops), then UV it (`blender-retopology-uv`). Bake folds into normal maps (`blender-texture-baking`) so the low mesh stays light.
3. **Skin**: copy weights from the body (same bones, same influences), clean them (limit 4, normalize, drop < 0.001), then blend toward smoother weights only on loose parts (skirts, coats) and add extra bones for those.
4. **Hide what's covered**: delete body faces under the garment (save tris, stop poke-through) or mask them per outfit. Keep one ring of skin under cuffs and collars.
5. **Verify in motion**: stress poses (extreme bends of each joint, keyed on frames 1 (rest), 10, 20, 30, 40 and 50 by `blender-character-rigging` `stress_poses.py`), then `--check` in each. Fix in this order, flags before hand work: raise `--offset`, `--hide-body`, weight tweaks, smoothing the body there. Rebuild or re-check after each fix.

**Your scope**: `garment.py` does the fitted path of step 1, the copy and clean of step 3, the mask of step 4 and the check of step 5. Step 2, and the smoother weights and extra bones of step 3, are your work only when the task asks for a production game mesh or the garment comes from a sim: do them with the skills named there. Pattern-sewn garments are not built by this skill (cloth settings: `blender-simulation`).

**When blocked**: if pokes remain after 3 fix rounds, stop fixing. Report the pose, `poke_verts`, `poke_max_m`, what you tried and your recommendation to whoever gave you the task. Ask once. With nobody to ask, record the question in your result and continue to Finish.

## garment.py
- The shell is a starting block, not the design. Shape it to the brief or the reference: hem, cuffs, neckline, openings, looser parts by `--drape` or sculpting. The requester decides the design, you decide how to shape it. The ease, thickness and frame ranges below are starting points per material (thicker, stiffer material sits further from the skin): depart from them when the look needs it and say why.
- Region: `--group` (body vertex group, weight > 0.5) or a world `--zmin/--zmax` band. Prefer `--group` near the arms: a Z band takes every body part at that height (hands beside the hips, arms in a T-pose). The faces are copied in world space and pushed out along the vertex normals by `--offset` (ease: 5–10 mm fitted cotton, 10–20 mm jackets, 15–30 mm armor). Then `Solidify` adds `--thickness` (2–4 mm fabric, 5–10 mm leather/armor), growing outward. UVs carry over from the body.
- Weights: each garment vertex takes the weights of the nearest point on the body surface (in Blender 5.2: a Data Transfer modifier, `POLYINTERP_NEAREST`, all groups by name; if your Blender rejects the enum, list its values as `blender-core` shows under Enums), applied, limited to `--max-influences`, normalized and cleaned. The body's Armature modifier is added and parented to the rig.
- `--hide-body`: `Hidden_<name>` vertex group (the region shrunk by one ring) + an inverted Mask modifier on the body. Swappable outfits toggle masks. For export, delete those faces on a body copy instead.
- `--drape N`: classic cloth (cotton-ish: mass 0.15, tension 15, bending 0.5, quality 8). The top 8% is pinned, the body collides at 3 mm, it settles N frames, then the result is applied. That gives gravity folds on loose areas. Start with 30–60 frames.
- `--morphs`: for each body shape key, a same-named garment shape key, via Surface Deform bound in the rest pose and applied as a shape key per morph. Engines drive body and garment keys together (fat/thin, muscle, breathing). Measured: a 30% body morph pokes through 346 verts. With the matching garment key, 0.
- **Poke check** (also run at the end of every build): casts along each body vertex normal. If the garment is hit inward before outward (or sits < 0.5 mm away), it's poke-through. Verts that hit no garment within 0.1 m aren't covered and are ignored. It reports `covered_verts`, `poke_verts` and `poke_max_m`, uses the **evaluated** pose, and respects the body masks.

## Layered clothing
- Order from the skin out: underwear/base → shirt → vest → jacket → armor. Each layer offsets from the one below and copies weights from the body, not from the layer below: `garment.py -- --body Shirt --weights-from Body --zmin 0.9 --zmax 1.4 --name Vest`. `--body` gives the shell, drape, mask and poke check; `--weights-from` gives the weights and the Armature.
- Interpenetration between layers in motion usually comes from mismatched weights. Copying all layers from the same body keeps them moving together.
- Roblox layered clothing needs cages, the fitting meshes of Roblox (the inner hugs the body, the outer hugs the clothing): `<Name>_InnerCage` + `<Name>_OuterCage`, built from Roblox's template cages (same vert order/UVs). Other engines (UE Mutable/Unity) blend shape keys or use body-hiding masks. Same principle.

## Gotchas
- A new morph key must start at value 0. In Blender 5.2 `shape_key_add()` creates it at 1.0 (measured), so set `.value = 0` when authoring morphs from Python and read it back.
- Surface Deform for **morphs only**: if left live together with an Armature modifier, the pose is applied twice. `--morphs` removes it after baking the keys.
- Cloth sims need the body's collision mesh at a modest resolution. Decimate a proxy for the collision if the body is > 50k verts.
- Run `blender-asset-qa` on the final garment (z-fighting with the body, floating parts, normals) and check its tris against `blender-game-optimization` budgets.

## Finish
In a live session, save with `--save out.blend` on the last `garment.py` run (or `save_mainfile`). Headless, every run already saved. For an engine, export the body copy (covered faces deleted) and each garment with `blender-export-pipelines`, and check its re-import: same vertex groups, the Armature, and the shape keys from `--morphs`. Report the saved path, each garment with `poke_verts` and `poke_max_m` per stress pose, the hidden groups and the exported files.
