# Hand Tracking

Joint sampling from `XRHandTracker`, a pinch with start and end signals, and the fallback to controllers. GDScript + C#.

> ← Back to [SKILL.md](../SKILL.md)

OpenXR hand tracking provides skeletal hand data without controllers. The tracker comes from `XRServer` under the name `/user/hand_tracker/left` or `/user/hand_tracker/right` (`left_hand` is the controller tracker); no extra node is needed to read joints.

```gdscript
extends XROrigin3D

signal pinch_started
signal pinch_ended

## Thumb tip to index tip, in meters. A starting point: tune it on the device.
@export var pinch_distance: float = 0.02

var _pinching: bool = false

func _process(_delta: float) -> void:
    var pinching: bool = _is_pinching(XRServer.get_tracker("/user/hand_tracker/left") as XRHandTracker)
    if pinching == _pinching:
        return  # Act on the change, not on every frame.
    _pinching = pinching
    if pinching:
        pinch_started.emit()
    else:
        pinch_ended.emit()

func _is_pinching(tracker: XRHandTracker) -> bool:
    if tracker == null:
        return false  # No hand tracker: the controller path handles input.
    if not (tracker.get_hand_joint_flags(XRHandTracker.HAND_JOINT_INDEX_FINGER_TIP) & XRHandTracker.HAND_JOINT_FLAG_POSITION_TRACKED):
        return false
    var thumb_tip: Vector3 = tracker.get_hand_joint_transform(XRHandTracker.HAND_JOINT_THUMB_TIP).origin
    var index_tip: Vector3 = tracker.get_hand_joint_transform(XRHandTracker.HAND_JOINT_INDEX_FINGER_TIP).origin
    return thumb_tip.distance_to(index_tip) < pinch_distance
```

```csharp
public partial class XRHandTrackingOrigin : XROrigin3D
{
    [Signal] public delegate void PinchStartedEventHandler();
    [Signal] public delegate void PinchEndedEventHandler();

    [Export] public float PinchDistance { get; set; } = 0.02f; // Starting point: tune on the device.

    private bool _pinching;

    public override void _Process(double delta)
    {
        bool pinching = IsPinching(XRServer.GetTracker("/user/hand_tracker/left") as XRHandTracker);
        if (pinching == _pinching)
            return; // Act on the change, not on every frame.
        _pinching = pinching;
        EmitSignal(pinching ? SignalName.PinchStarted : SignalName.PinchEnded);
    }

    private bool IsPinching(XRHandTracker tracker)
    {
        if (tracker == null)
            return false; // No hand tracker: the controller path handles input.
        var flags = tracker.GetHandJointFlags(XRHandTracker.HandJoint.IndexFingerTip);
        if (!flags.HasFlag(XRHandTracker.HandJointFlags.PositionTracked))
            return false;
        Vector3 thumbTip = tracker.GetHandJointTransform(XRHandTracker.HandJoint.ThumbTip).Origin;
        Vector3 indexTip = tracker.GetHandJointTransform(XRHandTracker.HandJoint.IndexFingerTip).Origin;
        return thumbTip.DistanceTo(indexTip) < PinchDistance;
    }
}
```

## Fallback to controllers

Hand tracking depends on the headset and the runtime, so do not decide from the device name. Test at run time and keep exactly one input path per hand:

- `XRServer.get_tracker("/user/hand_tracker/left")` returns no `XRHandTracker` (the runtime has no hand tracking), or its `has_tracking_data` is false (the hand is not tracked now): use the controller path ([controllers-and-input.md](controllers-and-input.md)).
- The controller is not active (`get_is_active()` is false): use the hand path. The stick is gone, so give hand users another way to move, such as a teleport that a pinch starts.
