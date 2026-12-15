# Subemitters

Reference for `skills/godot-particles-vfx/SKILL.md` — trigger modes, scene setup, limitations. **GDScript + C# parity** (v1.6.0).

> ← Back to [SKILL.md](../SKILL.md)

---
## 6. Subemitters

Subemitters are child particle systems that spawn in response to parent particle events.

### Trigger Modes

`ParticleProcessMaterial.sub_emitter_mode` takes 1 of these values:

| Mode (constant)                  | Spawns When                           | Key Property                       |
|----------------------------------|---------------------------------------|------------------------------------|
| `SUB_EMITTER_CONSTANT`           | At regular intervals per particle     | `sub_emitter_frequency` (per second) |
| `SUB_EMITTER_AT_START` (4.4+)    | When a parent particle spawns         | `sub_emitter_amount_at_start`      |
| `SUB_EMITTER_AT_END`             | When a parent particle dies           | `sub_emitter_amount_at_end`        |
| `SUB_EMITTER_AT_COLLISION`       | When a particle hits a collision node | `sub_emitter_amount_at_collision`  |

There is no manual mode in the material. To spawn sub-particles from your own condition, write a particle process shader that calls `emit_subparticle()`: see [particle-shaders-and-scale.md](particle-shaders-and-scale.md).

### Setup

1. Create two GPUParticles3D nodes in the same scene
2. On the parent GPUParticles3D node → **Sub Emitter** → assign the child system (the `sub_emitter` NodePath is a property of the particles node, not of the material)
3. On the parent's ParticleProcessMaterial → Sub Emitter → set the **Mode** and amount/frequency

```gdscript
# Parent material setup
var parent_mat := ParticleProcessMaterial.new()
parent_mat.sub_emitter_mode = ParticleProcessMaterial.SUB_EMITTER_AT_END
parent_mat.sub_emitter_amount_at_end = 8
parent_mat.sub_emitter_keep_velocity = true

# Assign child particle system as sub-emitter
$ParentParticles.process_material = parent_mat
$ParentParticles.sub_emitter = $ParentParticles.get_path_to($ChildParticles)
```

```csharp
public partial class Explosion : GpuParticles3D
{
    [Export] public GpuParticles3D ChildParticles { get; set; }

    public override void _Ready()
    {
        var parentMat = new ParticleProcessMaterial
        {
            SubEmitterMode = ParticleProcessMaterial.SubEmitterModeEnum.AtEnd,
            SubEmitterAmountAtEnd = 8,
            SubEmitterKeepVelocity = true,
        };
        ProcessMaterial = parentMat;
        SubEmitter = GetPathTo(ChildParticles);
    }
}
```

> Most projects configure subemitters in the Inspector (assign the child node to the **Sub Emitter** property of the parent `GPUParticles3D`). The C# code above is only needed when building particle effects programmatically.

### Limitations

- Child particle **amount** caps the total active sub-emitter particles
- `explosiveness` has no effect on subemitters
- A system cannot be its own subemitter
- Subemitters can chain (sub-sub-emitters) but watch performance

---

