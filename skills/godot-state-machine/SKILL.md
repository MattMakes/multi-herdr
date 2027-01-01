---
name: godot-state-machine
description: Use when implementing state machines in Godot - enum-based, node-based, and resource-based FSM patterns with trade-offs. Also covers pushdown state stacks with pause and resume, transition guards, re-entrant transition queuing, enter payloads, timed states, state_changed observers for AnimationTree travel and sound, transition history, an on-screen state label and utility scoring.
---

# State Machines in Godot 4.3+

Goal: pick the simplest state machine pattern that fits the object's real complexity, and build it so that every state has clear enter and exit behavior and every transition is explicit.

- **Versions.** The patterns do not depend on the engine version. The listings in this file and in `references/hierarchical-and-parallel.md` target Godot 4.3+ with no deprecated APIs. The 2 other references (`pushdown-and-transitions.md`, `observers-debug-and-utility.md`) were checked on Godot 4.7 only, and their typed dictionaries (`Dictionary[StringName, Array]`) need Godot 4.4 or later: on an older engine use an untyped `Dictionary`. Run `godot --version` in the project before you rely on either.
- **Language.** Write in the language the project already uses. The listings here are GDScript. The C# base classes are in `references/hierarchical-and-parallel.md`; the enum pattern translates line for line (`match` becomes `switch`).
- **Existing code.** If the project already has a state machine, extend it in its own style and do not paste a second one beside it. The listings are shapes to adapt: change the `entity` type (`CharacterBody2D` here) and the state names to the project's own.
- **When unsure.** If two patterns fit, or an existing machine cannot take the change without a rewrite, ask whoever gave you the task, once, with your recommendation. With nobody to ask, take the simpler pattern, record the question in your result and continue.

> **Related skills:** **godot-player-controller** for movement state integration, **godot-ai-navigation** for AI state patterns, **godot-resource-pattern** for resource-based state configuration, **godot-animation-system** for AnimationTree states driven by FSM, **godot-dialogue-system** for dialogue flow as a state machine, **godot-ability-system** for caster state gating (casting/stunned), **godot-limboai** for the LimboAI addon's HSM (`BTState`) if you need a behavior tree alongside your FSM, **godot-beehave** for a GDScript-only BT alternative.

> **When to reach for an addon:** This skill covers the built-in FSM patterns (enum, node-based, resource-based). If your agent needs a full behavior tree, see **godot-limboai** (C++ + HSM) or **godot-beehave** (pure GDScript) instead. Each addon skill states the Godot version it needs.

---

## 1. Approach Comparison

| Approach       | Complexity | Best For                                               |
|----------------|------------|--------------------------------------------------------|
| Enum-Based     | Low        | Simple objects, fewer than 5 states, no enter/exit logic |
| Node-Based     | Medium     | Characters with complex behavior                       |
| Resource-Based | High       | Data-driven or editor-configurable AI                  |

The state counts in this skill (5, about 8) are rough guides. The real test is duplicated enter/exit code and mixed concerns: when either shows, move up.

---

## 2. Approach 1: Enum-Based (Simplest)

Use when you have a small number of states and no significant enter/exit logic.

### GDScript

```gdscript
extends CharacterBody2D

enum State { IDLE, PATROL, CHASE, ATTACK }

@export var patrol_range: float = 200.0
@export var chase_range: float = 300.0
@export var attack_range: float = 50.0
@export var speed: float = 80.0

var current_state: State = State.IDLE
var patrol_target: Vector2 = Vector2.ZERO

@onready var player: Node2D = get_tree().get_first_node_in_group("player")


func _physics_process(delta: float) -> void:
	match current_state:
		State.IDLE:
			_state_idle()
		State.PATROL:
			_state_patrol()
		State.CHASE:
			_state_chase()
		State.ATTACK:
			_state_attack()

	move_and_slide()


func _state_idle() -> void:
	velocity = Vector2.ZERO
	if _player_in_range(chase_range):
		current_state = State.CHASE
	elif randf() < 0.005:
		patrol_target = global_position + Vector2(randf_range(-patrol_range, patrol_range), 0.0)
		current_state = State.PATROL


func _state_patrol() -> void:
	var direction := (patrol_target - global_position)
	if direction.length() < 4.0:
		current_state = State.IDLE
		return
	velocity = direction.normalized() * speed
	if _player_in_range(chase_range):
		current_state = State.CHASE


func _state_chase() -> void:
	if not is_instance_valid(player):
		current_state = State.IDLE
		return
	if _player_in_range(attack_range):
		current_state = State.ATTACK
		return
	if not _player_in_range(chase_range):
		current_state = State.PATROL
		return
	velocity = (player.global_position - global_position).normalized() * speed


func _state_attack() -> void:
	velocity = Vector2.ZERO
	if not _player_in_range(attack_range):
		current_state = State.CHASE


func _player_in_range(range: float) -> bool:
	if not is_instance_valid(player):
		return false
	return global_position.distance_to(player.global_position) <= range
```

> **When to upgrade away from enum-based:**
> - Enter/exit logic starts duplicating across state methods
> - Animation sync requires explicit enter/exit hooks
> - The `match`/`switch` block grows beyond ~100 lines

---

## 3. Approach 2: Node-Based (Recommended for Characters)

Each state is its own node. The `StateMachine` node delegates input and process calls to whichever state is active, and states trigger transitions by name.

### Scene Tree

```
Player (CharacterBody2D)
└── StateMachine (Node)
    ├── Idle  (State)
    ├── Run   (State)
    ├── Jump  (State)
    └── Attack (State)
```

### State Base Class

**GDScript (`state.gd`)**

```gdscript
class_name State
extends Node

## Populated by StateMachine._ready()
var entity: CharacterBody2D
var state_machine: StateMachine


## Called when this state becomes active.
func enter() -> void:
	pass


## Called when this state is deactivated.
func exit() -> void:
	pass


## Mirrors _process. Return a state name string to transition, or "" to stay.
func update(delta: float) -> String:
	return ""


## Mirrors _physics_process. Return a state name string to transition, or "".
func physics_update(delta: float) -> String:
	return ""


## Mirrors _unhandled_input.
func handle_input(event: InputEvent) -> String:
	return ""
```

### StateMachine Class

**GDScript (`state_machine.gd`)**

```gdscript
class_name StateMachine
extends Node

@export var initial_state: State

var current_state: State
var states: Dictionary = {}


func _ready() -> void:
	for child in get_children():
		if child is State:
			states[child.name] = child
			child.entity = owner as CharacterBody2D
			child.state_machine = self

	assert(initial_state != null, "StateMachine: set initial_state in the Inspector")
	current_state = initial_state
	current_state.enter()


func _unhandled_input(event: InputEvent) -> void:
	var next := current_state.handle_input(event)
	if next:
		transition_to(next)


func _process(delta: float) -> void:
	var next := current_state.update(delta)
	if next:
		transition_to(next)


func _physics_process(delta: float) -> void:
	var next := current_state.physics_update(delta)
	if next:
		transition_to(next)


func transition_to(state_name: String) -> void:
	if not states.has(state_name):
		push_error("StateMachine: unknown state '%s'" % state_name)
		return
	current_state.exit()
	current_state = states[state_name]
	current_state.enter()
```

`initial_state` must be set: every callback calls a method on `current_state`, so the `assert` stops a machine that has none at start-up.

### Concrete Example: IdleState

**GDScript (`idle_state.gd`)**

```gdscript
class_name IdleState
extends State


func enter() -> void:
	entity.get_node("AnimationPlayer").play("idle")


func physics_update(delta: float) -> String:
	if not entity.is_on_floor():
		return "Jump"
	if Input.get_axis("move_left", "move_right") != 0.0:
		return "Run"
	return ""


func handle_input(event: InputEvent) -> String:
	if event.is_action_pressed("jump") and entity.is_on_floor():
		return "Jump"
	if event.is_action_pressed("attack"):
		return "Attack"
	return ""
```

---

## 4. Approach 3: Resource-Based (Data-Driven)

Use when designers need to configure states in the Godot Inspector without modifying code.

### StateData Resource

```gdscript
class_name StateData
extends Resource

@export var state_name: String = ""
@export var animation_name: String = ""
@export var move_speed: float = 0.0
@export var can_transition_to: Array[String] = []
```

A `StateData` entry holds tuning data and the allowed transitions; it holds no behavior. The controller below owns the list, checks `can_transition_to` before a switch and applies `animation_name`; movement code reads `current.move_speed`. Behavior that differs in kind between states (not only in numbers) stays in code: keep an enum or node-based machine for it, and let it read the active entry.

```gdscript
extends CharacterBody2D

@export var states: Array[StateData] = []

var current: StateData


func _ready() -> void:
	assert(not states.is_empty(), "states is empty")
	current = states[0]


func transition_to(state_name: String) -> bool:
	if state_name not in current.can_transition_to:
		push_error("%s -> %s is not allowed" % [current.state_name, state_name])
		return false
	for data in states:
		if data.state_name == state_name:
			current = data
			$AnimationPlayer.play(data.animation_name)
			return true
	push_error("unknown state '%s'" % state_name)
	return false
```

The first entry as the initial state and the `AnimationPlayer` child are choices of this sketch: change them to fit the project.

---

## 5. Hierarchical and Parallel State Machines

When a flat FSM grows beyond about 8 states or spans multiple concerns (movement + combat + animation), split into **hierarchical** machines (states own sub-state machines, e.g. `OnGround` containing `Idle/Walk/Run`) or **parallel** machines (independent FSMs for movement, combat, animation running side-by-side). Both keep state counts additive instead of multiplicative.

See [references/hierarchical-and-parallel.md](references/hierarchical-and-parallel.md) for full scene trees, `HierarchicalState` base class, parallel-machine character example, and a "which to choose" comparison table, in GDScript and C#.

---

## 6. Decision Flowchart

```
Start
  │
  ▼
Fewer than 5 states and
no enter/exit logic?
  ├─ Yes ──────────────────────────────────► Enum-Based
  └─ No
       │
       ▼
     Multiple independent concerns
     (movement + combat + animation)?
       ├─ Yes ──────────────────────────────► Parallel State Machines
       └─ No
            │
            ▼
          States naturally nest
          (sub-states within states)?
            ├─ Yes ────────────────────────► Hierarchical State Machine
            └─ No
                 │
                 ▼
               Designers need to configure
               states in the Inspector?
                 ├─ Yes ──────────────────► Resource-Based
                 └─ No ──────────────────► Node-Based
```

Then read the symptoms in section 7: each one adds a feature to the pattern you chose.

---

## 7. Interrupts, Guards, Observers and Utility

Add one of these only when its symptom shows.

| Symptom | Add | Where |
|---------|-----|-------|
| A state must interrupt another and later give control back (stun, pause menu, dialogue) | Pushdown stack | [pushdown-and-transitions.md](references/pushdown-and-transitions.md) |
| A state needs data when it starts, or ends after a fixed time | Enter payload, timed state | same file |
| An illegal transition happened (`Dead -> Idle`) | Guard table | same file |
| A state asks for a transition inside its own `enter()` or `exit()` | Queued transition | same file |
| States call animation and audio code directly, or a transition bug is hard to reproduce | `state_changed` observers, transition history, on-screen state label | [observers-debug-and-utility.md](references/observers-debug-and-utility.md) |
| An AI picks between many actions and the transition table gets large | Utility selection | same file |

The reference listings are standalone, each with its own small contract. The section 3 `StateMachine` is the base. To add a feature to it:

- **Observers, history, label:** declare `signal state_changed(previous: StringName, current: StringName)` and emit it in `transition_to()` after the new state's `enter()`, with the names of the 2 state nodes.
- **Guards:** check the allowed-transition table at the top of `transition_to()` and refuse before `exit()` runs.
- **Queue:** put the `_busy` / `_queued` lines of the reference around the body of `transition_to()`.
- **Payload:** add a `msg: Dictionary = {}` parameter to `enter()` in `State` and in every state, and pass it through `transition_to()`.

Use `StateStack` in place of the section 3 machine when states must pause and resume. Its states do not return a state name: the caller pushes and pops. With utility selection the machine picks the state from the scores, so states do not return a name either.

---

## 8. Implementation Checklist

Done when every line that applies holds and the last line was observed in a run:

- [ ] Chose the approach that matches actual complexity (enum / node / resource)
- [ ] Node-based and above: every state has explicit `enter()` and `exit()` methods (or equivalent)
- [ ] All transitions are named explicitly, with no implicit fallthrough between states. A guard table (section 7) makes an unlisted one fail loudly
- [ ] Animations are started in `enter()` and cleaned up in `exit()` where needed
- [ ] No circular transition loops that could cause infinite recursion in a single frame. The transition history shows 2 transitions in the same physics frame; a queued transition makes a request from inside `enter()` or `exit()` safe (both in section 7)
- [ ] Flat FSM is replaced with hierarchical or parallel when states exceed about 8 or span multiple concerns
- [ ] Parallel state machines don't modify the same state (e.g., both setting velocity): one concern per machine
- [ ] Verified: ran the scene, drove every transition once and confirmed the order with the on-screen state label or the transition history (section 7). If the scene cannot be run, say so in your result and list the transitions that were not checked
