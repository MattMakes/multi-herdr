# Custom Dock Panels

Reference for `skills/godot-addon-development/SKILL.md` - adding a custom dock to the editor (GDScript and C#), and the Godot 4.7+ unsaved-state calls for build tooling.

> ← Back to [SKILL.md](../SKILL.md)

---

## Custom Dock Panel

Docks are `Control`-based scenes added to one of the editor's dock slots. Add the control in `_enter_tree()` and remove it in `_exit_tree()`. This scaffold is the pattern for every registered object: a member reference, `push_error()` and return when a load fails, and in `_exit_tree()` a null-check, the removal and a reset to `null`.

### GDScript

```gdscript
# plugin.gd
@tool
extends EditorPlugin

var _dock: Control


func _enter_tree() -> void:
    # Load a scene or instantiate a Control directly.
    var scene := load("res://addons/my_plugin/my_dock.tscn") as PackedScene
    if scene == null:
        push_error("[my_plugin] cannot load my_dock.tscn")
        return
    _dock = scene.instantiate()

    # DOCK_SLOT_LEFT_UL = upper-left dock area (same as Scene/Import panel).
    # Other slots: DOCK_SLOT_LEFT_BL, DOCK_SLOT_RIGHT_UL, DOCK_SLOT_RIGHT_BL
    add_control_to_dock(DOCK_SLOT_LEFT_UL, _dock)


func _exit_tree() -> void:
    if _dock:
        remove_control_from_docks(_dock)
        _dock.queue_free()
        _dock = null
```

### C#

```csharp
#if TOOLS
using Godot;

[Tool]
public partial class MyPlugin : EditorPlugin
{
    private Control _dock;

    public override void _EnterTree()
    {
        var scene = GD.Load<PackedScene>("res://addons/my_plugin/MyDock.tscn");
        if (scene == null)
        {
            GD.PushError("[my_plugin] cannot load MyDock.tscn");
            return;
        }
        _dock = scene.Instantiate<Control>();
        AddControlToDock(DockSlot.LeftUl, _dock);
    }

    public override void _ExitTree()
    {
        if (_dock != null)
        {
            RemoveControlFromDocks(_dock);
            _dock.QueueFree();
            _dock = null;
        }
    }
}
#endif
```

**Creating the dock scene:**

1. Create a new scene with a `Control` (or `VBoxContainer`, `PanelContainer`, etc.) as root.
2. Set the scene root's `Custom Minimum Size` so the dock has a sensible default size.
3. Add any UI controls (buttons, labels, trees) as children.
4. Save as `my_dock.tscn` inside your plugin folder.

**Available dock slots:**

| Constant | Location |
|---|---|
| `DOCK_SLOT_LEFT_UL` | Left column, upper (Scene / Import) |
| `DOCK_SLOT_LEFT_BL` | Left column, lower (FileSystem) |
| `DOCK_SLOT_RIGHT_UL` | Right column, upper (Inspector / Node) |
| `DOCK_SLOT_RIGHT_BL` | Right column, lower |

---

## Unsaved-State & Script Editor Control (Godot 4.7+)

For a dock button or menu item that runs a build or export action. Godot 4.7 adds file-management APIs useful for build/export tooling: check for unsaved work before running an action, or refresh scripts changed by an external tool. Use them only when the project is on 4.7 or later, and confirm each call in that version's class reference.

```gdscript
func _run_pre_build_check() -> void:
    var unsaved_scenes := EditorInterface.get_unsaved_scenes()  # PackedStringArray of scene paths
    var script_editor := EditorInterface.get_script_editor()
    var unsaved_files := script_editor.get_unsaved_files()      # PackedStringArray of script paths
    if not unsaved_scenes.is_empty() or not unsaved_files.is_empty():
        push_warning("Unsaved work detected - save before building.")

    script_editor.save_all_scripts()   # saves every open script
    script_editor.reload_open_files()  # re-read files changed outside the editor
    # Closes the tab, discarding unsaved changes; OK or ERR_FILE_NOT_FOUND.
    var err := script_editor.close_file("res://addons/my_plugin/generated.gd")
```

```csharp
#if TOOLS
private void RunPreBuildCheck()
{
    string[] unsavedScenes = EditorInterface.Singleton.GetUnsavedScenes();
    var scriptEditor = EditorInterface.Singleton.GetScriptEditor();
    string[] unsavedFiles = scriptEditor.GetUnsavedFiles();
    if (unsavedScenes.Length > 0 || unsavedFiles.Length > 0)
        GD.PushWarning("Unsaved work detected - save before building.");

    scriptEditor.SaveAllScripts();
    scriptEditor.ReloadOpenFiles();
    Error err = scriptEditor.CloseFile("res://addons/my_plugin/Generated.cs");
}
#endif
```

---
