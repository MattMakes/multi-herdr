---
name: godot-ability-system
description: Use when building character abilities - Resource-based abilities with cost/cooldown/cast, buffs/debuffs, stat modifiers, gameplay tags, and HUD binding. Optional extensions cover a global cooldown, shared cooldown groups, ability charges, combo finishers, per-caster state in shared Resources, saving cooldowns in game or real time, a capped experience curve, level-up rewards, skill trees with prerequisites, ranks and respec, derived stats and one damage formula.
---

# Ability System

Build a data-driven ability system from Godot-native parts: abilities are `Resource`s, an `AbilityComponent` node owns and runs them, and effects/stats/tags compose on top. No third-party addon required.

**Scope.** Build only the layers the task needs: sections 2-3 are the base, each reference is optional. The core rule below is fixed. Class names, field names, numbers and formulas are examples: fit them to the game's design and existing code, and say where you departed. If the project already has an ability or stat system, extend it; do not add a second one. Use the language the project uses: the C# blocks mirror the GDScript, and the optional extensions are GDScript only (port them by the same pattern).

> **Related skills:** **godot-resource-pattern** for the `Resource` data containers, **godot-component-system** for the component node pattern, **godot-event-bus** for cross-system ability events, **godot-state-machine** for caster states (e.g. casting/stunned), **godot-hud-system** for cooldown UI.

---

## 1. Architecture overview

An ability system in Godot 4.x has three layers (code in sections 2-3):

- **Data layer - `Ability` (Resource):** exported fields plus `can_activate(caster)` to validate preconditions and `activate(caster)` to execute. Designers create and balance abilities in the editor without touching code.
- **Behaviour layer - `AbilityComponent` (Node):** one node on any entity that uses abilities. It holds the granted set (`grant()`), enforces cost and cooldown, runs `try_activate()`, and reports through four signals so nothing couples to it.
- **Effects layer - stat modifiers, buffs/debuffs, gameplay tags:** abilities change a caster's `StatSet` (a Resource of named `StatModifier` entries). Gameplay tags are runtime labels such as `status.stunned`, kept in a `GameplayTagContainer` child node; they gate activation. Deep-dives:
  - [Stat modifiers and StatSet](references/stat-modifiers.md)
  - [Gameplay tags and conditions](references/tags-and-conditions.md)
  - [HUD binding for cooldowns and resource bars](references/ui-binding.md)

**Core rule:** *Data in Resources, behavior in the component, communication via signals.*

This separation means an `Ability` resource carries no Node references and can be safely duplicated, saved, and loaded as any other Godot Resource. The `AbilityComponent` owns runtime state (cooldown timers, active ability set), keeping `Ability` resources stateless and reusable across multiple casters simultaneously.

---

## 2. Abilities (cost / cooldown / cast)

### GDScript

```gdscript
# ability.gd
class_name Ability
extends Resource

@export var ability_name: String
@export var cost: float = 0.0
@export var cooldown: float = 1.0
@export var cast_time: float = 0.0

# Override in subclasses or compose via exported effect resources.
func can_activate(caster: Node) -> bool:
    return true

func activate(caster: Node) -> void:
    pass
```

```gdscript
# ability_component.gd
class_name AbilityComponent
extends Node

signal ability_activated(ability: Ability)
signal ability_failed(ability: Ability, reason: String)
signal cooldown_started(ability: Ability, duration: float)
signal cooldown_finished(ability: Ability)

@export var resource_pool: float = 100.0  # mana/energy, not a Godot Resource

var _granted: Dictionary = {}        # ability_name -> Ability
var _cooldowns: Dictionary = {}      # ability_name -> seconds remaining
var _casting: Ability = null         # ability whose cast_time is running

func grant(ability: Ability) -> void:
    _granted[ability.ability_name] = ability

func _process(delta: float) -> void:
    for name in _cooldowns.keys():
        _cooldowns[name] -= delta
        if _cooldowns[name] <= 0.0:
            _cooldowns.erase(name)
            if _granted.has(name):
                cooldown_finished.emit(_granted[name])

func try_activate(ability_name: String) -> bool:
    var ability: Ability = _granted.get(ability_name)
    if ability == null:
        return false
    if _casting != null:
        ability_failed.emit(ability, "casting")
        return false
    if _cooldowns.has(ability_name):
        ability_failed.emit(ability, "on_cooldown")
        return false
    if resource_pool < ability.cost:
        ability_failed.emit(ability, "insufficient_resource")
        return false
    if not ability.can_activate(get_parent()):
        ability_failed.emit(ability, "conditions_unmet")
        return false
    resource_pool -= ability.cost
    if ability.cast_time > 0.0:
        _casting = ability
        # process_always = false: the cast pauses with the scene tree.
        get_tree().create_timer(ability.cast_time, false).timeout.connect(_finish_cast.bind(ability))
    else:
        _finish_cast(ability)
    return true

func _finish_cast(ability: Ability) -> void:
    _casting = null
    ability.activate(get_parent())
    _cooldowns[ability.ability_name] = ability.cooldown
    cooldown_started.emit(ability, ability.cooldown)
    ability_activated.emit(ability)
```

`try_activate()` returns true when the ability starts. With `cast_time > 0` the cost is paid at once, and `activate()`, the cooldown and `ability_activated` follow when the cast timer ends.

### C#

```csharp
// Ability.cs
using Godot;

[GlobalClass]
public partial class Ability : Resource
{
    [Export] public string AbilityName { get; set; } = "";
    [Export] public float Cost { get; set; } = 0.0f;
    [Export] public float Cooldown { get; set; } = 1.0f;
    [Export] public float CastTime { get; set; } = 0.0f;

    public virtual bool CanActivate(Node caster) => true;
    public virtual void Activate(Node caster) { }
}
```

```csharp
// AbilityComponent.cs
using Godot;
using System.Collections.Generic;

public partial class AbilityComponent : Node
{
    [Signal] public delegate void AbilityActivatedEventHandler(Ability ability);
    [Signal] public delegate void AbilityFailedEventHandler(Ability ability, string reason);
    [Signal] public delegate void CooldownStartedEventHandler(Ability ability, float duration);
    [Signal] public delegate void CooldownFinishedEventHandler(Ability ability);

    [Export] public float ResourcePool { get; set; } = 100.0f;

    private readonly Dictionary<string, Ability> _granted = new();
    private readonly Dictionary<string, float> _cooldowns = new();
    private Ability? _casting;

    public void Grant(Ability ability) => _granted[ability.AbilityName] = ability;

    public override void _Process(double delta)
    {
        foreach (var name in new List<string>(_cooldowns.Keys))
        {
            _cooldowns[name] -= (float)delta;
            if (_cooldowns[name] <= 0.0f)
            {
                _cooldowns.Remove(name);
                if (_granted.TryGetValue(name, out var finished))
                    EmitSignal(SignalName.CooldownFinished, finished);
            }
        }
    }

    public bool TryActivate(string abilityName)
    {
        if (!_granted.TryGetValue(abilityName, out var ability)) return false;
        if (_casting != null)
        {
            EmitSignal(SignalName.AbilityFailed, ability, "casting");
            return false;
        }
        if (_cooldowns.ContainsKey(abilityName))
        {
            EmitSignal(SignalName.AbilityFailed, ability, "on_cooldown");
            return false;
        }
        if (ResourcePool < ability.Cost)
        {
            EmitSignal(SignalName.AbilityFailed, ability, "insufficient_resource");
            return false;
        }
        if (!ability.CanActivate(GetParent()))
        {
            EmitSignal(SignalName.AbilityFailed, ability, "conditions_unmet");
            return false;
        }
        ResourcePool -= ability.Cost;
        if (ability.CastTime > 0f)
        {
            _casting = ability;
            GetTree().CreateTimer(ability.CastTime, false).Timeout += () => FinishCast(ability);
        }
        else
        {
            FinishCast(ability);
        }
        return true;
    }

    private void FinishCast(Ability ability)
    {
        _casting = null;
        ability.Activate(GetParent());
        _cooldowns[ability.AbilityName] = ability.Cooldown;
        EmitSignal(SignalName.CooldownStarted, ability, ability.Cooldown);
        EmitSignal(SignalName.AbilityActivated, ability);
    }
}
```

---

## 3. Buffs & debuffs (timed effects)

Effects are `Resource` subclasses: designers create them in the editor and abilities apply them. An `EffectHolder` node owns the runtime: it tracks elapsed time, calls periodic ticks, and removes effects when they expire.

### GDScript

```gdscript
# effect.gd
class_name Effect
extends Resource

@export var effect_name: String
@export var duration: float = 5.0       # seconds; <= 0 means instant
@export var tick_interval: float = 0.0  # 0 = no periodic tick

func on_apply(target: Node) -> void: pass
func on_tick(target: Node) -> void: pass
func on_expire(target: Node) -> void: pass
```

```gdscript
# effect_holder.gd
class_name EffectHolder
extends Node

signal effect_applied(effect: Effect)
signal effect_expired(effect: Effect)

# effect -> [elapsed, tick_accum]
var _active: Dictionary = {}

func apply_effect(effect: Effect) -> void:
    if _active.has(effect):
        _active[effect][0] = 0.0  # refresh: the same Effect resource restarts its duration
        effect_applied.emit(effect)
        return
    effect.on_apply(get_parent())
    effect_applied.emit(effect)
    if effect.duration <= 0.0:
        effect.on_expire(get_parent())
        effect_expired.emit(effect)
        return
    _active[effect] = [0.0, 0.0]

func _process(delta: float) -> void:
    var to_remove: Array = []
    for effect in _active:
        _active[effect][0] += delta
        if effect.tick_interval > 0.0:
            _active[effect][1] += delta
            if _active[effect][1] >= effect.tick_interval:
                _active[effect][1] -= effect.tick_interval
                effect.on_tick(get_parent())
        if effect.duration > 0.0 and _active[effect][0] >= effect.duration:
            to_remove.append(effect)
    for effect in to_remove:
        _active.erase(effect)
        effect.on_expire(get_parent())
        effect_expired.emit(effect)
```

### C#

`Effect.cs` and `EffectHolder.cs` are printed once, in [references/tags-and-conditions.md](references/tags-and-conditions.md) section 3. They are these two classes plus the immunity lines, which are named there; leave those lines out if the game has no tags.

> **Refresh or stack by source:** `_active` is keyed by the `Effect` object. Re-applying the same resource (one ability re-casting its own buff) refreshes the duration without a second `on_apply`. A different resource (another source, or `effect.duplicate()` for one stack per hit) gets its own entry, so the two stack. This is the same rule as `StatSet` sources in [references/stat-modifiers.md](references/stat-modifiers.md) section 3.

> **Footgun:** Never iterate `_active` directly while removing entries. GDScript builds a `to_remove` list and erases after the loop; C# iterates `new List<Effect>(_active.Keys)` for the same reason.

---

## Implementation checklist

Structure, for the parts you built:

- [ ] Abilities are `Resource`s; behavior lives in `AbilityComponent`, not in the data.
- [ ] Activation validates cost, cooldown, and `can_activate()` before spending resources.
- [ ] Cooldowns tick in `_process`/`_Process` and emit start/finish signals.
- [ ] Buffs/debuffs apply → tick → expire and emit signals; re-applying the same `Effect` resource refreshes it, a different resource stacks.
- [ ] An ability with `cast_time > 0` fires only when the cast timer ends, and no other ability starts during the cast.
- [ ] Stat modifiers recompute deterministically (ADD → MULTIPLY → OVERRIDE) and clamp.
- [ ] Ability gating uses the gameplay-tag container; immunities block effects.
- [ ] The HUD learns state only from signals and never reads `_cooldowns`/`_active`; animating between two signals is fine ([ui-binding](references/ui-binding.md) section 1).

**Prove it.** Done when every check below that applies was run and seen to pass, as tests (**godot-testing**) or in a scratch scene:

1. `try_activate()` on cooldown returns false and emits `ability_failed` with `"on_cooldown"`.
2. During a `cast_time` cast a second `try_activate()` fails with `"casting"`; `activate()` runs only when the timer ends.
3. The same `Effect` applied twice calls `on_apply` once and restarts its duration; its `duplicate()` stacks.
4. A stunned caster fails with `"conditions_unmet"` ([tags](references/tags-and-conditions.md) section 4).
5. Two casters granted the same `.tres` do not share a cooldown.
6. One check per optional extension built, such as: a 2-charge ability fires twice, then fails; a saved cooldown loads with its time left.

If a check fails, fix and re-run it. After 3 failed attempts, or if it cannot be run, leave it unticked and report which check, what you saw and what you tried to whoever gave you the task. With nobody to ask, record it in your result and continue.

## Optional extensions

- [references/cooldown-rules-charges-and-combos.md](references/cooldown-rules-charges-and-combos.md): global cooldown, cooldown groups, charges, combo finishers, per-caster state, saving cooldowns, and the changed `AbilityComponent` lines that wire them in.
- [references/progression-and-formulas.md](references/progression-and-formulas.md): experience curve and levels, skill tree with prerequisites and respec (refund all points), derived stats, damage formula.
