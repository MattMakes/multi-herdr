---
name: godot-optimization
description: Use when optimizing Godot games - profiler, draw calls, physics tuning, memory management, and common bottlenecks. Also covers measuring correctly (debug profiling versus release timing, V-Sync and frame caps, Visual Profiler and --gpu-profile, render statistics from Viewport.get_render_info, frame-time percentiles, a repeatable benchmark launch) and scaling to large counts (MultiMesh instancing, RenderingServer canvas items without nodes, direct physics space queries, time-sliced work queues, staggered agent updates, WorkerThreadPool group tasks)
---

# Godot Optimization

**Goal:** make one named scenario of a Godot game (GDScript or C#) meet its frame-time budget: measure, fix the largest measured cost, keep a fix only when the number improves. API names, flags and monitor names are as of Godot 4.7. On another version, check flags with `godot --help` and monitor names in the Debugger; the method does not change.

> **Related skills:** measuring depends on **godot-export-pipeline** (the release export) and **godot-debugging** (headless runs, diagnostics). Also **godot-code-review** (performance review checklist), **godot-physics-system** (collision shapes, layers, body types), **godot-2d-essentials** (2D mesh, particle and draw-order cost), **godot-multithreading** (work off the main thread), **godot-mobile-development** (mobile performance budgets).

---

## Workflow: measure, fix, confirm

**Done when:** the target scenario meets its frame budget on the target hardware, at the percentile the task names (if it names none, you choose one and say which), and the report below is written. Sections 2 to 8 are options to pick from after measuring, not changes to apply everywhere.

1. **Get the target:** platform, FPS, and the scenario that is slow. Check: you can state all three. If one is missing, ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question and your assumption in your result and continue.
2. **Record a baseline:** the scene, the camera path or input script, the window size, and the frame times or monitor values. Check: a second run of the same scenario gives close numbers.
3. **Find the largest cost** in a debug run: CPU or GPU, then which system (section 1, and [references/measuring-performance.md](references/measuring-performance.md) section 3). Check: you can name the function, monitor or render step.
4. **Apply the one fix** from sections 2 to 7 that matches that cost. Check: the diff holds that fix only.
5. **Confirm:** rerun the same scenario and compare. Prove the size of the gain with frame-time percentiles from a release export with V-Sync off and no frame cap (`--disable-vsync --max-fps 0`), several runs before and after. Keep the fix only when the number improves, else revert it.
6. **Repeat from step 3** until the target is met, then stop. Code that was not measured as a cost stays as it is.

**When blocked:**

- Nobody can click through the editor: script the scenario (benchmark scene, measuring-performance.md section 6) and see the headless diagnostics reference in **godot-debugging**.
- No release export or no target hardware: compare before and after in the same build on the same machine, and label the result, for example "debug build, not target hardware". Report a gain you could not measure as "not measured", never as a result.
- 2 different fixes for the same cost both fail, or the target is still missed and no measured cost has a matching fix left: stop and report to whoever gave you the task.

**Report:** scenario, build and hardware, before and after median, 95th and 99th percentile frame time, each fix kept or reverted, and anything not measured.

---

## 1. Using the Profiler

### Frame Time Budget

The entire frame (update, physics, rendering) must complete within the budget. Any single system that consumes the majority of it is a bottleneck.

| Target FPS | Frame budget |
|---|---|
| 120 | 8.3 ms |
| 60 | 16.6 ms |
| 30 | 33.3 ms |

### Reading Profiler Output

Open **Debugger > Profiler**, click **Start**, play through the scenario you want to measure, then click **Stop**.

- **Frame Time** - total wall-clock time for that frame in milliseconds.
- **Self** - time spent inside that function *excluding* callees. This is the primary hotspot indicator. A function with a high Self time is doing expensive work directly.
- **Total** - time including all callees. Useful for identifying expensive subtrees.
- **Calls** - call count per frame. A function called thousands of times per frame (even if each call is cheap) can dominate the frame.
- Click any function name to jump to its source in the script editor.

```gdscript
# Manual micro-benchmark for a specific block
var start := Time.get_ticks_usec()
_run_expensive_operation()
var elapsed := Time.get_ticks_usec() - start
print("_run_expensive_operation: %d µs" % elapsed)
```

**C#:**

```csharp
// Manual micro-benchmark (System.Diagnostics.Stopwatch works too)
long start = (long)Time.GetTicksUsec();
RunExpensiveOperation();
long elapsed = (long)Time.GetTicksUsec() - start;
GD.Print($"RunExpensiveOperation: {elapsed} µs");
```

### Monitors Tab

**Debugger > Monitors** shows real-time engine metrics while the game is running. Click a monitor name to open a live graph. Key monitors to watch:

| Monitor | What to watch for |
|---|---|
| `Time > FPS` | Below target - frame budget overrun |
| `Time > Process` | High - `_process()` callbacks are expensive |
| `Time > Physics Process` | High - `_physics_process()` or physics sim is expensive |
| `Render > Total Draw Calls` | Above ~500 (mobile) or ~2 000 (desktop) - look at batching. A starting point that varies with hardware and renderer: frame time on the target device decides |
| `Render > Video RAM` | Steadily growing - unfreed textures or meshes (memory leak) |
| `Object > Object Count` | Growing across scene reloads - nodes are not being freed |
| `Physics 3D > Active Bodies` | Large count in simple scenes - bodies not sleeping |

```gdscript
# Query any monitor at runtime from code
var fps := Performance.get_monitor(Performance.TIME_FPS)
var draw_calls := Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME)
var video_ram := Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED)
print("FPS: %d | Draw calls: %d | VRAM: %.1f MB" % [fps, draw_calls, video_ram / 1_048_576.0])
```

**C#:**

```csharp
// Query any monitor at runtime from code
double fps = Performance.GetMonitor(Performance.Monitor.TimeFps);
double drawCalls = Performance.GetMonitor(Performance.Monitor.RenderTotalDrawCallsInFrame);
double videoRam = Performance.GetMonitor(Performance.Monitor.RenderVideoMemUsed);
GD.Print($"FPS: {fps:F0} | Draw calls: {drawCalls:F0} | VRAM: {videoRam / 1_048_576.0:F1} MB");
```

---

## 2. Draw Call Optimization

Every distinct mesh, sprite, or canvas item that cannot be batched with its neighbours costs one draw call. Reducing draw calls is one of the highest-leverage optimisations, especially on mobile. Godot 4.7 batches compatible 2D work automatically in every renderer, so keep compatible sprites consecutive and sharing a texture. `CanvasGroup` is a backbuffer-compositing node, not a batcher, and can add cost. Keep unique-material count low, atlas sprites, and cull off-screen work.

> See [references/draw-calls.md](references/draw-calls.md) for the full recipes (automatic 2D batching, instance-uniform materials, texture atlases, `VisibleOnScreenNotifier2D/3D` culling, and 3D mesh LOD with visibility ranges).

---

## 3. Physics Optimization

Physics tuning hinges on minimising broadphase work and avoiding mesh colliders on moving bodies. Trim collision masks to only the layers each body actually needs, replace `ConcavePolygonShape3D` with primitives on anything that moves, and use `Area2D/3D` for continuous enter/exit tracking but a bounded direct query for sparse or on-demand checks, measured at the real entity count.

> See [references/physics-tuning.md](references/physics-tuning.md) for the full recipes (layer/mask bit examples, collision-shape cost table, `Engine.physics_ticks_per_second` tuning, Area-vs-raycast patterns). The bounded direct query recipe (a line-of-sight test through `PhysicsDirectSpaceState`, no RayCast node) is section 3 of [references/scaling-techniques.md](references/scaling-techniques.md).

---

## 4. GDScript Performance

Hot-path GDScript wins come from eliminating per-frame allocations, comparing `StringName` instead of `String`, using typed arrays / `PackedArray`s, and `preload`-ing resources at class scope. The same allocation discipline applies to C# (with `List<T>` in place of typed `Array[T]` and `static readonly StringName` fields).

> See [references/cpu-bottlenecks.md](references/cpu-bottlenecks.md) for the full recipes (cached group queries, reused vector locals, `&"..."` literals, `PackedVector2Array`, static typing, `preload` vs `load`, plus C# parity blocks).

---

## 5. Memory Management

Watch `Performance.MEMORY_STATIC` and `OBJECT_COUNT` across scene reloads - steady growth means leaked references. Resources loaded by path are cached and shared; call `.duplicate()` when you need per-instance mutation. Always prefer `queue_free()` for nodes; `free()` inside a self-emitted signal will crash.

> See [references/memory-management.md](references/memory-management.md) for the full recipes (Performance singleton queries, ResourceLoader cache semantics, `queue_free` vs `free` table, plus the full GDScript and C# **object pool** implementations for bullets/effects/particles).

---

## 6. Common Bottlenecks

| Problem | Diagnosis tool | Fix |
|---|---|---|
| Too many draw calls | Debugger > Monitors `Render > Total Draw Calls`; Viewport > Debug > Draw Calls overlay | Keep compatible 2D items consecutive (section 2); merge meshes for 3D; use texture atlases; reduce unique materials |
| Heavy GDScript in `_process` | Profiler > Self column shows script functions at top | Keep simulation in `_physics_process`; give delay-tolerant work an explicit cadence or budget, scheduled on accumulated `delta`, a `Timer` or a physics-tick count, not on a rendered-frame count; cache queries, avoid per-frame allocations. Moving a loop to C# is a last resort: only when it is still the top measured cost after these fixes, and ask before you switch language |
| Excessive signal connections | Profiler shows signal dispatch overhead; manually audit `get_signal_connection_list()` | Remove redundant connections; prefer polling over per-frame signals for high-frequency data; use `CONNECT_ONE_SHOT` for fire-and-forget |
| Unoptimised TileMap | Profiler shows `TileMap._process` or high draw call count | Split into fewer layers; use a single atlas texture per layer; disable `use_parent_material` if not needed; use `TileMapLayer` (added in Godot 4.3) instead of legacy TileMap |
| Large uncompressed textures | Monitors `Render > Video RAM` is high; check Import dock for texture settings | Enable texture compression (VRAM Compressed) in the Import dock; use mipmaps; halve resolution of assets not viewed up-close |
| Too many active physics bodies | Monitors `Physics 3D > Active Bodies` is high; slow `_physics_process` in Profiler | Enable sleeping on `RigidBody3D` (`can_sleep = true`); lower physics tick rate; replace distant bodies with fake animations; use layers/masks to narrow collision checks; no `ConcavePolygonShape3D` on a moving body |
| String operations in hot paths | Profiler shows `String` allocation functions; high GC pressure | Replace `String` comparisons with `StringName` (`&"..."`); avoid `String` formatting in `_process`; build strings once and cache |
| `instantiate()` in hot paths | Profiler shows `PackedScene.instantiate` with high Self time | Implement object pooling (see `references/memory-management.md`); preload scenes at startup, never `load()` in `_process`; spawn during loading screens rather than during gameplay |

---

## 7. Scaling to Large Counts

Use this when the profiler shows that the cost grows with the number of entities and the fixes above are not enough.

> See [references/scaling-techniques.md](references/scaling-techniques.md) for the recipes (MultiMesh, `RenderingServer` canvas items without nodes, direct ray queries, a time-budgeted job queue, staggered agent updates, worker-thread batch jobs).

---

## 8. Checklist

Check the measurement with this list. "Where to look" is not a list of changes to make: a line there matters only for a cost you measured.

**Measurement**
- [ ] Each fix reran the same scenario before and after (Workflow step 5).
- [ ] Each claimed gain comes from a release export with V-Sync off and no frame cap, reported as frame-time percentiles (median, 95th, 99th) from several runs, not average FPS. A fallback measurement is labelled as one.

**Profiler**
- [ ] The Profiler ran during the most demanding gameplay scenario.
- [ ] Total frame time stays under budget (16.6 ms at 60 fps).
- [ ] A function whose Self time is above about 30% of the frame budget is where to look next (a starting point, not a failure).

**Where to look** (fixes: the named section and the table in section 6)
- [ ] Draw calls: order, atlases, materials, culling, LOD (section 2).
- [ ] Physics: masks, shapes on moving bodies, tick rate, Area or direct query, sleeping (section 3).
- [ ] Script hot paths: allocations, `StringName`, typed arrays and signatures, `preload` (section 4).
- [ ] Memory: stable between scene reloads, `.duplicate()`, `queue_free()`, pools for short-lived objects (section 5).
- [ ] Cost that grows with entity count (section 7).
