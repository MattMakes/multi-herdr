---
name: godot-dialogue-manager
description: Use when using the Dialogue Manager addon — .dialogue files with titles, responses, conditions and mutations, runtime balloons, and C# support
---

# Dialogue Manager

> **Related skills:** **godot-dialogue-system** (§1), **godot-localization** (§6), **godot-popochiu** (full adventure-game framework).

> **Goal:** a conversation in a `.dialogue` file plays in the running game from first line to end. Done when "Verify" passes.

> **Addon:** Dialogue Manager · version `v3.10.4` · Godot 4.6 · source: https://github.com/nathanhoad/godot_dialogue_manager · GDScript with official C# support. Check `version` in the project's `addons/dialogue_manager/plugin.cfg`: if it differs, that version's docs and source win over this page.

---

## 1. When to use Dialogue Manager

| Approach | Best for |
|---|---|
| **godot-dialogue-system** skill (hand-rolled `Resource` data) | Full control over data shape, no addon dependency, small dialogue trees |
| **Dialogue Manager** | Script-like `.dialogue` text format, branching responses, conditions/mutations, translation pipeline, visual editor tab, official C# wrapper |
| Full adventure-game framework | Point-and-click games needing rooms/inventory/actors bundled with dialogue: Dialogue Manager only owns the dialogue layer |

Choose Dialogue Manager when writers author branching dialogue as readable script text, not as
Inspector-edited Resources. For strongly-typed Resources you fully own, use `godot-dialogue-system`.

---

## 2. Install & setup

1. Godot AssetLib → search "Dialogue Manager" → Download. Or copy `addons/dialogue_manager/` from the
   GitHub repo into `res://addons/dialogue_manager/`.
2. **Project → Project Settings → Plugins** → enable "Dialogue Manager". This adds a **Dialogue** tab to
   the bottom editor panel and registers the `DialogueManager` autoload automatically.
3. C# projects need no extra NuGet package: `using DialogueManagerRuntime;` is enough (§4).
4. Settings live at **Project Settings → General → Dialogue Manager**: notably **State Autoload
   Shortcuts** (autoload names usable in dialogue without a prefix) and **Balloon Path** (the scene
   `show_dialogue_balloon()` opens; leave empty to use the built-in example balloon). A **balloon** is
   the UI scene that shows the current line and its response buttons.

---

## 3. `.dialogue` syntax

Open/create a `.dialogue` file from the **Dialogue** editor tab. Lines are `Character: text` or bare
`text` (narrator). Godot's RichTextLabel BBCode works, plus extras: `[[A|B|C]]` (random inline pick),
`[wait=N]` / `[wait="ui_accept"]` (pause typing), `[speed=N]`, `[next=auto]` (auto-advance).
This is the common subset: for `match`, `while`, concurrent lines and syntax not shown, read the
addon's docs.

**Titles and jumps** - `~ name` marks a title; `=> name` jumps to it; `=> END` ends the flow; `=> END!`
force-ends past any pending jump-and-returns; `=>< name` jumps and returns here once that branch hits `END`:

```
~ start
Nathan: Well?
- First one
- Another one => another_title
- Start again => start
=> END

~ another_title
Nathan: Another one?
=> END
```

**Responses** (`- `) nest by indentation and can carry a condition in `[...]`: put any jump *last*:

```
Nathan: How many projects have you started and not finished?
- Just a couple
	Nathan: That's not so bad.
- A lot [if SomeGlobal.some_property == true]
	Nathan: Maybe you should finish one before another.
- Another one [if SomeGlobal.some_method()] => another_title
```

**Conditions** - `if` / `elif` / `else`, boolean `and`/`or`/`()`:

```
if SomeGlobal.some_property >= 10
    Nathan: That property is >= 10.
elif SomeGlobal.some_other_property == "some value"
    Nathan: Or we might be in here.
else
    Nathan: If neither are true, I'll say this.
```

Inline conditions: `Nathan: I have done this [if already_done]once again[/if]`, with an optional
`[else]`. Null-safe member access uses `?.`: `if some_node_reference?.name == "SomeNode"`.

**Mutations** - `set` assigns state, `do` calls a method or emits a signal; both can run inline
(`[do wave()]`, suppress the implicit `await` with `[do! wave()]`):

```
if SomeGlobal.has_met_nathan == false
    do SomeGlobal.animate("Nathan", "Wave")
    Nathan: Hi, I'm Nathan.
    set SomeGlobal.has_met_nathan = true
```

Built-in mutations: `do wait(float)`, `do debug(...)`. Emit a signal from dialogue with
`do SomeGlobal.some_signal.emit("arg")`.

**How dialogue finds game state** - a name in a condition or mutation is an autoload
(`SomeGlobal.some_property`; no prefix if listed in **State Autoload Shortcuts**) or a member of an
object in the `extra_game_states` array, referenced directly by name; its mutations persist after the
conversation ends. Pass **instances**, not classes (`GameStateClass.new()`, never the bare class). The
array is passed in the call that starts or advances the dialogue (§4): for its position, search
`addons/dialogue_manager/` for `extra_game_states`. A C# property that dialogue reads or writes
carries `[Export]`. `set locals.asked = true` makes a per-conversation temp variable: an *example
balloon* convention, not a core feature.

**Randomised lines** - prefix with `%` (equal weight) or `%N` (relative weight); a blank line separates
random groups:

```
Nathan: I will say this.
%3 Nathan: This line has a 60% chance of being picked
%2 Nathan: This line has a 40% chance of being picked
```

**Variables and tags** - `{{SomeGlobal.some_property}}` interpolates state into text (also usable as a
character name). `[#happy, #mood=calm]` attaches tags, readable via `line.get_tag_value("mood")`.

---

## 4. Runtime API & example balloon

Load a `DialogueResource` (`.dialogue` file) and either let `DialogueManager` open a balloon for you, or
pull lines manually with `await DialogueManager.get_next_dialogue_line(resource, title)`. End of
dialogue is a falsy return: test for falsy (`if not line:` / `while line:` in GDScript, `line != null`
in C#), not for a specific empty value. As of v3.10.4 the source returns `null` on every end path,
though that tag's `API.md` says "empty dictionary `{}`": a `line == {}` check would never fire.

### GDScript

```gdscript
extends Node2D

@export var dialogue_resource: DialogueResource

func _on_interact() -> void:
    DialogueManager.show_dialogue_balloon(dialogue_resource, "start")

func _manual_walk() -> void:
    var line: DialogueLine = await DialogueManager.get_next_dialogue_line(dialogue_resource, "start")
    while line:
        print("%s: %s" % [line.character, line.text])
        if line.responses.is_empty():
            line = await DialogueManager.get_next_dialogue_line(dialogue_resource, line.next_id)
        else:
            var chosen: DialogueResponse = line.responses[0]  # replace with real UI selection
            line = await DialogueManager.get_next_dialogue_line(dialogue_resource, chosen.next_id)
```

### C#

```csharp
using Godot;
using DialogueManagerRuntime;

public partial class Npc : Node2D
{
    [Export] public Resource DialogueResource;

    private void OnInteract()
    {
        DialogueManager.ShowDialogueBalloon(DialogueResource, "start");
    }

    private async void ManualWalk()
    {
        var line = await DialogueManager.GetNextDialogueLine(DialogueResource, "start");
        while (line != null)
        {
            GD.Print($"{line.Character}: {line.Text}");
            if (line.Responses.Count == 0)
                line = await DialogueManager.GetNextDialogueLine(DialogueResource, line.NextId);
            else
            {
                var chosen = line.Responses[0]; // replace with real UI selection
                line = await DialogueManager.GetNextDialogueLine(DialogueResource, chosen.NextId);
            }
        }
    }
}
```

### Custom balloon

Built around the loop above, where `responses[0]` stands in for the player's pick. It must:

- show `character` and `text` of each line
- never let the player pick a response whose `is_allowed` is false
- advance with the `next_id` of the line or of the chosen response, and close on a falsy line
- replace what the dialogue uses of the example balloon (`locals`, §3; read its scene for more)

The rest is yours: layout, animation, sound, how tags such as `#happy` drive portraits. A look the
requester stated wins.

Other `DialogueManager` methods: `show_dialogue_balloon_scene(balloon_scene, resource, title)` (open a
specific balloon scene), `show_example_dialogue_balloon(resource, title)` (force the built-in balloon),
`create_resource_from_text(text)` (compile a `.dialogue` string at runtime; fails on syntax errors). C#
names are the same in PascalCase.

`get_next_dialogue_line` takes a `mutation_behaviour` param: GDScript `DMConstants.MutationBehaviour`,
C# `MutationBehaviour` (both: `Wait` default, `DoNotWait`, `Skip`). The enum lives on `DMConstants`, **not**
on the `DialogueManager` autoload. The example balloon only supports `Wait`. `do!` (§3) is the writer's
choice not to wait for one mutation; `DoNotWait` is the balloon code's choice for a whole traversal
call. In v3.10.4 the param acts only on mutation lines (`do`, `set`) that the traversal passes on the
way to the next line:

| Value | What it does with a mutation line | Use it when |
|---|---|---|
| `Wait` | Runs it and `await`s it before it returns the next line | Normal play: a `do` that animates or waits must finish before the next line shows |
| `DoNotWait` | Runs it and returns the next line at once | A custom balloon shows the next line while a long `do` (a walk, a camera move) still runs |
| `Skip` | Does not run it | A tool reads the text of a conversation with no side effects: a line-count or text-length check, a voice-script export, or a test that walks every branch and must not change game state |

---

## 5. Signals & typed access

`DialogueLine` fields: `id`, `next_id`, `character`, `text`, `tags` (`PackedStringArray`),
`translation_key`, `responses` (`Array[DialogueResponse]`), `concurrent_lines`. `DialogueResponse` adds
`is_allowed: bool` and `condition_as_text: String` on top of the same `id`/`next_id`/`character`/`text`/
`tags`/`translation_key` fields.

### GDScript

```gdscript
func _ready() -> void:
    DialogueManager.dialogue_started.connect(func(resource: DialogueResource): pass)
    DialogueManager.dialogue_ended.connect(func(resource: DialogueResource): pass)
    DialogueManager.got_dialogue.connect(_on_got_dialogue)
    # fires before a `do`/inline mutation runs (not `set` lines)
    DialogueManager.mutated.connect(func(mutation: Dictionary): pass)

func _on_got_dialogue(line: DialogueLine) -> void:
    print(line.character, ": ", line.text, " tags=", line.tags)
```

### C#

```csharp
using DialogueManagerRuntime;

public override void _Ready()
{
    DialogueManager.DialogueStarted += (Resource resource) => { };
    DialogueManager.DialogueEnded += (Resource resource) => { };
    DialogueManager.GotDialogue += (DialogueLine line) =>
    {
        GD.Print($"{line.Character}: {line.Text} tags={line.Tags}");
    };
    DialogueManager.Mutated += (Godot.Collections.Dictionary mutation) => { };
}
```

> These C# events are bridged to the underlying Godot signals lazily, on the **first access to
> `DialogueManager.Instance`**. A project that only subscribes here and then drives dialogue from
> GDScript never touches `Instance`, so the handlers never fire. Touch the API from C# at least once
> (e.g. `_ = DialogueManager.Instance;`, or run the dialogue via `GetNextDialogueLine`/`ShowDialogueBalloon`
> from C#) to wire them up.

The built-in responses menu node only exposes `response_selected` as a Godot signal, so connect it with
`Connect` + `Callable` instead of a C# event handler:

```csharp
responsesMenu.Connect("response_selected", Callable.From((DialogueResponse response) =>
{
    // advance using response.NextId
}));
```

`passed_title(title)` (GDScript) / `DialogueManager.PassedTitle += (string title) => { }` (C#) fires
every time a `~ title` marker is crossed.

---

## 6. Translations

By default all dialogue/response text is run through Godot's `tr()`. The `DialogueManager.translation_source`
property picks the backend: its enum type is GDScript `DMConstants.TranslationSource` / C#
`TranslationSource` (`None`, `CSV`, `PO`, `Guess` default), **not** `DialogueManager.TranslationSource`.
`Guess` inspects your locale project settings for a PO file and falls back to CSV.

Static per-line IDs (`Nathan: Hi! I'm Nathan. [ID:HI_IM_NATHAN]`) give a stable `translation_key` for
matching voiced lines and CSV/PO round-trips, instead of keying off the literal text. `.dialogue` files
auto-register in the POT Generation list; a `##` comment line before a dialogue line becomes a
`#. TRANSLATORS:` note in the exported PO/POT.

**CSV round trip** (the upstream `docs/Translations.md` of v3.10.4):

1. Add `[ID:KEY]` to every line and response that a writer may edit in the CSV. The re-import matches
   lines by static key only, so a line with no ID cannot take an edit from the CSV.
2. In the Dialogue tab, open the **Translations** menu and export the lines as CSV. The key column holds
   the static ID, or the line text when there is no ID. An existing CSV file is merged, not replaced.
3. Translators fill one column per locale. A writer may also change the source text column.
4. **Source text changed:** open the **Translations** menu again and import the CSV. Dialogue Manager
   replaces the text of each line whose static key matches. Check: reopen the `.dialogue` file and read
   the changed lines.
5. **Locale columns:** Godot imports a `.csv` in `res://` as translations and writes 1 `.translation`
   file per locale. Add those files in **Project Settings → Localization → Translations**. Check: switch
   the locale with `TranslationServer.set_locale()` and show a line; it appears in that language.

See the **godot-localization** skill for `TranslationServer`, locale switching, and RTL: Dialogue Manager
only produces the translation keys and the CSV/PO export.

---

## Verify

Run the scene and trigger the conversation. Done when you have seen:

1. The first line shows, with its character name.
2. Each response, picked once (rerun as needed), leads to its branch.
3. Every path ends: the balloon closes and `dialogue_ended` fires (connect a `print`, §5).
4. A `set` changed the state it names (print it after the conversation).

## When it does not work

- **A `.dialogue` file does not compile:** open it in the **Dialogue** tab; look for the error there and in
  Godot's Output panel.
- **The balloon does not open:** plugin enabled (§2)? **Balloon Path** empty or an existing scene?
  Title spelled as on its `~` line?
- **A state name is not found:** "How dialogue finds game state" (§3). **C# handlers silent:**
  the `Instance` note (§5).

After 2 failed fixes of one symptom, stop and report it, with the addon version and what you tried,
to whoever gave you the task: ask once, with your recommendation. With nobody to ask, record the
question in your result and continue.
