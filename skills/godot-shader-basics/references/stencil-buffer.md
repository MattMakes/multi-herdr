# Stencil Buffer Effects (Godot 4.5+)

Reference for `skills/godot-shader-basics/SKILL.md` — stencil-write/read render modes, X-ray vision portal worked example.

> ← Back to [SKILL.md](../SKILL.md)

---

Principle: mark pixels in one draw, test the mark in a later draw. The draw that writes must come first. This gives portals, X-ray vision through walls, per-object masks and holes in geometry.

As of Godot 4.5 the shading language exposes hardware stencil operations on all backends (Vulkan, D3D12, Metal, GLES3); before 4.5 this needed custom CompositorEffect code.

> **Check the syntax:** the example is not compiled here, and the engine docs call stencil support experimental. Confirm the modes against "Stencil modes" in the spatial shader reference of the project's version, and trust the compile check in SKILL.md section 13 over this page.

### How It Works

The stencil works in two passes:
1. **Write pass** - marks pixels with a reference value using `stencil_mode write`
2. **Read pass** - tests pixels against the written value using `stencil_mode read`. It works only in the transparent pass, so the reading shader must set `ALPHA`

### Key Stencil Modes (spatial shaders only)

`stencil_mode` is its own statement beside `render_mode`: `stencil_mode <modes>, <reference value 0-255>;`

| Mode | Effect |
|------|--------|
| `write` | Writes the reference value to the stencil buffer |
| `write_depth_fail` | Writes it only where the depth test fails |
| `read` | Reads (tests against) the stencil buffer |
| `compare_equal`, `compare_not_equal`, `compare_always`, `compare_less`, ... | Comparison of the reference value with the buffer |

### Example — X-Ray Vision Portal

Pass 1: Mask shader marks where the portal mesh is rendered.

```glsl
// portal_mask.gdshader
shader_type spatial;
render_mode unshaded;
stencil_mode write, 1;

void fragment() {
    // Write stencil value 1 everywhere the portal mesh appears.
    // The portal itself can be invisible — just set ALPHA = 0 if needed.
    ALBEDO = vec3(0.0);
    ALPHA = 0.0;
}
```

Pass 2: X-ray shader only draws where stencil value is 1.

```glsl
// xray_object.gdshader
shader_type spatial;
render_mode unshaded, depth_test_disabled; // drawn through walls
stencil_mode read, compare_equal, 1;

void fragment() {
    // Only visible inside the portal area.
    ALBEDO = vec3(0.2, 0.8, 1.0);
    ALPHA = 1.0; // puts it in the transparent pass, which a stencil read needs
}
```

In your scene, assign `portal_mask.gdshader` to the portal mesh and `xray_object.gdshader` to the character/object you want to see through walls. Render priority controls draw order (portal mask must render before the x-ray pass).

> **When to use:** Use stencil effects for portal/window cutouts, selective object highlights, and masking effects. For a sprite outline without stencils, the neighbor-sampling outline in [2d-shader-recipes.md](2d-shader-recipes.md) is simpler.

C# uses the same shader code and `ShaderMaterial.SetShaderParameter()` API: stencil state is set entirely by `stencil_mode` in the `.gdshader`, not in GDScript/C#.

---

