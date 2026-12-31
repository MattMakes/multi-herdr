# LimboAI: Advanced HSM Patterns

> Deep-dive reference for `LimboHSM` + `LimboState` + `BTState`. Load when you need the C# form of the basic setup, any-state transitions, guard callables, nested HSMs, or HSM + BT bridging via `BTState`.

---

## Basic setup in C#

The C# form of both scripts of SKILL.md section 6. C# needs the module build (SKILL.md section 2).

### Scene-tree setup

```csharp
// Character.cs
using Godot;

public partial class Character : CharacterBody2D
{
    [Export] private LimboHSM _hsm;
    [Export] private LimboState _idle;
    [Export] private LimboState _move;

    public override void _Ready()
    {
        _hsm.AddTransition(_idle, _move, _idle.EventFinished);
        _hsm.AddTransition(_move, _idle, _move.EventFinished);
        _hsm.Initialize(this);
        _hsm.SetActive(true);
    }
}
```

### State script

```csharp
// IdleState.cs
using Godot;

public partial class IdleState : LimboState
{
    public override void _Setup() { }

    public override void _Enter()
    {
        Agent.GetNode<AnimationPlayer>("AnimationPlayer").Play("idle");
    }

    public override void _Exit() { }

    public override void _Update(double delta)
    {
        if (Input.GetVector("ui_left", "ui_right", "ui_up", "ui_down").Length() > 0.1f)
            Dispatch(EventFinished);
    }
}
```

---

## Any-state transitions

Use `hsm.ANYSTATE` as `from_state` to define a transition that fires from any active state:

### GDScript

```gdscript
# From any state, dispatch "stunned" → go to StunnedState
hsm.add_transition(hsm.ANYSTATE, stunned_state, &"stunned")
hsm.add_transition(hsm.ANYSTATE, dead_state, &"died")
```

### C#

```csharp
_hsm.AddTransition(_hsm.Anystate, _stunnedState, "stunned");
_hsm.AddTransition(_hsm.Anystate, _deadState, "died");
```

---

## Guard callables

A guard prevents a transition from firing unless the callable returns `true`:

### GDScript

```gdscript
func _has_enough_health() -> bool:
    return agent.health > 0.0

func _ready() -> void:
    hsm.add_transition(idle_state, move_state, &"movement_started",
        _has_enough_health)
```

### C#

```csharp
private bool HasEnoughHealth() => _agent.Health > 0f;

public override void _Ready()
{
    _hsm.AddTransition(_idle, _move, "movement_started",
        Callable.From(HasEnoughHealth));
}
```

---

## Fluent (single-file) setup

Create states programmatically without scene-tree nodes: useful for procedural or data-driven characters:

### GDScript

```gdscript
func _init_hsm() -> void:
    var hsm := LimboHSM.new()
    add_child(hsm)

    var idle := LimboState.new().named("Idle") \
        .call_on_enter(func(): $AnimationPlayer.play("idle")) \
        .call_on_update(_idle_update)
    var move := LimboState.new().named("Move") \
        .call_on_enter(func(): $AnimationPlayer.play("walk")) \
        .call_on_update(_move_update)

    hsm.add_child(idle)
    hsm.add_child(move)
    hsm.add_transition(idle, move, &"movement_started")
    hsm.add_transition(move, idle, &"movement_ended")
    hsm.initialize(self)
    hsm.set_active(true)
```

### C#

```csharp
// Fluent chaining (.Named()/.CallOnEnter()) is GDScript-only via LimboState builder methods.
// In C# assign properties and connect signals instead.
private void InitHsm()
{
    var hsm = new LimboHSM();
    AddChild(hsm);

    var idle = new LimboState { Name = "Idle" };
    idle.Connect(LimboState.SignalName.Entered,
        Callable.From(() => GetNode<AnimationPlayer>("AnimationPlayer").Play("idle")));
    idle.Connect(LimboState.SignalName.Updated,
        Callable.From((double d) => IdleUpdate(d)));

    var move = new LimboState { Name = "Move" };
    move.Connect(LimboState.SignalName.Entered,
        Callable.From(() => GetNode<AnimationPlayer>("AnimationPlayer").Play("walk")));
    move.Connect(LimboState.SignalName.Updated,
        Callable.From((double d) => MoveUpdate(d)));

    hsm.AddChild(idle);
    hsm.AddChild(move);
    hsm.AddTransition(idle, move, "movement_started");
    hsm.AddTransition(move, idle, "movement_ended");
    hsm.Initialize(this);
    hsm.SetActive(true);
}
```

---

## BTState: bridging HSM and behavior trees

`BTState` is a `LimboState` that runs a `BehaviorTree` resource (author it first: SKILL.md section 3, "Building the tree"). When the BT returns `SUCCESS` it dispatches `success_event`; on `FAILURE` it dispatches `failure_event`. Use it to embed a BT inside an HSM state slot:

### GDScript

```gdscript
func _ready() -> void:
    var hsm := LimboHSM.new()
    add_child(hsm)

    var patrol := BTState.new()
    patrol.behavior_tree = preload("res://ai/trees/patrol.tres")
    patrol.set_scene_root_hint(self)  # call before initialize()
    # patrol.success_event = &"patrol_done"  # default is &"success"

    hsm.add_child(patrol)
    hsm.initial_state = patrol
    hsm.initialize(self)
    hsm.set_active(true)
```

### C#

```csharp
public override void _Ready()
{
    var hsm = new LimboHSM();
    AddChild(hsm);

    var patrol = new BTState();
    patrol.BehaviorTree = GD.Load<BehaviorTree>("res://ai/trees/patrol.tres");
    patrol.SetSceneRootHint(this);  // call before Initialize()

    hsm.AddChild(patrol);
    hsm.InitialState = patrol;
    hsm.Initialize(this);
    hsm.SetActive(true);
}
```

---

## Nested HSMs

`LimboHSM` inherits `LimboState`, so a `LimboHSM` can be a child state of another `LimboHSM`. Use this to group states that share exits: for example a `Combat` HSM with `Aim`, `Fire` and `Reload` inside a root HSM with `Idle` and `Combat`. A transition from the `Combat` node leaves whichever substate is active.

Rules (from the `LimboHSM` class reference and `hsm/limbo_hsm.cpp` of the release named in the SKILL.md header; check them against your release):

- Call `initialize()` and `set_active(true)` only on the root HSM. `initialize()` on a nested HSM fails with "initialize() must be called on the root HSM". The root initializes every child state, nested HSMs included.
- `update_mode` applies only to the root. The inspector hides it on a nested HSM.
- A nested HSM enters its `initial_state` each time it becomes active. If `initial_state` is not set, its first child is the initial state.
- An event goes from the active leaf state up to the root and stops at the first state that consumes it. A transition inside the nested HSM wins over a transition on the root with the same event.

### GDScript

```gdscript
# Scene tree: Character → RootHSM → IdleState, CombatHSM (LimboHSM) → AimState, FireState, ReloadState
@onready var root_hsm: Node = $RootHSM
@onready var idle_state: Node = $RootHSM/IdleState
@onready var combat_hsm: Node = $RootHSM/CombatHSM
@onready var aim_state: Node = $RootHSM/CombatHSM/AimState
@onready var fire_state: Node = $RootHSM/CombatHSM/FireState

func _ready() -> void:
    root_hsm.add_transition(idle_state, combat_hsm, &"enemy_seen")
    root_hsm.add_transition(combat_hsm, idle_state, &"enemy_lost")
    combat_hsm.initial_state = aim_state
    combat_hsm.add_transition(aim_state, fire_state, &"aimed")
    root_hsm.initialize(self)
    root_hsm.set_active(true)
```

### C#

```csharp
public override void _Ready()
{
    var rootHsm = GetNode("RootHSM");
    var idle = GetNode("RootHSM/IdleState");
    var combat = GetNode("RootHSM/CombatHSM");
    var aim = GetNode("RootHSM/CombatHSM/AimState");
    var fire = GetNode("RootHSM/CombatHSM/FireState");

    rootHsm.Call("add_transition", idle, combat, "enemy_seen");
    rootHsm.Call("add_transition", combat, idle, "enemy_lost");
    combat.Set("initial_state", aim);
    combat.Call("add_transition", aim, fire, "aimed");
    rootHsm.Call("initialize", this);
    rootHsm.Call("set_active", true);
}
```

Typed is the normal form, as in every other example: in a project, type the nodes as `LimboHSM` and `LimboState`, and in C# use `GetNode<LimboHSM>`, `AddTransition` and `InitialState`. The 2 blocks above use plain `Node` and calls by name only so that they parse where the addon is not installed.

---

## Dispatching events

Any state or external code can dispatch events. Events propagate from the leaf state up to the root:

### GDScript

```gdscript
# From inside a LimboState subclass:
dispatch(EVENT_FINISHED)           # use per-state shorthand
dispatch(&"stunned", damage_info)  # named event with cargo (an optional value sent with the event)

# From outside (e.g. the agent script):
hsm.dispatch(&"player_spotted")
```

### C#

```csharp
// From inside a LimboState subclass:
Dispatch(EventFinished);
Dispatch("stunned", damageInfo);

// From outside:
_hsm.Dispatch("player_spotted");
```

`dispatch()` returns `true` if an event was consumed by a transition. Unhandled events are silently ignored.
