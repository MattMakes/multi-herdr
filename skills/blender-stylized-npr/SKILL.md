---
name: blender-stylized-npr
description: Stylized / NPR looks in Blender 5.2 - toon and cel shading (bands, shadow tint, rim, hard specular), anime faces with custom normals, inverted-hull outlines with smoothed outline normals for game engines, Line Art and Freestyle lines, Grease Pencil drawing, unlit export. Use for anime, cartoon, comic, cel-shaded or outlined styles.
license: MIT
metadata:
  author: blender-agent-skills
  version: "1.2.0"
---

# Stylized / NPR (non-photorealistic rendering)

**Goal:** give the named meshes a flat, graphic toon look (2 or 3 shading bands, tinted shadows, optional rim and specular, outlines) that matches the reference style, holds up in the target (a Blender render or a game engine) and can be removed again.

**Settle first:** the reference style and the target. They come from whoever gave you the task. If one is missing, ask that person once, with your recommendation. With nobody to ask, record the question in your result and continue with `--lighting key` and a hull outline, which work in renders and in engines. The target fixes 2 choices: `--lighting key` is the mode that matches engine toon shaders (`scene` is EEVEE-only), and Line Art and Freestyle work only in renders.

**You decide:** band count, shadow tint, rim, specular, line weight and which outline methods to combine. Every number below is a starting point with its reason. Change it when a test render reads better against the reference, and say what you changed and why.

`blender-core` owns how a script runs (headless runner, live session, the `@@JSON@@` result line). Base colors come from `blender-pbr-materials`/`blender-texturing`. This skill replaces how they're lit.

## Steps
1. Prepare the targets. Apply scale, because the Solidify thickness of the outline is in object space. Check: scale is (1, 1, 1), and every target has a material with a Principled BSDF.
2. If a restore may be asked for, render a "before" still now (command in Verify). Check: the PNG exists.
3. Run `toon_setup.py` (next section). Check: one `@@JSON@@` line with `"ok":true`.
4. Read the whole JSON, `warning` as well as `ok`. Check: `materials` lists every target material, `view_transform` is `Standard`, `saved` is there if you passed `--save`, and there is no `warning` (or you fixed its cause, see "When it does not work").
5. Render a still and go through the Verify list. Tune the flags and repeat steps 3-5 until it passes.
6. Only when a restore is asked for: run with `--remove`, delete the sun `NPR_Key` if step 3 created it, render, and compare with the "before" still.

**Done when** every line of Verify passes and the .blend is saved. **Blocked:** if the same check still fails after 2 fixes, stop. Report the command, the JSON line and the render to whoever gave you the task, with what you tried.

## One call each
Full form: `blender -b f.blend -P scripts/toon_setup.py -- <flags> --save out.blend`, or the `blender-core` runner. In background mode nothing persists without `--save`. The lines below show the flags only.
```
--objects Hero Sword --bands 2 --rim 0.4 --outline 0.004
--objects Hero --bands 3 --spec 0.3 --smooth-normals      # + engine outline data
--objects Hero --lighting scene                           # EEVEE: all lights + cast shadows
--line-art --outline 0                                    # toon on ALL targets + scene-wide Line Art, no hull
--objects Hero Sword --remove --line-art                  # restore (leaves a created NPR_Key sun)
```
Without `--objects` the targets are the selected meshes, else every visible mesh. Toon shading and view transform Standard are always applied to the targets, and the hull is on by default (`--outline 0.004`; 0 turns it off). The script has no lines-only mode: for ink lines over an unchanged scene use Freestyle (below).

## toon_setup.py
- Inserts an `NPR_Toon` emission group between each material's Principled base color and the output, and records the original surface link for `--remove`. Re-running updates values in place.
- **`--lighting key`** (default, Cycles + EEVEE): shading = N·L (surface normal dot light direction: how much the surface faces the light) against one sun (`--light`; `NPR_Key` is created if there's none). Drivers follow the sun's rotation, so rotate the sun to art-direct the shadow shape. This is how engine toon shaders work, and the look matches after export.
- **`--lighting scene`**: Shader to RGB on a white diffuse, so every light and cast shadow shapes the bands. **EEVEE only.** Measured: in Cycles, Shader to RGB returns a constant regardless of light (identical render at 0, 3 and 10 W/m² sun).
- Bands: 2 (lit/shadow, classic anime) or 3 (adds a mid band 0.45 above `--threshold`). `--softness` (start 0.02) is the half-width of the band edge, so 0 aliases. `--shadow-tint` multiplies the base color: start cool and saturated (0.6, 0.55, 0.75), not grey/black, because grey shadows read as dirty.
- `--rim` (0–1) adds a lit-side rim, and `--spec` (0–1) a hard highlight disc (Blinn specular; start 0.2–0.4 for hair/metal, 0 for skin).
- Sets **view transform Standard**: AgX/Filmic desaturate and compress flat colors, so the albedo you pick is the pixel you get only under Standard. The original is restored on `--remove`.

## Outlines
Methods combine. In renders: hull for the silhouette plus Line Art for the inner creases and intersections that the hull misses. For engines: hull plus `--smooth-normals`.
| Method | Where it works | Notes |
|---|---|---|
| Inverted hull (`--outline`, m) | Cycles, EEVEE, engines | Solidify outward, flipped normals, outline slot, Backfacing→transparent. Width: start at 2–6 mm on a 1.75 m character. `--outline-group` = vertex group for width (taper toward tips, 0 inside the mouth) |
| `--smooth-normals` | engine outline shaders | `NPR_OutlineNormal` corner color = position-welded normal in tangent space (0.5 + 0.5n). Hard edges/UV splits no longer open gaps. Decode `n = TBN·(c·2−1)` (TBN = tangent, bitangent, normal matrix) |
| Line Art (`--line-art`, Grease Pencil) | renders | contour + crease + intersection from the camera. Needs a scene camera. `--line-radius` (m) |
| Freestyle | renders | `scene.render.use_freestyle = True`, `line_thickness` px. Slowest, most options |
toon_setup.py has no Freestyle flag. Turn it on yourself: `blender -b f.blend --python-expr "import bpy; s=bpy.context.scene; s.render.use_freestyle=True; s.render.line_thickness_mode='ABSOLUTE'; s.render.line_thickness=1.5; s.view_layers[0].use_freestyle=True; bpy.ops.wm.save_mainfile()"`. Check: the reopened file has `render.use_freestyle` and `view_layers[0].use_freestyle` both true.

Known hull limits: lines at intersections and inner creases are missing (use Line Art for those in renders), and hard-edged meshes split the hull. In Blender, merge by distance before the Solidify. In engines, use `--smooth-normals`.

## Anime faces and hair
- Face shadows from real normals look blotchy. Copy smooth **custom normals** from a simple ellipsoid proxy onto the face, so the shadow edge is one clean curve: a Data Transfer modifier, masked by a face vertex group. Its settings as of Blender 5.2: `use_loop_data=True`, `data_types_loops={'CUSTOM_NORMAL'}`, `loop_mapping='POLYINTERP_NEAREST'` (no auto smooth needed since 4.1). If a name fails, check `dir()` of the modifier in the running Blender. Check: the face shadow edge is smooth in a test render. Engines import the custom normals (FBX/glTF export normals).
- For a stylized nose/cheek shadow, many games use an SDF (signed distance field) face shadow texture sampled with the light angle in-engine. Author it as a grayscale threshold map, not in the node tree.
- Hair: a strong `--spec` plus a hand-painted highlight band ("angel ring") in the base color texture.

## Grease Pencil (5.x API)
For ink strokes you place yourself, where no mesh edge gives a line (for example hatching or an expression line). When the line follows the geometry, use Line Art. A stroke is a list of points with a position and a radius in metres. Check: the drawing holds the stroke and point counts you wrote.
```python
gp = bpy.data.grease_pencils.new("Ink"); ob = bpy.data.objects.new("Ink", gp); scene.collection.objects.link(ob)
mat = bpy.data.materials.new("Ink"); bpy.data.materials.create_gpencil_data(mat); gp.materials.append(mat)
drawing = gp.layers.new("Lines").frames.new(1).drawing
drawing.add_strokes([3]); s = drawing.strokes[0]
for i, p in enumerate(s.points): p.position, p.radius = (i * 0.5, 0, 0), 0.01   # radius in m
```
Strokes expose `cyclic`, `material_index`, `fill_id`, `hide_stroke`. Raw attributes: `drawing.attributes` (`position`, `radius`). `GreasePencilv3`/`grease_pencils_v3` are gone (5.0). 5.2 Line Art can emit fill strokes (`fill_strokes`). These names are as of Blender 5.2: if one fails, print `bpy.app.version` and look the type up with `dir()` or in that version's Python API reference.

## To game engines
Node toon shading doesn't export. `blender-export-pipelines` owns the FBX and glTF export settings. Export the base color textures and rebuild the toon ramp in the engine (UE material/post-process, Unity URP toon shader, Godot `ShaderMaterial`), driven by the same sun direction. Ship the hull as a second material slot (apply the modifier), or as `NPR_OutlineNormal` for a shader outline pass.
For flat, unlit assets in glTF, use a **Background** shader, or Light Path *Is Camera Ray* mixing Transparent→Background: both export as `KHR_materials_unlit`. Emission exports as emissive on a black base, not unlit (measured).

## Verify
Render a test still with `blender-rendering` (`render_batch.py -- --preset preview --frames 1`, EEVEE for `--lighting scene`) and open the PNG. Pass:
- the JSON of toon_setup.py lists every target material, and the scene view transform is `Standard`;
- each lit surface shows exactly 2 or 3 flat bands with a soft but not aliased edge;
- shadows carry the tint color, not grey or black;
- the outline is continuous around the silhouette at the chosen width, with no gaps at hard edges;
- after `--remove` (and after deleting a created `NPR_Key`), a second render matches the "before" still.

## When it does not work
- `"ok":false`: read `error`. `objects not found` means a wrong name. `--smooth-normals needs a UV map` means the mesh has none: unwrap it first.
- `warning: no material (skipped)`: the object got no toon shading. Assign a material first (`blender-pbr-materials`), then run again.
- Flat light grey instead of your color, with no warning: the material has no Principled BSDF, so there was no base color to read. Give it one.
- `warning: lighting=scene needs EEVEE`: switch the render engine to EEVEE or use `--lighting key`.
- `warning: Line Art needs a scene camera`: add a camera and run again.
- Only one `warning` is reported per run. Run again after each fix until none is left.
- `--remove` restores materials, slots, modifiers, the outline-normal attribute and the view transform. It leaves the `NPR_Toon` group, the outline material datablock and a sun `NPR_Key` that the script created (`key_light` in the JSON names the sun it used).

## Gotchas
- Bloom and AO fight the flat look. toon_setup.py does not change the world, bloom or AO, and does not add lights: `--rim` is a shader rim, not a light. With `--lighting key` the bands ignore world light. With `--lighting scene`, set it yourself: a dim, uniform world (`world.node_tree.nodes["Background"].inputs["Strength"]`, factory default 1.0), one key light, and maybe 1 rim light. Then render the Verify still again.
- `--lighting scene` bands shift with light energy (luminance 0.3 ≈ threshold 0). Raise/lower `--threshold` instead of the light power.
