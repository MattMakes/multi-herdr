---
name: godot-shader-basics
description: Use when implementing shaders — Godot shader language, visual shaders, common visual recipes, post-processing effects, stencil buffer effects, SMAA antialiasing and the export-time Shader Baker. Fleet additions cover instance uniforms and global uniforms instead of per-object materials, texture arrays, vertex-to-fragment varyings, alpha scissor and alpha hash cutouts for foliage and 3D dissolve, world position from the depth buffer, full-screen spatial quads under reversed-Z, triplanar mapping, fog volume shaders and pipeline warm-up
---

# Shaders in Godot 4.3+

Sections target Godot 4.3+ with no deprecated APIs, unless the heading names a later floor. The fleet references at the end target 4.7.

**Goal:** the requested effect, by the lightest technique that gives it, compiling in a windowed run, without one material per object.

> **Related skills:** **godot-animation-system** for shader-driven effects like hit flash, **godot-optimization** for shader performance considerations, **godot-camera-system** for post-processing camera effects, **godot-2d-essentials** for 2D lighting, pixel-art shaders, and CanvasTexture normal maps, **godot-3d-essentials** for spatial shaders and environment materials, **godot-particles-vfx** for custom particle shaders, **godot-tween-animation** for animating shader parameters at runtime, **godot-export-pipeline** for the export preset that enables the Shader Baker.

---

## Before You Write a Shader

1. Read the engine version (`godot --version`, or `config/features` in `project.godot`) and the renderer (`rendering/renderer/rendering_method` there: `forward_plus`, `mobile` or `gl_compatibility`; absent means Forward+). Use only sections whose version tag the project meets. Under Compatibility, check each reference for its Compatibility note.
2. Pick the lightest row that gives the effect:

| Need | Technique |
|---|---|
| Effect on one object | ShaderMaterial on the node |
| A different value per object | `instance uniform`, one shared material |
| One world value for many materials | `global uniform` |
| Simple full-screen 2D effect | CanvasLayer + ColorRect |
| Built-in 3D post-processing | WorldEnvironment |
| Custom render pass, compute shader | CompositorEffect |

3. You decide the technique and the starting values; the requester decides the look. Who gave you the task is who you ask: ask once with your recommendation; with nobody to ask, record the question in your result and continue.

**Done when** section 13 holds: each "Every shader" item, plus each "Only when the task asks for it" item that the task names.

**Fleet rules** replace any line or recipe below that says otherwise:

- A per-object value is an `instance uniform`, not a material copy (below 4.4: spatial only, not Compatibility; there, copy the material): [per-instance-and-global-uniforms.md](references/per-instance-and-global-uniforms.md), section 1.
- An editor click path is one way to a result. The result in files counts: make it in the editor, in the scene file (`.tscn`) or from script.

## 1. Core Concepts

### Shader Types

| Shader Type | Applied To | Use For |
|---|---|---|
| `canvas_item` | 2D nodes (Sprite2D, Control, etc.) | 2D effects — outlines, dissolve, color swap |
| `spatial` | 3D meshes (MeshInstance3D) | 3D materials — water, terrain, toon shading |
| `particles` | GPUParticles2D/3D | Custom particle behavior |
| `sky` | WorldEnvironment | Procedural sky rendering |
| `fog` | FogVolume | Volumetric fog effects |

### Shader vs ShaderMaterial

```
Shader (.gdshader)        → The code (GLSL-like language)
ShaderMaterial            → Instance of a shader with specific uniform values
CanvasItemMaterial / StandardMaterial3D → Built-in materials (no code needed)
```

Multiple nodes share one Shader and one ShaderMaterial. A value that differs per node (e.g., dissolve progress per enemy) is an `instance uniform`.

### Creating a Shader

In the editor: select a node (e.g., Sprite2D) → Inspector → Material → New ShaderMaterial → Shader → New Shader, then edit the `.gdshader` file. Or create the file directly.

Result: a `.gdshader` file, and a ShaderMaterial assigned to the node (`material` on a 2D node) whose shader is that file.

---

## 2. Godot Shader Language Basics

Godot uses a GLSL ES 3.0-like language with Godot-specific additions.

### Minimal Canvas Item Shader

```glsl
shader_type canvas_item;

void fragment() {
    // COLOR is the output pixel color
    // TEXTURE is the sprite's texture
    // UV is the texture coordinate (0,0 top-left to 1,1 bottom-right)
    vec4 tex = texture(TEXTURE, UV);
    COLOR = tex;
}
```

### Minimal Spatial Shader

```glsl
shader_type spatial;

void fragment() {
    // ALBEDO is the base color (vec3)
    ALBEDO = vec3(0.8, 0.2, 0.2);
}
```

### Built-in Variables (canvas_item)

| Variable | Type | Description |
|---|---|---|
| `UV` | `vec2` | Texture coordinates |
| `COLOR` | `vec4` | Output color (set this in `fragment()`) |
| `TEXTURE` | `sampler2D` | The node's texture |
| `VERTEX` | `vec2` | Vertex position (in `vertex()`) |
| `TIME` | `float`| Elapsed time in seconds |
| `SCREEN_UV`| `vec2` | Screen-space UV (for screen effects) |

> `SCREEN_TEXTURE` was removed in Godot 4.0. To read the screen, declare a uniform: `uniform sampler2D screen_texture : hint_screen_texture, filter_linear_mipmap;`

### Built-in Variables (spatial)

| Variable | Type | Description |
|---|---|---|
| `ALBEDO` | `vec3` | Base surface color |
| `METALLIC` | `float`| Metallic value (0.0–1.0) |
| `ROUGHNESS` | `float`| Roughness value (0.0–1.0) |
| `NORMAL` | `vec3` | Surface normal (for normal mapping) |
| `EMISSION` | `vec3` | Emissive color |
| `ALPHA` | `float`| Transparency (enable in render mode) |
| `VERTEX` | `vec3` | Vertex position (in `vertex()`) |

### Uniforms (Shader Parameters)

Uniforms expose shader values to the Inspector and code.

```glsl
shader_type canvas_item;

uniform float speed : hint_range(0.0, 10.0, 0.1) = 1.0;
uniform vec4 tint_color : source_color = vec4(1.0, 1.0, 1.0, 1.0);
uniform sampler2D noise_texture : filter_linear_mipmap;

void fragment() {
    vec4 tex = texture(TEXTURE, UV);
    COLOR = tex * tint_color;
}
```

### Common Uniform Hints

| Hint | Type | Description |
|---|---|---|
| `hint_range(min, max, step)` | `float/int` | Slider in Inspector |
| `source_color` | `vec4` | Color picker in Inspector |
| `filter_linear_mipmap` | `sampler2D` | Texture filtering mode |
| `repeat_enable` | `sampler2D` | Allow texture tiling |
| `hint_normal` | `sampler2D` | Treat as normal map |

### Setting Uniforms from Code

#### GDScript

```gdscript
var mat: ShaderMaterial = $Sprite2D.material
mat.set_shader_parameter("speed", 2.0)
mat.set_shader_parameter("tint_color", Color.RED)
```

#### C#

```csharp
var mat = GetNode<Sprite2D>("Sprite2D").Material as ShaderMaterial;
mat.SetShaderParameter("speed", 2.0f);
mat.SetShaderParameter("tint_color", Colors.Red);
```

---

## 3. Common 2D Shader Recipes

The canvas_item recipes most projects need: **dissolve** (noise + edge glow), **outline** (sample neighbors, expand alpha), **flash-white** (uniform-driven hit effect), **color swap** (palette shift), **scrolling UV** (water/lava/clouds), **wave distortion**.

> See [references/2d-shader-recipes.md](references/2d-shader-recipes.md) for complete shader code for all six recipes.

The recipes here and in section 4 are starting points: tune colors, widths and speeds to the game's art direction.

---

## 4. Common 3D Shader Recipes

Spatial-shader recipes: **toon/cel shading** (banded NdotL), **rim lighting / Fresnel** (1 - NdotV), **simple water surface** (UV scroll + normal-map blend + Fresnel).

> See [references/3d-shader-recipes.md](references/3d-shader-recipes.md) for the full shader source for each recipe.

---

## 5. Visual Shaders

Visual shaders provide a node-based graph editor — no code required.

### When to Use Visual Shaders

| Use Visual Shaders When | Use Code Shaders When |
|---|---|
| Prototyping effects quickly | Complex math or branching logic |
| Artists need to tweak values | Need precise control over every line |
| Learning shader concepts | Performance-critical shaders |
| Simple effects (color adjust, UV scroll) | Loops or advanced techniques |

### Creating a Visual Shader

Select node → Inspector → Material → New ShaderMaterial → Shader → New VisualShader. Click the shader to open the Visual Shader editor, add nodes from the palette and connect pins; the output nodes are pre-placed.

> Visual shaders compile to the same GPU code as written shaders. There is no performance difference.

> **Godot 4.7+:** Two new spatial `Input` nodes: `in_shadow_pass` (vertex/fragment; the `IN_SHADOW_PASS` built-in, `true` in a shadow mapping pass, to render objects differently in shadow maps) and `specular_amount` (`light()`; the `SPECULAR_AMOUNT` built-in: `2.0` × `light_specular` for OmniLight3D/SpotLight3D, `1.0` for DirectionalLight3D).

---

## 6. Post-Processing Effects

The standard pattern: full-rect `ColorRect` with a canvas_item shader on top of the gameplay canvas. For 3D, use a `WorldEnvironment` Adjustment, Glow, or custom shader. For chained effects, render the world to a `SubViewport` then sample its texture in a final shader pass.

> See [references/post-processing.md](references/post-processing.md) for each setup and the vignette and CRT/scanline shader source.

---

## 7. Compositor Effects (Godot 4.3+)

`CompositorEffect` runs custom render passes within Godot's render pipeline (post-tonemap or pre-tonemap). Use when ColorRect overlays aren't enough: multi-pass effects, depth-aware effects, custom AO/SSR variants.

> See [references/compositor-effects.md](references/compositor-effects.md) for the setup and a skeleton in GDScript and C#.

---

## 8. Render Modes

Render modes go on the first line after `shader_type` and control how the shader interacts with the rendering pipeline.

### Canvas Item Render Modes

```glsl
shader_type canvas_item;
render_mode unshaded;           // Ignore all lighting
render_mode light_only;         // Only visible where lit
render_mode blend_add;          // Additive blending (glow, fire)
render_mode blend_mix;          // Standard alpha blending (default)
render_mode blend_premul_alpha; // Pre-multiplied alpha
```

### Spatial Render Modes

```glsl
shader_type spatial;
render_mode unshaded;              // No lighting calculations
render_mode cull_disabled;         // Render both sides of faces
render_mode depth_draw_always;     // Always write to depth buffer
render_mode specular_toon;         // Toon specular model
render_mode diffuse_toon;          // Toon diffuse model
render_mode blend_add;             // Additive blending
```

---

## 9. Stencil Buffer Effects (Godot 4.5+)

`stencil_mode` in spatial shaders marks pixels in one draw and tests them in a later one: portals, X-ray vision, outline masks, holes in geometry.

> See [references/stencil-buffer.md](references/stencil-buffer.md) for the render modes and an X-ray portal example.

---

## 10. SMAA Antialiasing (Godot 4.5+)

Sub-pixel Morphological Antialiasing (SMAA 1x) is a built-in post-processing AA mode added in Godot 4.5.

Set **Project Settings → Rendering → Anti Aliasing → Quality → Screen Space AA** to **SMAA**. Result: that one project setting in `project.godot`; read its exact key from the editor tooltip or the ProjectSettings class reference. Project-wide: change it only when the task asks.

SMAA can be combined with MSAA (for geometry edge aliasing) or used standalone. It does not require any shader code changes.

> **Starting point:** SMAA over FXAA for desktop projects (sharper text and thin edges, similar cost); SMAA + MSAA 2x for best quality at moderate cost.

---

## 11. Shader Baker — Export-time Pre-compilation (Godot 4.5+)

The Shader Baker pre-compiles the project's shaders at export, so the first draw of a material does not stutter. It is an option of each export preset, and the **godot-export-pipeline** skill owns that edit. Turn it on only when the task asks: [shader-baker.md](references/shader-baker.md) has the steps.

---

## 12. Common Pitfalls

| Symptom | Cause | Fix |
|---|---|---|
| Shader has no visible effect | Material not assigned or shader not saved | Check node's Material property in Inspector |
| Transparent parts render as black | Alpha not handled in shader | Set `COLOR.a = tex.a;` and use appropriate blend mode |
| Uniform doesn't appear in Inspector | Typo in uniform name or wrong type | Re-save the shader; check for compilation errors |
| Texture appears stretched/tiled | Missing `repeat_enable` or wrong UV scale | Add `repeat_enable` hint to sampler2D uniform |
| Shader works in editor but not in game | Screen texture uniform needs backbuffer | Use `hint_screen_texture` on a `sampler2D` uniform (Godot 4.x) |
| Performance drops with many shaders | Each unique shader = draw call break | Share one ShaderMaterial; use `instance uniform` for a per-object value |
| Screen-space UV is wrong | `SCREEN_UV` not available in some contexts | Ensure the node is rendered in the correct viewport |
| Visual shader node missing | Node was renamed or removed in newer Godot version | Check Godot docs for the current node name |

---

## 13. Implementation Checklist

Every shader:

- [ ] Shader type matches the node type (`canvas_item` for 2D, `spatial` for 3D)
- [ ] Uniforms use appropriate hints (`hint_range`, `source_color`, `filter_linear_mipmap`)
- [ ] One effect uses one Shader and one shared ShaderMaterial; a per-object value is an `instance uniform`
- [ ] Post-processing shaders are on a CanvasLayer (2D) or WorldEnvironment (3D), not on game objects
- [ ] `TEXTURE` is sampled in canvas_item shaders (otherwise sprite content is lost)
- [ ] Alpha-transparent shaders set `COLOR.a` correctly and use `blend_mix` render mode
- [ ] Animated shader parameters (dissolve, flash) are driven by Tweens or AnimationPlayer, not `_process`
- [ ] Screen-reading shaders use `hint_screen_texture` on a `sampler2D` uniform (Godot 4.x approach)
- [ ] Complex shaders are profiled with the Godot profiler to check GPU frame time
- [ ] Each changed shader compiles: run a scene that uses it with a window, for example `godot --path . res://scene.tscn --quit-after 120`, and confirm the output has no `SHADER ERROR` line. Do not use `--headless` for this check: headless Godot uses a dummy renderer and compiles no shader
- [ ] The result matches the request: look at it once (a screenshot or a frame) after it compiles

Only when the task asks for it:

- [ ] Stencil effects use two-pass materials (write pass first, read pass second) with correct render priority (Godot 4.5+)
- [ ] SMAA is set as the screen-space AA mode (section 10, Godot 4.5+)
- [ ] Shader Baker is enabled in the release export presets (section 11, Godot 4.5+)

When blocked:

- No window, GPU or `godot` on PATH: put "shader not compiled" and the reason in your result, and do not call the task verified.
- No scene uses the shader: make a minimal scene that does.
- `SHADER ERROR` remains after 3 fix attempts: stop, and report the error line and what you tried to whoever gave you the task.

## Version notes

If a shader breaks after an engine upgrade, check this list and the new version's migration guide.

- **4.7:** the `LinearToSRGB` visual shader node no longer clamps to `[0.0, 1.0]` under Forward+ or Mobile. Add a `Clamp` node for the old result. See the [4.7 migration guide](https://docs.godotengine.org/en/latest/tutorials/migrating/upgrading_to_godot_4.7.html).
- **4.7:** `textureQueryLod()` outside `fragment()` is a compile error. Move the call into `fragment()`. See [GH-118962](https://github.com/godotengine/godot/pull/118962).

## Fleet additions

- [references/per-instance-and-global-uniforms.md](references/per-instance-and-global-uniforms.md): `instance uniform`, `global uniform`, `sampler2DArray` skins, varyings, shader writing rules.
- [references/cutout-depth-and-world-space.md](references/cutout-depth-and-world-space.md): alpha scissor and hash cutouts, depth-to-world reconstruction, reversed-Z full-screen quad, triplanar, `shader_type fog`, warm-up.
