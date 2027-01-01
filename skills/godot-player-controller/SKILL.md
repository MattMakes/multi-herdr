---
name: godot-player-controller
description: Use when implementing player movement — CharacterBody2D/3D patterns, input handling, physics, common movement recipes. Fleet additions cover air control, ceiling bonk, wall slide with a wall-coyote window, decaying knockback, dash with invulnerability signals, a jump-arc debug view, the slide-collision loop, floor properties, one-way platforms with drop-through (4.7 one_way_collision_direction), moving platforms, 2D step-up, tank controls, pixel-art snapping and off-screen body disabling
---

# Player Controllers in Godot 4.3+

**Goal:** a player character that moves the way the game's genre needs and passes the checklist in section 7.

- **Choose:** top-down: section 2. Side-view platformer: section 3. First-person 3D: section 4. Nothing fits (for example 3D third-person): apply the movement loop of section 1 and take the nearest controller as the model.
- **Language:** the one the project's scripts use. The C# versions of the controllers are in [references/common-movement-recipes.md](references/common-movement-recipes.md). C# differs in 3 ways: PascalCase names, `Velocity` is copied, changed and assigned back, and `(float)delta`.
- **Engine version:** check the project's version first (`project.godot`). This file is for Godot 4.3+. The references were written against 4.7; the one line that needs 4.7 says so. On an older project, look up each API you take from a reference in that version's class reference.
- **Input actions:** this file uses the built-in `ui_*` actions so a controller runs in a new project; that is for a prototype. A real game defines its own actions in the Input Map. The references read `move_left`, `move_right`, `move_up`, `move_down`, `jump` and `dash` (common-movement-recipes.md: `ui_*` and `dash`): create them first or rename them to the project's actions (**godot-input-handling**). One controller uses one set of names.
- **Questions:** ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

> **Related skills:** **godot-physics-system** for RigidBody, Area, raycasting, and collision shapes, **godot-2d-essentials** for TileMaps, parallax, and 2D lighting, **godot-3d-essentials** for CharacterBody3D and 3D movement setup, **godot-state-machine** for movement state management, **godot-camera-system** for camera follow and shake, **godot-component-system** for hitbox/hurtbox integration, **godot-animation-system** for animation driven by movement state, **godot-input-handling** for InputMap actions and controller support, **godot-ai-navigation** for enemy movement and pathfinding.

---

## 1. Core Concepts

### CharacterBody vs RigidBody

| Body Type            | Use For                    | Physics Control | Notes                                                       |
|----------------------|----------------------------|-----------------|-------------------------------------------------------------|
| `CharacterBody2D/3D` | Player, enemies, NPCs      | Manual (full)   | You control velocity; `move_and_slide()` handles collisions |
| `RigidBody2D/3D`     | Projectiles, props, debris | Engine-driven   | Physics engine applies forces; harder to control precisely  |

### The Movement Loop

Every physics frame follows this order:

```
1. Read input          → get axis/action values
2. Apply forces        → gravity, friction, acceleration
3. Modify velocity     → move_toward, lerp, clamp
4. move_and_slide()    → engine resolves collisions, updates position
5. Post-movement state → check is_on_floor(), is_on_wall(), landing events
```

Always put this loop in `_physics_process(delta)`, never `_process(delta)`.

### Gravity

Gravity comes from the engine, never from a hard-coded number. Use one source per controller:

- The `ProjectSettings` value, as sections 3 and 4 use it: a size without a direction. Add it to `velocity.y` in 2D, subtract it in 3D.
- `get_gravity()`, as most reference recipes use it: a vector that includes `Area2D` gravity zones (`velocity += get_gravity() * delta`). Take it when the level has gravity zones or when you merge a reference recipe, if the project's engine has it.

### Combining recipes

Each reference recipe is a complete script so that it reads alone. A body has one `_physics_process`: merge the recipe's parts into the controller, in this order:

1. Count down the timers (coyote, buffer, cooldown, input lock, drop-through).
2. Overrides that replace `velocity` (dash). While one is active, skip step 3.
3. Gravity, jump and input. An input lock (wall jump) skips only the horizontal input.
4. Terms added on top (knockback).
5. Pre-move tests (step-up), then `move_and_slide()`.
6. Post-move checks (ceiling bonk, slide-collision loop, floor snap after a step-up).

Replace a recipe's own gravity, run speed and literals such as `1400.0 * delta` with the controller's gravity source and exported values.

---

## 2. 2D Top-Down Controller

```gdscript
extends CharacterBody2D

@export var speed: float = 200.0
@export var acceleration: float = 1500.0
@export var friction: float = 1200.0

func _physics_process(delta: float) -> void:
    # 1. Read input (normalized 4-directional vector)
    var input_dir: Vector2 = Input.get_vector("ui_left", "ui_right", "ui_up", "ui_down")

    # 2 & 3. Apply acceleration or friction to velocity
    if input_dir != Vector2.ZERO:
        velocity = velocity.move_toward(input_dir * speed, acceleration * delta)
    else:
        velocity = velocity.move_toward(Vector2.ZERO, friction * delta)

    # 4. Move and resolve collisions
    move_and_slide()
```

---

## 3. 2D Platformer Controller

```gdscript
extends CharacterBody2D

@export var speed: float = 200.0
@export var jump_velocity: float = -400.0
@export var acceleration: float = 1200.0
@export var deceleration: float = 900.0

# Coyote time and jump buffer
@export var coyote_time: float = 0.12
@export var jump_buffer_time: float = 0.12

var _gravity: float = ProjectSettings.get_setting("physics/2d/default_gravity")
var _coyote_timer: float = 0.0
var _jump_buffer_timer: float = 0.0
var _was_on_floor: bool = false

func _physics_process(delta: float) -> void:
    # Coyote time: allow jump briefly after walking off a ledge
    if is_on_floor():
        _coyote_timer = coyote_time
        _was_on_floor = true
    else:
        _coyote_timer -= delta

    # Jump buffer: register jump input before landing
    if Input.is_action_just_pressed("ui_accept"):
        _jump_buffer_timer = jump_buffer_time
    else:
        _jump_buffer_timer -= delta

    # Apply gravity when airborne
    if not is_on_floor():
        velocity.y += _gravity * delta

    # Jump: consume coyote time and buffer together
    var can_jump: bool = _coyote_timer > 0.0
    if _jump_buffer_timer > 0.0 and can_jump:
        velocity.y = jump_velocity
        _coyote_timer = 0.0
        _jump_buffer_timer = 0.0

    # Variable jump height: cut velocity when button released early
    if Input.is_action_just_released("ui_accept") and velocity.y < 0.0:
        velocity.y *= 0.5

    # Horizontal movement with deceleration
    var input_x: float = Input.get_axis("ui_left", "ui_right")
    if input_x != 0.0:
        velocity.x = move_toward(velocity.x, input_x * speed, acceleration * delta)
    else:
        velocity.x = move_toward(velocity.x, 0.0, deceleration * delta)

    move_and_slide()
```

---

## 4. 3D First-Person Controller

```gdscript
extends CharacterBody3D

@export var move_speed: float = 5.0
@export var jump_velocity: float = 5.0
@export var mouse_sensitivity: float = 0.002

@onready var head: Node3D = $Head  # Child Node3D that holds Camera3D

var _gravity: float = ProjectSettings.get_setting("physics/3d/default_gravity")

func _ready() -> void:
    Input.mouse_mode = Input.MOUSE_MODE_CAPTURED

func _unhandled_input(event: InputEvent) -> void:
    if event is InputEventMouseMotion and Input.mouse_mode == Input.MOUSE_MODE_CAPTURED:
        # Horizontal look: rotate the body (yaw)
        rotate_y(-event.relative.x * mouse_sensitivity)
        # Vertical look: rotate the head (pitch), clamped to ±90°
        head.rotate_x(-event.relative.y * mouse_sensitivity)
        head.rotation.x = clamp(head.rotation.x, -PI / 2.0, PI / 2.0)

    if event.is_action_pressed("ui_cancel"):
        Input.mouse_mode = Input.MOUSE_MODE_VISIBLE

func _physics_process(delta: float) -> void:
    # Gravity
    if not is_on_floor():
        velocity.y -= _gravity * delta

    # Jump
    if Input.is_action_just_pressed("ui_accept") and is_on_floor():
        velocity.y = jump_velocity

    # Movement relative to the direction the player is facing
    var input_dir: Vector2 = Input.get_vector("ui_left", "ui_right", "ui_up", "ui_down")
    var direction: Vector3 = (transform.basis * Vector3(input_dir.x, 0, input_dir.y)).normalized()

    if direction != Vector3.ZERO:
        velocity.x = direction.x * move_speed
        velocity.z = direction.z * move_speed
    else:
        velocity.x = move_toward(velocity.x, 0.0, move_speed)
        velocity.z = move_toward(velocity.z, 0.0, move_speed)

    move_and_slide()
```

---

## 5. Common Movement Recipes

- **Dash** and **Wall Jump**, in GDScript and C#: [references/common-movement-recipes.md](references/common-movement-recipes.md).
- A dash during which a hurtbox ignores damage, and a wall slide that still allows a jump just after the wall: "Dash with invulnerability" and "Wall slide and wall-coyote window" in [references/platformer-feel.md](references/platformer-feel.md).

### Tuning the feel

The code is given; the feel is yours to tune. Every exported number in this skill (`speed = 200.0`, `coyote_time = 0.12`, the `0.5` jump cut) is a starting value that gives a playable character, not a target. The goal: the character does what the player meant, and a missed jump reads as the player's mistake, not the controller's.

- The requester decides the kind of feel (tight, floaty, heavy) and any gap or height the jump must clear. You decide the values. With no feel stated, choose one that fits the genre and say which.
- The levers and what each does: "Tuning levers" in [references/platformer-feel.md](references/platformer-feel.md). Change one at a time and watch the path with its "Jump-arc debug view".
- Only a human play test proves feel. If you cannot play the scene, report the values you chose and "feel: not play-tested".

---

## 6. Common Pitfalls

| Symptom                        | Cause                                        | Fix                                                              |
|-------------------------------|----------------------------------------------|------------------------------------------------------------------|
| Player sticks to walls        | Default wall blocking behavior               | Set `floor_block_on_wall = false` on the CharacterBody           |
| Jittery or frame-rate-dependent movement | Movement in `_process`              | Move all physics/velocity code to `_physics_process(delta)`      |
| Inconsistent jump height      | Fixed velocity ignores frame timing          | Use variable jump (cut `velocity.y` on button release)           |
| Player slides down slopes     | No snap or angle limits                      | Set `floor_snap_length` > 0 and tune `floor_max_angle`           |
| Mouse look inverted           | Wrong sign on rotation delta                 | Negate `event.relative.x` for yaw and/or `event.relative.y` for pitch |
| Player cannot drop through a one-way platform, or a rotated one-way shape blocks from the wrong side | Drop-through moves `position`, or a project from before 4.7 rotates its one-way shapes | Clear the platform layer bit of `collision_mask` for a short time, and check `one_way_collision_direction` on each rotated shape. See "One-way platforms" in [references/collision-and-platforms.md](references/collision-and-platforms.md) |
| 2D body stops at a low ledge that it should climb | `move_and_slide()` does not climb steps | Lift the body when `test_move()` shows the raised path is free. See "Step up a small ledge" in [references/collision-and-platforms.md](references/collision-and-platforms.md) |

---

## 7. Implementation Checklist

Done when every line that applies to the controller is checked, and the report says how.

**Check by reading the code:**

- [ ] All movement logic is inside `_physics_process(delta)`, not `_process`
- [ ] Input action names match exactly what is defined in **Project > Project Settings > Input Map**
- [ ] Gravity comes from the engine (`get_gravity()` or the `ProjectSettings` value, see section 1), not a hard-coded number
- [ ] `move_and_slide()` is called once, after all velocity modifications each frame
- [ ] Platformers implement coyote time and jump buffering, and variable jump height via early-release velocity reduction
- [ ] FPS controllers capture mouse in `_ready()` and release on escape
- [ ] Pixel snapping: only the drawn position is rounded, and `global_position` stays unrounded in `_physics_process`

**Check by running the scene**, for each recipe the controller uses: play it, or run a script that steps the physics and asserts position and velocity, with the project's own run or test command.

- [ ] Base controller: the character moves, stops and jumps on its actions, with no error in the output
- [ ] Air control and ceiling bonk: a turn in the air is slower than on the floor, and the body starts to fall on the tick it hits a ceiling
- [ ] Dash: no second dash before the cooldown ends (basic dash: also none in the same airtime); with invulnerability, `dash_started` and `dash_ended` each emit once per dash
- [ ] Wall-coyote: a wall jump still works for the length of the window after the body leaves the wall, and not after it
- [ ] Knockback: the push fades to zero in the same time at 60 and at 120 physics ticks per second
- [ ] One-way platforms: the player lands from above, passes from below, and drops through on the drop input
- [ ] Moving platforms: the player rides the platform without sliding and without double speed
- [ ] Step-up: the body climbs a ledge up to `max_step` high and stops at a higher one
- [ ] Tank controls: left and right turn the body, forward and back move it along its facing
- [ ] Off-screen bodies: a body stops when it leaves the screen and resumes when it returns

**When blocked:** if you cannot run the project, report each run item as "not run" with the reason, never as passed. If a run item still fails after 3 fix attempts, stop and report the item, what you tried and what you saw to whoever gave you the task.

## More recipes

- [references/platformer-feel.md](references/platformer-feel.md): air control, ceiling bonk, wall slide and wall-coyote window, decaying knockback, dash with invulnerability signals, jump-arc debug view.
- [references/collision-and-platforms.md](references/collision-and-platforms.md): slide-collision loop, floor properties, one-way platforms and drop-through, moving platforms, 2D step-up.
- [references/top-down-pixel-and-crowds.md](references/top-down-pixel-and-crowds.md): tank controls, pixel-art display without jitter, disabling off-screen bodies.
