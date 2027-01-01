---
name: godot-popochiu
description: Use when using the Popochiu addon — point-and-click adventure framework with rooms, characters, props/hotspots, inventory items and combining, dialog trees, a command-based GUI with verb dispatch (on_look_at), Aseprite import, audio cues, room transitions (T) and save/load persistence
---

# Popochiu

> **Related skills:** hand-rolled alternatives: **godot-dialogue-system** (dialogue data), **godot-inventory-system** (inventory patterns), **godot-state-machine** (interaction states). Core-engine persistence: **godot-save-load**.

> **Addon:** Popochiu `v2.1.1` for Godot 4.6 · source: https://github.com/carenalgas/popochiu · GDScript only (no C# API).

**Outcome:** the adventure plays in Popochiu and passes the play checks at the end. This skill fixes the wiring only. The puzzles, the dialog text, the room design and the GUI style are yours to decide from the task.

**Version:** the signatures, defaults and deprecations here were read from v2.1.1. The project's version is in `addons/popochiu/plugin.cfg`. If it differs, the addon source is the authority: check a signature there (singletons: `addons/popochiu/engine/interfaces/`) before use. The checklist rules at the end are the durable part; only the `T` line is tied to a release (2.1 and later). v2.1.1 requires Godot 4.6: for another version, check its release notes against `godot --version`.

## 1. When to use Popochiu

Use Popochiu for a classic point-and-click adventure: rooms, walk-to-click, verb-based interaction, dialog trees, inventory and save/load come pre-wired, and the dock (the Popochiu panel that the plugin adds to the Godot editor) scaffolds each new object. Hand-roll with the 3 alternatives above when the genre is not point-and-click, or you need full control over the interaction model. If the task names Popochiu, the choice is made.

## 2. Install & project setup

1. Get Popochiu from itch.io or [GitHub Releases](https://github.com/carenalgas/popochiu/releases); copy `addons/popochiu/` into your project.
2. **Project → Project Settings → Plugins** → enable **Popochiu**. Godot prompts a restart - **Project → Reload Current Project**.
3. On first run, Popochiu scaffolds `res://game/`, with `popochiu_data.cfg` (a `ConfigFile` registry of every object) and `popochiu_globals.gd` (an empty `Globals` autoload for your own state).
4. The **setup wizard** pops up automatically (re-open via the dock's "Setup" button): pick a **Game Type** (Custom/2D/Pixel - configures stretch mode), a **Resolution**, and a **GUI Template**: `9 Verb` (10 verb buttons), `Sierra` (4 verbs), `SimpleClick` (left/right click, no verb buttons) or Custom. [references/gui.md](references/gui.md) names a known game per style.
5. The companion plugin **PopochiuImporters** (Aseprite import docks) is enabled separately in Project Settings.

Dock-generated layout:
```
res://game/
  popochiu_globals.gd
  popochiu_data.cfg          # also holds the GUI and setup choices
  autoloads/{r,c,i,d,a}.gd   # generated, see §3
  rooms/<name>/room_<name>.gd (+ .tscn, state script)
  characters/<name>/character_<name>.gd (+ .tscn, state script)
  inventory_items/<name>/inventory_item_<name>.gd (+ .tscn, state script)
  dialogs/<name>/dialog_<name>.gd (+ .tres)
  gui/gui.tscn, gui/gui_commands.gd
  transition_layer/transition_layer.tscn (+ .gd)
```

A **state script** (`*_state.gd`) holds an object's saved fields ([references/pipeline.md](references/pipeline.md)).

## 3. Core concepts & the one-letter autoloads

Game scripts talk to Popochiu through short autoload singletons (`PopochiuUtils` and class names are for engine-internal code):

| Autoload | Interface | Purpose | Key signature |
|---|---|---|---|
| `E` | `Popochiu` | Core engine: queue/cutscene scripting, save/load, camera, commands | `func queue(instructions: Array, show_gui := true) -> void` |
| `R` | `PopochiuIRoom` | Room registry & navigation | `func goto_room(script_name := "", use_transition := true, store_state := true, ignore_change := false) -> void` |
| `C` | `PopochiuICharacter` | Character registry (`C.player`, `C.Popsy`) | `func walk_to_clicked(offset := Vector2.ZERO) -> void` |
| `I` | `PopochiuIInventory` | Inventory registry & active item | `func set_active_item(item: PopochiuInventoryItem = null) -> void` |
| `D` | `PopochiuIDialog` | Dialog registry & inline dialogs | `func show_inline_dialog(options: Array) -> PopochiuDialogOption` |
| `G` | `PopochiuIGraphicInterface` | GUI control: block/unblock, show/hide, hover/system text | `func show_system_text(msg: String) -> void` |
| `A` | `PopochiuIAudio` | Audio cue registry (`A.sfx_boing`) | `func is_playing_cue(cue_name: String) -> bool` |

`R`/`C`/`I`/`D` back onto **generated files** (`res://game/autoloads/*.gd`) that the dock rewrites for every new object: never hand-edit them; put custom logic in the object's own script. Two more singletons: `T` (`PopochiuITransitionLayer`, screen transitions - §4) and `Cursor` (mouse cursor rendering).

Every action has 2 forms. `x()` runs now: `await` it. `queue_x()` returns a `Callable` and does nothing by itself: put it in `E.queue([...])`. A bare `queue_x()` is a silent no-op, and an un-awaited `x()` runs at the same time as the next line.

## 4. Rooms & navigation

Create rooms from the dock's "Create room" button - it scaffolds the room (layout in §2) with child nodes `$Props`, `$Characters`, `$Hotspots`, `$Regions`, `$WalkableAreas`, `$Markers`.

Props, hotspots, regions, walkable areas and markers belong to a room and are also added in the editor, with the room open. Their buttons and file paths are not recorded here: after you add one, find the generated script (search `res://game/rooms/<name>/`) and edit that one, as with `prop_key.gd` in §5. A room needs at least one enabled Walkable Area (checklist).

`R.goto_room()` changes rooms - **there is no `E.goto_room()`**:

```gdscript
func _on_click() -> void:
    await C.player.walk_to_clicked()
    R.goto_room("Garden")
```

`E.queue()` scripts a cutscene from an ordered list of `queue_*` `Callable`s (§3) and plain strings:

```gdscript
func _on_room_transition_finished() -> void:
    E.queue([
        "Popsy: Finally, some fresh air.",
        C.Popsy.queue_walk_to(Vector2(400, 300)),
        "...",  # 1s pause
        C.Popsy.queue_say("Now, where did I put that key?"),
    ])
```

String shorthand accepted by `queue()`/`cutscene()`: `"Name: text"` (says a line), `"Name(emotion): text"`, `"Name[N]: text"` (auto-continues after N seconds), `"."`/`".."`/`"..."` (0.25s/0.5s/1s pauses), any other string shown via `G.show_system_text()`. `E.cutscene()` is additionally skippable via the `popochiu-skip` input action (default Esc).

As of v2.1, `T` replaces `E.play_transition()`/`E.queue_play_transition()`, which v2.1.1 keeps with a runtime warning. In an older addon, search `addons/popochiu/` for `PopochiuITransitionLayer` to see whether `T` exists:

```gdscript
await T.play_transition("fade", 0.5, T.PLAY_MODE.IN_OUT)
```

## 5. Interactions

| Type | Base | Purpose |
|---|---|---|
| **Prop** | `PopochiuProp` (`Area2D`) | Visible/interactive scenery - sprite, optional `link_to_item`, can be a nav obstacle |
| **Hotspot** | `PopochiuHotspot` (`Area2D`) | Invisible interaction zone (e.g. part of the background art) |
| **Region** | `PopochiuRegion` (`Area2D`) | Trigger area that tints/scales a character on enter/exit; does **not** receive clicks |

Props, Hotspots, and Characters all extend `PopochiuClickable` and share one virtual lifecycle. Override the underscore-prefixed methods in generated scripts. The engine calls public wrappers (`on_click()`, etc.) that call them, so never override a public wrapper:

```gdscript
# prop_key.gd
extends PopochiuProp

func _on_click() -> void:
    await C.player.walk_to_clicked()
    I.Key.add_as_active()

func _on_item_used(item: PopochiuInventoryItem) -> void:
    if item == I.Oil:
        await C.player.say("That should stop it squeaking.")
```

Other callbacks: `_on_room_set`, `_on_{double,right,middle}_click`, `_on_position_changed`, `_on_movement_{started,ended}`.

**Inventory items** (dock: "Create inventory item", reached as `I.<Name>`): a `PopochiuInventoryItem` extends `Node`, not `PopochiuClickable`, but uses the same underscore callbacks. Its `_on_item_used(item)` runs when the player uses one item on another: that is how items combine. More in [references/inventory.md](references/inventory.md).

**Command-based GUI**: each shipped GUI template registers verbs via `E.register_command(id, "Display Name", fallback)`. On click, Popochiu snake_cases the active command and looks for `on_<command>()` on the clicked object (e.g. `on_look_at()`) before falling back to `_on_click()`. More in [references/gui.md](references/gui.md).

## 6. Characters & dialog basics

Create characters from the dock; the first one created becomes the Player Character. Say a line with an optional emotion:

```gdscript
await C.player.walk_to_clicked()
await C.player.say("What a mess.", "annoyed")
```

Emotions map to the `voice_cues` and `avatars` export arrays (emotion name → audio cue / GUI portrait); `say()` sets `emotion` for the line, then resets it to `""`.

Start a named dialog tree with `D.PopsyHouseChat.start()`. Dialog trees are `PopochiuDialog` resources with branching options and handler methods: the authoring pattern is in [references/dialogs.md](references/dialogs.md).

## 7. Assets, audio and save/load

[references/pipeline.md](references/pipeline.md) covers the rest: `T` transitions, the Aseprite importer, audio cues (`A.<cue_name>`) and save/load.

## Implementation checklist

Done when every line below is true. Report a line you could not check as "not tested".

- [ ] Popochiu enabled in **Project Settings → Plugins**; project reloaded after enabling
- [ ] Setup wizard run once (Game Type, Resolution, GUI Template) before authoring rooms
- [ ] Every room has at least one enabled Walkable Area, or characters won't path on click
- [ ] Room navigation uses `R.goto_room()` - not a nonexistent `E.goto_room()`
- [ ] Cutscene scripting uses `E.queue([...])`/`E.cutscene([...])`, not bare `queue_*()` calls (those are silent no-ops outside a queue)
- [ ] Non-`queue_` action calls (`say()`, `walk_to()`, …) are `await`ed, or they run concurrently instead of sequentially
- [ ] Room transitions use `T.play_transition()`, not the deprecated `E.play_transition()`
- [ ] `res://game/autoloads/{r,c,i,d,a}.gd` are never hand-edited - they're dock-regenerated
- [ ] Custom persisted fields live on the generated `*_state.gd` resource (JSON-safe types, or `_on_save`/`_on_load` overrides for complex ones)
- [ ] `turn_on_options()`/`turn_off_options()`/`turn_off_forever_options()` are called with an `Array`, even for one id
- [ ] Command handlers use `on_<command>()` (verb-specific) or the `_on_click()` fallback - never override the public `on_click()` wrapper itself
- [ ] GUI template chosen once: switching templates later replaces the whole `res://game/gui/` tree

Run the game to prove the static checks (**Run Project**, or **Run Current Scene** on a room):

- [ ] Click the floor of each new room: the player character walks there along the Walkable Area
- [ ] Start each new dialog: every option branch ends, and the GUI comes back
- [ ] Use each new item on its target: the handler runs and the cursor item clears
- [ ] Save to a slot, change the room state, load the slot: the room, the inventory and the custom `*_state.gd` fields come back as saved

**When blocked.** Creating an object (room, character, item, dialog, prop, audio cue) needs the dock, and the play checks need a running game that you can click in. This skill records no way around either, and no format for hand-writing `popochiu_data.cfg`. Without them, write the scripts of the objects that exist, list each dock action still needed (object kind and name), and report the play checks as "not tested". If a check still fails after 2 fix attempts, stop and report the check, what you saw and what you tried. Ask whoever gave you the task, once, with your recommendation. With nobody to ask, record the question in your result and continue.
