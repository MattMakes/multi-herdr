---
name: godot-xr-development
description: "Use when building VR/AR/XR applications — OpenXR setup, XROrigin3D, hand tracking, controllers, grabbing objects, in-world UI on a SubViewport, passthrough, and Meta Quest deployment in Godot 4.3+, plus Godot 4.5 to 4.7 XR features (D3D12, SpaceWarp, Render Models, visionOS, OpenXR 1.1, spatial anchors, user presence, the 4.7 foveation defaults). Also covers comfort-first locomotion (snap turn around the head, teleport, play-area checks, vignette, seated mode) and the OpenXR session lifecycle (focus, visibility, recenter, session loss) with frame-time levers (refresh rate, foveation, render scale, effects budget)"
---

# XR Development in Godot 4.3+

All examples target Godot 4.3+ with no deprecated APIs. GDScript is shown first, then C#.

> **Related skills:** **godot-3d-essentials** for 3D rendering and environment, **godot-physics-system** for 3D physics interactions, **godot-input-handling** for non-XR input patterns, **godot-export-pipeline** for platform exports, **godot-mobile-development** for the adaptive 3D scale on standalone headsets, **godot-optimization** for draw calls and shared materials in the effects budget.

---

## 1. XR Setup

### Enabling OpenXR

1. **Project Settings → Plugins → Enable:** `OpenXR` (or `OpenXR Plugin` depending on version)
2. **Project Settings → XR → OpenXR → Enabled** → `true`
3. **Project Settings → XR → Shaders → Enabled** → `true` (for XR shader support)
4. **Rendering:**
   - Use **Forward+** or **Mobile** renderer (Compatibility also works for simpler scenes)
   - Set **Project Settings → Display → Window → VSync Mode** to `Disabled` (the XR runtime controls frame timing)

### Core Scene Structure

```
Main (Node3D)
├── XROrigin3D                    ← Player's physical space origin
│   ├── XRCamera3D                ← Head-mounted display
│   ├── XRController3D (left)     ← Left controller
│   │   └── LeftHandModel (MeshInstance3D or hand tracking)
│   ├── XRController3D (right)    ← Right controller
│   │   └── RightHandModel
│   └── (XRBodyTracker via XRServer — optional full body tracking)
├── WorldEnvironment
└── GameWorld (Node3D)
    └── ... level geometry
```

### Starting XR Session

```gdscript
extends Node3D

func _ready() -> void:
    var xr_interface: XRInterface = XRServer.find_interface("OpenXR")
    if xr_interface and xr_interface.is_initialized():
        get_viewport().use_xr = true
    else:
        push_error("OpenXR not available")
```

```csharp
public partial class XRMain : Node3D
{
    public override void _Ready()
    {
        var xrInterface = XRServer.FindInterface("OpenXR");
        if (xrInterface != null && xrInterface.IsInitialized())
            GetViewport().UseXR = true;
        else
            GD.PushError("OpenXR not available");
    }
}
```

---

## 2. Controllers and Input

`XRController3D` nodes (one per hand, child of `XROrigin3D`) expose buttons via the OpenXR action map. Common actions of the default action map: trigger (`trigger_click`, analog `trigger`), grip (`grip_click`, analog `grip`), thumbstick (`primary`, a Vector2 read with `get_vector2("primary")`). Apply thumbstick locomotion velocity to `XROrigin3D` (not the camera).

> See [references/controllers-and-input.md](references/controllers-and-input.md) for full XRController3D wiring, OpenXR button reference, and thumbstick locomotion recipe.

---

## 3. Hand Tracking

When the headset supports hand tracking (Quest 2+, Vision Pro), `XRController3D` nodes can be configured to track hand joints. Sample finger positions for gesture detection, or bind to standard select / grip events when the user pinches.

> See [references/hand-tracking.md](references/hand-tracking.md) for hand-tracking node setup, joint sampling, and gesture-driven interactions.

---

## 4. Grabbing Objects

Standard pattern: an `Area3D` on the controller detects nearby `RigidBody3D` objects; on grip-press, freeze the body (kinematic freeze mode) and reparent it to the controller; on grip-release, restore the parent, unfreeze it and apply the controller's velocity to launch. A joint does not work here, because a joint needs a physics body on both ends.

> See [references/grabbing-objects.md](references/grabbing-objects.md) for the full physics-based grabbing implementation (GDScript + C#).

---

## 5. XR UI Interaction

For UI in VR, render a `Control` tree to a `SubViewport`, map its texture onto a `Quad` mesh placed in 3D space. Pointer: a `RayCast3D` from the controller hits the quad, the hit position is converted back to 2D viewport coords, an `InputEventMouseMotion` is forwarded into the SubViewport.

> See [references/xr-ui.md](references/xr-ui.md) for the SubViewport-on-quad recipe and pointer/ray interaction.

---

## 6. Passthrough (Mixed Reality)

For headsets that support it (Quest 2+, Vision Pro), set `environment_blend_mode = XRInterface.XR_ENV_BLEND_MODE_ALPHA_BLEND` on the OpenXR interface and clear the `WorldEnvironment` background to transparent. The user sees the real world with virtual content composited on top.

> See [references/passthrough.md](references/passthrough.md) for the full enabling steps and Quest-specific notes.

---

## 7. Meta Quest Export

### Setup

1. Install Android Build Template: **Project → Install Android Build Template**
2. Install OpenXR Vendors plugin: **Project → Project Settings → Plugins → Enable `Godot OpenXR Vendors`** (or install from AssetLib)
3. **Export → Add → Android**
4. In the Android export preset:
   - **XR Features → XR Mode** → `OpenXR`
   - **XR Features → Hand Tracking** → `Optional` or `Required`
   - **XR Features → Passthrough** → `Optional` (if needed)
   - **Architectures → arm64** → enabled (Quest is ARM)
5. Set minimum API level to 29+

### Performance Settings for Quest

| Setting | Recommended Value |
|---------|-------------------|
| Renderer | Mobile |
| MSAA | 2x or 4x (VR needs antialiasing) |
| Texture Compression | ETC2/ASTC |
| Target FPS | 72 (Quest 2) or 90 (Quest 3) |

> **Critical:** VR must maintain consistent frame rate. Dropped frames cause nausea. Profile aggressively and keep draw calls low. The frame-time levers in order of cost (refresh rate, foveation, render scale, effects budget) and the OpenXR session signals are in [references/session-and-performance.md](references/session-and-performance.md).

> ⚠️ **Changed in Godot 4.7:** New project settings `xr/openxr/foveation_eye_tracked` and `xr/openxr/foveation_with_subsampled_images` both default to `true` — when the foveation level is not "Disabled", eye-tracked foveation is used where the headset supports it, and subsampled images are used on Vulkan for a bigger foveation win. Subsampled images are incompatible with many screen-space features (e.g., FXAA, glow); if any are enabled, subsampled images are automatically disabled with a log warning. Set either setting to `false` to opt out. See [GH-117868](https://github.com/godotengine/godot/pull/117868).

---

## 8. Godot 4.5+ XR Features

Godot 4.5 adds a D3D12 OpenXR backend on Windows (Quest Link / SteamVR alternative to Vulkan), foveated rendering on the Mobile Vulkan renderer, Application SpaceWarp frame synthesis for Quest/Pico, OpenXR Render Models for platform-native controller meshes, and native visionOS export via the Apple Embedded preset. All are enabled through Project Settings or the Godot OpenXR Vendors plugin — no engine-level code changes.

> See [references/godot-4-5-features.md](references/godot-4-5-features.md) for enabling steps, GDScript + C# render-model snippets, and per-feature caveats.

---

## 9. Godot 4.6+ XR Features

### OpenXR 1.1 Support (Godot 4.6+)

Godot 4.6 ships with native OpenXR 1.1 runtime support. Devices and runtimes that implement OpenXR 1.1 automatically unlock 1.1 features (improved compositor layers, updated interaction profiles, etc.) without any project-level change. No API change is required — the engine negotiates the spec version with the runtime at startup.

> **Note:** OpenXR 1.1 support shipped in Godot 4.6 stable: the engine asks the runtime for OpenXR 1.1 first and falls back to 1.0 when the runtime does not support it.

---

### Spatial Entities — Anchors, Plane Tracking, Marker Tracking (Godot 4.6+)

Godot 4.6 stabilises the **XR Spatial Entities** extension, enabling:

- **Spatial anchors** — persist virtual object positions across sessions (`OpenXRSpatialAnchorCapability`, `OpenXRAnchorTracker`, shown with an `XRAnchor3D` node)
- **Plane detection** — detect floor, wall, and ceiling surfaces from the environment scan
- **Marker tracking** — track QR codes or image markers in the scene

**Basic spatial anchor usage:**

```gdscript
# Requires: OpenXR enabled with the spatial entities / spatial anchor extension.
# An anchor is created through OpenXRSpatialAnchorCapability, which returns an
# OpenXRAnchorTracker. An XRAnchor3D node under XROrigin3D follows that tracker.

extends XROrigin3D

func place_anchor_at(world_transform: Transform3D) -> XRAnchor3D:
    var capability := Engine.get_singleton("OpenXRSpatialAnchorCapability") as OpenXRSpatialAnchorCapability
    if capability == null or not capability.is_spatial_anchor_supported():
        return null
    # Anchor poses are in the XR reference space, which is local to XROrigin3D.
    var local: Transform3D = global_transform.affine_inverse() * world_transform
    var tracker: OpenXRAnchorTracker = capability.create_new_anchor(local)
    if tracker == null:
        return null
    var anchor := XRAnchor3D.new()
    anchor.tracker = tracker.name
    add_child(anchor)
    # The runtime now keeps the node locked to the real-world location.
    # Persist it with capability.persist_anchor(tracker); tracker.uuid identifies it later.
    return anchor
```

```csharp
// Requires: OpenXR enabled with the spatial entities / spatial anchor extension.
public partial class SpatialAnchorManager : XROrigin3D
{
    public XRAnchor3D PlaceAnchorAt(Transform3D worldTransform)
    {
        var capability = Engine.GetSingleton("OpenXRSpatialAnchorCapability") as OpenXRSpatialAnchorCapability;
        if (capability == null || !capability.IsSpatialAnchorSupported())
            return null;
        Transform3D local = GlobalTransform.AffineInverse() * worldTransform;
        OpenXRAnchorTracker tracker = capability.CreateNewAnchor(local);
        if (tracker == null)
            return null;
        var anchor = new XRAnchor3D();
        anchor.Tracker = tracker.Name;
        AddChild(anchor);
        return anchor;
    }
}
```

> **Note:** The spatial anchor, plane tracking, and marker tracking APIs shipped in Godot 4.6 stable, and the class reference marks them experimental: `OpenXRSpatialAnchorCapability` carries the experimental flag, so its signatures can change in a later minor version. Section 10 lists the 4.7 additions. See the Godot OpenXR Vendors plugin for platform-specific spatial entity setup.

---

## 10. Godot 4.7+ XR Features

### User Presence Detection (Godot 4.7+)

`OpenXRInterface` exposes the OpenXR user presence extension: the `user_presence_changed(is_user_present: bool)` signal fires when the user puts on or removes the headset, `is_user_presence_supported()` reports whether the extension is supported and enabled, and `is_user_present()` polls the current state (both only return valid values after OpenXR is initialized). Typical use: pause the game and mute audio when the headset comes off.

> **Note:** The signal is not emitted during application startup or shutdown — assume user presence is gained on startup and lost on shutdown.

```gdscript
func _ready() -> void:
    var xr_interface: OpenXRInterface = XRServer.find_interface("OpenXR")
    if xr_interface and xr_interface.is_user_presence_supported():
        xr_interface.user_presence_changed.connect(_on_user_presence_changed)

func _on_user_presence_changed(is_user_present: bool) -> void:
    get_tree().paused = not is_user_present
```

```csharp
public override void _Ready()
{
    var xrInterface = XRServer.FindInterface("OpenXR") as OpenXRInterface;
    if (xrInterface != null && xrInterface.IsUserPresenceSupported())
        xrInterface.UserPresenceChanged += OnUserPresenceChanged;
}

private void OnUserPresenceChanged(bool isUserPresent)
{
    GetTree().Paused = !isUserPresent;
}
```

### Composition Layer Eye Visibility (Godot 4.7+)

`OpenXRCompositionLayer` gains `eye_visibility` (`EyeVisibility` enum: `EYE_VISIBILITY_BOTH = 0` default, `EYE_VISIBILITY_LEFT = 1`, `EYE_VISIBILITY_RIGHT = 2`) — the eye(s) the composition layer is visible to. Renders a quad/cylinder/equirect layer to one eye only, e.g. for per-eye calibration screens or stereo content authored per eye.

```gdscript
$OpenXRCompositionLayerQuad.eye_visibility = OpenXRCompositionLayer.EYE_VISIBILITY_LEFT
```

```csharp
GetNode<OpenXRCompositionLayerQuad>("OpenXRCompositionLayerQuad").EyeVisibility =
    OpenXRCompositionLayer.EyeVisibilityEnum.Left;
```

> **Note:** Not all composition layer types or runtimes support restricting visibility to a single eye.

### Spatial Anchor Extensibility (Godot 4.7+)

`OpenXRSpatialAnchorCapability.create_new_anchor()` gains an optional `next` parameter — full signature: `create_new_anchor(transform: Transform3D, spatial_context: RID = RID(), next: OpenXRStructureBase = null) -> OpenXRAnchorTracker`. `next` must be a valid next object for the `XrSpatialAnchorCreateInfoEXT` chain, letting vendor-specific create-info structs be appended when creating an anchor. Existing calls are unaffected (compatible change, [GH-118128](https://github.com/godotengine/godot/pull/118128)).

> **Note:** `OpenXRSpatialAnchorCapability` is still marked experimental — the class may change in future versions. For typical anchor placement, keep using the node-based workflow from Section 9.

---

## 11. Common Pitfalls

| Symptom | Cause | Fix |
|---------|-------|-----|
| Black screen in headset | `use_xr = true` not set on viewport | Set in `_ready()` after checking XR interface |
| Controller input not firing | Wrong signal name for the platform | Check OpenXR action map bindings in Project Settings |
| Objects scale wrong in VR | Scene not built at real-world scale | Use 1 unit = 1 meter throughout the scene |
| Motion sickness from locomotion | Smooth rotation | Use snap turning (30° increments) or add a vignette during movement; the comfort rules, snap turn around the head, teleport and seated mode are in [references/comfort-and-locomotion.md](references/comfort-and-locomotion.md) |
| UI unreadable in VR | Panel too far away or too small | Place UI at 1–3m distance, use SubViewport at 1024+ resolution |
| Hand tracking jittery | Raw joint data used directly | Apply smoothing (lerp toward new position each frame) |
| Export fails on Quest | Missing Android build template or wrong architecture | Install Android Build Template; enable arm64; set API level 29+ |

---

## 12. Implementation Checklist

- [ ] OpenXR is enabled in Project Settings
- [ ] Scene uses `XROrigin3D` → `XRCamera3D` + `XRController3D` hierarchy
- [ ] XR session is started with `get_viewport().use_xr = true` after interface check
- [ ] World is built at 1 unit = 1 meter scale
- [ ] Controller input uses OpenXR action names (`trigger_click`, `grip_click`, etc.)
- [ ] Fallback exists for hand tracking → controller tracking
- [ ] UI panels use SubViewport rendered on a 3D mesh
- [ ] Locomotion includes comfort options (snap turn, vignette), per [references/comfort-and-locomotion.md](references/comfort-and-locomotion.md)
- [ ] Focus loss, visibility loss, recenter and session loss are handled, per [references/session-and-performance.md](references/session-and-performance.md)
- [ ] VSync is disabled (XR runtime handles frame timing)
- [ ] Quest export uses Mobile renderer, arm64 architecture, API level 29+
- [ ] On Windows Quest Link / SteamVR builds, consider D3D12 backend if Vulkan drivers are problematic (Godot 4.5+)
- [ ] Foveated rendering enabled via OpenXR Vendors plugin for standalone Quest/Pico targets (Godot 4.5+)
- [ ] Application SpaceWarp evaluated for performance budget on Meta Quest / Pico targets (Godot 4.5+)
- [ ] OpenXR Render Models used for controller visuals instead of bundled meshes where supported (Godot 4.5+)
- [ ] visionOS export uses the Apple Embedded preset with visionOS SDK target (Godot 4.5+)
- [ ] Spatial anchors use `OpenXRSpatialAnchorCapability` + `XRAnchor3D` and the spatial entities extension (Godot 4.6+)
- [ ] Headset on/off handled via `OpenXRInterface.user_presence_changed` — pause/mute when the user is away (Godot 4.7+)
- [ ] Foveation defaults reviewed — `xr/openxr/foveation_eye_tracked` and `xr/openxr/foveation_with_subsampled_images` are on by default; disable subsampled images if you rely on FXAA/glow (Godot 4.7+)

## Fleet additions

- [references/comfort-and-locomotion.md](references/comfort-and-locomotion.md) — comfort rules, snap turn around the head, teleport and play area, vignette hook, seated mode
- [references/session-and-performance.md](references/session-and-performance.md) — OpenXR session signals, recenter, refresh rate, foveation, render scale, effects budget
