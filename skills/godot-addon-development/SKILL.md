---
name: godot-addon-development
description: Use when creating Godot editor plugins - EditorPlugin, @tool scripts, custom inspectors, and dock panels
---

# Addon Development in Godot 4.3+

**Goal:** an editor plugin in `addons/<name>/` that enables without an error, does in the editor what the task asks, and leaves nothing behind when disabled.

**Order of work:**
1. Read the project's Godot version (`config/features` in `project.godot`, or `godot --version`). Use a block marked **4.7+** only when the project is at that version, and confirm the call in that version's class reference. If the editor prints a deprecation warning for a call shown here, use the replacement it names.
2. Write `plugin.cfg` and the main `EditorPlugin` script (sections 1-3).
3. Build only the extension points the task needs:

| The user needs | Mechanism | Section |
|---|---|---|
| A new node type in the Add Node dialog | `add_custom_type` | 3 |
| A command in the Project menu | `add_tool_menu_item` | 3 |
| A custom widget for a property | `EditorInspectorPlugin` | 4 |
| A panel for project-wide tooling | dock | 5 |
| To pick or preview a custom Resource | resource picker, preview generator | 6 |
| Handles on a 3D node in the viewport | `EditorNode3DGizmoPlugin` | 7 |

4. Prove it loads (section 8), then go through the checklist (section 9).

**Taste:** the tool should feel built in: editor theme, usable at the default dock width, every change undoable, no work while idle. You design layout and interaction; the requester decides what the tool does. If the task leaves that open, ask whoever gave you the task once, with your recommendation; with nobody to ask, record the question in your result and continue.

> **Related skills:** **godot-resource-pattern** for custom Resource editors, **godot-ui** for panel layout and theme, **godot-csharp-godot** for C# plugin development.

---

## 1. Plugin Structure

Every plugin lives inside `addons/` at the project root. Godot discovers plugins by scanning for `plugin.cfg` files.

```
res://
└── addons/
    └── my_plugin/
        ├── plugin.cfg          # required - plugin metadata
        ├── plugin.gd           # main EditorPlugin script (named in plugin.cfg)
        ├── my_inspector.gd     # optional - EditorInspectorPlugin
        ├── my_dock.tscn        # optional - dock panel scene
        └── icons/
            └── my_node.svg     # optional - custom node icons
```

Enable the plugin: **Project → Project Settings → Plugins** → tick the checkbox next to your plugin name.

### plugin.cfg Format

A plain INI file. Write all five keys of the `[plugin]` section. The example is complete.

```ini
[plugin]

name="My Plugin"
description="Adds MyNode, a custom inspector, and a dock panel to the editor."
author="Your Name"
version="1.0.0"
script="plugin.gd"
```

`name` and `description` are shown in Project Settings → Plugins. `version` is a semantic version string. `script` is the path to the main `EditorPlugin` script, **relative to the plugin folder**.

> These five keys are all a plugin needs. Dependency management is handled externally (e.g., by the Asset Library or manual installation instructions).

---

## 2. @tool Annotation

`@tool` (C#: `[Tool]`) makes a script run inside the editor process as well as at runtime. Without it, the script only runs when the game is playing.

### GDScript

```gdscript
@tool
extends Sprite2D

# Engine.is_editor_hint() is true when running inside the editor,
# false during a running game. Branch on it (rule below).
func _process(delta: float) -> void:
    if Engine.is_editor_hint():
        # This block runs in the editor viewport - safe to call editor APIs.
        update_configuration_warnings()
    else:
        # Normal game logic here.
        pass


# _get_configuration_warnings() returns an array of strings shown as
# yellow warning icons on the node in the Scene panel.
func _get_configuration_warnings() -> PackedStringArray:
    var warnings := PackedStringArray()
    if texture == null:
        warnings.append("Texture is not set. Assign a Texture2D in the Inspector.")
    return warnings
```

### C#

```csharp
#if TOOLS
using Godot;

[Tool]
public partial class MyToolSprite : Sprite2D
{
    public override void _Process(double delta)
    {
        if (Engine.IsEditorHint())
        {
            // Editor-only logic - safe to call editor APIs here.
            UpdateConfigurationWarnings();
        }
        else
        {
            // Normal game logic.
        }
    }

    public override string[] _GetConfigurationWarnings()
    {
        if (Texture == null)
            return new[] { "Texture is not set. Assign a Texture2D in the Inspector." };
        return System.Array.Empty<string>();
    }
}
#endif
```

> Wrap editor-only C# scripts in `#if TOOLS` / `#endif` to keep them out of exports. Do not wrap a node the game uses. A GDScript `@tool` script runs in exports too.

**Key rules:**
- A `@tool` script runs in the editor and in the game. Branch on `Engine.is_editor_hint()`: game logic must not run in the editor (it can change or crash the open scene), and editor-only calls must not run in the game.
- Call `update_configuration_warnings()` whenever a property changes that might affect the warning state.

---

## 3. EditorPlugin Base

The main plugin script extends `EditorPlugin`. Godot calls `_enter_tree()` when the plugin is enabled and `_exit_tree()` when it is disabled or the project is closed. **Everything added in `_enter_tree()` must be removed in `_exit_tree()`.**

For each object you create and register (dock, inspector plugin, preview generator, gizmo plugin): keep a member reference; in `_exit_tree()`, if it is set, remove it, free it if it is a node, set it to `null`. A setup step that can fail at run time (a `load()` that returns `null`) calls `push_error()` and returns. The dock scaffold in [references/dock-panels.md](references/dock-panels.md) shows both.

### GDScript

```gdscript
# plugin.gd
@tool
extends EditorPlugin


func _enter_tree() -> void:
    # Register a custom node type. The editor shows MyNode in the
    # "Add Node" dialog under the chosen base class, with a custom icon.
    add_custom_type(
        "MyNode",                              # name shown in editor
        "Node2D",                              # base class to extend
        preload("res://addons/my_plugin/my_node.gd"),
        preload("res://addons/my_plugin/icons/my_node.svg")
    )

    # Add a menu item to the Project menu (top toolbar).
    add_tool_menu_item("My Plugin Action", _on_tool_menu_item)


func _exit_tree() -> void:
    remove_custom_type("MyNode")
    remove_tool_menu_item("My Plugin Action")


func _on_tool_menu_item() -> void:
    print("My Plugin Action triggered")
```

### C#

```csharp
// Plugin.cs
#if TOOLS
using Godot;

[Tool]
public partial class MyPlugin : EditorPlugin
{
    public override void _EnterTree()
    {
        AddCustomType(
            "MyNode",
            "Node2D",
            GD.Load<Script>("res://addons/my_plugin/MyNode.cs"),
            GD.Load<Texture2D>("res://addons/my_plugin/icons/my_node.svg")
        );

        AddToolMenuItem("My Plugin Action", new Callable(this, MethodName.OnToolMenuAction));
    }

    public override void _ExitTree()
    {
        RemoveCustomType("MyNode");
        RemoveToolMenuItem("My Plugin Action");
    }

    private void OnToolMenuAction()
    {
        GD.Print("My Plugin Action triggered");
    }
}
#endif
```

**add_custom_type parameters:**

| Parameter | Description |
|---|---|
| `name` | The name shown in the Add Node dialog |
| `base` | String name of the Godot base class |
| `script` | The GDScript / C# script resource |
| `icon` | A `Texture2D`, typically a 16×16 SVG |

**add_tool_menu_item** adds an entry under **Project** in the top menu bar. Pass a `Callable` that takes no arguments.

> **Godot 4.7+:** build or export tooling can check for unsaved scenes and scripts, save all scripts and reload files changed by an external tool: [references/dock-panels.md](references/dock-panels.md).

---

## 4. Custom Inspector Plugin

When you want a custom widget for an exported property of a specific type, register an `EditorInspectorPlugin` from your main `EditorPlugin`. The inspector plugin overrides `_can_handle` to opt in and `_parse_property` (or `_parse_begin`) to inject custom widgets. Pair with an `EditorProperty` subclass for the actual UI. Full GDScript and C# scaffold: [references/inspector-plugins.md](references/inspector-plugins.md)

> **Godot 4.7+** (same reference): `EditorInspector.create_default_inspector()` returns an inspector configured like the editor's Inspector dock, to embed in plugin UIs with optional `LineEdit` filtering; `CONTEXT_SLOT_INSPECTOR_PROPERTY` lets an `EditorContextMenuPlugin` extend the right-click menu of an inspector property.

---

## 5. Custom Dock Panel

Add a custom dock to the editor by calling `add_control_to_dock(slot, control)` from your `EditorPlugin._enter_tree`. Free the control on `_exit_tree`. Useful for project-wide tooling UIs (level browser, asset summary, build dashboard). Full GDScript and C# scaffold: [references/dock-panels.md](references/dock-panels.md)

---

## 6. Custom Resource Editors

`EditorResourcePicker` lets you constrain a property to a specific Resource subclass with a tooltip and base-type filter. `EditorResourcePreviewGenerator` provides custom thumbnails for resources in the FileSystem dock and Inspector. Full GDScript and C# scaffolds: [references/inspector-plugins.md](references/inspector-plugins.md)

---

## 7. Gizmos

`EditorNode3DGizmoPlugin` adds visual handles for 3D nodes in the editor - wireframe shapes, draggable handles, rotation rings. Implement `_init` (materials), `_get_gizmo_name`, `_has_gizmo`, `_redraw` (draw lines/handles), and `_get_handle_value` / `_set_handle` / `_commit_handle` for interactive editing. Full GDScript and C# gizmo plugin with undo/redo: [references/gizmos-deep-dive.md](references/gizmos-deep-dive.md)

> **Godot 4.7+:** override `_can_commit_handle_on_click() -> bool` (returns `false` if not overridden) to commit a handle action on a plain click, when the handle did not move.

---

## 8. Testing Plugins

**Goal:** prove the plugin loads and unloads cleanly. **Done when:**
- the plugin is enabled and the log has no error that names it;
- after a disable then enable cycle there is 1 of each dock, custom type and inspector widget, not 2, and still no error.

Steps:
1. Start the editor from a terminal so the log is on the console: `godot --editor --path <project>` (confirm the flags with `godot --help`; **godot-headless-runs** covers time limits and log scans). **C# plugins must recompile first**: `Could not find type "Plugin"` means the assembly failed to build, so fix the build errors (MSBuild panel) first. Check: the editor opens the project.
2. Enable the plugin (section 1, or `EditorInterface.set_plugin_enabled`). Check: the first "done when" line; `print()` / `push_warning()` / `push_error()` go to the Output panel and the console.
3. Disable and enable it again. Saving a `@tool` script hot-reloads it, but new class registrations and dock changes need this full cycle. Check: the second "done when" line.

**Blocked:** if you cannot run the editor, or an error remains after 2 fix attempts, stop. Report "not tested" (or the error line and what you tried) to whoever gave you the task, and leave the last "Always" item of the checklist unticked.

Reload scripts and the lifecycle-gotcha table (orphaned docks, stale types, double registration): [references/testing-plugins.md](references/testing-plugins.md)

---

## 9. Checklist

**Always:**
- [ ] `addons/<plugin_name>/plugin.cfg` exists with all five keys
- [ ] Main script extends `EditorPlugin` with `@tool` (GDScript) or `[Tool]`; every C# plugin script is inside `#if TOOLS` / `#endif`
- [ ] Everything registered in `_enter_tree()` is unregistered in `_exit_tree()`
- [ ] `@tool` scripts branch on `Engine.is_editor_hint()` (rule in section 2)
- [ ] A setup step in `_enter_tree` that can fail calls `push_error()`, never fails silently
- [ ] Section 8 is "done" after the last structural change

**Only if you built one:**
- [ ] Custom node type: `add_custom_type` / `remove_custom_type` with a matching icon SVG; `_get_configuration_warnings()` returns a non-empty array when the node is misconfigured
- [ ] Inspector plugin: `_can_handle` claims only the intended types; `_parse_property` returns `true` only for properties that need a custom editor
- [ ] Dock: the scene has a `Custom Minimum Size` usable at default dock widths; the `Control` is freed with `queue_free()` in `_exit_tree()`
- [ ] `EditorResourcePreviewGenerator`: added and removed via `EditorInterface.get_resource_previewer()`
- [ ] Gizmo plugin: `_commit_handle` uses `get_undo_redo()` so handle drags are undoable
