---
name: blender-facial-shapekeys
description: Facial rigs and shape keys in Blender 5.2 - ARKit 52 blendshapes, visemes for lip-sync, sculpting expressions, splitting symmetric shapes into Left/Right, mirroring, corrective and combination shapes, drivers and control rigs, bone+blendshape hybrids, export to engines (Unity, Unreal, Roblox dynamic heads, VRM/web). Use for faces, expressions, lip-sync, or any shape-key work.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Facial Rig & Shape Keys

Goal: the head mesh carries the full, exactly named key set the target reads (ARKit 52, the 15 visemes, or both), every key is sculpted, extremes and combinations look right, and the keys survive export with the same count and names.

Read `blender-core` first: it defines the two ways to run anything here, live (a running Blender reached over its MCP server, where you can also look at the viewport) and headless (`blender -b` from a shell). The body rig is in `blender-character-rigging`.

Done when:
- `--report` on the source file: `unsculpted` is empty apart from keys that are neutral on purpose (`viseme_sil` is the silence shape and normally stays equal to Basis), `arkit_missing` is empty for an ARKit set, and `keys` is the expected count (52, 15 or 67, plus the corrective keys you added).
- No key remains that the target does not read (for example the source key of a split). Corrective keys you keep are named in your result.
- The extreme and combination poses of step 7 look right.
- The exported file, imported into an empty scene, reports the same `keys` count and names (step 8). For a Roblox dynamic head: the template check in Engine notes instead.

## Choose the approach
| Approach | Use | Notes |
|---|---|---|
| **Blendshapes (ARKit 52)** | games, VTubers, mocap (iPhone/Live Link Face), web/VRM | the industry interchange set; each shape is sculpted |
| **Bones** (jaw, eyes, lids, brows, lips) | stylized, low memory, mobile | jaw + eyes as bones are almost always right |
| **Hybrid** | most production game heads | jaw/eye/tongue bones + blendshapes for everything soft |
| **Rigify face** (`human` metarig) | film-style keyframe animation inside Blender | 100+ face bones, heavy for engines |

When the task names no approach, take Hybrid for a head that goes to a game engine and Blendshapes for face tracking, VTubing or VRM, and say in your result which you took and why. The bone part of Bones, Hybrid and Rigify face is built with `blender-character-rigging`; the procedure below covers the blendshape part.

## Procedure (blendshapes)
1. The head mesh needs clean loops around the eyes and mouth, with eyes, teeth and tongue as separate objects parented or weighted to bones. If the loops are missing, stop: the mesh goes back through `blender-retopology-uv` before any key is made, because a later topology change destroys every key.
2. `blender -b f.blend -P scripts/shapekeys.py -- --mesh Head --create arkit --save out.blend` (or `--create visemes` for the 15 Oculus visemes) creates empty, correctly named keys. The later steps show only the flags and use the same prefix. Check: `created` in the output.
3. Sculpt each key: see Sculpting the shapes. Symmetric expressions can be sculpted once, then `--split eyeBlink` gives `eyeBlinkLeft/Right` with a soft blend across X=0. Left is the character's left, which is +X. `--falloff` is how far the blend reaches on each side of X=0, in meters; its default 0.02 is a starting value, so change it when the middle of the face shows a seam or one half drags the other side. `--style dot` names the halves `eyeBlink.L/.R` instead. The source key `eyeBlink` stays on the mesh: remove it once the halves look right (step 8 has the call).
4. `--mirror browDownLeft` builds `browDownRight`. It also maps `.L` to `.R` and back. It deletes and rebuilds the target key, so a sculpted `browDownRight` is lost. It mirrors by vertex position and gives a wrong shape without an error on a mesh that is not symmetric on X: look at the result, and on such a mesh fix the symmetry first or sculpt each side by hand.
5. `--report` lists unsculpted keys and the max offset per key. When the mesh holds at least 1 ARKit name, it also lists the missing ARKit names in `arkit_missing`. A viseme-only mesh gets no `arkit_missing`: check that `keys` is 15. Check: the report meets the first two "Done when" lines.
6. Optional: `--drivers FaceCtrl` adds a controller with 0–1 custom properties driving each key, for keyframing in Blender.
7. Check the extremes and **combinations** (jawOpen + mouthSmile, eyeBlink + eyeSquint). In Blender 5.2 the script's keys start at value 1 (measured), so set every value to 0 first. Live: set the key values to 1 and use the MCP `look` tool (`blender-core`). Headless: set the values, then render a contact sheet with `blender-asset-qa`: `blender -b f.blend --python-expr "import bpy; k=bpy.data.objects['Head'].data.shape_keys.key_blocks; [setattr(b,'value',0) for b in k]; k['jawOpen'].value=1; k['mouthSmileLeft'].value=1" -P <blender-asset-qa>/scripts/review_shots.py -- --objects Head --views front three_quarter`, and open the PNG. Fix bad poses with corrective combination keys driven by the product of two keys.
8. Export. First drop the unused keys: a key the target does not read by name, such as the source key of a split, a test key, or a whole set the target does not need. Each key costs memory per vertex (glTF sparse accessors help). Remove a key with `ob = bpy.data.objects["Head"]; ob.shape_key_remove(ob.data.shape_keys.key_blocks["eyeBlink"])`, then run `--report` again: this report is the source report. Export with `blender-export-pipelines` and the target settings in Engine notes. Verify: import the exported file into an empty scene and run `--report` on the imported head. Its `keys` count and key names must match the source report. A Roblox dynamic head follows its entry in Engine notes instead of this step.

Every command takes `--save out.blend` to save the file after the run. Without it, a headless run changes nothing on disk. Every command prints one `@@JSON@@{...}` line: `"ok": true` with the result, or `"ok": false` with an `error` (for example a key or mesh name that does not exist).

When blocked: on `ok: false`, read `error`, fix the cause and run the step again. Stop after 2 failed tries of the same step, or when a mesh fails step 1, or when you cannot author a shape. Then report the step, the command, the `error` text and the keys still open to whoever gave you the task, once, with the fix you recommend. With nobody to ask, write the question into your result and continue with the keys that are not affected.

## Sculpting the shapes
This is the creative part, and the look is yours to decide.
- Goal: each key is one isolated muscle action at its believable maximum for this character at value 1, readable from the front and from three-quarter view, in the character's style. The requester decides the style and the target set; you decide how each shape gets there.
- Reference: what each named shape means comes from the published spec of the set (Apple's ARKit blendshape documentation for the 52 names, the Oculus viseme reference for the 15), not from memory. If you cannot reach it, say so in your result.
- Hard constraints: the Shape key rules below.
- Ways to author: live, sculpt mode on the active key (`use_shape_key_edit_mode`). Headless, write the vertex positions of the key from Python (`kb.data.foreach_set("co", ...)`, as the split code in `scripts/shapekeys.py` does). The script has no command that moves vertices.
- Never ship an empty or placeholder key as sculpted. A shape you cannot author is a blocker (see When blocked).

## Shape key rules
- Shapes are **deltas from Basis**. Never change the Basis topology after creating keys (adding or removing verts destroys every key).
- One action per key. No head or neck movement inside face keys (bones do that). Keep eyelids sliding over the eye surface, not through it (check with `blender-asset-qa` zfighting on lid/eye).
- Range 0–1. `slider_max` can be raised for exaggeration, but engines clamp to 0–1.
- Relative keys (`use_relative=True`, the default) are the only kind that exports.
- Name exactly per spec (case-sensitive): `eyeBlinkLeft`, not `EyeBlink_L`. Engines map by name.
- Keys on meshes with Subdivision: sculpt at level 0, and keep the subdivision modifier **after** the shape keys (they're evaluated first anyway).
- Applying modifiers on a mesh with shape keys fails. Use `modifier_apply_as_shapekey` for deform modifiers, or apply them before creating keys.

## Correctives and combination shapes
- Corrective for a bone pose: sculpt in the posed state, then drive with a `TRANSFORMS` variable (`ROT_X`, `LOCAL_SPACE`, mapped to 0–1).
- Combination: key `jawOpen_mouthSmile` with driver `SCRIPTED` expression `a*b`, from the two key values (`SINGLE_PROP` `key_blocks["jawOpen"].value`). Simple expressions don't need Python auto-run.

## Engine notes
The goal on every target: the engine receives the keys in its own morph format, matched by exact name, with normals that shade correctly. The settings below are the way to get that as this skill was written (Blender 5.2). If a label or option is not there, find its current name in the docs of the project's engine version before you export.
- **Unity**: FBX blendshapes. In the Model importer, set Blend Shape Normals = Calculate (or Import if smoothing was exported). ARKit names map to the AR Foundation face-tracking samples.
- **Unreal**: morph targets ("Import Morph Targets"). Live Link Face / MetaHuman Animator use ARKit names, and the Pose Asset maps the curves. No leaf bones.
- **Roblox dynamic heads**: Roblox reads FACS poses as animation frames on a head rig, not shape keys. Open the official Blender template, map each sculpted ARKit pose to its Roblox FACS pose name and frame (Creator Hub "Dynamic heads" spec), and keep the head at most 4,000 triangles (`blender-asset-qa`; check the limit in the current spec). Verify: the template's pose frames all show the mapped expression.
- **VRM / web (three-vrm, ReadyPlayerMe-style)**: ARKit 52 + visemes as glTF morph targets (`export_morph=True`). Keep the morph-normal export on only if shading needs it (it doubles the size).

## Gotchas
Call names are those of Blender 5.2. If one is missing in the project's Blender, look it up in that version's Python API docs.
- `ob.shape_key_add(from_mix=False)` copies the Basis. `from_mix=True` bakes the current mix (useful for combos, dangerous by accident).
- `shape_key_mirror(use_topology=False)` needs a mesh symmetric on X. Run it on the **active** key (the script handles this).
- Driver variables on shape keys use the Key ID (`ob.data.shape_keys`), not the mesh: `fc = kb.driver_add("value")`.
