# Common UI Patterns

> ← Back to [SKILL.md](../SKILL.md)

---
## 6. Common UI Patterns

These scenes show wiring, not a required look: the shape of the layout is yours. Scripts are GDScript. In C# the names are PascalCase, and these differ: signals connect with `+=` (see [signals.md](signals.md)), `ProcessMode = ProcessModeEnum.Always`, `DisplayServer.WindowMode.Fullscreen`, `Mathf.DbToLinear()` / `Mathf.LinearToDb()`.

Scenes change with `get_tree().change_scene_to_file()`. If the project has its own scene-switching autoload, use that.

### Main Menu Scene Tree

```
MainMenu (Control — LayoutPreset: Full Rect)
└── Background (TextureRect — stretch: EXPAND_FIT, anchor: Full Rect)
└── CenterContainer (anchor: Full Rect)
    └── VBoxContainer
        ├── TitleLabel (Label)
        ├── StartButton (Button)
        ├── OptionsButton (Button)
        └── QuitButton (Button)
```

```gdscript
# scenes/screens/main_menu.gd
extends Control

@onready var _buttons: VBoxContainer = $CenterContainer/VBoxContainer

func _ready() -> void:
    _buttons.get_node("StartButton").pressed.connect(_on_start_button_pressed)
    _buttons.get_node("OptionsButton").pressed.connect(_on_options_button_pressed)
    _buttons.get_node("QuitButton").pressed.connect(_on_quit_button_pressed)
    _buttons.get_node("StartButton").grab_focus()

func _on_start_button_pressed() -> void:
    get_tree().change_scene_to_file("res://scenes/levels/level_01.tscn")

func _on_options_button_pressed() -> void:
    # Replace with your options screen path or overlay
    get_tree().change_scene_to_file("res://scenes/screens/options_screen.tscn")

func _on_quit_button_pressed() -> void:
    get_tree().quit()
```

---

### Settings Screen with Tabs

```
OptionsScreen (Control — anchor: Full Rect)
└── PanelContainer (anchor: Full Rect)
    └── VBoxContainer
        ├── TitleLabel (Label — text: "Settings")
        ├── TabContainer
        │   ├── AudioTab (VBoxContainer — name: "Audio")
        │   │   ├── HBoxContainer
        │   │   │   ├── Label (text: "Master Volume")
        │   │   │   └── MasterSlider (HSlider, min 0, max 1, step 0.01: linear volume)
        │   │   ├── HBoxContainer
        │   │   │   ├── Label (text: "Music Volume")
        │   │   │   └── MusicSlider (HSlider)
        │   │   └── HBoxContainer
        │   │       ├── Label (text: "SFX Volume")
        │   │       └── SFXSlider (HSlider)
        │   └── VideoTab (VBoxContainer — name: "Video")
        │       ├── HBoxContainer
        │       │   ├── Label (text: "Fullscreen")
        │       │   └── FullscreenCheck (CheckButton)
        │       └── HBoxContainer
        │           ├── Label (text: "Resolution")
        │           └── ResolutionOptions (OptionButton)
        └── CloseButton (Button — text: "Close")
```

```gdscript
# scenes/screens/options_screen.gd
extends Control

@onready var _tabs: TabContainer = $PanelContainer/VBoxContainer/TabContainer
@onready var _master: HSlider = _tabs.get_node("AudioTab/HBoxContainer/MasterSlider")

func _ready() -> void:
    var master_bus := AudioServer.get_bus_index("Master")
    _master.value = db_to_linear(AudioServer.get_bus_volume_db(master_bus))
    _master.value_changed.connect(_on_master_slider_value_changed)
    _tabs.get_node("VideoTab/HBoxContainer/FullscreenCheck").toggled.connect(_on_fullscreen_check_toggled)
    $PanelContainer/VBoxContainer/CloseButton.pressed.connect(_on_close_button_pressed)
    _master.grab_focus()

func _on_master_slider_value_changed(value: float) -> void:
    AudioServer.set_bus_volume_db(
        AudioServer.get_bus_index("Master"),
        linear_to_db(value)
    )

func _on_fullscreen_check_toggled(button_pressed: bool) -> void:
    DisplayServer.window_set_mode(
        DisplayServer.WINDOW_MODE_FULLSCREEN if button_pressed
        else DisplayServer.WINDOW_MODE_WINDOWED
    )

func _on_close_button_pressed() -> void:
    queue_free()   # or hide() if you want to keep state
```

The node paths reach the first `HBoxContainer` of each tab. Give the rows their own names when you address more than one.

---

### Pause Menu Overlay

The pause menu lives in its own scene that is added to the tree at runtime. Set the root `Control`'s `process_mode` to `PROCESS_MODE_ALWAYS` so it continues running while the tree is paused.

```
PauseMenu (Control — anchor: Full Rect, process_mode: Always)
└── ColorRect (anchor: Full Rect, color: Color(0,0,0,0.6))
└── CenterContainer (anchor: Full Rect)
    └── PanelContainer
        └── VBoxContainer
            ├── Label (text: "Paused")
            ├── ResumeButton (Button)
            ├── OptionsButton (Button)
            └── QuitToMenuButton (Button)
```

```gdscript
# scenes/ui/pause_menu.gd
extends Control

@onready var _buttons: VBoxContainer = $CenterContainer/PanelContainer/VBoxContainer

func _ready() -> void:
    # Ensure this node and all children keep processing while paused
    process_mode = Node.PROCESS_MODE_ALWAYS
    _buttons.get_node("ResumeButton").pressed.connect(_on_resume_button_pressed)
    _buttons.get_node("OptionsButton").pressed.connect(_on_options_button_pressed)
    _buttons.get_node("QuitToMenuButton").pressed.connect(_on_quit_to_menu_button_pressed)
    _buttons.get_node("ResumeButton").grab_focus()

func _unhandled_input(event: InputEvent) -> void:
    if event.is_action_pressed("ui_cancel"):
        _on_resume_button_pressed()

func _on_resume_button_pressed() -> void:
    get_tree().paused = false
    queue_free()

func _on_options_button_pressed() -> void:
    var options := preload("res://scenes/screens/options_screen.tscn").instantiate()
    add_child(options)

func _on_quit_to_menu_button_pressed() -> void:
    get_tree().paused = false
    get_tree().change_scene_to_file("res://scenes/screens/main_menu.tscn")
```

**Toggling the pause menu from game code:**

```gdscript
# In the script that owns pausing, for example a player HUD script
var _pause_menu_scene := preload("res://scenes/ui/pause_menu.tscn")
var _pause_menu: Control = null

func _unhandled_input(event: InputEvent) -> void:
    if event.is_action_pressed("ui_cancel"):
        if get_tree().paused:
            return  # PauseMenu handles its own resume
        _pause_menu = _pause_menu_scene.instantiate()
        get_tree().root.add_child(_pause_menu)
        get_tree().paused = true
```

---


## Godot 4.7 Additions

This block applies only when the project is on Godot 4.7 or later (version rule: [SKILL.md](../SKILL.md)). The added APIs do not exist on an older project. For a "changed" note, check the details on the "Upgrading to Godot 4.7" page of the official docs before you rely on it.

### Control Offset Transform (Godot 4.7+)

The principle: a visual-only effect must not change the layout rect, or the container moves the siblings. The `offset_transform_*` properties apply a visual transform on top of the resolved layout without moving the layout rect: use them for UI juice (shake, pulse) that must not re-trigger container layout. Enable with `offset_transform_enabled = true` (default `false`), then drive:

| Property | Default | Purpose |
|---|---|---|
| `offset_transform_position` / `offset_transform_position_ratio` | `Vector2(0, 0)` / `Vector2(0, 0)` | Position offset in absolute pixels / relative to the control's `size`; the final offset combines both |
| `offset_transform_rotation` | `0.0` | Rotation offset around the pivot |
| `offset_transform_scale` | `Vector2(1, 1)` | Scale offset around the pivot |
| `offset_transform_pivot` | `Vector2(0, 0)` | Pivot for rotation/scale in absolute pixels; combined with the ratio pivot |
| `offset_transform_pivot_ratio` | `Vector2(0.5, 0.5)` | Pivot relative to the control's `size` (`(0, 0)` top-left, `(1, 1)` bottom-right; default is the center) |
| `offset_transform_visual_only` | `true` | If `true`, input events still register at the control's original location; if `false`, input follows the visual transform |

```gdscript
# Punch-scale a button without disturbing its container siblings
func punch(button: Button) -> void:
    button.offset_transform_enabled = true
    var tween := create_tween()
    tween.tween_property(button, "offset_transform_scale", Vector2(1.15, 1.15), 0.08)
    tween.tween_property(button, "offset_transform_scale", Vector2.ONE, 0.15)
```

Introduced in [GH-87081](https://github.com/godotengine/godot/pull/87081).

### Per-Position Cursor Shape (Godot 4.7+)

Override the `Control._get_cursor_shape(at_position: Vector2) -> int` virtual (const) to return the cursor shape for a position in the control's local coordinates while hovering. Used by `get_cursor_shape()`; falls back to the static `mouse_default_cursor_shape` when not overridden ([GH-111819](https://github.com/godotengine/godot/pull/111819)).

**GDScript:**

```gdscript
# Show a horizontal-resize cursor on a panel's right edge
func _get_cursor_shape(at_position: Vector2) -> int:
    if at_position.x > size.x - 8.0:
        return Control.CURSOR_HSIZE
    return Control.CURSOR_ARROW
```

**C#:**

```csharp
public override int _GetCursorShape(Vector2 atPosition)
{
    if (atPosition.X > Size.X - 8f)
        return (int)Control.CursorShape.Hsize;
    return (int)Control.CursorShape.Arrow;
}
```

### PopupMenu Search Bar (Godot 4.7+)

`PopupMenu` gains a built-in filter bar and item reordering ([GH-114236](https://github.com/godotengine/godot/pull/114236)). When the bar is enabled, `allow_search` (keyboard type-ahead) is ignored.

```gdscript
popup_menu.search_bar_enabled = true              # default false
popup_menu.search_bar_fuzzy_search_enabled = true # default true — near-matches allowed
popup_menu.search_bar_fuzzy_search_max_misses = 2 # default 2 — max mismatches per result
popup_menu.search_bar_min_item_count = 20         # default 0 — bar shows only at >= 20 items (separators not counted)
popup_menu.set_item_index(3, 0)                   # move item 3 to the top
```

### TextureRect Atlas Tiling (Godot 4.7+)

`TextureRect.STRETCH_TILE` now supports `AtlasTexture` textures — only an `AtlasTexture` with a non-zero `margin` remains unsupported (previously tiling an `AtlasTexture` was unsupported outright, [GH-113808](https://github.com/godotengine/godot/pull/113808)).

### Other 4.7 Changes

- **Maximum size (4.7+):** `custom_maximum_size` (`Vector2(-1, -1)`) caps size per axis, prioritized over `custom_minimum_size`; `propagate_maximum_size` (default `false`) makes a parent's maximum constrain its Control children; `_get_maximum_size()` computes maximums from code.
- **Conic gradient (4.7+):** `GradientTexture2D`'s `Fill` enum gains `FILL_CONIC`: colors interpolated in a cone (angular) pattern, for radial progress or cooldown indicators without a shader (C#: `FillEnum.Conic`).
- **Changed, `Control.accessibility_live`:** its type changed from `DisplayServer.AccessibilityLiveMode` to `AccessibilityServer.AccessibilityLiveMode` (`LIVE_OFF = 0` default, `LIVE_POLITE`, `LIVE_ASSERTIVE`); accessibility enums and APIs moved to the new `AccessibilityServer` singleton. GDScript-compatible; breaks C# binary and source compatibility (rebuild against the new enum).
- **Changed, `TabContainer.all_tabs_in_front`:** deprecated. It does nothing now, since tabs are always in front. Remove code that sets it ([GH-118623](https://github.com/godotengine/godot/pull/118623)).
- **Changed, `RichTextLabel.add_image()` / `update_image()` sizing:** `width`/`height` are now `float`; the `width_in_percent`/`height_in_percent` bools become `width_unit`/`height_unit`, taking the new `ImageUnit` enum (`IMAGE_UNIT_PIXEL`, `IMAGE_UNIT_PERCENT`, `IMAGE_UNIT_EM`; em scales with font size). `ImageUpdateMask.UPDATE_WIDTH_IN_PERCENT` is renamed `UPDATE_WIDTH_UNIT`, which breaks GDScript that uses the old name.
