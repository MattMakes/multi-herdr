# Grabbing Objects

Reference for `skills/godot-xr-development/SKILL.md` — physics-based grabbing pattern (controller area + RigidBody3D capture + release on trigger). GDScript + C#.

> ← Back to [SKILL.md](../SKILL.md)

---
## 4. Grabbing Objects

### Physics-Based Grabbing

```gdscript
extends XRController3D

var _held_object: RigidBody3D = null
var _held_parent: Node = null

@onready var grab_area: Area3D = $GrabArea  # small Area3D at controller position

func _ready() -> void:
    button_pressed.connect(_on_button_pressed)
    button_released.connect(_on_button_released)

func _on_button_pressed(button_name: String) -> void:
    if button_name == "grip_click" and _held_object == null:
        _try_grab()

func _on_button_released(button_name: String) -> void:
    if button_name == "grip_click" and _held_object != null:
        _release()

func _try_grab() -> void:
    var bodies: Array[Node3D] = grab_area.get_overlapping_bodies()
    for body in bodies:
        if body is RigidBody3D:
            _held_object = body
            _held_parent = body.get_parent()
            # Freeze the body so physics stops moving it, then let the
            # controller carry it. reparent() keeps the global transform.
            _held_object.freeze_mode = RigidBody3D.FREEZE_MODE_KINEMATIC
            _held_object.freeze = true
            _held_object.reparent(self)
            break

func _release() -> void:
    _held_object.reparent(_held_parent)
    _held_object.freeze = false
    # Throw with the controller's velocity; the pose is null while untracked
    var pose: XRPose = get_pose()
    if pose:
        _held_object.linear_velocity = pose.linear_velocity
        _held_object.angular_velocity = pose.angular_velocity
    _held_object = null
    _held_parent = null
```

A joint cannot do this job: `Joint3D.node_a` must be a `PhysicsBody3D`, and `XRController3D` is not one.

```csharp
public partial class XRGrabController : XRController3D
{
    private RigidBody3D _heldObject = null;
    private Node _heldParent = null;

    [Export] public Area3D GrabArea { get; set; }

    public override void _Ready()
    {
        ButtonPressed += OnButtonPressed;
        ButtonReleased += OnButtonReleased;
    }

    private void OnButtonPressed(string buttonName)
    {
        if (buttonName == "grip_click" && _heldObject == null)
            TryGrab();
    }

    private void OnButtonReleased(string buttonName)
    {
        if (buttonName == "grip_click" && _heldObject != null)
            Release();
    }

    private void TryGrab()
    {
        foreach (var body in GrabArea.GetOverlappingBodies())
        {
            if (body is RigidBody3D rigidBody)
            {
                _heldObject = rigidBody;
                _heldParent = rigidBody.GetParent();
                _heldObject.FreezeMode = RigidBody3D.FreezeModeEnum.Kinematic;
                _heldObject.Freeze = true;
                _heldObject.Reparent(this);
                break;
            }
        }
    }

    private void Release()
    {
        _heldObject.Reparent(_heldParent);
        _heldObject.Freeze = false;
        var pose = GetPose();
        if (pose != null)
        {
            _heldObject.LinearVelocity = pose.LinearVelocity;
            _heldObject.AngularVelocity = pose.AngularVelocity;
        }
        _heldObject = null;
        _heldParent = null;
    }
}
```

---

