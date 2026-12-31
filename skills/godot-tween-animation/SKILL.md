---
name: godot-tween-animation
description: Use when implementing tweens - property animation, method tweening, chaining, parallel sequences, easing, and common UI/gameplay motion recipes. Also covers nested timelines with tween_subtween (4.4+), Curve-based custom easing, PathFollow path tweens, physics-tick tweens with reset_physics_interpolation, feel presets as Resources, and the hard limits of the Tween API
---

# Tweens in Godot 4.3+

**Goal:** tween code that gives the wanted motion with a deliberate easing choice, does not fight other tweens, and behaves as intended on pause, node free and loops. Section 10 says when it is done.

**Check the project's Godot version first** (`config/features` in `project.godot`, or `godot --version`). The examples work from 4.3 with no deprecated APIs. An API with a higher floor is marked where it appears: `has_tweeners()` 4.7+ (section 7), `tween_subtween()` 4.4+. `references/tween-composition.md` was checked on 4.7. On a newer engine, trust its class docs (`Tween`, `PropertyTweener`) over this file.

GDScript comes first. Where no C# block follows, the C# call is the same name in PascalCase (`tween_property` -> `TweenProperty`).

> **Related skills:** **godot-animation-system** for AnimationPlayer/AnimationTree (keyframe-based), **godot-ui** for UI transitions, **godot-shader-basics** for tweening shader parameters, **godot-camera-system** for camera shake and transitions, **godot-math-essentials** for easing curves and interpolation math, **godot-particles-vfx** for code-driven VFX timing and sequencing.

---

## 1. Core Concepts

### Tween vs AnimationPlayer

| Feature | Tween (code-driven) | AnimationPlayer (data-driven) |
| --- | --- | --- |
| Setup | Code only, no editor needed | Animation panel with keyframes |
| Best for | Procedural motion, UI transitions, VFX | Complex multi-track, artist-driven clips |
| Reusability | Recreated per use, lightweight | Saved as resources, reusable across scenes |
| Blending | No: one tween per property at a time | Yes: AnimationTree supports blending |
| Method calls | `tween_callback()` at any point | Call Method tracks at keyframed times |

**Rule of thumb:** Use Tweens for one-off procedural animations (fade in, bounce, slide). Use AnimationPlayer for repeating, artist-tuned animations (walk cycle, attack sequence).

### Creating a Tween

Tweens are created from any `Node` and auto-bind to it. When the node is freed, the tween stops automatically.

```gdscript
var tween := create_tween()
tween.tween_property(self, "position", Vector2(400, 300), 1.0)
```

```csharp
var tween = CreateTween();
tween.TweenProperty(this, "position", new Vector2(400, 300), 1.0f);
```

> **Important:** Each call to `create_tween()` creates a new tween. Previous tweens on the same property are **not** killed: they compete. Kill the old one first (section 7).

---

## 2. Tweener Types

### tween_property() — Animate any property

```gdscript
var tween := create_tween()
tween.tween_property($Sprite2D, "position", Vector2(200, 100), 0.5)
# Animate modulate alpha (fade out)
tween.tween_property($Sprite2D, "modulate:a", 0.0, 0.3)
```

```csharp
var tween = CreateTween();
tween.TweenProperty(GetNode("Sprite2D"), "position", new Vector2(200, 100), 0.5);
tween.TweenProperty(GetNode("Sprite2D"), "modulate:a", 0.0f, 0.3);
```

**Sub-property access:** Use `:` to target individual components — `"position:x"`, `"modulate:a"`, `"scale:y"`.

### tween_callback() — Call a method at a point in the sequence

```gdscript
var tween := create_tween()
tween.tween_property(self, "position", Vector2.ZERO, 0.5)
tween.tween_callback(func(): print("Arrived!"))
tween.tween_callback(queue_free)
```

```csharp
var tween = CreateTween();
tween.TweenProperty(this, "position", Vector2.Zero, 0.5f);
tween.TweenCallback(Callable.From(() => GD.Print("Arrived!")));
tween.TweenCallback(Callable.From(QueueFree));
```

### tween_interval() — Wait/delay between steps

```gdscript
var tween := create_tween()
tween.tween_property(self, "modulate:a", 0.0, 0.3)  # fade out
tween.tween_interval(1.0)                             # wait 1 second
tween.tween_property(self, "modulate:a", 1.0, 0.3)  # fade back in
```

```csharp
var tween = CreateTween();
tween.TweenProperty(this, "modulate:a", 0.0f, 0.3);
tween.TweenInterval(1.0f);
tween.TweenProperty(this, "modulate:a", 1.0f, 0.3);
```

### tween_method() — Animate a custom method with interpolated values

```gdscript
func _ready() -> void:
    var tween := create_tween()
    tween.tween_method(_set_health_bar, 100.0, 0.0, 2.0)

func _set_health_bar(value: float) -> void:
    $HealthBar.value = value
    $HealthLabel.text = "%d%%" % int(value)
```

```csharp
public override void _Ready()
{
    var tween = CreateTween();
    tween.TweenMethod(Callable.From<float>(SetHealthBar), 100.0f, 0.0f, 2.0f);
}

private void SetHealthBar(float value)
{
    GetNode<ProgressBar>("HealthBar").Value = value;
    GetNode<Label>("HealthLabel").Text = $"{(int)value}%";
}
```

---

## 3. Sequencing — Chain vs Parallel

### Sequential (Default)

By default, tweeners run **sequentially** — each waits for the previous to finish.

```gdscript
var tween := create_tween()
tween.tween_property(self, "position:x", 300.0, 0.5)   # Step 1
tween.tween_property(self, "position:y", 200.0, 0.5)   # Step 2 (after Step 1)
tween.tween_property(self, "rotation", PI, 0.3)         # Step 3 (after Step 2)
```

### Parallel — Run tweeners simultaneously

#### Option 1: `set_parallel(true)` — All tweeners run at once

```gdscript
var tween := create_tween().set_parallel(true)
tween.tween_property(self, "position", Vector2(300, 200), 0.5)
tween.tween_property(self, "rotation", PI, 0.5)
tween.tween_property(self, "modulate:a", 0.5, 0.5)
```

```csharp
var tween = CreateTween().SetParallel(true);
tween.TweenProperty(this, "position", new Vector2(300, 200), 0.5f);
tween.TweenProperty(this, "rotation", Mathf.Pi, 0.5f);
tween.TweenProperty(this, "modulate:a", 0.5f, 0.5f);
```

#### Option 2: `chain()` — Switch back to sequential mid-tween

```gdscript
var tween := create_tween().set_parallel(true)
# These two run at the same time
tween.tween_property(self, "position", Vector2(300, 200), 0.5)
tween.tween_property(self, "scale", Vector2(2, 2), 0.5)
tween.chain().tween_property(self, "modulate:a", 0.0, 0.3)
tween.tween_callback(queue_free)
```

```csharp
var tween = CreateTween().SetParallel(true);
tween.TweenProperty(this, "position", new Vector2(300, 200), 0.5f);
tween.TweenProperty(this, "scale", new Vector2(2, 2), 0.5f);
tween.Chain().TweenProperty(this, "modulate:a", 0.0f, 0.3f);
tween.TweenCallback(Callable.From(QueueFree));
```

#### Option 3: `parallel()` — Make the next tweener parallel with the previous

```gdscript
var tween := create_tween()
tween.tween_property(self, "position", Vector2(300, 200), 0.5)
# This runs at the same time as position, not after
tween.parallel().tween_property(self, "rotation", PI, 0.5)
# This runs after both finish (back to sequential)
tween.tween_callback(func(): print("done"))
```

---

## 4. Easing & Transitions

### Setting Easing

```gdscript
var tween := create_tween()
# Set defaults for the entire tween
tween.set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
tween.tween_property(self, "position", Vector2(400, 300), 0.6)
```

```csharp
var tween = CreateTween();
tween.SetTrans(Tween.TransitionType.Cubic).SetEase(Tween.EaseType.Out);
tween.TweenProperty(this, "position", new Vector2(400, 300), 0.6f);
```

### Per-Tweener Override

```gdscript
var tween := create_tween()
# This tweener uses bounce, overriding the tween default
tween.tween_property(self, "position:y", 0.0, 0.5) \
    .set_trans(Tween.TRANS_BOUNCE).set_ease(Tween.EASE_OUT)
```

```csharp
var tween = CreateTween();
tween.TweenProperty(this, "position:y", 0.0f, 0.5f)
    .SetTrans(Tween.TransitionType.Bounce)
    .SetEase(Tween.EaseType.Out);
```

### Transition Types

| Transition | Character | Common Use |
| --- | --- | --- |
| `TRANS_LINEAR` | Constant speed | Progress bars, timers |
| `TRANS_SINE` | Gentle acceleration | Subtle UI animations |
| `TRANS_QUAD` | Moderate curve | General movement |
| `TRANS_CUBIC` | Smooth curve | Most UI transitions |
| `TRANS_QUART` | Strong curve | Dramatic entrances |
| `TRANS_QUINT` | Very strong curve | Emphasis effects |
| `TRANS_EXPO` | Exponential: sharp start/stop | Snap-to-position |
| `TRANS_CIRC` | Circular: smooth deceleration | Natural motion |
| `TRANS_BACK` | Overshoots target slightly | Bouncy UI buttons |
| `TRANS_ELASTIC` | Spring oscillation | Playful/cartoon effects |
| `TRANS_BOUNCE` | Bounces at the end | Dropping objects, landing |

### Ease Types

| Ease | Behavior |
| --- | --- |
| `EASE_IN` | Slow start, fast end |
| `EASE_OUT` | Fast start, slow end (most natural) |
| `EASE_IN_OUT` | Slow at both ends |
| `EASE_OUT_IN` | Fast at both ends (rarely used) |

> **Starting points, not rules:** `TRANS_CUBIC` + `EASE_OUT` for natural-feeling UI transitions. `TRANS_BACK` + `EASE_OUT` for playful bounce-in effects. You choose the transition, ease and duration that fit the feel the task asks for, and say why in your result; a feel the task names wins.

---

## 5. PropertyTweener Modifiers

Each `tween_property()` call returns a `PropertyTweener` you can chain modifiers on: `.from(value)` for a custom start, `.from_current()` to capture current value, `.as_relative()` to add (not replace), `.set_delay(seconds)` to delay this tweener's start.

> See [references/property-tweener-modifiers.md](references/property-tweener-modifiers.md) for full code examples of each modifier.

---

## 6. Looping and Signals

`tween.set_loops(N)` repeats N times (`0` = infinite). Signals: `finished` (whole tween done), `step_finished(idx)` (one step done), `loop_finished(loop_count)` (one full cycle done).

> See [references/looping-and-signals.md](references/looping-and-signals.md) for loop-count semantics and signal wiring.

---

## 7. Tween Lifecycle

The SceneTree runs every tween; the bound node decides when it pauses and dies. Kill running tweens with `tween.kill()` before starting a new one to avoid stacking. Use `set_pause_mode`, `set_speed_scale`, `set_ignore_time_scale` for runtime control. `get_tree().create_tween()` binds the tween to no node: call `bind_node(node)` so the tween follows that node's pause and process mode and is killed with it (`references/tween-composition.md`, section 6).

> See [references/lifecycle.md](references/lifecycle.md) for kill/replace patterns, pause modes, speed scale, ignore-time-scale.

### has_tweeners() (Godot 4.7+)

`Tween.has_tweeners()` (const) returns `true` if any `Tweener` has been added to the tween and the tween is valid — useful when tweeners are appended dynamically and the tween can end up empty. Killing an empty tween before it starts prevents errors.

```gdscript
var tween := create_tween()
_add_intro_steps(tween)  # may append zero tweeners
if not tween.has_tweeners():
    tween.kill()
```

```csharp
var tween = CreateTween();
AddIntroSteps(tween); // may append zero tweeners
if (!tween.HasTweeners())
    tween.Kill();
```

---

## 8. Common Recipes

The patterns most projects need: fade in/out, UI panel slide in/out, button press bounce, damage number popup, pulsing/breathing effect, screen shake, shader parameter animation.

> See [references/common-recipes.md](references/common-recipes.md) for the code of each recipe. Read the note at its top before you copy one.

---

## 9. Common Pitfalls

| Symptom | Cause | Fix |
| --- | --- | --- |
| Tween jumps or jitters | Multiple tweens competing on the same property | Kill the old tween before creating a new one |
| Tween stops, and code after `await tween.finished` never runs | The node that owns the tween was freed. That kills the tween, and `finished` never fires (measured on 4.7.2) | Put follow-up work in a `tween_callback()` on the same tween, which runs before the free, or keep the owner alive until the tween ends |
| Tween stops when the game pauses, but should keep running (pause menu) | The default `TWEEN_PAUSE_BOUND` follows the bound node | `set_pause_mode(Tween.TWEEN_PAUSE_PROCESS)` |
| Tween runs during pause, but should stop | `TWEEN_PAUSE_PROCESS` is set, or a `get_tree().create_tween()` tween has no bound node | Keep the default `TWEEN_PAUSE_BOUND`, and `bind_node()` a tree tween (lifecycle.md) |
| Looping tween jumps at the loop point, or drifts | `as_relative()` adds to the value on each loop; absolute values do not | Loop that returns to the same place (pulse, bob): absolute values, last step ending where the first starts. Loop that keeps accumulating (endless spin): `as_relative()` |
| Callback fires at wrong time | Callback added to parallel section | Use `chain()` to switch back to sequential before the callback |
| Tween property path not found | Typo or wrong path format | Use `"property:component"`, e.g. `"position:x"`, `"modulate:a"` |
| Tween faster/slower than expected | `Engine.time_scale` affects tween | Use `set_ignore_time_scale()` for UI tweens during slow-mo |

---

## 10. Implementation Checklist

**Done when** (observed, not assumed):

- The scene ran and you watched the motion, or a headless run printed the end value of the tweened property
- Triggering the motion twice in quick succession does not jitter
- Pausing mid-tween and freeing the node mid-tween do what the task intends
- Every item under "Always" holds

**If blocked:**

- The project's Godot version lacks an API named here: use the older form (for example a plain sequence in place of `tween_subtween()`) and say so in your result
- You cannot run the scene: say "not run" and list the checks you could not make
- A check still fails after 2 fix attempts: stop and ask whoever gave you the task, once, with the symptom, what you tried, the Godot version and your recommendation. With nobody to ask, record the question in your result and continue

**Always:**

- [ ] Old tweens are killed before creating new ones on the same property
- [ ] Tween references are stored in variables when they need to be killed later
- [ ] Easing and duration are a deliberate choice that fits the feel wanted (tables in section 4); linear only where constant speed is the intent
- [ ] Every `get_tree().create_tween()` calls `bind_node()` on the node it animates
- [ ] A tween that moves a physics body uses `set_process_mode(Tween.TWEEN_PROCESS_PHYSICS)` ([references/tween-composition.md](references/tween-composition.md), section 4)
- [ ] An API with a version floor (`tween_subtween()` 4.4+, `has_tweeners()` 4.7+) is used only when the project's Godot version has it

**When it applies:**

- [ ] Properties animate at once: `set_parallel(true)`, then `chain()` before a step that must come after
- [ ] The start value matters: `from()` or `from_current()`
- [ ] A move is an increment from the current value: `as_relative()`
- [ ] The motion repeats: `set_loops()`, not manual recreation (relative or absolute: section 9)
- [ ] The tween must run during pause: `set_pause_mode(Tween.TWEEN_PAUSE_PROCESS)`
- [ ] A fire-and-forget node (damage number, particle): `tween_callback(queue_free)` as the last step
- [ ] Easing comes from a `Curve`: `set_custom_interpolator()` (tween-composition.md, section 2)

## Advanced composition

- [references/tween-composition.md](references/tween-composition.md): subtween timelines, custom interpolators from a `Curve`, path motion, physics-synced tweens, data-driven feel presets, API limits.
