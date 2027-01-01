# XR UI Interaction

In-world UI panels (`SubViewport` texture on a quad) and the pointer that drives them.

> ← Back to [SKILL.md](../SKILL.md)

Goal: the UI receives the same mouse events it would get on a flat screen (motion, then a press and a release). Any design that delivers those events is fine; this is the plain one.

### In-World UI Panels

Standard Godot `Control` nodes don't work directly in 3D XR. Use a `SubViewport` rendered onto a `MeshInstance3D`:

```
UIPanel (StaticBody3D)
├── MeshInstance3D (QuadMesh, material with SubViewport texture)
├── CollisionShape3D (for ray interaction)
└── SubViewport (size = 1024x768)
    └── Control (your UI scene)
```

The panel turns a world hit point into viewport pixels and pushes mouse events into the `SubViewport`. GDScript only: port it for a C# project.

```gdscript
# ui_panel.gd - on the UIPanel
extends StaticBody3D

@onready var viewport: SubViewport = $SubViewport
@onready var quad: MeshInstance3D = $MeshInstance3D

var _mouse_pos: Vector2

func _ready() -> void:
    var material := StandardMaterial3D.new()
    material.albedo_texture = viewport.get_texture()
    material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
    quad.material_override = material

func xr_hover(world_point: Vector3) -> void:
    # Quad-local: x from -width/2 (left) to +width/2, y from -height/2 (bottom) to +height/2.
    var local: Vector3 = quad.to_local(world_point)
    var size: Vector2 = (quad.mesh as QuadMesh).size
    var pos := Vector2(local.x / size.x + 0.5, 0.5 - local.y / size.y) * Vector2(viewport.size)
    var motion := InputEventMouseMotion.new()
    motion.position = pos
    motion.relative = pos - _mouse_pos
    _mouse_pos = pos
    viewport.push_input(motion, true)

func xr_press(world_point: Vector3) -> void:
    xr_hover(world_point)
    _push_button(true)

func xr_release() -> void:
    _push_button(false)

func _push_button(pressed: bool) -> void:
    var click := InputEventMouseButton.new()
    click.button_index = MOUSE_BUTTON_LEFT
    click.pressed = pressed
    click.position = _mouse_pos
    viewport.push_input(click, true)
```

### Pointer/Ray Interaction

The pointer sends one press when the trigger goes down and one release when it comes up. A level check (`trigger > 0.8` every frame) would click every physics frame. The 0.8 threshold is a starting point.

```gdscript
extends XRController3D

@onready var ray: RayCast3D = $RayCast3D  # pointing forward from controller

var _pressed_panel: Object = null

func _physics_process(_delta: float) -> void:
    var panel: Object = ray.get_collider() if ray.is_colliding() else null
    if panel != null and not panel.has_method("xr_hover"):
        panel = null
    if panel != null:
        panel.xr_hover(ray.get_collision_point())

    var down: bool = get_float("trigger") > 0.8
    if down and _pressed_panel == null and panel != null:
        _pressed_panel = panel
        panel.xr_press(ray.get_collision_point())
    elif not down and _pressed_panel != null:
        if is_instance_valid(_pressed_panel):
            _pressed_panel.xr_release()
        _pressed_panel = null
```

```csharp
public partial class XRPointerController : XRController3D
{
    [Export] public RayCast3D Ray { get; set; }

    private GodotObject _pressedPanel;

    public override void _PhysicsProcess(double delta)
    {
        GodotObject panel = Ray.IsColliding() ? Ray.GetCollider() : null;
        if (panel != null && !panel.HasMethod("xr_hover"))
            panel = null;
        panel?.Call("xr_hover", Ray.GetCollisionPoint());

        bool down = GetFloat("trigger") > 0.8f;
        if (down && _pressedPanel == null && panel != null)
        {
            _pressedPanel = panel;
            panel.Call("xr_press", Ray.GetCollisionPoint());
        }
        else if (!down && _pressedPanel != null)
        {
            if (IsInstanceValid(_pressedPanel))
                _pressedPanel.Call("xr_release");
            _pressedPanel = null;
        }
    }
}
```

Check without a headset: call `xr_press` and `xr_release` on the panel from a test script with a point on a button, and see the button's `pressed` signal fire once.

> **Tip:** The community addon [Godot XR Tools](https://github.com/GodotVR/godot-xr-tools) has production-ready interaction systems, locomotion, and UI helpers. Prefer it when the project already uses it or needs more than a pointer on a panel; write the code above when one panel is the whole need or the project takes no addons.
