---
name: blender-character-rigging
description: Character rigging in Blender 5.2 - Rigify metarig fit/generate, bone naming/roll/collections, DEF/MCH/control layers, IK/FK, robust skinning (heat + proxy fallback), weight-painting rules, correctives, engine game skeletons (Unity, Unreal, Roblox R15), rig validation and deformation stress tests. Use for armature, skinning or weights tasks.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Character Rigging

**Goal**: take a prepared character mesh to a Rigify control rig, a skin that deforms cleanly in the stress poses, and an engine skeleton that passes `rig_check.py` for the target engine.

Faces and shape keys are in `blender-facial-shapekeys`, animation in `blender-animation`. For a hand-built armature without Rigify, see `blender-rigging`.

**Partial tasks** enter the pipeline here: weights only on an existing rig = steps 5, 6 and 8. Engine skeleton only = steps 7 and 8. Non-human = another `--add` type (the list is in the `rigify_build.py` header), same steps; some stress poses may not apply (`missing_roles`, step 6). **Roblox R15** does not come from Rigify: skip steps 2-4 and 7, build the fixed R15 skeleton (Engine skeleton specifics), then run steps 5, 6 and 8 on that armature.

## Done when
- `rig_check.py` returns `pass: true` with `errors` empty. `ok: true` only means that the script ran.
- Each remaining warning is fixed, or named in your report with its reason. The warning "deform bones have constraints" on `GAME_RIG_*` is expected until the animation is baked (step 7).
- The stress frames show no collapsing elbow, candy-wrapped forearm, sunken shoulder or hip crease, and `missing_roles` is empty or explained.
- `QA_Stress` is cleared and the .blend is saved.

## Pipeline (scripts chain; each returns JSON)
How to run a script is in `blender-core` (Execute). Each step works on what the step before left in the scene. Live (a blender-mcp session: import the script and call `run()`), the scene stays open between steps. Headless (`blender -b in.blend -P script.py -- args`), nothing is kept unless you pass `--save out.blend`, and the next step opens that file. `look` is the viewport-screenshot tool of the live session; headless, render the frames (`blender-core`, Verify). A result with `ok: false` carries the `error`: fix it before the next step.
1. **Prepare the mesh**: scale applied, facing **-Y**, feet at Z=0, centered on X=0, symmetric, in T- or A-pose (A-pose 30–45° deforms shoulders better). Run `blender-asset-qa` first.
2. **Metarig**: `scripts/rigify_build.py -- --add basic_human --fit Body` (`human` adds a full face rig; for games use `--no-face` + shape keys).
3. **Place the joints** (the fit only scales). This is the judgement step: where each joint goes is yours to decide against the mesh. Joints sit at the **pivot of rotation** (inside the volume, not on the surface). The elbow and knee need a slight bend toward their natural direction (elbow back, knee forward) so the IK solves the right way. Means: in Edit mode, move the `head`/`tail` of the `META_Body` edit bones on one side (by script against mesh landmarks, or by hand in a live session), then `bpy.ops.armature.symmetrize()`, and confirm that your edited side was the one copied. Check before step 4 with `look` (`shading="xray"`), front and side: each joint inside the mesh at its pivot, elbows and knees bent the right way, left and right mirrored, no bone outside the silhouette. A joint moved later means generate again, then bind again, and weights made by hand are lost.
4. **Generate**: `--metarig META_Body --generate` gives `RIG_Body` (control rig: FK/IK, IK/FK snapping, tweak bones, bone collections).
5. **Skin**: `scripts/bind_mesh.py -- --armature RIG_Body --meshes Body`. It uses heat weights and switches to the voxel-proxy transfer by itself only when heat leaves a large share of the vertices unweighted (non-manifold, kitbashed or AI meshes), then cleans, limits the influences and normalizes (`--limit`, `--clean`; the script owns the defaults and the threshold). A few unweighted vertices do not trigger the switch, so always read `unweighted_verts` per mesh in the result and get it to 0: re-run with `--method proxy`, or weight the rest by script (step 6). Other methods: `--method envelope` (bone envelopes, for simple mechanical parts) and `--method empty` (empty vertex groups named after the deform bones, for weights you write yourself).
6. **Stress test**: `scripts/stress_poses.py -- --armature RIG_Body`, then `look(mode="frames", frames=[1,10,20,30,40,50])`. Read `missing_roles` in the result: a role that was not found is a pose that was not applied, so that joint is not tested. Look for collapsing elbows, candy-wrapped forearms, a sunken shoulder or a hip crease. Fix loop, one round: (a) change the weights by the rules below. Without a live session, do it by script: `vertex_group_smooth`, `object.data_transfer` from a good mesh, or weights written straight into the vertex groups; (b) clean with `scripts/rig_check.py -- --armature RIG_Body --fix` (only its skin results matter here); (c) run `stress_poses.py` again and look again. Stop when the defects are gone. 3 rounds is the starting limit: after that, add a corrective (below) or report what remains (When blocked). When the review is done, remove the `QA_Stress` action with `scripts/stress_poses.py -- --armature RIG_Body --clear`, so it is not exported.
7. **Engine skeleton**: `rigify_build.py -- --rig RIG_Body --game-skeleton` gives `GAME_RIG_Body` = `root` + DEF bones in a clean hierarchy, with `DEF-` stripped, constrained to the control rig and with the meshes re-targeted. Animate with the control rig, then bake to the game skeleton and export it (`blender-animation` → `blender-export-pipelines`).
8. **Validate**: `scripts/rig_check.py -- --armature GAME_RIG_Body --profile unity|unreal [--fix]` (Roblox: `--profile roblox` on your R15 armature). `--fix` changes weights only: it removes near-zero weights, limits the influences per vertex (`--limit`), normalizes, and removes vertex groups that have no bone. Bone errors you fix yourself. Run it again until Done when holds.

## When blocked
Whoever gave you the task is who you ask: ask once, with your recommendation. With nobody to ask, record the question in your result and continue.
- A mesh that fails the step 1 conditions, or that `blender-asset-qa` rejects, goes back to modeling. Do not rig it as it is.
- A failed generate (step 4): read Rigify's own messages in the Blender output, compare the metarig with a fresh `--add` one (bones, connections, rig types), restore what differs and generate again. After 2 failed tries, report the message.
- A defect that survives the fix loop: report it with the frame number and a screenshot. Never hide it by removing the pose.

## Bone rules
- **Layers of a production rig**: `DEF` (deforming, the only ones exported), `ORG` (original metarig copy), `MCH` (mechanism helpers), controls (what animators touch). Never weight to control/MCH bones.
- **Naming**: `.L`/`.R` suffixes (mirror tools, Rigify and `rig_check` depend on them). Unique, ASCII. Group bones in bone collections (`arm.collections.new("FK")`, `bcoll.assign(bone)`).
- **Roll**: consistent local axes. Y points down the bone; recalc with `armature.calculate_roll(type="GLOBAL_POS_Z")` for limbs, or per chain. Mirrored bones must have mirrored roll (`rig_check` flags this).
- **Chains**: connected parent→child for limbs. Spine 3–5 bones, neck 1–2. Twist bones on the forearm and upper arm (Rigify's `.001` segments) prevent candy-wrapping.
- The root bone sits at the origin, Y-forward, carries no weights, and is used for root motion.
- **Scale**: armature object scale 1, rotation 0. Apply before skinning. Non-uniform bone scale animation breaks engines.

## Weight painting rules (what pros check)
- ≤ 4 influences per vertex (mobile/Roblox), ≤ 8 on PC if the engine supports it. Always normalized. Weights below 0.01 removed.
- **Smooth falloff across joints**: a 50/50 blend at the joint line, fading over ~1–2 edge loops. A hard 1/0 cut shows a crease; too wide gives rubbery limbs.
- **Elbows/knees**: weight the outer side to the upper bone longer so the joint keeps volume. Add a helper/corrective bone or corrective shape for sharp bends.
- **Shoulders**: blend the clavicle, upper arm and spine. Test arms raised above the head (stress frame 10).
- **Hips**: the thigh-pelvis blend in front stays tight (crease) and soft at the back (glutes).
- **Head/neck**: rigid head (100% head bone above the jawline), smooth neck blend. Props (helmets, armor plates) get 100% weight to a single bone, so they stay rigid with no stretching.
- **Mirror**: paint one side, then `object.vertex_group_mirror(all_groups=True, flip_group_names=True, use_topology=False)`, or work with X-mirror on.
- **Tools**: by script, Smooth (`vertex_group_smooth`), Levels, and `object.data_transfer` from a good mesh (clothing gets its weights from the body). The brushes (Weight Paint mode with auto-normalize on, the gradient tool) need a person at a live session.

## Correctives (beyond weights)
Corrective shape keys driven by bone rotation fix elbows, knees and shoulders in hero rigs. Sculpt the fix in the posed state (`modifier_apply_as_shapekey` or the Corrective Shape Keys add-on approach), then drive the key value from the bone's local rotation (driver `TRANSFORMS` var `ROT_X` in `LOCAL_SPACE`, mapped from 0 at rest to 1 at full bend). Games: correctives export as blendshapes. Drive them in the engine (UE Pose Driver / Unity script) or bake them into the animation.

## Engine skeleton specifics
- **Unity Humanoid**: Hips → Spine → Chest → Neck → Head, plus limbs. The game skeleton maps automatically (`rig_check --profile unity` shows the mapping). T-pose bind pose recommended.
- **Unreal**: retarget to the UE5 Mannequin with IK Retargeter. Matching names (`pelvis`, `spine_01`, `thigh_l`...) speeds up chain mapping (`--profile unreal` lists the gaps). No leaf bones.
- **Roblox R15**: a fixed hierarchy and names (`LowerTorso`, `UpperTorso`, `LeftUpperArm`...), `Root > HumanoidRootNode > LowerTorso`, no weights on Root, ≤ 4 influences. Build it manually or from Roblox's Blender template rather than Rigify. Details are in `blender-export-pipelines/references/roblox.md`.

## Gotchas
- `rigify_generate` needs the metarig **selected and active** (`temp_override` isn't enough). The scripts handle this.
- "Bone Heat Weighting: failed to find solution" comes from non-manifold, intersecting parts or tiny scale. `bind_mesh.py` falls back to proxy. Fix the scale first.
- Meshes parented with "Keep Transform" but with unapplied scale get a double transform. Apply the scale before parenting.
- Modifier order: Armature should come **after** shape-key-like deforms and **before** Subdivision/Corrective Smooth (Corrective Smooth after Armature reduces collapsing).
- Code written for an older Blender: bone layers are bone collections now, and since 5.0 `bone.select` is gone (use `pose_bone.select` or `edit_bone.select`; `bone.hide` affects edit bones too). Check your version with `blender --version` and the table in `blender-core/references/api-changes-5x.md`.
