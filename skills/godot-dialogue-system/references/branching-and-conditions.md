# Branching and Conditions

Reference for `skills/godot-dialogue-system/SKILL.md`: choice-driven branching, the one condition format, the condition evaluators and the rules for condition input. GDScript + C#.

> ← Back to [SKILL.md](../SKILL.md)

---
## 5. Branching and Conditions

### Choice Nodes

A `DialogueLine` with a non-empty `choices` array acts as a branch point. Each choice entry is a plain Dictionary:

```gdscript
# Inside a DialogueLine resource (set in code or loaded from JSON)
var ask_line := DialogueLine.new()
ask_line.speaker = "Guard"
ask_line.text    = "What brings you here, traveller?"
ask_line.choices = [
    {"text": "I seek the king.",       "next_line_id": "seek_king"},
    {"text": "Just passing through.",  "next_line_id": "passing_through"},
    {"text": "I have a letter.",       "next_line_id": "letter_branch",
     "condition": "GameState.has_item('royal_letter')"},
]
```

```csharp
// Inside a DialogueLine resource (set in code or loaded from JSON)
using Godot;
using Godot.Collections;

var askLine = new DialogueLine();
askLine.Speaker = "Guard";
askLine.Text    = "What brings you here, traveller?";
askLine.Choices = new Array<Dictionary>
{
    new Dictionary { { "text", "I seek the king." },      { "next_line_id", "seek_king" } },
    new Dictionary { { "text", "Just passing through." }, { "next_line_id", "passing_through" } },
    new Dictionary { { "text", "I have a letter." },      { "next_line_id", "letter_branch" },
                     { "condition", "GameState.HasItem(\"royal_letter\")" } },
};
```

The third choice only appears when `GameState.has_item('royal_letter')` is true. `DialogueManager._visible_choices()` filters the list before emitting `choice_presented`.

### Condition Evaluator

SKILL.md section 5 holds the rule: a condition is an `Expression` string in which exactly one name, `GameState`, is bound. `DialogueManager._evaluate_condition()` binds it to the `GameState` autoload:

```gdscript
# game_state.gd — autoload named GameState
extends Node

var flags:     Dictionary = {}  # arbitrary boolean flags
var inventory: Inventory         # set by the player scene


func has_flag(key: String) -> bool:
    return flags.get(key, false)


func set_flag(key: String, value: bool = true) -> void:
    flags[key] = value


func has_item(item_id: String, quantity: int = 1) -> bool:
    if inventory == null:
        return false
    var item: ItemData = ItemRegistry.get_item(item_id)
    return item != null and inventory.has_item(item, quantity)


func quest_stage(quest_id: String) -> int:
    return flags.get("quest_%s_stage" % quest_id, 0)
```

```csharp
// GameState.cs — autoload named GameState
using Godot;
using Godot.Collections;

public partial class GameState : Node
{
    public Dictionary Flags { get; } = new();
    public Inventory Inventory { get; set; }  // set by the player scene

    public bool HasFlag(string key)
    {
        return Flags.TryGetValue(key, out var val) && val.AsBool();
    }

    public void SetFlag(string key, bool value = true)
    {
        Flags[key] = value;
    }

    public bool HasItem(string itemId, int quantity = 1)
    {
        if (Inventory == null)
            return false;
        var item = ItemRegistry.GetItem(itemId);
        return item != null && Inventory.HasItem(item, quantity);
    }

    public int QuestStage(string questId)
    {
        var flagKey = $"quest_{questId}_stage";
        return Flags.TryGetValue(flagKey, out var val) ? val.AsInt32() : 0;
    }
}
```

Bind `GameState` as the only input name, and pass no base instance, so that a condition can reach nothing else:

```gdscript
# In DialogueManager._evaluate_condition():
var err    := expr.parse(expression, ["GameState"])  # the one bound name
var result  = expr.execute([GameState])              # its value: the autoload
```

Condition strings in dialogue data then read:

```
"GameState.has_flag('met_queen')"
"GameState.quest_stage('main') >= 2"
"GameState.has_item('potion', 3)"
```

Rules for condition input:

- Conditions come only from dialogue data that ships with the game. Never evaluate a string that a player typed or that came over the network.
- A condition calls only query methods (`has_flag`, `has_item`, `quest_stage`). A change of state (`set_flag`) belongs to a line event, not to a condition.
- The graph validator (events-validation-state.md) parses every condition with the same input name, so a typo fails a test and not a play session.

### C# fallback: prefix conditions

The C# manager in dialogue-manager.md uses the same `Expression` form with the C# method names (`GameState.HasItem("royal_letter")`). Check with one condition in a test that this works in the project's engine version. If `Expression` cannot call your C# `GameState`, replace `EvaluateCondition` with the evaluator below and write every condition of the project in its prefix form (`has_flag:met_queen`, `has_item:potion:3`). A project uses one of the 2 forms, never both.

```csharp
// In DialogueManager, in place of the Expression-based EvaluateCondition():
private bool EvaluateCondition(string condition)
{
    var gs = GetNode<GameState>("/root/GameState");
    // Simple flag check: "has_flag:met_queen"
    if (condition.StartsWith("has_flag:"))
        return gs.HasFlag(condition["has_flag:".Length..]);
    // Item check: "has_item:royal_letter" or "has_item:potion:3"
    if (condition.StartsWith("has_item:"))
    {
        var parts = condition["has_item:".Length..].Split(':');
        int qty = parts.Length > 1 ? int.Parse(parts[1]) : 1;
        return gs.HasItem(parts[0], qty);
    }
    GD.PushError($"DialogueManager: unknown condition format '{condition}'");
    return false;
}
```

---

