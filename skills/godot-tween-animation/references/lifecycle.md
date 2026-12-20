# Tween Lifecycle

Reference for `skills/godot-tween-animation/SKILL.md` — kill/replace patterns, pause modes, speed scale, ignore time scale.

> ← Back to [SKILL.md](../SKILL.md)

---
## 7. Tween Lifecycle

### Killing and Replacing Tweens

```gdscript
var _move_tween: Tween

func move_to(target: Vector2) -> void:
    # Kill the previous tween if still running
    if _move_tween and _move_tween.is_valid():
        _move_tween.kill()

    _move_tween = create_tween()
    _move_tween.set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
    _move_tween.tween_property(self, "position", target, 0.4)
```

```csharp
private Tween _moveTween;

public void MoveTo(Vector2 target)
{
    if (_moveTween != null && _moveTween.IsValid())
        _moveTween.Kill();

    _moveTween = CreateTween();
    _moveTween.SetTrans(Tween.TransitionType.Cubic).SetEase(Tween.EaseType.Out);
    _moveTween.TweenProperty(this, "position", target, 0.4f);
}
```

### Pause Mode

```gdscript
# Tween continues during SceneTree pause (for pause menu animations)
var tween := create_tween()
tween.set_pause_mode(Tween.TWEEN_PAUSE_PROCESS)

# Tween pauses when bound node's process_mode stops it (default)
tween.set_pause_mode(Tween.TWEEN_PAUSE_BOUND)
```

`TWEEN_PAUSE_BOUND` needs a bound node. `create_tween()` on a node binds
that node. A tween from `get_tree().create_tween()` has no bound node until
you call `bind_node()`:

```gdscript
var tree_tween := get_tree().create_tween().bind_node(self)
```

Without `bind_node()`, the tween ignores the node's pause and process mode
and is not killed when the node is freed. When the bound node is freed, the
tween is killed and `finished` never fires (measured on 4.7.2).

### Speed Scale

```gdscript
# Slow motion tween (half speed)
var tween := create_tween()
tween.set_speed_scale(0.5)

# Double speed
tween.set_speed_scale(2.0)
```

### Ignore Time Scale

```gdscript
# Tween runs at normal speed even when Engine.time_scale is changed
var tween := create_tween()
tween.set_ignore_time_scale()
```

---

