---
name: godot-ai-navigation
description: Use when implementing AI movement — NavigationAgent2D/3D, steering behaviors, behavior trees, and patrol patterns. Fleet additions cover region enter and travel costs, NavigationLink2D/3D traversal with link_reached, NavigationObstacle avoidance versus mesh carving, unreachable-target handling, stuck detection and recovery, leader-relative formations, server-side avoidance agents, reused query_path objects, procedural bakes from parsed source geometry, async region updates (4.5) and empty AStar paths from a disabled or solid start (4.6).
---

# AI Navigation in Godot 4.3+

Goal: an enemy or NPC reaches its target (a patrol point, the player, a crowd goal) without getting stuck, jittering or waiting forever on a target it cannot reach. Done when every box of section 10 is ticked.

**Before you start**

- Read the project's engine version (`godot --version`, or `config/features` in `project.godot`). Baseline: Godot 4.3. An item marked "(4.x+)" needs that version; below it, use the synchronous form next to it. Two references (`costs-links-obstacles-and-recovery.md`, `server-crowds-and-queries.md`) target 4.7: on an older engine, look up each call in your version's class reference first.
- Use the language the project already uses. The GDScript and C# examples are equivalent; C# uses the same names in PascalCase (`BakeNavigationMesh()`).
- In every version, a bake or a region change reaches the navigation map later. Wait for `map_changed` on `NavigationServer2D` or `NavigationServer3D`, or one physics frame, before you set a target or query a path.

**Terms**

- **Navigation mesh:** the walkable area. **Bake:** compute that mesh from the level geometry.
- **Path:** a route over the mesh. It goes around walls.
- **Avoidance (RVO):** a velocity change each frame that dodges other agents and moving obstacles. It does not go around walls; only the path does.
- **RID:** a handle to a server object that has no node.

**Choose the approach**

| The task has | Use |
|---|---|
| walls or obstacles in the level | navigation mesh + NavigationAgent (sections 1-3) |
| open space, no walls | steering (section 4) |
| a fixed route | patrol (section 5) |
| two or three behaviors | enum states (section 7) |
| many behaviors | behavior tree (section 6), or **godot-limboai** / **godot-beehave** |
| hundreds of units, and the profiler shows agent nodes as the cost | server agents (the reference that section 8 names) |

Build in this order: the region and its bake, then one agent that reaches a fixed point (section 2, "Verify that a path exists"), then the behavior.

> **Related skills:** **godot-state-machine** (AI states), **godot-component-system** (modular AI behaviors), **godot-player-controller** (movement physics), **godot-math-essentials** (steering math), **godot-limboai** (behavior trees and hierarchical state machines with a visual editor), **godot-beehave** (lightweight GDScript behavior trees).

## 1. Navigation Setup

### Scene Structure

```
World (Node2D or Node3D)
└── NavigationRegion2D (or NavigationRegion3D)
    ├── TileMapLayer / StaticBody2D (geometry)
    └── Enemy (CharacterBody2D with NavigationAgent2D child)
```

### NavigationRegion2D / NavigationRegion3D

1. Add a **NavigationRegion2D** (or **NavigationRegion3D**) node to your scene.
2. Assign a **NavigationPolygon** (2D) or **NavigationMesh** (3D) resource to it.
3. Draw the walkable area in the NavigationPolygon editor, or configure the NavigationMesh bounds in 3D.
4. **Bake the mesh at edit time:** select the NavigationRegion node → click **Bake NavigationPolygon** (2D) or **Bake NavigationMesh** (3D) in the toolbar.
5. **Bake at runtime** when the world changes dynamically:

```gdscript
# 2D
$NavigationRegion2D.bake_navigation_polygon()

# 3D
$NavigationRegion3D.bake_navigation_mesh()
```

**No editor window:** steps 3 and 4 need it. Use step 5, and make the walkable outline in code as in "Bake a generated level" of [references/server-crowds-and-queries.md](references/server-crowds-and-queries.md).

### Async Navigation Baking (Godot 4.4+)

A bake on a large map can drop frames. Use a background-thread bake when the mesh is rebuilt at runtime (generated levels, destructible terrain): pass `true` to `bake_navigation_polygon(true)` (2D) or `bake_navigation_mesh(true)` (3D) and connect the region's `bake_finished` signal with `CONNECT_ONE_SHOT`.

> See [references/async-baking.md](references/async-baking.md) for the examples: GDScript for 2D and 3D, C# for 3D.

### Navigation Layers

Navigation layers let you separate walkable areas for different agent types (ground troops, flying units, large enemies).

```gdscript
# Assign layer bits on the NavigationRegion (Inspector or code)
# Layer 1 = ground, Layer 2 = air, Layer 3 = large

# On the NavigationAgent, set matching layers:
$NavigationAgent2D.navigation_layers = 1   # ground only
$NavigationAgent2D.navigation_layers = 2   # air only
$NavigationAgent2D.navigation_layers = 1 | 2  # both (bitwise OR)
```

> **Roads cheaper than mud, jumps and ladders, or moving obstacles:** read [references/costs-links-obstacles-and-recovery.md](references/costs-links-obstacles-and-recovery.md) for region enter and travel costs, NavigationLink2D/3D with `link_reached`, and NavigationObstacle avoidance versus mesh carving.

## 2. NavigationAgent2D Basic Usage

### GDScript

```gdscript
extends CharacterBody2D

@export var speed: float = 120.0

@onready var nav_agent: NavigationAgent2D = $NavigationAgent2D


func _ready() -> void:
	# velocity_computed fires when avoidance calculates a safe velocity
	nav_agent.velocity_computed.connect(_on_velocity_computed)


func _physics_process(delta: float) -> void:
	if nav_agent.is_navigation_finished():
		return

	var next_pos: Vector2 = nav_agent.get_next_path_position()
	var direction: Vector2 = (next_pos - global_position).normalized()
	var desired_velocity: Vector2 = direction * speed

	if nav_agent.avoidance_enabled:
		# Hand desired velocity to the avoidance system; wait for the signal
		nav_agent.velocity = desired_velocity
	else:
		velocity = desired_velocity
		move_and_slide()


func _on_velocity_computed(safe_velocity: Vector2) -> void:
	velocity = safe_velocity
	move_and_slide()


func set_target(target_pos: Vector2) -> void:
	nav_agent.target_position = target_pos
```

**Key NavigationAgent2D properties:**

| Property | Purpose |
|---|---|
| `target_position` | World-space destination |
| `path_desired_distance` | How close to each waypoint counts as reached (default 1) |
| `target_desired_distance` | How close to the final target counts as finished (default 10) |
| `avoidance_enabled` | Enable avoidance (see Terms) |
| `radius` | Agent collision radius for avoidance |
| `time_horizon_agents` | Seconds of avoidance look-ahead (tune to reduce jitter) |

### Verify that a path exists before the agent moves

The agent builds its path on the next physics frame after `target_position` changes. When the target is off the mesh or on an island, the path ends at the closest reachable point and `is_navigation_finished()` turns true there, so a wait for "finished" can loop forever.

1. Set `target_position`, then `await get_tree().physics_frame`.
2. Check `nav_agent.is_target_reachable()`. When it is `false`, skip the target or pick another one; do not start the move.
3. In a test or a debug run, also check that `nav_agent.get_current_navigation_path()` is not empty. An empty path means no mesh, an unbaked mesh or mismatched `navigation_layers`.

> See [references/costs-links-obstacles-and-recovery.md](references/costs-links-obstacles-and-recovery.md#unreachable-targets) for the `target_unreachable` signal example and the softer `get_final_position()` test.

### C#

```csharp
using Godot;

public partial class Enemy2D : CharacterBody2D
{
    [Export] public float Speed { get; set; } = 120f;

    private NavigationAgent2D _navAgent;

    public override void _Ready()
    {
        _navAgent = GetNode<NavigationAgent2D>("NavigationAgent2D");
        _navAgent.VelocityComputed += OnVelocityComputed;
    }

    public override void _PhysicsProcess(double delta)
    {
        if (_navAgent.IsNavigationFinished()) return;

        Vector2 nextPos = _navAgent.GetNextPathPosition();
        Vector2 direction = (nextPos - GlobalPosition).Normalized();
        Vector2 desiredVelocity = direction * Speed;

        if (_navAgent.AvoidanceEnabled)
            _navAgent.Velocity = desiredVelocity;
        else
        {
            Velocity = desiredVelocity;
            MoveAndSlide();
        }
    }

    private void OnVelocityComputed(Vector2 safeVelocity)
    {
        Velocity = safeVelocity;
        MoveAndSlide();
    }

    public void SetTarget(Vector2 targetPos) => _navAgent.TargetPosition = targetPos;
}
```

## 3. NavigationAgent3D Basic Usage

### GDScript

```gdscript
extends CharacterBody3D

@export var speed: float = 4.0
@export var gravity: float = 9.8

@onready var nav_agent: NavigationAgent3D = $NavigationAgent3D


func _ready() -> void:
	nav_agent.velocity_computed.connect(_on_velocity_computed)


func _physics_process(delta: float) -> void:
	if not is_on_floor():
		velocity.y -= gravity * delta

	if nav_agent.is_navigation_finished():
		move_and_slide()
		return

	var next_pos: Vector3 = nav_agent.get_next_path_position()
	var direction: Vector3 = (next_pos - global_position)
	direction.y = 0.0
	direction = direction.normalized()
	var desired_velocity: Vector3 = direction * speed
	desired_velocity.y = velocity.y  # preserve gravity

	if nav_agent.avoidance_enabled:
		nav_agent.velocity = desired_velocity
	else:
		velocity = desired_velocity
		move_and_slide()


func _on_velocity_computed(safe_velocity: Vector3) -> void:
	velocity = safe_velocity
	move_and_slide()


func set_target(target_pos: Vector3) -> void:
	nav_agent.target_position = target_pos
```

### C#

```csharp
using Godot;

public partial class Enemy3D : CharacterBody3D
{
    [Export] public float Speed   { get; set; } = 4f;
    [Export] public float Gravity { get; set; } = 9.8f;

    private NavigationAgent3D _navAgent;

    public override void _Ready()
    {
        _navAgent = GetNode<NavigationAgent3D>("NavigationAgent3D");
        _navAgent.VelocityComputed += OnVelocityComputed;
    }

    public override void _PhysicsProcess(double delta)
    {
        var vel = Velocity;
        if (!IsOnFloor()) vel.Y -= Gravity * (float)delta;

        if (_navAgent.IsNavigationFinished())
        {
            Velocity = vel;
            MoveAndSlide();
            return;
        }

        Vector3 nextPos = _navAgent.GetNextPathPosition();
        var direction = (nextPos - GlobalPosition) with { Y = 0f };
        direction = direction.Normalized();
        vel.X = direction.X * Speed;
        vel.Z = direction.Z * Speed;

        if (_navAgent.AvoidanceEnabled)
            _navAgent.Velocity = vel;
        else
        {
            Velocity = vel;
            MoveAndSlide();
        }
    }

    private void OnVelocityComputed(Vector3 safeVelocity)
    {
        Velocity = safeVelocity;
        MoveAndSlide();
    }

    public void SetTarget(Vector3 targetPos) => _navAgent.TargetPosition = targetPos;
}
```

## 4. Steering Behaviors

Lightweight per-frame calculations (seek, flee, arrive, wander) that produce natural-looking movement without a navigation mesh. Combine them by summing the returned vectors, or pick one and assign it to `velocity` each `_physics_process` tick.

> See [references/steering-behaviors.md](references/steering-behaviors.md) for the GDScript and C# implementations of seek, flee, arrive and wander.

## 5. Patrol Patterns

A `NavigationAgent2D` plus an array of `Marker2D` waypoints and a `Timer` for the pause at each point produces a clean patrol loop. Cycle the index on `wait_timer.timeout`, set `nav_agent.target_position` to the next waypoint, skip a waypoint that fails the reachable check of section 2, and gate movement on `is_navigation_finished()`.

> See [references/patrol-patterns.md](references/patrol-patterns.md) for the full GDScript and C# waypoint-chain patrol with wait-timer pauses and the skip of unreachable waypoints.

> **A patrol point is unreachable, an agent gets stuck, or a group moves in formation:** read [references/costs-links-obstacles-and-recovery.md](references/costs-links-obstacles-and-recovery.md) for unreachable-target handling, stuck detection and recovery, and leader-relative formations.

## 6. Behavior Tree Concept

A behavior tree (BT) is a tree of nodes evaluated every tick. Three core node types:

| Type | Succeeds when | Fails when |
|---|---|---|
| **Sequence** | all children succeed (AND) | any child fails |
| **Selector** | any child succeeds (OR) | all children fail |
| **Action** | the leaf action completes | the leaf reports failure |

Sequences model "do A then B then C". Selectors model "try A, else try B, else try C".

> See [references/behavior-trees.md](references/behavior-trees.md) for a lightweight BT implementation and a worked "chase OR patrol" enemy, in GDScript and C#.

## 7. Chase + Attack Pattern

Combines NavigationAgent2D with a finite state machine (FSM). See the **godot-state-machine** skill for the full FSM infrastructure.

How an enemy notices, chases and gives up sets the feel of the game: you decide it per enemy, unless the requester gave ranges or states. Keep the structure: an escape range larger than the detect range (or the enemy flickers between PATROL and CHASE), a new chase target on a timer and not every frame, movement along the agent's path. The numbers in the reference and the set of states are starting values: tune them, and add states the design needs, for example a search state after the player is lost.

### States

| State | Entry condition | Exit condition |
|---|---|---|
| PATROL | default / player escaped | player enters detect_range |
| CHASE | player in detect_range | player in attack_range OR player escaped |
| ATTACK | player in attack_range | player left attack_range |

> See [references/chase-attack.md](references/chase-attack.md) for the full GDScript and C# implementation, with the retarget timer, the attack cooldown and the hand-off back to patrol.

## 8. Direct Server Queries

Query a path from the server with no agent node. The map must have synced first (see "Before you start"); a query on a map that has not synced returns an empty path.

```gdscript
func query_path_to(target: Vector2) -> PackedVector2Array:
    var map: RID = get_world_2d().get_navigation_map()
    return NavigationServer2D.map_get_path(
        map,
        global_position,
        target,
        true  # optimize path
    )
```

In C#: `NavigationServer2D.MapGetPath(GetWorld2D().GetNavigationMap(), GlobalPosition, target, true)`.

> **Hundreds of units, many path queries per frame, or a generated level to bake:** read [references/server-crowds-and-queries.md](references/server-crowds-and-queries.md) for server-side avoidance agents, reused `query_path` objects, procedural bakes from parsed source geometry, and the version notes for 4.5 to 4.7.

## 9. Common Pitfalls

| Pitfall | Symptom | Fix |
|---|---|---|
| **Navigation mesh not baked** | Agent stands still; no path found | Bake the NavigationPolygon/NavigationMesh before running, or call `bake_navigation_polygon()` at runtime after scene loads |
| **Baked `agent_radius` too large** | Agent can't fit through doorways or narrow corridors; the mesh has no walkable area there | Lower `agent_radius` on the **NavigationPolygon** (2D) or **NavigationMesh** (3D) to the agent's collision radius, then bake again. `NavigationAgent.radius` sets only the avoidance radius and does not change the path |
| **Avoidance jitter** | Agent stutters or oscillates when near other agents | Increase `time_horizon_agents` (try 2–4 s) or slightly lower `max_speed` on the agent |
| **Path recalculation too frequent** | CPU spike each frame; agents lag | Add a `Timer` (0.2–0.5 s) and only set `target_position` when the timer fires, not every physics frame |
| **Wrong navigation layer** | Agent ignores some regions or finds no path | Confirm `navigation_layers` bitmask matches between the NavigationRegion and the NavigationAgent |
| **Target set before NavigationServer is ready** | Path is empty on the first frame | Wait one physics frame (`await get_tree().physics_frame`) or for `NavigationServer2D.map_changed` before the first `target_position` |
| **Gravity ignored in 3D** | Agent floats or sinks into the floor | Always accumulate `velocity.y` from gravity separately; only zero out X/Z from the nav direction |
| **Baking causes frame drop** | Synchronous bake on large maps blocks the main thread | Use async baking: `bake_navigation_mesh(true)` (Godot 4.4+); connect `bake_finished` signal |

## 10. Checklist

Done when every box is ticked. Prove the first two by a run of the scene (a `--headless` run is enough).

- [ ] One physics frame after `target_position` is set, `get_current_navigation_path()` is not empty
- [ ] The agent comes within `target_desired_distance` of a reachable target inside a time limit that you set and state in your result
- [ ] NavigationRegion2D/3D added to the scene with a NavigationPolygon/NavigationMesh resource
- [ ] Navigation mesh baked (edit-time or at runtime before the agent needs a path)
- [ ] `navigation_layers` bitmask matches between NavigationRegion and NavigationAgent
- [ ] `NavigationAgent2D`/`NavigationAgent3D` is a **child** of the enemy node
- [ ] `get_next_path_position()` called each physics frame; the agent moves toward that waypoint, not straight toward `target_position`
- [ ] `velocity_computed` signal connected when `avoidance_enabled` is `true`
- [ ] `is_navigation_finished()` checked before moving to avoid jitter at the destination
- [ ] Path target updated via a throttle timer rather than every frame when following a moving player
- [ ] The baked `agent_radius` of the NavigationPolygon/NavigationMesh is small enough to fit through the narrowest passage in the level
- [ ] A target that can be unreachable is checked with `is_target_reachable()` one physics frame after `target_position` is set, before the agent waits for `is_navigation_finished()`
- [ ] Gravity applied independently of horizontal nav velocity (3D only)
- [ ] Large or dynamic maps use async baking (`bake_navigation_mesh(true)`) to avoid frame drops (Godot 4.4+)

**When blocked:** the path stays empty or the agent does not arrive after you checked the three causes of an empty path (no mesh, mesh not baked, mismatched `navigation_layers`) and applied each matching row of section 9 once. Stop; do not guess a further fix. Tell whoever gave you the task, once: the engine version, the scene, the target, what each check showed, and the fix you recommend. With nobody to ask, record that in your result and continue with the rest of the task.
