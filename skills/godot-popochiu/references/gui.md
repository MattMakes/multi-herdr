# Popochiu - GUI Templates & the Command Framework

> Deep dive for [../SKILL.md](../SKILL.md) §5. Read from v2.1.1. Check against the project's addon: `addons/popochiu/editor/helpers/popochiu_gui_templates_helper.gd`, `addons/popochiu/engine/objects/gui/popochiu_commands.gd`, `.../gui/templates/9_verb/9_verb_commands.gd`.

## Shipped templates

| Template | Class | Style |
|---|---|---|
| `9_verb` | `NineVerbCommands` (10 verbs) | Verb buttons, as in Monkey Island 2 / Thimbleweed Park |
| `sierra` | `SierraCommands` (4 verbs) | As in King's Quest VI |
| `simple_click` | `SimpleClickCommands` (no verb buttons) | Left/right click only, as in Beneath a Steel Sky / Broken Sword |

Which style suits the game is your choice from the task. Each template has a `_high_res` sibling folder (`9_verb_high_res`, `sierra_high_res`, `simple_click_high_res`). A **Custom** option (`PopochiuResources.GUI_CUSTOM`) copies a minimal starter instead of a preset.

## Selection & swapping

The Setup wizard's GUI tab (or the dock's "Setup" button later) copies the chosen template into `res://game/gui/` (`gui.tscn`, its component scenes, `gui_commands.gd`) with `copy_gui_template` and records its name in `popochiu_data.cfg`. You edit the copies freely.

**Switching templates later replaces the whole `res://game/gui/` tree**, including the copies you edited: back up custom GUI edits before you switch.

## Command dispatch mechanics

1. Each GUI template's `*Commands` class (`extends PopochiuCommands`) registers its verbs in `_init()` via `E.register_command(id, "Display Name", fallback_callable)`, e.g. `E.register_command(Commands.LOOK_AT, "Look at", look_at)`. `Commands` here is a **local enum defined on the template's own commands class** (`9_verb_commands.gd`) - there is no global `Commands` enum shared across templates.
2. On click, `PopochiuClickable.handle_command(button_idx)` snake_cases the active command's name and looks for `on_<command>()` (or `on_right_<command>()` / `on_middle_<command>()`) on the clicked object.
3. If that method doesn't exist, dispatch falls back to the generic `_on_click()` / `_on_right_click()` / `_on_middle_click()`. If that virtual calls `E.command_fallback()`, the engine invokes the command's registered fallback `Callable` (e.g. `NineVerbCommands.look_at()`).
4. Game-level overrides live in the generated `res://game/gui/gui_commands.gd`, which `extends` the template's commands class (e.g. `extends NineVerbCommands`) and can override any fallback method, `fallback()` itself (the id `-1` global default), or register new commands with `E.register_command_without_id(name, fallback) -> int`.

```gdscript
# game/gui/gui_commands.gd
extends NineVerbCommands

func look_at() -> void:
    # Fallback methods take no arguments - read the clicked object off E.clicked.
    await C.player.face_clicked()
    await C.player.say("Nothing special about that.")
```

## Reading the current command

`E.current_command: int` is the active command id (settable - assigning it emits `command_selected`); `E.get_current_command_name() -> String` returns its display name; `E.get_command_name(id) -> String` looks up any registered command's name.

Use `E.current_command` and the template-local `Commands` enum. `E.active_command` and a global `Commands.LOOK_AT` in old tutorials do not exist in v2.1.1: in another version, search `addons/popochiu/` for the name before you use it.
