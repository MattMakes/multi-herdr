---
name: godot-camera-system
description: Use when implementing cameras - smooth follow, screen shake, camera zones, and transitions for 2D and 3D. Also covers frame-rate independent exponential smoothing and zoom, RemoteTransform2D/3D decoupled rigs, multi-target framing, a priority camera director, ray-based 3D occlusion, look_at up-vector safety, first-person head bob and weapon sway, and minimap SubViewports with throttled updates.
---

# Camera Systems in Godot

**Goal:** the player always sees what matters, camera motion is equally smooth at any frame rate, and camera effects (follow, shake, zones, transitions) never overwrite each other.

Written for **Godot 4.7**. On another engine version, check each property and method you use against that version's class reference (the editor's built-in help) before you rely on it. Code is GDScript; C# is given where the source had it.

> **Related skills:** **godot-player-controller** for first-person camera setup, **godot-state-machine** for camera state transitions, **godot-optimization** for camera culling and performance, **godot-physics-system** for physics interpolation and camera smoothing, **godot-2d-essentials** for canvas layers, parallax scrolling, and coordinate conversion, **godot-math-essentials** for smoothstep and lerp-based interpolation, **godot-tween-animation** for camera shake and cinematic transitions, **godot-phantom-camera** for a Cinemachine-style camera addon.

---

## Pick your pattern

Start with the first option of the row. Use the second only when the first does not meet the need.

| Need | Start with | When that is not enough |
|---|---|---|
| 2D follow | built-in smoothing and limits (section 1) | manual follow with look-ahead (section 2); zoom in [follow-rigs-and-framing.md](references/follow-rigs-and-framing.md) |
| Camera spins or jitters with the player | decoupled rig in [follow-rigs-and-framing.md](references/follow-rigs-and-framing.md) | |
| Feedback on a hit or explosion | screen shake (section 3) | |
| Rooms | camera zones (section 4) | |
| 3D third person or orbit | `SpringArm3D` (section 5) | ray occlusion, `look_at` guard in [occlusion-bob-and-minimap.md](references/occlusion-bob-and-minimap.md) |
| First person | **godot-player-controller** | head bob and weapon sway in [occlusion-bob-and-minimap.md](references/occlusion-bob-and-minimap.md) |
| Several players | one camera that frames all targets, in [follow-rigs-and-framing.md](references/follow-rigs-and-framing.md) | split screen (section 7) |
| Cutscene or camera switch | transition (section 6) | priority director in [follow-rigs-and-framing.md](references/follow-rigs-and-framing.md), or the **godot-phantom-camera** addon |
| Minimap | throttled `SubViewport` in [occlusion-bob-and-minimap.md](references/occlusion-bob-and-minimap.md) | |

### One owner per property

A camera node takes one script, and sections 2 and 3 are each a full script. Merge them into one script or split them over separate nodes, whichever the project already does. Either way, each property has one writer:

- follow writes `global_position`
- shake writes `offset` and `rotation` (3D: `h_offset` and `v_offset`), never `position`
- zones write the limits
- one director calls `make_current()`

Why: "Decouple the camera from the body" in follow-rigs-and-framing.md.

### Feel

Every number in the code is a starting point. You choose the values by playing the scene. Whoever gave you the task chooses the intended feel (calm, tight, heavy) and whether an effect exists at all; if the feel was not stated, pick one and name it in your result.

- `follow_speed`: about 5 is soft, 15 is tight.
- `look_ahead_distance`: larger shows more of the path ahead, and moves the view more when the player turns.
- Shake: the offset scales with `trauma^2`, so small amounts stay subtle. The `0.6` in the example is an explosion; a light hit needs less. A higher `decay_rate` ends the shake sooner.
- Shake and head bob make some players sick. Give both a player setting that scales them down to 0.

---

## 1. Camera2D Basics

| Property | Rule |
|---|---|
| `position_smoothing_enabled`, `position_smoothing_speed` | Built-in follow smoothing (speed default `5.0`) |
| `drag_horizontal_enabled`, `drag_vertical_enabled` | Drag zone: the camera moves only when the target leaves the zone |
| `limit_left`, `limit_right`, `limit_top`, `limit_bottom` | `int`, in world pixels, not tiles |
| `zoom` | `Vector2(2, 2)` zooms in 2x, `Vector2(0.5, 0.5)` zooms out |

Set limits to match your tilemap or level bounds so the camera never shows outside the world.

---

## 2. Smooth Follow

A manual follow camera gives more control than the built-in smoothing: you can add look-ahead, offset, and custom easing.

```gdscript
extends Camera2D

## Target node to follow (assign in Inspector or via code)
@export var target: Node2D

## How quickly the camera catches up to the target (higher = snappier)
@export var follow_speed: float = 8.0

## How far ahead the camera leads in the movement direction
@export var look_ahead_distance: float = 80.0

## How quickly the look-ahead offset responds to direction changes
@export var look_ahead_speed: float = 4.0

var _look_ahead_offset: Vector2 = Vector2.ZERO
var _previous_target_pos: Vector2 = Vector2.ZERO

func _ready() -> void:
    # Disable built-in smoothing; this script does it
    position_smoothing_enabled = false
    if target:
        _previous_target_pos = target.global_position
        global_position = target.global_position

func _process(delta: float) -> void:
    if not target:
        return

    # Compute movement direction from last frame
    var move_delta: Vector2 = target.global_position - _previous_target_pos
    _previous_target_pos = target.global_position

    # Smoothly steer look-ahead offset toward movement direction
    var desired_ahead: Vector2 = move_delta.normalized() * look_ahead_distance if move_delta.length() > 0.5 else Vector2.ZERO
    _look_ahead_offset = _look_ahead_offset.lerp(desired_ahead, 1.0 - exp(-look_ahead_speed * delta))

    var desired_pos: Vector2 = target.global_position + _look_ahead_offset
    global_position = global_position.lerp(desired_pos, 1.0 - exp(-follow_speed * delta))
```

> Why this weight, and the C# version: [references/follow-rigs-and-framing.md](references/follow-rigs-and-framing.md).

---

## 3. Screen Shake

A trauma-based system produces more natural-looking shake than a simple sine wave. High trauma = violent shake; trauma decays over time.

```gdscript
class_name ScreenShakeCamera
extends Camera2D

## Maximum pixel offset during maximum trauma
@export var max_offset: Vector2 = Vector2(20.0, 15.0)

## Maximum rotation offset in degrees during maximum trauma
@export var max_roll: float = 3.0

## Rate at which trauma decays per second (0–1 range)
@export var decay_rate: float = 1.5

var _trauma: float = 0.0  # 0.0 = no shake, 1.0 = maximum shake

# Optional: use noise for smooth, organic shake
var _noise: FastNoiseLite
var _noise_time: float = 0.0
@export var use_noise: bool = true
@export var noise_speed: float = 60.0

func _ready() -> void:
    _noise = FastNoiseLite.new()
    _noise.noise_type = FastNoiseLite.TYPE_SIMPLEX
    _noise.seed = randi()

## Call this from any node to trigger a shake (amount in 0–1 range; can stack)
func add_trauma(amount: float) -> void:
    _trauma = minf(_trauma + amount, 1.0)

func _process(delta: float) -> void:
    if _trauma <= 0.0:
        offset = Vector2.ZERO
        rotation = 0.0
        return

    # Decay trauma over time
    _trauma = maxf(_trauma - decay_rate * delta, 0.0)
    _noise_time += delta * noise_speed

    var shake: float = _trauma * _trauma  # squaring gives subtle feel at low trauma

    if use_noise:
        offset.x = max_offset.x * shake * _noise.get_noise_2d(_noise_time, 0.0)
        offset.y = max_offset.y * shake * _noise.get_noise_2d(0.0, _noise_time)
        rotation = deg_to_rad(max_roll) * shake * _noise.get_noise_2d(_noise_time, _noise_time)
    else:
        offset.x = max_offset.x * shake * randf_range(-1.0, 1.0)
        offset.y = max_offset.y * shake * randf_range(-1.0, 1.0)
        rotation = deg_to_rad(max_roll) * shake * randf_range(-1.0, 1.0)
```

**Triggering shake from another node:**

```gdscript
# Any node that can reach the camera
func on_explosion() -> void:
    var cam := get_viewport().get_camera_2d() as ScreenShakeCamera
    if cam:
        cam.add_trauma(0.6)
```

> C# version: [references/follow-rigs-and-framing.md](references/follow-rigs-and-framing.md).

---

## 4. Camera Zones / Rooms

For room-based games (metroidvanias, top-down dungeons): an `Area2D` per room with a script that, on `body_entered`, tweens the active `Camera2D`'s `limit_left` / `limit_right` / `limit_top` / `limit_bottom` to the room's bounds. Smooth transitions when the player crosses room boundaries.

> See [references/camera-zones.md](references/camera-zones.md) for the full GDScript + C# CameraZone implementation.

---

## 5. Camera3D Patterns

Three canonical 3D camera setups: **third-person follow** with `SpringArm3D` (handles wall collision), **orbit camera** with mouse-drag rotation, **first-person** with mouse-look-from-camera.

> See [references/camera3d-patterns.md](references/camera3d-patterns.md) for full GDScript implementations of each pattern.

---

## 6. Camera Transitions

Async camera transitions with a `Tween`. The pattern: tween the current camera's position and zoom (3D: FOV) to the next camera's values, await the tween, then call `make_current()` on the next camera. Works for both 2D and 3D.

> See [references/transitions.md](references/transitions.md) for the full `CameraTransitionManager` implementation (2D and 3D).

---

## 7. Split Screen (Local Multiplayer)

Render multiple cameras to separate `SubViewport`s, then arrange `SubViewportContainer`s in a layout (`HBoxContainer`, `VBoxContainer`, or `GridContainer`). Each player's camera is set as `current` for its viewport.

> See [references/split-screen.md](references/split-screen.md) for the SubViewport scene-tree setup and a 2-player split-screen example.

---

## 8. Implementation Checklist

**Done when** the run check passes and every item below for a feature you built is true. Skip the items of features you did not build.

**Run check:** play the scene. No edge outside the world shows, and the camera does not jitter or flip. For follow or zoom, the motion looks the same at a low and a high frame rate cap (for example 30 and 144).

- [ ] `Camera2D` limits match level/tilemap bounds
- [ ] Visual smoothing runs in `_process`; ray queries run in `_physics_process`
- [ ] Smoothing weights are `1.0 - exp(-rate * delta)`, never `rate * delta`
- [ ] Screen shake resets `offset` and `rotation` to zero when `_trauma` reaches `0.0`
- [ ] `add_trauma()` clamps to `1.0`
- [ ] A rig that must not spin with the player is outside the player's subtree (`RemoteTransform2D`/`3D`)
- [ ] Camera zone `Area2D` collision layers are set so only the player triggers them
- [ ] `SpringArm3D` collision mask includes all environment layers; a rig without one guards occlusion with a ray
- [ ] `look_at` never gets an up vector parallel to the view direction; orbit pitch stays below 90 degrees
- [ ] Camera transition awaits tween completion before calling `make_current()`; one director owns `make_current()`
- [ ] Multi-target framing has a `min_zoom`
- [ ] Split screen `SubViewport` sizes are updated on window resize (`get_tree().root.size_changed` signal)
- [ ] Only one `SubViewport` has `audio_listener_enable_2d` or `audio_listener_enable_3d` set to `true`
- [ ] Head bob and shake have a player setting that scales them to 0
- [ ] A minimap `SubViewport` renders at its own lower rate, not every frame

**When blocked:** if you cannot run the game, say so in your result and report the run check as not done. If a pattern still does not fit after 2 attempts, use the first option of its row in "Pick your pattern", and report what did not fit and which related skill covers it. For a question only the requester can answer, ask whoever gave you the task, once, with your recommendation; with nobody to ask, record the question in your result and continue.
