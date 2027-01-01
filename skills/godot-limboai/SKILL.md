---
name: godot-limboai
description: Use when using the LimboAI addon — behavior trees and hierarchical state machines (C++ GDExtension) with a visual editor, BTTask subclassing, and a blackboard
---

# LimboAI

> **Related skills:** **godot-ai-navigation** for movement the tasks drive, **godot-state-machine** for core-engine FSM (when you don't need an addon), **godot-brainstorming** for choosing an AI approach, **godot-beehave** for the lighter GDScript-only behavior tree that section 1 compares.

> **Goal:** give a Godot agent (enemy, NPC) working AI with LimboAI (a behavior tree, a state machine, or both) so that the closing checklist holds.

> **Addon:** LimboAI · source: https://github.com/limbonaut/limboai · C++. GDExtension build: GDScript only. Engine-module build (custom engine): **required for C#**.
>
> **Version rule:** the supported Godot version is the one the upstream README gives for the LimboAI release you install, not `compatibility_minimum` in the shipped `.gdextension` manifest (only the lowest API that Godot will load; do not edit it). Verified against v1.8.0: GDExtension on Godot 4.6+, module build on Godot 4.7. Check the project's version with `godot --version` or `config/features` in `project.godot`.

---

## 1. When to use LimboAI

| Approach | Best for |
|---|---|
| Core-engine FSM (`godot-state-machine` skill) | Simple agents, < 5 states, no addon |
| **Beehave** (GDScript addon) | Lightweight BT, GDScript-only projects |
| **LimboAI** | BT **and** HSM together, visual editor and debugger, C++ task speed, C# support (module build) |

Inside LimboAI the structure is your decision: report which you picked and why. Starting points:

| Structure | When |
|---|---|
| `LimboHSM` | A few distinct modes with clear events between them (idle, patrol, combat) |
| Behavior tree | Prioritized, reactive decisions inside one mode (attack in range, else approach) |
| HSM of `BTState`s ([references/hsm.md](references/hsm.md)) | Both: each mode runs its own tree |

---

## 2. Install & setup

### GDExtension (recommended, no custom engine)

1. **Godot AssetLib** → search "LimboAI" → Download → Reload project.  
   Or download from GitHub Releases and place `addons/limboai/` in `res://addons/limboai/`.
2. Enable the plugin: **Project → Project Settings → Plugins** → tick LimboAI.
3. Check: `var p: BTPlayer` parses in a script.

**GDExtension limitations:** no in-editor documentation tooltips; no inspector editor for `BBParam` properties (a parameter type not used here; read its class reference first).

### Module version (C# or full editor integration)

Download pre-compiled editor + export templates from [GitHub Releases](https://github.com/limbonaut/limboai/releases). Requires the custom engine for export. Required before any C# example compiles: add the NuGet package that the module build ships as a local source (`dotnet nuget add source path/to/nupkgs --name LimboNugetSource`), then follow the upstream C# setup page. Write only the language the project already uses.

---

## 3. Behavior trees

- **Agent**: the node the AI controls: the parent of `BTPlayer`, or the node passed to `hsm.initialize()`. Tasks and states read it as `agent`.
- **Tick**: one run of the tree. Each task returns a **status**: `SUCCESS`, `FAILURE` or `RUNNING` (tick me again).

A `BehaviorTree` resource holds the task tree and `BTPlayer` runs it. Add `BTPlayer` as a child of the agent node and assign a `BehaviorTree` resource.

### Building the tree

A tree is composites over leaf tasks (section 4), ticked from the root down; each task returns its status to its parent.

- **Sequence**: children in order; fails at the first failure, succeeds when all succeed.
- **Selector**: children in order; succeeds at the first success, fails when all fail. Order is priority.
- **Decorator**: wraps one child and changes its result or timing (invert, repeat, cooldown).

Example with the section 4 tasks (`Attack` is yours to write): `BTDynamicSelector[ Sequence[InRange, Attack], MoveToward ]` attacks when in range else approaches. It restarts at the first child each tick; a plain one resumes its `RUNNING` child.

Author the `BehaviorTree` in the LimboAI editor panel and assign the saved resource (for example `res://ai/trees/patrol.tres`) to `BTPlayer`, or build it in code (the way without editor access). The other class names and the tree-building calls are in the class reference of your release.

### GDScript

```gdscript
# EnemyAI.gd - assign behavior_tree in the Inspector or here
extends CharacterBody2D

@onready var bt_player: BTPlayer = $BTPlayer

func _ready() -> void:
    # BTPlayer starts executing automatically (active = true by default).
    # Connect to updated(status) to react when the tree finishes.
    bt_player.updated.connect(_on_bt_updated)

func _on_bt_updated(status: int) -> void:
    if status == BT.SUCCESS:
        bt_player.restart()  # loop the tree
```

### C#

```csharp
// EnemyAI.cs
using Godot;

public partial class EnemyAI : CharacterBody2D
{
    [Export] private BTPlayer _btPlayer;

    public override void _Ready()
    {
        _btPlayer.Updated += OnBtUpdated;
    }

    private void OnBtUpdated(int status)
    {
        if (status == (int)BT.Status.Success)
            _btPlayer.Restart();
    }
}
```

`BTPlayer.UpdateMode` controls when the tree ticks: `IDLE` (every `_process`), `PHYSICS` (every `_physics_process`, default), or `MANUAL` (call `bt_player.update(delta)` yourself).

---

## 4. Custom tasks

Subclass `BTAction` (multi-tick work) or `BTCondition` (immediate check). Annotate with `@tool` so `_generate_name()` and `_get_configuration_warnings()` work in the editor. Place scripts under `res://ai/tasks/`; subfolders become task categories.

### GDScript

```gdscript
@tool
extends BTAction
## Moves the agent toward a blackboard position each tick.

@export var target_pos_var: StringName = &"target_pos"
@export var speed: float = 200.0

func _generate_name() -> String:
    return "MoveToward %s" % LimboUtility.decorate_var(target_pos_var)

func _setup() -> void:
    pass  # one-time init; agent and blackboard are available here

func _enter() -> void:
    pass  # called when task transitions from non-RUNNING → RUNNING

func _tick(delta: float) -> Status:
    var target: Vector2 = blackboard.get_var(target_pos_var, Vector2.ZERO)
    if agent.global_position.distance_to(target) < 5.0:
        return SUCCESS
    agent.velocity = agent.global_position.direction_to(target) * speed
    agent.move_and_slide()
    return RUNNING

func _exit() -> void:
    pass  # cleanup after SUCCESS or FAILURE
```

```gdscript
@tool
extends BTCondition
## Returns SUCCESS if the agent is within range of a target node.

@export var target_var: StringName = &"target"
@export var distance_max: float = 150.0

var _max_sq: float

func _setup() -> void:
    _max_sq = distance_max * distance_max

func _tick(_delta: float) -> Status:
    var target: Node2D = blackboard.get_var(target_var, null)
    if not is_instance_valid(target):
        return FAILURE
    var in_range := agent.global_position.distance_squared_to(
        target.global_position) <= _max_sq
    return SUCCESS if in_range else FAILURE
```

### C#

```csharp
// MoveTowardTask.cs - place in res://ai/tasks/
using Godot;

[Tool]
public partial class MoveTowardTask : BTAction
{
    [Export] public StringName TargetPosVar { get; set; } = "target_pos";
    [Export] public float Speed { get; set; } = 200f;

    public override string _GenerateName() =>
        $"MoveToward {LimboUtility.DecorateVar(TargetPosVar)}";

    public override void _Setup() { }

    public override void _Enter() { }

    public override Status _Tick(double delta)
    {
        var target = (Vector2)Blackboard.GetVar(TargetPosVar, Vector2.Zero);
        var body = (CharacterBody2D)Agent;
        if (body.GlobalPosition.DistanceTo(target) < 5f)
            return Status.Success;
        body.Velocity = body.GlobalPosition.DirectionTo(target) * Speed;
        body.MoveAndSlide();
        return Status.Running;
    }

    public override void _Exit() { }
}
```

```csharp
// InRangeCondition.cs
using Godot;

[Tool]
public partial class InRangeCondition : BTCondition
{
    [Export] public StringName TargetVar { get; set; } = "target";
    [Export] public float DistanceMax { get; set; } = 150f;

    private float _maxSq;

    public override void _Setup() => _maxSq = DistanceMax * DistanceMax;

    public override Status _Tick(double delta)
    {
        var target = Blackboard.GetVar(TargetVar, default(Variant)).As<Node2D>();
        if (!GodotObject.IsInstanceValid(target))
            return Status.Failure;
        var agent2D = (Node2D)Agent;
        bool inRange = agent2D.GlobalPosition.DistanceSquaredTo(
            target.GlobalPosition) <= _maxSq;
        return inRange ? Status.Success : Status.Failure;
    }
}
```

Task lifecycle: `_setup()` once before first tick → `_enter()` when status transitions from non-RUNNING → `_tick(delta)` every execution → `_exit()` after SUCCESS or FAILURE.

---

## 5. Blackboard

The `Blackboard` is a `RefCounted` key/value store shared by all tasks in a tree. Use `StringName` keys (`&"key"`) and export them as task properties so the inspector shows a picker.

```gdscript
@tool
extends BTAction

@export var speed_var: StringName = &"speed"
@export var target_var: StringName = &"target"

func _tick(delta: float) -> Status:
    # Read with a default; use no type annotation for object vars
    # to avoid errors if the stored instance was freed.
    var speed: float = blackboard.get_var(speed_var, 100.0)
    var obj = blackboard.get_var(target_var, null)
    if not is_instance_valid(obj):
        return FAILURE

    # Write back
    blackboard.set_var(speed_var, speed * 1.1)
    return RUNNING
```

C#: there is no generic `GetVar<T>`; cast the returned `Variant` as the section 4 tasks do.

Other methods: `has_var(name)`, `erase_var(name)`, `print_state()` (debug); `bind_var_to_property(name, obj, prop)` ties a variable to an object's property; `link_var(name, target_bb, target_name)` ties it to a variable of another blackboard.

`BlackboardPlan` defines the variable schema (types, defaults, hints) and is edited in the Inspector on `BTPlayer` or `LimboHSM`. Call `blackboard_plan.create_blackboard(scene_root)` to create a `Blackboard` at runtime; as `scene_root` (and for `set_scene_root_hint` in the reference) pass what the examples pass: `self` in the agent script.

---

## 6. Hierarchical state machine (LimboHSM)

`LimboHSM` is a `LimboState` node that manages child `LimboState` nodes. Transitions fire when a state calls `dispatch(event)`. An event is a `StringName`; `EVENT_FINISHED` is the one every `LimboState` already has, for "this state is done". See [references/hsm.md](references/hsm.md) for the C# form of both scripts below and advanced patterns (any-state transitions, `BTState`, nested HSMs, guards).

### GDScript - scene-tree setup

```gdscript
# Character.gd - scene tree: Character → LimboHSM → IdleState, MoveState
extends CharacterBody2D

@onready var hsm: LimboHSM = $LimboHSM
@onready var idle: LimboState = $LimboHSM/IdleState
@onready var move: LimboState = $LimboHSM/MoveState

func _ready() -> void:
    hsm.add_transition(idle, move, idle.EVENT_FINISHED)
    hsm.add_transition(move, idle, move.EVENT_FINISHED)
    hsm.initialize(self)
    hsm.set_active(true)
```

### GDScript - state script

```gdscript
# IdleState.gd
extends LimboState

func _setup() -> void:
    pass  # agent and blackboard available; runs once during hsm.initialize()

func _enter() -> void:
    agent.get_node("AnimationPlayer").play("idle")

func _exit() -> void:
    pass

func _update(delta: float) -> void:
    if Input.get_vector(&"ui_left", &"ui_right", &"ui_up", &"ui_down").length() > 0.1:
        dispatch(EVENT_FINISHED)
```

---

## Implementation checklist

Done when each line that applies holds:

- [ ] `BTPlayer` added as a child of the agent; `behavior_tree` resource assigned
- [ ] Custom tasks annotated with `@tool` (GDScript) or `[Tool]` (C#) for editor display
- [ ] Every `_tick` returns `SUCCESS`, `FAILURE`, or `RUNNING`, never `void`/`null`
- [ ] Blackboard keys documented as exported `StringName` properties (suffix `_var`)
- [ ] C# Blackboard reads cast the `Variant` explicitly (`(float)Blackboard.GetVar(...)`)
- [ ] C# uses module build (not GDExtension) for C# support
- [ ] `BTPlayer.updated` signal used (not deprecated `behavior_tree_finished`)
- [ ] HSM: all `LimboState` nodes wired with `add_transition` before `initialize()`
- [ ] HSM: `set_active(true)` called after `initialize()`
- [ ] HSM transitions are exhaustive: every reachable state has an exit path
- [ ] `BBParam` inspector binding: use module build; GDExtension lacks the param editor UI
- [ ] Runtime: the scene runs without script errors and you saw each requested behavior (visual debugger, `blackboard.print_state()`, or a `print` in each `_enter`)

### When blocked

Stop and report, with no workaround, when the addon, a supported Godot version, the module build (for C#) or editor access (to enable the plugin) is missing, when `BTPlayer` or `LimboHSM` is not found after the install, or when the same fix failed 2 times. Report to whoever gave you the task: what is missing, what you checked, what you recommend. Ask once; with nobody to ask, record the question in your result and continue with the rest.
