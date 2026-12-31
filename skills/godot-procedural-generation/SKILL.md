---
name: godot-procedural-generation
description: Use when implementing procedural generation — noise-based terrain, BSP dungeons, cellular automata caves, wave function collapse, and seeded randomness in Godot 4.3+. Also covers the drunkard's walk, Poisson disk sampling and jittered grids for even prop placement, graph-first dungeon layout with an AStar2D reachability and lock-and-key check, one seed per chunk, chunk data built on WorkerThreadPool and committed on the main thread, saving the seed plus player changes, and height-field mesh terrain with SurfaceTool.
---

# Procedural Generation in Godot 4.3+

**Goal:** content built from a seed that is the same on every run with that seed, always playable (connected, valid spawn), and never freezes the game.

**Done when:** in section 9, every item under "Always" passes, and every item of each group whose technique you used.

Work in this order:

1. Read the project's Godot version (`config/features` in `project.godot`, or `godot --version`) and the design goal of the task. Check: you can state both in one line.
2. Pick the technique from the table below. Check: you can name what it does not guarantee.
3. Build it with one seeded generator (section 1). Check: the same seed twice gives equal output.
4. Validate, and retry on failure ("Validate and retry"). Check: the spawn and the key points are in the reachable set.
5. Tune on several seeds ("Fixed rules and free choices"), then run section 9.

**Versions.** Sections 1 to 5 target Godot 4.3+ with no deprecated APIs and show GDScript first, then C#. The references of sections 6 and 7 are GDScript only, target Godot 4.7, and name the Godot version of each behavior they rely on. On an older engine keep their approach (graph before geometry, one seed per chunk, data on a worker and nodes on the main thread) and adapt the syntax: where a note says "since 4.5" or "since 4.6", or the engine rejects a typed `Dictionary[K, V]`, read the class page in the docs of your version.

> **Related skills:** **godot-2d-essentials** for TileMapLayer usage, **godot-3d-essentials** for 3D terrain meshes, **godot-math-essentials** for vectors and transforms, **godot-optimization** for chunk loading and performance.

---

## Pick by the result you want

| Wanted result | Technique | It guarantees | It does not guarantee |
|---|---|---|---|
| Height map, biomes, 2D terrain | Noise (2) | Seamless values at any coordinate | Reachability |
| Rectangular rooms and corridors | BSP (3) | Grid-aligned rooms | That every floor cell connects: validate |
| Organic caves | Cellular automata (4) | No straight corridors | Connection between cave regions: validate |
| Patterns that obey tile rules | WFC (5) | Adjacency rules hold where it succeeds | Success: it can end in a contradiction |
| Winding tunnels | Drunkard's walk (6) | Every floor cell connects | Room shapes |
| Dungeon with keys, locks, an exit | Graph-first (6) | Reachability and lock order, checked before geometry | The geometry: you place it |
| Even spread of props or spawns | Poisson disk, jittered grid (6) | No clumps | Valid ground: filter after sampling |
| World too big for one frame | Chunks on workers (7) | The same chunk in any load order | Content: use it with a technique above |

Techniques combine: noise for the terrain, Poisson disk for the props, chunks for the size.

## Fixed rules and free choices

**Fixed:** the same seed gives the same result, the spawn and the key points are reachable, generation does not freeze a frame, and saves follow section 7.

**Yours to decide:** which techniques to use and mix, and every parameter. The numbers in this skill (0.45 fill, 5 iterations, frequency 0.02, 10 to 15 percent extra edges) are starting points for a usable first result, not targets. Generate about 5 seeds, look at each (a screenshot or a text dump of the grid), and adjust against the design goal: does the cave read as a cave, is the dungeon fun to cross. Expose the parameters with `@export` so a designer can keep tuning, and say in your result what you changed and why.

The design goal belongs to whoever gave you the task. If it is missing, ask them once, with your recommendation. With nobody to ask, record the question and the goal you assumed in your result and continue.

---

## 1. Seeded Randomness

Always use seeds for reproducible generation. This enables shareable seeds, replay, and deterministic testing.

Use one generator per level or per chunk and pass it to each generation step, so that steps combine and stay reproducible. The classes of sections 3 to 5 each own a private `rng` to stay short: when you combine them, pass the shared one in. Write tiles in one batch call where the API offers one (see section 6); the per-cell `set_cell()` loops of sections 2 to 4 are kept simple for teaching.

### GDScript

```gdscript
# RandomNumberGenerator — per-instance, seedable
var rng := RandomNumberGenerator.new()

func generate_level(level_seed: int) -> void:
    rng.seed = level_seed

    var width: int = rng.randi_range(20, 40)
    var height: int = rng.randi_range(15, 30)
    var enemy_count: int = rng.randi_range(3, 8)
    var treasure_chance: float = rng.randf_range(0.05, 0.15)
```

Never call the global `randf()`/`randi()`: they are not reproducible. Call `rng.randf()`, `rng.randi()`, `rng.randf_range()` and `rng.randi_range()`.

### C#

```csharp
private RandomNumberGenerator _rng = new();

public void GenerateLevel(ulong levelSeed)
{
    _rng.Seed = levelSeed;

    int width = _rng.RandiRange(20, 40);
    int height = _rng.RandiRange(15, 30);
    int enemyCount = _rng.RandiRange(3, 8);
    float treasureChance = _rng.RandfRange(0.05f, 0.15f);
}
```

> **Tip:** Generate a seed from a string for shareable level codes: `var seed: int = "MyLevel".hash()`

---

## 2. Noise-Based Generation (FastNoiseLite)

`FastNoiseLite` for height maps, biome distribution, 2D terrain. Key params: `noise_type` (Perlin / Simplex / Cellular / Value), `frequency` (lower = larger features), `seed`. For terrain, sample noise at each tile coord, threshold the value to pick a tile.

> See [references/noise-generation.md](references/noise-generation.md) for the basic noise-map recipe, noise-type reference table, and 2D terrain + TileMapLayer walkthrough.

---

## 3. BSP Dungeon Generation

Binary Space Partitioning recursively splits a rectangle into smaller rectangles, carves a room inside each leaf, connects siblings with corridors. Produces grid-aligned room-based dungeons (think roguelike).

> See [references/bsp-dungeons.md](references/bsp-dungeons.md) for the full recursive partition + room placement + corridor connection algorithm in GDScript + C#.

---

## 4. Cellular Automata (Cave Generation)

Fill a grid with random walls/floors at ~45% density, then iterate "a cell becomes a wall if ≥ 5 of 8 neighbors are walls" 4-5 times. The result is organic cave shapes with no straight corridors.

> See [references/cellular-automata.md](references/cellular-automata.md) for the full GDScript + C# implementation with TileMapLayer integration.

---

## 5. Wave Function Collapse (WFC)

WFC is a constraint solver: given a tile set with adjacency rules, pick the lowest-entropy cell, collapse it to a valid tile, propagate constraints, repeat. Produces tile-rule-respecting output but is non-trivial to implement.

> See [references/wave-function-collapse.md](references/wave-function-collapse.md) for concept overview and a simplified GDScript + C# implementation.

---

## 6. Walks, Even Placement and Graph-First Layout

The drunkard's walk carves tunnels where every floor cell connects. Poisson disk sampling and a jittered grid spread props without clumps. Graph-first layout builds the room graph first, checks reachability and lock-and-key order with `AStar2D`, and places geometry second.

> See [references/placement-and-layout.md](references/placement-and-layout.md) for the GDScript code of each method.

---

## 7. Chunked, Threaded Generation

Give each chunk its own seed from the world seed and the chunk coordinate. Build chunk data on `WorkerThreadPool` and create nodes on the main thread. Save the world seed, the generator version and the player changes, not the world. Build 3D terrain meshes from a height field with `SurfaceTool`.

> See [references/threaded-chunks.md](references/threaded-chunks.md) for the GDScript code and the worker rules.

---

## Validate and retry

No technique above except the drunkard's walk promises a connected level, so check each result before you use it:

1. Collect the floor cells and pick the spawn cell. The spawn must be a floor cell.
2. Flood-fill from the spawn. The spawn, each room center, the exit and each key point must be in the filled set.
3. Floor cells outside the set are unreachable: turn them into wall, or carve a corridor to them and fill again.

The fill is `FloodFill.reachable()` in [references/placement-and-layout.md](references/placement-and-layout.md).

**When a result fails** (a key point is unreachable, WFC leaves a cell without exactly 1 tile, the graph check fails): generate again with a derived seed, `level_seed + attempt`, so the same input seed still gives the same level. Cap the attempts (10 is a starting point). When the cap is reached, use a known-good layout if the task gives one. Otherwise stop and report to whoever gave you the task: the seed, the technique, the parameters and the check that failed.

---

## 8. Common Pitfalls

| Symptom | Cause | Fix |
|---------|-------|-----|
| Same level every time, or one that cannot be repeated | RNG not seeded, or global `randf()` / `randi()` | Set `rng.seed` on a dedicated `RandomNumberGenerator` before generation |
| Noise looks blocky | Frequency too high | Lower `frequency` (try 0.01–0.05) |
| Caves are all wall or all floor | `fill_chance` too extreme or too few iterations | Use fill_chance 0.40–0.50 and 4–6 iterations |
| BSP rooms overlap | Split position too close to edge | Ensure `min_room_size` buffer in split calculation |
| WFC contradiction (no valid tile) | Adjacency rules too restrictive | Retry as in "Validate and retry"; if most seeds fail, add more allowed neighbors or implement backtracking |
| Generation takes too long | Processing entire map in one frame | Use `await get_tree().process_frame` to spread across frames, or build chunk data on worker threads as in [references/threaded-chunks.md](references/threaded-chunks.md) |

---

## 9. Implementation Checklist

**Always**

- [ ] All generation uses a seedable `RandomNumberGenerator`, never global `randf()`/`randi()`. Proof: the same seed twice gives equal output, and 2 different seeds give different output
- [ ] Seeds are stored with save data so levels can be reproduced
- [ ] Large generation is spread across frames or run on a thread. Proof: at the largest map size of the task, the game keeps drawing frames while it generates
- [ ] The player spawn is a floor cell, and the flood fill of "Validate and retry" reaches every key point from it
- [ ] A failed result retries with a derived seed, and the attempts are capped
- [ ] The parameters are exported, and were tuned on several seeds against the design goal
- [ ] Tile coordinates are named in one place, or the tiles are written with terrain autotiling (`set_cells_terrain_connect()`, section 6). The examples hardcode them to stay short

**If you used it**

- [ ] BSP: the room floors are written, not only the corridors, and every room center is in the reachable set
- [ ] Caves: unreached regions are filled or connected
- [ ] WFC: after `collapse()` every cell holds exactly 1 tile
- [ ] Graph-first: the dungeon passes the `AStar2D` check: every room reaches the start, and each key is reachable with its locked door disabled
- [ ] Chunks: each chunk gets its own seed from the world seed and its coordinate, and a test shows that 2 load orders give the same chunk
- [ ] Workers: every `WorkerThreadPool` task is waited on with `wait_for_task_completion()`, also in `_exit_tree()`
- [ ] Saves: they hold the world seed, the generator version and the player changes, and a bumped version keeps or migrates the old generator
