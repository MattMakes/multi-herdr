# Particle Trails

Reference for `skills/godot-particles-vfx/SKILL.md` — enabling trails (Forward+ / Mobile only), trail mesh types.

> ← Back to [SKILL.md](../SKILL.md)

---
## Trails (Forward+ and Mobile only)

Trails create ribbon or tube shapes that follow each particle's path.

### Setup

```
GPUParticles3D
├── Trail Enabled = true
├── Trail Lifetime = 0.3
├── Process Material (ParticleProcessMaterial)
└── Draw Pass 1 (RibbonTrailMesh or TubeTrailMesh)
```

| Property                 | Description                                     |
|--------------------------|--------------------------------------------------|
| `trail_enabled`          | Turn trails on/off                              |
| `trail_lifetime`         | How long the trail lingers (seconds)            |

**3D:**

1. Set `trail_enabled = true` and `trail_lifetime` on the `GPUParticles3D`.
2. Put a trail mesh in Draw Pass 1 (types below). You create it; it is not generated for you.
3. Enable **Use Particle Trails** on that mesh's material (note at the end).

**2D:** `GPUParticles2D` has no draw pass, so it takes no trail mesh. Set `trail_enabled = true` and `trail_lifetime` on the node. The examples here are 3D only: check the node's other `trail_*` properties in the class reference of the project's editor.

### Trail Mesh Types

For Draw Pass 1 (3D), create a **RibbonTrailMesh** or **TubeTrailMesh**:

| Mesh Type          | Shape                       | Best For               |
|--------------------|-----------------------------|------------------------|
| `RibbonTrailMesh`  | Flat quad strip             | Sword swings, streaks  |
| `TubeTrailMesh`    | Cylindrical                 | Lasers, energy trails  |

```gdscript
var particles := GPUParticles3D.new()
particles.trail_enabled = true
particles.trail_lifetime = 0.3
particles.amount = 20

var trail_mesh := RibbonTrailMesh.new()
trail_mesh.size = 0.2  # trail width
trail_mesh.sections = 4
trail_mesh.section_length = 0.1
particles.draw_pass_1 = trail_mesh
```

```csharp
var particles = new GpuParticles3D();
particles.TrailEnabled = true;
particles.TrailLifetime = 0.3f;
particles.Amount = 20;

var trailMesh = new RibbonTrailMesh();
trailMesh.Size = 0.2f;
trailMesh.Sections = 4;
trailMesh.SectionLength = 0.1f;
particles.DrawPass1 = trailMesh;
```

> **Important:** Trail materials need **Use Particle Trails** enabled in the StandardMaterial3D's Transform section to render correctly.

---

