---
name: godot-hud-system
description: Use when building in-game HUDs — health bars, score displays, minimap, notifications, and damage numbers
---

# HUD Systems in Godot 4.3+

**Goal:** build the HUD pieces the task names, and only those, so that they stay fixed on screen, update from game signals, read at a glance and never block game clicks. Done when the checklist items of your pieces hold and their run checks pass (section 8).

**Scope:** Godot 4.3+, 2D world. Check an API name against the class reference of the project's engine version before you rely on it. GDScript comes first, then C#: use the project's language, skip the other blocks. In 3D the wiring holds, but a world point becomes a screen point with `Camera3D.unproject_position()`, not the canvas transform.

**Fixed:** the wiring ("Every HUD" in the checklist): the HUD only listens and never owns game state. **Yours to tune:** the feel, which is durations, easing, sizes, colours, layout and extra effects. Numbers in the examples are starting values. Aim: the player reads a change at a glance and it never hides the action. A look the task specifies stays; report what you tuned and why.

**The HUD needs from the game** (example names: bind to the project's own if it has them):
- `HealthComponent` with `max_health`, `current_health`, `health_changed(current: int, maximum: int)` (**godot-component-system**)
- `EventBus` autoload (**godot-event-bus**) with `score_changed(new_score: int)`, `damage_dealt(position: Vector2, amount: int, is_critical: bool)`, `notification_requested(message: String)`
- the player body in group `player`, the prompt `Label` in group `interaction_prompt`

If one is missing and adding it is outside your task, ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.

> **Related skills:** **godot-ui** (Control layout, themes), **godot-inventory-system** (inventory UI), **godot-2d-essentials** (CanvasLayer setup, draw order), **godot-ability-system** (cooldown and resource bars).

## 1. HUD Architecture

### Why CanvasLayer

A `CanvasLayer` renders its children in a fixed screen-space layer that is completely independent of any `Camera2D` or `Camera3D` transform. Without it, HUD nodes attached to the scene root still move with the camera when you pan or zoom. Wrapping all HUD nodes in a `CanvasLayer` (layer `≥ 1`) ensures the HUD always stays in place regardless of camera movement.

### Scene Tree

```
World (Node2D)
├── TileMapLayer
├── Player (CharacterBody2D)
│   ├── Camera2D
│   ├── HealthComponent
│   └── HurtboxComponent
├── Enemies
└── HUD (CanvasLayer - layer: 1)
    ├── MarginContainer (anchor: Full Rect, edge padding)
    │   ├── TopBar (HBoxContainer)
    │   │   ├── HealthBarPanel (PanelContainer)
    │   │   │   └── HealthBar (TextureProgressBar or ProgressBar)
    │   │   └── ScoreLabel (Label)
    │   └── BottomBar (HBoxContainer)
    │       └── InteractionPrompt (Label - hidden by default)
    ├── DamageNumbersLayer (Node2D - screen-space parent of damage labels)
    ├── MinimapContainer (SubViewportContainer)
    │   └── MinimapViewport (SubViewport - shares the main `world_2d`)
    │       └── MinimapCamera (Camera2D)
    └── NotificationStack (VBoxContainer - anchored top-right)
```

**Key rules:**
- Keep all HUD scenes under a single `CanvasLayer`. Do not mix HUD nodes into the game world tree.
- Use `layer = 1` for the main HUD. Use higher values (e.g. `10`) for overlays or pause menus that must appear above the HUD.
- Set `mouse_filter = MOUSE_FILTER_IGNORE` (Inspector: **Mouse > Filter = Ignore**) on every HUD `Control` that takes no input: the root container, bars, labels and the `NotificationStack`. Keep `STOP` only on clickable controls. A full-rect container left at `STOP` swallows every game click under it.
- Damage labels and the interaction prompt sit at a world point: they live under the `CanvasLayer` and convert it to a screen point with `get_viewport().get_canvas_transform() * world_position`.

## 2. Health Bar

Use `ProgressBar` for prototypes and plain-colour bars, `TextureProgressBar` for pixel-art or stylised bars (bar texture in `texture_progress`, `fill_mode = FILL_LEFT_TO_RIGHT`). Both expose `min_value`, `max_value` and `value`. Set `step = 0` so the tween is smooth and does not snap to integer steps.

```gdscript
## health_bar.gd - for ProgressBar, or extend TextureProgressBar
class_name HealthBar
extends ProgressBar

@export var health_component: HealthComponent

@export var tween_duration: float = 0.25

var _tween: Tween

func _ready() -> void:
    step = 0.0
    if health_component:
        _connect_component(health_component)

## For a player that spawns after the HUD.
func bind(component: HealthComponent) -> void:
    if health_component:
        health_component.health_changed.disconnect(_on_health_changed)
    health_component = component
    _connect_component(component)

func _connect_component(component: HealthComponent) -> void:
    max_value = component.max_health
    value     = component.current_health
    component.health_changed.connect(_on_health_changed)

func _on_health_changed(current: int, maximum: int) -> void:
    max_value = maximum
    _animate_to(current)

func _animate_to(target_value: float) -> void:
    if _tween:
        _tween.kill()
    _tween = create_tween()
    _tween.set_ease(Tween.EASE_OUT)
    _tween.set_trans(Tween.TRANS_QUAD)
    _tween.tween_property(self, "value", target_value, tween_duration)
```

```csharp
// HealthBar.cs
using Godot;

public partial class HealthBar : ProgressBar
{
    [Export] public HealthComponent HealthComponent { get; set; }
    [Export] public float TweenDuration { get; set; } = 0.25f;

    private Tween _tween;

    public override void _Ready()
    {
        Step = 0.0;
        if (HealthComponent != null)
            ConnectComponent(HealthComponent);
    }

    public void Bind(HealthComponent component)
    {
        if (HealthComponent != null)
            HealthComponent.HealthChanged -= OnHealthChanged;
        HealthComponent = component;
        ConnectComponent(component);
    }

    private void ConnectComponent(HealthComponent component)
    {
        MaxValue = component.MaxHealth;
        Value    = component.CurrentHealth;
        component.HealthChanged += OnHealthChanged;
    }

    private void OnHealthChanged(int current, int maximum)
    {
        MaxValue = maximum;
        AnimateTo(current);
    }

    private void AnimateTo(float targetValue)
    {
        _tween?.Kill();
        _tween = CreateTween();
        _tween.SetEase(Tween.EaseType.Out);
        _tween.SetTrans(Tween.TransitionType.Quad);
        _tween.TweenProperty(this, "value", targetValue, TweenDuration);
    }
}
```

## 3. Score / Label Display

```gdscript
## score_display.gd - attach to a Label
class_name ScoreDisplay
extends Label

@export var count_duration: float = 0.4

var _displayed_score: int = 0
var _tween: Tween

func _ready() -> void:
    EventBus.score_changed.connect(_on_score_changed)
    text = "0"

func _on_score_changed(new_score: int) -> void:
    _animate_counter(_displayed_score, new_score)

func _animate_counter(from: int, to: int) -> void:
    if _tween:
        _tween.kill()

    _tween = create_tween()
    _tween.set_ease(Tween.EASE_OUT)
    _tween.set_trans(Tween.TRANS_QUAD)
    _tween.tween_method(_set_counter_value, float(from), float(to), count_duration)

func _set_counter_value(value: float) -> void:
    _displayed_score = int(value)
    text = str(_displayed_score)
```

```csharp
// ScoreDisplay.cs
using Godot;

public partial class ScoreDisplay : Label
{
    [Export] public float CountDuration { get; set; } = 0.4f;

    private int _displayedScore = 0;
    private Tween _tween;

    public override void _Ready()
    {
        EventBus.Instance.ScoreChanged += OnScoreChanged;
        Text = "0";
    }

    private void OnScoreChanged(int newScore) => AnimateCounter(_displayedScore, newScore);

    private void AnimateCounter(int from, int to)
    {
        _tween?.Kill();
        _tween = CreateTween();
        _tween.SetEase(Tween.EaseType.Out);
        _tween.SetTrans(Tween.TransitionType.Quad);
        _tween.TweenMethod(Callable.From<double>(SetCounterValue), (double)from, (double)to, CountDuration);
    }

    private void SetCounterValue(double value)
    {
        _displayedScore = (int)value;
        Text = _displayedScore.ToString();
    }
}
```

The game emits `EventBus.score_changed` with the new total wherever points are awarded.

## 4. Damage Numbers

Floating labels ("25", crit "!25") that rise and fade at the hit point. A HUD-side spawner pools them: a pooled label is never freed, it hides when its tween ends.

> Scene and pooled spawner: [references/damage-numbers.md](references/damage-numbers.md)

## 5. Notification System

Toast stack: a `VBoxContainer` anchored top-right. When `max_visible` toasts show, new messages wait in a queue and show as old ones expire.

> Stack with auto-dismiss timers: [references/notifications.md](references/notifications.md)

## 6. Minimap Concept

The minimap viewport draws the same 2D world as the main view, and each view draws only its chosen layers: a `SubViewport` in a `SubViewportContainer` shares the main `world_2d`, and its `Camera2D` follows the player. Optional circular mask shader on the container.

> The 4 setup steps, MinimapCamera and mask shader: [references/minimap.md](references/minimap.md)

## 7. Interaction Prompts

"Press [E] to interact": a HUD `Label` that follows an interactable's screen position each frame, shown and hidden by `body_entered` / `body_exited` of its `Area2D`. `InputMap.action_get_events(name)` gives the currently bound key.

> Prompt and Interactable `Area2D`: [references/interaction-prompts.md](references/interaction-prompts.md)

## 8. Checklist

Apply the items of the pieces you built.

**Every HUD**
- [ ] All HUD nodes are children of one `CanvasLayer` with `layer >= 1`
- [ ] Every update is driven by a signal: nothing polls game state in `_process`
- [ ] A running tween is killed before a new one starts
- [ ] Controls that take no input set `mouse_filter = MOUSE_FILTER_IGNORE`
- [ ] A world point is converted to a screen point with the canvas transform

**Health bar**
- [ ] `step` is `0.0`

**Score**
- [ ] The counter interpolates with `tween_method`: no jump cut

**Damage numbers**
- [ ] A pooled label hides when its tween ends and is never freed
- [ ] The pool is large enough that no label is reused mid-tween

**Notifications**
- [ ] The stack enforces `max_visible` and re-checks the queue after each dismissal
- [ ] Auto-dismiss uses a `Timer` child of the toast, freed with it; a pending `await get_tree().create_timer()` is not

**Minimap**
- [ ] The `SubViewport` shares the main `world_2d` and has `render_target_update_mode = UPDATE_ALWAYS`
- [ ] Each view's cull mask shows only its intended layers

**Interaction prompt**
- [ ] The interactable's position is converted every frame, not cached
- [ ] The key text comes from `InputMap.action_get_events()`

### Verify in the running game

Run the scene (F6); do the checks of your pieces:

1. Move and zoom the camera. HUD elements keep their screen position and size.
2. Take damage quickly. The bar animates to each value; damage numbers appear at the hit point, also after more hits than the pool size.
3. Click the world through a HUD area. The game gets the click.
4. Score: award points. The counter counts up to the new total.
5. Notifications: push `max_visible + 3` messages. At most `max_visible` show; the rest follow in order.
6. Minimap: the player dot shows on the minimap and not in the main view, and the map follows the player.
7. Prompt: enter the area, the prompt shows the bound key; rebind and re-enter, the text changes; leave, it hides.

A failure of 1-3 means a node outside the `CanvasLayer`, a bad world-to-screen step, or a `Control` at `STOP`. If a check still fails after 2 fix attempts, stop and report the check, what you tried and what you saw to whoever gave you the task.
