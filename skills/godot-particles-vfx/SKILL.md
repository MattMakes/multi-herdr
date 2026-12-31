---
name: godot-particles-vfx
description: Use when implementing particle effects — GPUParticles2D/3D, ParticleProcessMaterial, emission shapes, subemitters, trails, attractors, collision, and common VFX recipes. Fleet additions cover the one-shot lifecycle with restart() and finished, pooled bursts, local versus world coordinates for trails and teleports, visibility AABB and rect capture, distance LOD with visibility ranges, amount versus amount_ratio, shader_type particles process shaders, emit_subparticle on collision, attractor and collider cull masks, and camera-following height-field collision for weather
---

# Particle Systems in Godot 4.3+

**Goal:** an effect that tells the player what happened, fits the game's look, stays cheap, is spawned and freed correctly, and is proved by a capture from a real renderer.

**Done when:** every "Must hold" item of section 11 is true and the result message of section 12 is written.

**Work order:**

1. Write 1 sentence: what the effect must tell the player, and how it should look and feel at game speed. Check: step 5 judges the capture against this sentence.
2. Start from the nearest recipe (section 4) or the Minimal Setup (section 1). Check: the scene runs and particles show.
3. Tune amount, lifetime, speed, color and fade by eye in the running scene. Check: it matches the sentence of step 1.
4. Apply the lifecycle and bounds rules. Check: the "Must hold" list of section 11.
5. Prove it. Check: section 12.

**Who decides:** the requester decides the intent, the art style and any specific sprite. You decide the recipe, numbers, curves and shapes: the numbers in this skill are example values that give a visible result, not targets, so depart from them when the intent needs it and say why in your result. For a decision that is not yours, ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question in your result and continue.

**Versions:** examples run on Godot 4.3+ with no deprecated APIs, unless a heading or line names a newer version (4.4+, 4.7+). Check the project's version first (`godot --version`, or `config/features` in `project.godot`). An API marked newer does not exist on an older engine; the class reference in the project's own editor is the final word on a property name. GDScript is shown first, then C#.

> **Related skills:** **godot-shader-basics** for custom particle shaders, **godot-3d-essentials** for lighting and environment that affect particles, **godot-2d-essentials** for 2D rendering context, **godot-tween-animation** for code-driven VFX timing, **godot-optimization** for particle performance tuning, **godot-visual-verification** for the screenshot or clip that proves an effect looks right, **godot-perf-measure** for measuring what an effect costs per frame.

---

## 1. Core Concepts

### GPU vs CPU Particles

| Node                | Processing | Features                                | Use For                        |
|---------------------|------------|-----------------------------------------|--------------------------------|
| `GPUParticles2D`    | GPU        | Full features, high counts, trails      | Most 2D effects                |
| `GPUParticles3D`    | GPU        | Full features, attractors, collision    | Most 3D effects                |
| `CPUParticles2D`    | CPU        | Simpler, no trails/attractors           | Low-end devices, few particles |
| `CPUParticles3D`    | CPU        | Simpler, no trails/attractors           | Low-end devices, few particles |

**Rule of thumb:** Use GPU particles by default. Switch to CPU particles only for low-end/web targets or when you need CPU-side particle positions (e.g., spawning objects at particle locations).

> You can convert between GPU and CPU particles in the editor: select the node → toolbar → **Convert to CPUParticles2D/3D** (or vice versa).

### Particle System Architecture

```
GPUParticles2D/3D
├── Process Material (ParticleProcessMaterial)   ← physics, emission, color
├── Draw Pass 1 (Mesh)                            ← what each particle looks like
└── (Optional) Draw Pass 2-4                      ← additional meshes
```

### Minimal Setup

1. Add a **GPUParticles2D** (or 3D) node
2. In Inspector → Process Material → **New ParticleProcessMaterial**
3. Set **Amount** (number of particles)
4. Configure emission, direction, velocity, gravity
5. (2D) Set **Texture** for particle appearance
6. (3D) Set **Draw Pass 1** mesh (QuadMesh for billboards, or custom mesh)

---

## 2. Key Node Properties

### GPUParticles2D/3D Properties

| Property          | Type     | Description                                         |
|-------------------|----------|-----------------------------------------------------|
| `emitting`        | `bool`   | Start/stop emission                                 |
| `amount`          | `int`    | Total particles alive at once                       |
| `lifetime`        | `float`  | Seconds each particle lives                         |
| `one_shot`        | `bool`   | Emit once then stop                                 |
| `preprocess`      | `float`  | Simulate this many seconds before first frame       |
| `speed_scale`     | `float`  | Time multiplier for particle physics                |
| `explosiveness`   | `float`  | 0.0 = spread over lifetime, 1.0 = all at once      |
| `fixed_fps`       | `int`    | Lock particle update rate (0 = match render FPS)    |
| `local_coords`    | `bool`   | Particles move with the node (true) or stay in world (false) |
| `draw_order`      | `enum`   | Index, Lifetime, or Reverse Lifetime                |
| `amount_ratio`    | `float`  | Fraction of particles to emit (0.0–1.0)             |

### One-Shot vs Continuous

```gdscript
# Continuous emitter (fire, smoke, ambient dust)
$GPUParticles2D.one_shot = false
$GPUParticles2D.emitting = true

# One-shot burst (explosion, impact splash)
$GPUParticles2D.one_shot = true
$GPUParticles2D.emitting = false  # arm it
# Later, trigger:
$GPUParticles2D.restart()
```

Fire a one-shot with `restart()`, on the first play and on every replay: it clears old particles and sets `emitting` to `true` itself, so do not set `emitting = true` as well. With `one_shot = true` the node emits `finished` when the last particle dies: free or reuse the node from that signal, not from a `Timer` that guesses the length. Burst pools, coordinate space, culling bounds, distance LOD, `amount_ratio` limits and preprocess cost: [references/particle-lifecycle-and-pooling.md](references/particle-lifecycle-and-pooling.md).

---

## 3. ParticleProcessMaterial: Essential Properties

The material drives per-particle behavior: **emission shape** (Point / Sphere / Box / Ring / Points / Directed Points), **direction + spread + initial velocity**, **gravity**, **scale and color over lifetime** (via `scale_curve` / `color_ramp`), **damping**, **radial/tangential acceleration**, and **angular velocity**.

> See [references/process-material-basics.md](references/process-material-basics.md) for the emission-shape table and GDScript + C# snippets for each property group.

### Newer API (Godot 4.7+)

Finer control exists only on newer engines: per-axis random scale and rotation, rotation velocity per axis, local billboard alignment, inherited emitter scale (all in [references/process-material-basics.md](references/process-material-basics.md), "Newer API") and timeline seek ([references/performance-and-pitfalls.md](references/performance-and-pitfalls.md)). On an older project use the uniform `scale_min/max` and `angular_velocity_min/max`.

---

## 4. Common VFX Recipes

The recipes most projects need: **fire** (2D, looped emission with hot-color gradient + scale-down), **explosion burst** (one-shot, high-amount short-lifetime), **dust / footstep puff** (one-shot, rapid alpha fade).

> See [references/vfx-recipes.md](references/vfx-recipes.md) for the GDScript wiring and starting `ParticleProcessMaterial` settings of all three. Its texture path is a placeholder: the reference says what to use.

---

## 5. Trails (Forward+ and Mobile only)

Set `trail_enabled = true` on `GPUParticles2D/3D`. In 3D, put a `RibbonTrailMesh` or `TubeTrailMesh` in Draw Pass 1; the 2D node has no draw pass and takes no trail mesh. Trails are NOT supported in the Compatibility renderer.

> See [references/trails.md](references/trails.md) for the 3D and 2D setup and the trail-mesh-type comparison.

---

## 6. Subemitters

A particle can spawn particles of another system at fixed intervals (`SUB_EMITTER_CONSTANT`), at spawn (`SUB_EMITTER_AT_START`, Godot 4.4+), at death (`SUB_EMITTER_AT_END`) or on collision (`SUB_EMITTER_AT_COLLISION`). Set `ParticleProcessMaterial.sub_emitter_mode` and its amount property, and the `sub_emitter` NodePath on the parent particles node. For any other trigger, a particle process shader calls `emit_subparticle()`: [references/particle-shaders-and-scale.md](references/particle-shaders-and-scale.md), which starts from a converted material, not a blank file.

> See [references/subemitters.md](references/subemitters.md) for trigger modes, scene setup, GDScript and C#, and limitations.

> **Changed in Godot 4.7:** subemitter velocity inheritance was reworked. With `sub_emitter_keep_velocity = true` (default `false`), subemitted particles inherit the parent particle's velocity when they spawn. Subemitter effects authored on earlier versions may look different after upgrading: re-check initial velocity and spread on affected systems.

---

## 7. Attractors & Collision (3D)

`GPUParticlesAttractor*3D` (Box / Sphere / Vector Field) pulls particles toward a region. `GPUParticlesCollision*3D` (Box / Sphere / SDF / HeightField) lets particles bounce off geometry. Both Forward+/Mobile only; no 2D equivalents.

> See [references/attractors-and-collision.md](references/attractors-and-collision.md) for full setup of each attractor and collision type, and [references/particle-shaders-and-scale.md](references/particle-shaders-and-scale.md) for attractor and collider masks and weather collision that follows the camera.

---

## 8. Turbulence

Set `turbulence_enabled = true` on `ParticleProcessMaterial` and tune `turbulence_noise_strength` (start between 0.5 and 2.0), `turbulence_noise_scale` (lower = larger swirls), `turbulence_noise_speed` (animate the noise field). Cheap effect for "alive" smoke, fire, dust.

> See [references/attractors-and-collision.md](references/attractors-and-collision.md), "Turbulence", for the GDScript and C# setup.

---

## 9. Flipbook Animation (2D)

Sprite-sheet animated particles via `ParticleProcessMaterial.AnimSpeedMin/Max` + `CanvasItemMaterial.ParticlesAnimHFrames/VFrames` for the sheet layout. Particles cycle through frames over their lifetime.

> See [references/flipbook-animation.md](references/flipbook-animation.md) for the full setup with GDScript + C#.

---

## 10. Performance and Common Pitfalls

The biggest wins are the obvious ones: keep `amount` at the minimum that reads well, set `fixed_fps = 30` for ambient systems, always set `visibility_rect` on 2D particles, and expose `amount_ratio` as a quality slider.

Most "broken particles" reports are one of twelve known causes: invisible, vanishing, not re-firing, wrong direction, wrong color.

Full performance table, dynamic quality scaling (GDScript + C#), and the symptom/cause/fix table: [references/performance-and-pitfalls.md](references/performance-and-pitfalls.md)

---

## 11. Implementation Checklist

**Must hold** (every effect):

- [ ] `amount` is the minimum that still reads as the effect
- [ ] A burst has `one_shot` on, fires with `restart()`, and is freed or returned to a pool from the `finished` signal, not from a `Timer`
- [ ] `local_coords` is chosen on purpose: `true` for attached effects, `false` for world-space
- [ ] Culling bounds cover the effect at its largest: `visibility_rect` (2D) or `visibility_aabb` (3D)
- [ ] `preprocess` is near one `lifetime` for always-visible ambient effects (fire, smoke, dust); a higher value stalls the first frame
- [ ] Player quality settings scale with `amount_ratio`, and heavy features (turbulence, trails) are off on low-end targets
- [ ] The effect is proved visually (section 12), not only by a headless run

**Look** (you decide per effect, against your sentence from work-order step 1):

- Does `lifetime` match the visual duration, not too short or too long?
- Does a particle end without a visible pop (alpha in `color_ramp` or size in `scale_curve` reaches 0)?
- Does size over lifetime fit the material (sparks and fire shrink, smoke may grow)?
- Does the emission shape match the source (sphere for explosions, box for area effects)?

## 12. Proving an Effect

Headless Godot has no GPU renderer: it simulates no GPU particle and compiles no particle shader. A headless test or parse check proves only that the scripts load. To prove what an effect draws:

1. Follow **godot-visual-verification**: run the scene with a renderer (Forward+, Mobile or Compatibility, the one the game ships with) and capture a screenshot at the moment the effect peaks, or a `--write-movie` clip for a one-shot or a trail.
2. Look at the capture: particles visible, colors and fade as intended, nothing cut off at the edge of `visibility_rect` or the visibility AABB.
3. For a one-shot, trigger it 2 times in the clip. The 2nd burst must play in full.
4. If the cost matters, measure it with **godot-perf-measure**, not with an FPS counter.

Name the renderer and the capture files in your result: the message that says the task is done, sent to whoever gave you the task. Without a capture the effect is not proved: write "proof: not run (needs a GPU renderer)" and say what a person must check.

**When blocked:** if the effect does not show, go through the pitfalls table (section 10) once, then reduce to the Minimal Setup of section 1 and add settings back one at a time. If it still does not show, stop: report what you tried and what you see.
