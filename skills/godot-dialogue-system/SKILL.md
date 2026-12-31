---
name: godot-dialogue-system
description: Use when implementing dialogue — data structures for branching dialogue, conditions, and UI presentation. Also covers translated dialogue (translation keys, tr_n plurals, context, auto_translate_mode), voice-over per line, text-to-speech, portraits by speaker and mood, gameplay events fired from lines, a graph validator for broken links and unreachable lines, dialogue state that survives a save, and choice analytics with a custom Logger (4.5+).
---

# Dialogue Systems in Godot 4

**Goal:** a conversation can be started, advanced, branched and ended from data, and the UI can be replaced without a change to the manager or the data.

**Done when:** one conversation plays from start to end in the running game, the graph validator test (section 10) returns no message for every dialogue file, and the checklist of section 11 holds.

**What to build:** sections 1-6 are the core. Build the rest only when the task needs it: writers edit JSON -> 7; game values in text -> 8; translation, voice or portraits -> 9; lines that change the world, a save in mid-story or choice analytics -> 10. Always build the graph validator of section 10: it proves done.

**Before you start, and when blocked:** if the project already has a dialogue system or a dialogue addon, extend it; do not build a second one. A choice the project does not settle (which format, which addon) goes to whoever gave you the task: ask once, with your recommendation; with nobody to ask, record the question in your result and continue. If the validator test or the play-through still fails after 3 fixes of the same problem, stop and report the message, the dialogue file and what you tried.

Examples are written for current Godot 4. A feature that needs a newer minor version is marked where it appears: check the project's engine version (`godot --version`) before you use it. Sections 2-8 show GDScript, then C#. Sections 9 and 10 are GDScript only; a C# project ports them.

> **Related skills:** **godot-resource-pattern** for dialogue data as Resources, **godot-ui** for Control node layout, **godot-state-machine** for dialogue flow management, **godot-save-load** for dialogue state persistence, **godot-dialogue-manager** for a full-featured dialogue addon, **godot-popochiu** for adventure games, **godot-localization** for the translation server and locale switching behind section 9, **godot-audio-system** for the voice-over bus of section 9, **godot-quest-system** for quest steps that the line events of section 10 start.

> **This skill or godot-dialogue-manager:** use this skill when the game needs dialogue data as typed `Resource` files that the project owns, with no addon, or when the dialogue graph is small. Use **godot-dialogue-manager** when writers author many branching conversations as script text (`.dialogue` files) and the project can depend on that addon. For a visual timeline editor, Dialogic is another addon option; no bundled skill covers it. Do not mix both in one project: pick one dialogue format.

---

## 1. Architecture Overview

```text
UI layer: DialogueUI (Control)
  Label (speaker_name)
  TextureRect (portrait)
  RichTextLabel (dialogue_text, typewriter effect)
  VBoxContainer (choice_container)
    Button x N (choice buttons)
  connects to: line_displayed, choice_presented
    ^ the manager drives the UI through signals
DialogueManager (Autoload / Node)
  start_dialogue(dialogue_data)
  advance() -> next line or end
  choose(choice_index)
  current_line: DialogueLine (read-only)
  signals: dialogue_started, line_displayed(line),
           choice_presented(choices), dialogue_ended
    v the manager reads the data
Data layer (Resources)
  DialogueData: lines (Dictionary, id -> DialogueLine), start_line_id (String)
  DialogueLine: speaker, text, choices, next_line_id, condition
```

---

## 2. DialogueLine Resource

`DialogueLine` holds all data for a single beat of dialogue. Each entry of `choices` is a Dictionary, so it can carry a `text`, `next_line_id`, and optional `condition` without a separate class.

### GDScript

```gdscript
# dialogue_line.gd
class_name DialogueLine
extends Resource

@export var speaker: String = ""

## Supports BBCode and placeholders: {player_name}.
@export_multiline var text: String = ""

## When non-empty, overrides next_line_id. Each Dictionary has:
##   "text"        : String - label on the choice button
##   "next_line_id": String - line to jump to when chosen
##   "condition"   : String - optional, in the format of section 5; "" always shows
@export var choices: Array = []

## "" ends the dialogue. Ignored when choices is non-empty.
@export var next_line_id: String = ""

## Optional, in the format of section 5. When false, the manager skips to next_line_id.
## Example: "GameState.has_item('key')"
@export var condition: String = ""
```

### C#

```csharp
// DialogueLine.cs
using Godot;
using Godot.Collections;

[GlobalClass]
public partial class DialogueLine : Resource
{
    // Same fields and rules as the GDScript version above.
    [Export] public string Speaker     { get; set; } = "";

    [Export(PropertyHint.MultilineText)]
    public string Text                 { get; set; } = "";

    [Export] public Array Choices      { get; set; } = new();

    [Export] public string NextLineId  { get; set; } = "";

    /// <summary>Example: "GameState.HasItem(\"key\")" (section 5).</summary>
    [Export] public string Condition   { get; set; } = "";
}
```

---

## 3. DialogueData Resource

`DialogueData` holds all lines, keyed by their string ID, and the ID of the first line. As a `.tres` file it can be assigned to NPCs in the Inspector.

### GDScript

```gdscript
# dialogue_data.gd
class_name DialogueData
extends Resource

## Example: { "intro": <DialogueLine>, "ask_quest": <DialogueLine> }
@export var lines: Dictionary = {}

@export var start_line_id: String = ""


## Returns null for an unknown id.
func get_line(id: String) -> DialogueLine:
    return lines.get(id, null)
```

### C#

```csharp
// DialogueData.cs
using Godot;
using Godot.Collections;

[GlobalClass]
public partial class DialogueData : Resource
{
    [Export] public Dictionary Lines        { get; set; } = new();

    [Export] public string StartLineId      { get; set; } = "";

    public DialogueLine GetLine(string id)
    {
        if (Lines.ContainsKey(id))
            return Lines[id].As<DialogueLine>();
        return null;
    }
}
```

> Populate `lines` in the Inspector (string keys, `DialogueLine` values), or load them from JSON (section 7).

---

## 4. DialogueManager

A singleton autoload owns the active `DialogueData` and the current line. `start_dialogue(data)` sets the data and emits the first line; `advance()` moves to the next line; `choose(index)` takes a choice by its index in the visible list. Four signals: `dialogue_started`, `line_displayed(line)`, `choice_presented(choices)`, `dialogue_ended`.

> See [references/dialogue-manager.md](references/dialogue-manager.md) for the full GDScript and C# manager.

---

## 5. Branching and Conditions

Choices live on `DialogueLine.choices` (an Array of Dictionary). Each choice has `text`, `next_line_id`, optional `condition`. A choice whose condition is false is not shown; a line whose condition is false is skipped.

**One condition format.** A condition is a string in the syntax of Godot's `Expression` class in which exactly one name is bound: `GameState`, the game-state autoload. Examples: `GameState.has_flag('met_queen')`, `GameState.quest_stage('main') >= 2`. The manager, the validator and every data file use this form. Conditions come only from shipped dialogue data, never from player or network input, and call only query methods.

**C#:** the same form with the C# method names (`GameState.HasItem("key")`). First check, with one condition in a test, that `Expression` can call your C# `GameState` in the project's engine version. If it cannot, use the prefix evaluator of the reference (`has_flag:met_queen`) for every condition of the project, and no `Expression`.

> See [references/branching-and-conditions.md](references/branching-and-conditions.md) for choice data, the `GameState` autoload and the condition evaluators (GDScript + C#).

---

## 6. Dialogue UI

The contract is 3 signals (`line_displayed`, `choice_presented`, `dialogue_ended`) and 2 calls (`advance`, `choose`). Layout, pacing and animation are yours to decide: fit them to the game's art direction, and rewire an existing dialogue box instead of rebuilding it. Only the 4 UI rules of section 11 are fixed (typewriter, confirm press, choice buttons, visible index).

> See [references/ui-presentation.md](references/ui-presentation.md) for a minimal sample (a `Control` scene, a `Timer`-driven typewriter, choice-button spawning) with GDScript + C# wiring.

---

## 7. External Formats

Load dialogue from JSON so that writers can edit it outside the Godot editor: map JSON keys to `DialogueLine` properties at load time. The addon options are in the box at the top.

> See [references/external-formats.md](references/external-formats.md) for the JSON loader.

---

## 8. Variable Interpolation

Dialogue text supports `{player_name}`-style placeholders. Resolve them in one `_interpolate()` helper: `text.format(vars)` (GDScript) or `Replace` per key (C#). In a translated game, `DialogueText.render` of section 9 takes its place.

> See [references/variable-interpolation.md](references/variable-interpolation.md) for both helpers.

---

## 9. Localization, Voice and Portraits

Store translation keys on each line, translate, then fill placeholders; play a voice file per line and locale; offer text-to-speech; pick portraits by speaker and mood.

> See [references/localization-voice-portraits.md](references/localization-voice-portraits.md) for each of these.

---

## 10. Events, Validation and Dialogue State

Fire gameplay events from lines through one router, validate the graph before a player finds a broken link, keep seen lines and flags in the save, and log choices for analytics with a custom `Logger` (4.5+).

> See [references/events-validation-state.md](references/events-validation-state.md) for each of these, and for how they join the core ("Wiring into the core").

---

## 11. Implementation Checklist

Always:

- [ ] `DialogueLine` and `DialogueData` extend `Resource` and carry `[GlobalClass]` (C#)
- [ ] `DialogueManager` is registered as an Autoload, so all scenes share one instance
- [ ] `start_dialogue()` asserts that `dialogue_data` is non-null
- [ ] `advance()` does nothing while choices are pending
- [ ] `choose()` indexes the filtered visible-choices list, not the raw `choices` array
- [ ] Every condition has the one format of section 5 and names only `GameState` methods, never a scene-local node
- [ ] `_evaluate_condition()` binds only `GameState` for the `Expression`
- [ ] UI: the typewriter reveals text through `RichTextLabel.visible_characters`, not string slicing, so BBCode stays intact
- [ ] UI: a confirm press mid-typewriter reveals the full text; a second press advances the line
- [ ] UI: old choice buttons are freed (`queue_free`) before new ones are created
- [ ] UI: a choice button passes its index in the visible list to `choose()`
- [ ] `next_line_id = ""` ends the dialogue; there is no other sentinel string
- [ ] Every `push_error()` message names its class and method
- [ ] The graph validator of section 10 returns no message for every dialogue file, and it runs in a test or a headless check
- [ ] One conversation was played from start to end in the running game

Only if you built that part:

- [ ] JSON (7): the loader checks file open and parse separately, with a clear error message for each
- [ ] Interpolation (8): one `_interpolate()` helper, not code in each signal handler
- [ ] Translation (9): lines store translation keys, not sentences, and every key resolves in each shipped locale
- [ ] State (10): seen lines and story flags live in one state object that an autoload holds and the save system writes, not in the UI node
- [ ] Analytics (10, Godot 4.5+): the custom `Logger` guards its storage with a `Mutex`, because the engine can call it from any thread
