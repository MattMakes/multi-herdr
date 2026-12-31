---
name: godot-multiplayer-sync
description: "Use when synchronizing multiplayer state — MultiplayerSynchronizer, interpolation, prediction, and lag compensation. Also covers rollback netcode (input delay, predicted remote inputs, rewind and re-simulate, determinism rules, desync checksums) and interest management (a server-side spatial grid, synchronizer visibility that also controls spawning, hysteresis, measuring bandwidth)"
---

# Multiplayer Synchronization in Godot 4.3+

**Goal:** every peer sees the same game: remote objects move smoothly, the local player responds at once, the server judges hits, bandwidth per peer stays bounded. Build only what the task needs:

| Situation | Build |
|---|---|
| Any networked object | Sections 1-3 (always) |
| The local player feels laggy | Section 4 |
| Hit-scan that the server validates | Section 5 |
| The sync model is not chosen yet | Section 6 |
| 2 to 4 players, a deterministic simulation | [Rollback reference](references/rollback-netcode.md) |
| Bandwidth or server CPU grows with players times objects | Section 7, then the [interest reference](references/interest-management.md) |

**Done when:** every item of section 8 that applies holds, and the run of section 9 shows what it lists.

**Numbers** (20 Hz, 100 ms, 128 ticks, 500 units and the like) are starting values: measure, tune per game, report changes.

**Versions:** written for Godot 4.3+, no deprecated APIs. Only the rollback and interest references record a test run (Godot 4.7.2). Check each class, property and signal name against the class reference in the project's own Godot editor.

**Languages:** GDScript here. C# is in the references (`SyncedPlayer.cs` in interpolation, the visibility filter in bandwidth); rollback and interest are GDScript only.

> **Related skills:** **godot-multiplayer-basics** for ENet setup, RPCs, and authority model, **godot-dedicated-server** for headless export and deployment, **godot-physics-system** for physics interpolation and RigidBody synchronization, **godot-library** for community networking addons such as netfox (rollback, time sync).

## 1. MultiplayerSynchronizer

`MultiplayerSynchronizer` is Godot's built-in node for replicating properties. Add it as a child of the node whose state you share; it sends the configured properties from the **authority** peer to the others.

### Replication Config in the Editor

1. Select the `MultiplayerSynchronizer` node in the scene tree.
2. In the Inspector, open **Replication** and click **Add Property**.
3. Pick the parent node path and property name (e.g. `position`, `velocity`).
4. Set each property's replication mode (never, **Always** or **On Change**) and whether it is also sent at **Spawn**. Labels differ between versions: use the ones your editor shows.
5. Set the two intervals in seconds (table below).

### Key Properties

| Property | Description |
|---|---|
| `replication_interval` | Seconds between sync updates of the `Always` properties. `0` = every network process frame |
| `delta_interval` | Seconds between delta updates of the `On Change` properties. `0` = every network process frame (not off) |
| `public_visibility` | When `true`, updates go to all peers (default) |
| `visibility_filters` | Array of `Callable`s; each returns `true` if a peer should receive updates |

### Delta vs Full Sync

Full sync (all `Always` properties) suits simple objects with few properties. Delta sync (only the `On Change` properties that changed) suits objects with many properties that change infrequently. Use both together: set `replication_interval` for periodic full state and `delta_interval` for frequent change-only bursts.

### Visibility Filters (GDScript)

```gdscript
# Only send updates to peers within 500 units of this object.
func _ready() -> void:
    $MultiplayerSynchronizer.add_visibility_filter(_is_peer_in_range)

func _is_peer_in_range(peer_id: int) -> bool:
    var peer_player := _get_player_node(peer_id)  # Your own lookup: peer id -> player node.
    if peer_player == null:
        return false
    return global_position.distance_to(peer_player.global_position) <= 500.0
```

## 2. Property Synchronization

### What to Sync

Sync the minimal state needed to reconstruct the visual on remote peers. Typical properties:

| Property | Notes |
|---|---|
| `position` | Core transform - sync every frame or use interpolation |
| `velocity` | Helps remote prediction stay ahead of position snaps |
| `health` | Sync reliably on change; delta sync is ideal |
| `animation_state` | Sync on change; use an enum int to save bandwidth |
| `is_crouching` | Low-change boolean; delta sync or RPC on change |

### Synced Player (GDScript)

```gdscript
# synced_player.gd
extends CharacterBody2D

## Sync interval in seconds - exposed so designers can tune per object type.
@export var sync_interval: float = 0.05  # 20 Hz

# These properties are listed in the MultiplayerSynchronizer replication config.
var synced_position: Vector2 = Vector2.ZERO
var synced_velocity: Vector2 = Vector2.ZERO
var synced_health: int = 100  # Your damage code writes it, on the authority only.
var synced_anim: int = 0  # 0 = idle, 1 = run, 2 = jump

@onready var _sync: MultiplayerSynchronizer = $MultiplayerSynchronizer


func _ready() -> void:
    _sync.replication_interval = sync_interval
    # Only the authority (owner) drives movement.
    set_physics_process(is_multiplayer_authority())


func _physics_process(_delta: float) -> void:
    # Authority: write canonical state for replication.
    synced_position = global_position
    synced_velocity = velocity
    synced_anim     = _compute_anim_state()


func _compute_anim_state() -> int:
    if not is_on_floor():
        return 2
    return 1 if velocity.length() > 1.0 else 0
```

The script syncs mirror variables (`synced_*`), not `position` itself, so the receiving side decides how to draw them: on other peers a display node, a sibling of this one (`$"../SyncedPlayer"`), reads them and blends (section 3).

### Synchronizer or RPC

The synchronizer is the default path for state (position, velocity, health, animation). Write an RPC by hand only for inputs, server corrections and one-off events (channel table: bandwidth reference). Never send one value both ways. To quantize a synced value, sync the quantized integer property in place of the float one.

## 3. Interpolation

State arrives at sync intervals (e.g., 30 Hz) but rendering runs at frame rate (60+ Hz), so remote players teleport between states. Principle: draw remote entities in `_process` by blending between received states, with a delay you know, because lag compensation (section 5) subtracts that delay as `interp_delay`.

The reference keeps only the previous and current received state and blends them with `Engine.get_physics_interpolation_fraction()`: no timestamps, no buffer, no set delay. For a set delay (start near 100 ms), buffer timestamped states yourself; this skill has no code for that. Either way, measure the delay your display has and use it as `interp_delay`.

> Display node in GDScript and C#: [references/interpolation.md](references/interpolation.md).

## 4. Client-Side Prediction

For local-player responsiveness: predict movement immediately on client, send input to server, reconcile when server snapshot arrives. If server diverges from client prediction beyond a threshold, snap; otherwise smoothly lerp the correction over 100-200 ms.

> Full pattern in GDScript and C#: [references/client-prediction.md](references/client-prediction.md).

## 5. Lag Compensation

For hit-scan weapons in fast-paced games: when the server validates a hit, it rewinds the world state to the client's view-time (`now - client_rtt/2 - interp_delay`) and tests the hit against that historical state.

> Code sketch in GDScript and C#: [references/lag-compensation.md](references/lag-compensation.md).

## 6. State vs Input Synchronization

| Factor | Sync State | Sync Inputs |
|---|---|---|
| **What is sent** | Current property values (position, health, etc.) | Player input actions each frame |
| **Who simulates** | Authority only; others receive results | All peers run the same simulation |
| **Determinism required** | No | Yes - every peer must produce identical output from the same inputs |
| **Bandwidth** | Higher - full state sent each interval | Lower - small input structs per frame |
| **Responsiveness** | Lower - non-authority peers wait for next sync tick | Higher - local prediction is trivial when deterministic |
| **Complexity** | Lower - no reconciliation loop | Higher - requires deterministic physics, fixed-point math, or lockstep |
| **Best for** | Action games, shooters, most real-time games | Fighting games, RTS, turn-based, simulation games |
| **Lag compensation needed** | Yes, for hit detection | Usually not - all peers are in sync |

**Hybrid approach** (most real-time games): sync inputs for the local player's character (enabling prediction), sync state for all other objects and game events. Whole-game input sync is rollback (rollback reference).

## 7. Bandwidth Optimization

Four levers: **sync only changed properties** (replication-config flag per property), **quantize floats** (Vector3 components in mm not floats: 16-bit cuts bytes by 2x), **distance-based sync rate** (far-away objects sync at 5 Hz, close at 30 Hz), and **channel selection** (reliable for state changes that must arrive, unreliable for position streams that get superseded).

> Each lever in GDScript and C#, plus the channel table: [references/bandwidth-optimization.md](references/bandwidth-optimization.md).

## 8. Implementation Checklist

**Always**

- [ ] `MultiplayerSynchronizer` is a direct child of the node it replicates
- [ ] Only the **authority** peer writes to synced properties; others are read-only
- [ ] `set_multiplayer_authority()` is called at spawn time with the correct peer ID
- [ ] `replication_interval` and `delta_interval` are tuned for the object's update rate
- [ ] Remote visuals blend between received states in `_process`, not `_physics_process`
- [ ] State goes through the synchronizer; an RPC is `unreliable` for a superseded stream, `reliable` for a change that must arrive
- [ ] Server validates all hit detection; clients never self-report kills

**Only if you built it**

- [ ] Prediction: only on the local player's own character; the pending input buffer is bounded (start at ~128 ticks); a reconciliation threshold prevents jitter from micro-corrections
- [ ] Lag compensation: snapshot history is pruned each tick to a bounded window
- [ ] Bandwidth: a quantized property is synced in place of the float position; far-away objects sync at a lower rate
- [ ] Rollback: the simulation follows the determinism rules of the rollback reference; a checksum of a confirmed state is sent every 30 ticks or so, and a mismatch is logged as a desync
- [ ] Interest management: each synchronizer is hidden from peers outside the grid range, with hysteresis

## 9. Verify, Report, Blocked

1. Run one host (or server) and at least 2 clients, with artificial latency and packet loss from a tool the project has (this skill names none).
2. Observe, for what you built:
   - Sections 1-3: remote characters move without teleporting; a change on the authority shows on both clients.
   - Prediction: the local player responds at once, with no jitter on corrections.
   - Lag compensation: the server accepts a shot that was on target on the shooter's screen.
   - Rollback: the checksums stay equal for the whole run.
   - Bandwidth, interest: bytes per second per peer, before and after ("Measure" in the interest reference).
3. If a check fails, fix and rerun, at most 3 times; then report what still fails.

**Report:** what you built, the Godot version, player and object count, latency and loss used, the result of each observation, the numbers you changed. Mark what you did not run "not tested".

**Blocked:** when a precondition is not met (a non-deterministic simulation for rollback, a netcode addon such as netfox already in the project, no way to run 2 clients), do not force the pattern. Ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.
