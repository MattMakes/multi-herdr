# Performance Debugging

Reference for `skills/godot-debugging/SKILL.md` — Profiler reading, Monitors tab usage, draw-call bottleneck identification, physics-tick monitoring.

> ← Back to [SKILL.md](../SKILL.md)

---
## Profiler, Monitors and Draw Calls

### Profiler

Open **Debugger > Profiler**, press **Start** while the game is running, play through the scenario you want to measure, then press **Stop**.

- **Frame Time** column — total time per frame in milliseconds.
- **Self** column — time spent in that function excluding callees; the primary bottleneck indicator.
- **Calls** column — call frequency; a function called thousands of times per frame is a candidate for optimisation.
- Click any function name to jump to its source.

```gdscript
# Profile a specific block manually
var start := Time.get_ticks_usec()
_run_expensive_operation()
var elapsed := Time.get_ticks_usec() - start
print("_run_expensive_operation took: %d µs" % elapsed)
```

```csharp
// Profile a specific block manually
ulong start = Time.GetTicksUsec();
RunExpensiveOperation();
ulong elapsed = Time.GetTicksUsec() - start;
GD.Print($"RunExpensiveOperation took: {elapsed} µs");
```

### Monitors

**Debugger > Monitors** — key metrics to watch:

| Monitor | What to look for |
|---|---|
| `Time > FPS` | Below target (e.g. 60 fps) indicates frame budget overrun |
| `Time > Process` | High value means `_process()` callbacks are expensive |
| `Time > Physics Process` | High value means `_physics_process()` or physics sim is expensive |
| `Render > Total Draw Calls` | Above ~500 on mobile or ~2000 on desktop may need batching (rough starting points: the real budget depends on the target hardware) |
| `Render > Video RAM` | Steadily growing value indicates a memory leak (unfreed textures/meshes) |
| `Object > Object Count` | Growing count across identical scenes indicates nodes are not freed |
| `Physics 3D > Active Bodies` | Large count with simple scenes suggests objects are not sleeping |

The tab also graphs node count, physics collision pairs and audio latency. Click a monitor name to open its graph. The tab needs the editor open; from a terminal, read a monitor with `Performance.get_monitor()`. Monitor names are as seen on Godot 4.x: if a name differs in your editor, look in the same category.

### Identifying Draw Call Bottlenecks

Read the draw-call count in the scene you suspect and in a scene that runs well, and compare. A count that is far higher in the suspect scene points at the bottleneck. Fixes are in **godot-optimization**.

- With the editor: `Render > Total Draw Calls` in the Monitors tab.
- Enable **Rendering > Debug > Draw Calls** in the editor Viewport menu to visualise batching.
- Without the editor: `RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_TOTAL_DRAW_CALLS_IN_FRAME)` or `Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME)` gives the count at runtime; print it in both scenes.

### Physics Tick Monitoring

```gdscript
# Track physics ticks to detect spiral-of-death (physics can't keep up)
var _physics_ticks_this_second := 0
var _second_timer := 0.0

func _physics_process(delta: float) -> void:
    _physics_ticks_this_second += 1

func _process(delta: float) -> void:
    _second_timer += delta
    if _second_timer >= 1.0:
        print("Physics ticks last second: ", _physics_ticks_this_second,
              " (target: ", Engine.physics_ticks_per_second, ")")
        _physics_ticks_this_second = 0
        _second_timer -= 1.0
```

```csharp
// Track physics ticks to detect spiral-of-death
private int _physicsTicksThisSecond = 0;
private double _secondTimer = 0.0;

public override void _PhysicsProcess(double delta)
{
    _physicsTicksThisSecond++;
}

public override void _Process(double delta)
{
    _secondTimer += delta;
    if (_secondTimer >= 1.0)
    {
        GD.Print($"Physics ticks last second: {_physicsTicksThisSecond}" +
                 $" (target: {Engine.PhysicsTicksPerSecond})");
        _physicsTicksThisSecond = 0;
        _secondTimer -= 1.0;
    }
}
```

- If ticks per second fall below `Engine.physics_ticks_per_second`, reduce physics complexity or lower `physics_ticks_per_second` in Project Settings.

---

