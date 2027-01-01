# Controllers and Input

`XRController3D` setup, common OpenXR button mappings, smooth thumbstick locomotion (GDScript only: port it for a C# project).

> ← Back to [SKILL.md](../SKILL.md)

### XRController3D

`XRController3D` automatically tracks the physical controller's position and rotation.

```gdscript
extends XRController3D

func _ready() -> void:
    button_pressed.connect(_on_button_pressed)
    button_released.connect(_on_button_released)
    input_float_changed.connect(_on_float_changed)

func _on_button_pressed(button_name: String) -> void:
    match button_name:
        "trigger_click":
            shoot()
        "grip_click":
            grab()
        "ax_button":  # A or X depending on hand
            jump()
        "by_button":  # B or Y depending on hand
            open_menu()

func _on_button_released(button_name: String) -> void:
    if button_name == "grip_click":
        release()

func _on_float_changed(float_name: String, value: float) -> void:
    if float_name == "trigger":
        # Analog trigger value 0.0–1.0
        update_trigger_visual(value)
```

```csharp
public partial class XRControllerHandler : XRController3D
{
    public override void _Ready()
    {
        ButtonPressed += OnButtonPressed;
        ButtonReleased += OnButtonReleased;
        InputFloatChanged += OnFloatChanged;
    }

    private void OnButtonPressed(string buttonName)
    {
        switch (buttonName)
        {
            case "trigger_click": Shoot(); break;
            case "grip_click": Grab(); break;
            case "ax_button": Jump(); break;
        }
    }

    private void OnButtonReleased(string buttonName)
    {
        if (buttonName == "grip_click") Release();
    }

    private void OnFloatChanged(string floatName, double value)
    {
        if (floatName == "trigger") UpdateTriggerVisual((float)value);
    }
}
```

### Common Controller Buttons (OpenXR)

These are the action names of Godot's default OpenXR action map as of Godot 4.7.2. A project can rename them, and another engine version can ship other defaults: read the names the project uses from `res://openxr_action_map.tres` or **Project Settings → XR → OpenXR**.

| Action name | Type | Physical input |
|-------------|------|----------------|
| `trigger_click` | bool | Index finger trigger (digital) |
| `trigger` | float | Index finger trigger (analog) |
| `grip_click` | bool | Side grip |
| `grip` | float | Side grip (analog) |
| `ax_button` | bool | A (right) or X (left) |
| `by_button` | bool | B (right) or Y (left) |
| `primary` | Vector2 | Thumbstick or trackpad axes (-1 to 1); read with `get_vector2("primary")` |
| `primary_click` | bool | Thumbstick or trackpad click |
| `menu_button` | bool | Menu button |

### Thumbstick Locomotion

Smooth movement is an option the player turns on, not the default. The defaults (teleport, snap turn) and the comfort options are in [comfort-and-locomotion.md](comfort-and-locomotion.md): read it first. `move_speed` is a starting point to tune in a play test.

```gdscript
extends XROrigin3D

@export var move_speed: float = 2.0

@onready var left_controller: XRController3D = $LeftController
@onready var camera: XRCamera3D = $XRCamera3D

func _physics_process(delta: float) -> void:
    # Hand-tracking fallback: with no tracked controller (hands only, or the
    # controller is off) there is no stick. Hand users need another way to
    # move, such as a teleport started by the pinch in hand-tracking.md.
    if not left_controller.get_is_active():
        return

    # Smooth locomotion from left thumbstick
    var input: Vector2 = left_controller.get_vector2("primary")

    if input.length() > 0.1:
        # Move in camera's forward direction (ignore vertical)
        var forward := -camera.global_basis.z
        forward.y = 0.0
        forward = forward.normalized()
        var right := camera.global_basis.x
        right.y = 0.0
        right = right.normalized()

        var movement: Vector3 = (forward * input.y + right * input.x) * move_speed * delta
        global_position += movement
```

---

