# Optional XR Capabilities (Godot 4.5 to 4.7)

The detail for the capability table in SKILL.md. Each heading carries the Godot version the capability arrived in. Before you use one: confirm the project's engine version has it, check the class or setting against the class reference of that version (names and signatures here are as of Godot 4.7), detect support at run time where a check exists, and keep the fallback. Do not raise the project's engine version to get one unless the task asks for it.

> ← Back to [SKILL.md](../SKILL.md)

---

### D3D12 OpenXR Backend (Windows) (Godot 4.5+)

On Windows, Godot 4.5 adds a Direct3D 12 rendering backend for OpenXR. Previously, Windows XR builds required Vulkan. D3D12 is relevant for Quest Link and SteamVR on machines with good D3D12 driver support.

**Enable in Project Settings:**

1. **Project Settings → Rendering → Rendering Device → Driver** → select `D3D12` (Windows only)
2. Re-export the Windows build - no code changes required.

> **When to use D3D12:** If your target audience runs Quest Link or SteamVR on Windows and encounters Vulkan driver issues, D3D12 can be more stable. Vulkan is the default up to Godot 4.5. A project created in Godot 4.6 or later starts on D3D12, and an older project keeps its driver: read the setting.

---

### Foveated Rendering on Mobile Vulkan (Godot 4.5+)

Standalone VR headsets (Meta Quest, Pico) running the **Mobile Vulkan** renderer now support foveated rendering via the `VK_EXT_fragment_density_map` extension. The peripheral view is rendered at lower resolution while the foveal region stays sharp, significantly reducing GPU load.

**Enable via the OpenXR Vendors plugin:**

1. Install or update the **Godot OpenXR Vendors** plugin (Project Settings → Plugins).
2. In the Android export preset, ensure **Renderer** is set to **Mobile** (not Forward+).
3. In the vendor plugin settings, enable **Foveated Rendering** and choose a density level (e.g., `LOW`, `MEDIUM`, `HIGH`).
4. The `VK_EXT_fragment_density_map` device extension is requested automatically by the plugin at runtime - no Vulkan code needed.

> **Note:** The fragment density map path above is for the Mobile renderer on standalone headsets. In Godot 4.7, OpenXR foveation also works on the Compatibility renderer, and on any Vulkan renderer when `Viewport.vrs_mode` is `VRS_XR` (see `OpenXRInterface.is_foveation_supported()`). Test GPU utilization with and without it on device using Meta's OVR Metrics Tool or Pico's equivalents.

---

### Application SpaceWarp (ASW) (Godot 4.5+)

Application SpaceWarp is a frame-synthesis technique supported on Meta Quest and Pico headsets. The GPU renders every other frame at half rate; the SpaceWarp runtime synthesizes the missing frames using motion vectors. This halves the rendering budget while maintaining perceived smoothness.

**Enable via the OpenXR Vendors plugin:**

1. Use a **Godot OpenXR Vendors** plugin version that supports ASW (4.x when this was written; check the plugin's release notes for the project's Godot version).
2. In the Android export preset extras, enable **Application SpaceWarp**.
3. Ensure the **Motion Vectors** rendering pass is active - the vendor plugin enables this automatically when ASW is on.
4. Set your target frame rate to **half the refresh rate the runtime reports** (e.g., 40 Hz in an 80 Hz mode) in your XR session configuration.

> **Caution:** SpaceWarp can introduce ghosting artifacts on fast-moving objects. Disable per-object if you see visual glitches. Test thoroughly on device.

---

### OpenXR Render Models (Godot 4.5+)

The OpenXR Render Models extension lets the platform supply animated, branded controller meshes at runtime. You no longer need to bundle Quest Touch or Pico controller meshes in your project.

**Enable:**

1. Enable the render model extension in the OpenXR project settings (check its name in the docs of the project's version). The classes are in the engine.
2. After OpenXR is initialized, check `OpenXRRenderModelExtension.is_active()`.
3. In your scene, add 1 `OpenXRRenderModelManager` node as a direct child of `XROrigin3D` - it creates an `OpenXRRenderModel` child for each active render model.

```gdscript
# On XROrigin3D. The manager creates the render models; no manual mesh assignment needed.
# You can show/hide it to toggle between your own model and the platform model:
@onready var render_model: Node3D = $OpenXRRenderModelManager

func _ready() -> void:
    render_model.visible = true  # Use platform-native controller model
```

```csharp
// The manager creates the render models; no manual mesh assignment needed.
// Assign the OpenXRRenderModelManager node in the Inspector.
[Export] public Node3D RenderModel { get; set; }

public override void _Ready()
{
    RenderModel.Visible = true; // Use platform-native controller model
}
```

> **Availability:** Render Models require the platform runtime to support the `XR_EXT_hand_tracking_data_source` or equivalent render model extension. Confirmed on Meta Quest and Pico runtimes. Fall back to bundled meshes when `is_active()` is false.

---

### visionOS Export (Godot 4.5+)

Godot 4.5 adds native **visionOS** (Apple Vision Pro) export via the unified "Apple Embedded" platform driver. Windowed visionOS apps (running in the Shared Space) can be exported directly without additional tooling beyond Xcode.

**Setup:**

1. Ensure you have Xcode with the visionOS SDK installed (15.4+ as of Godot 4.5; check the export docs of the project's version).
2. In **Export → Add Preset**, select **Apple Embedded** - it covers iOS, iPadOS, and visionOS.
3. Set **Target SDK** to `visionOS` in the preset options.
4. For XR content in visionOS Full Space, use OpenXR with the appropriate entitlements - see Apple's documentation for `ARKit` + `Passthrough` entitlements.
5. Build and deploy via Xcode as usual.

> **Note:** visionOS Full Space XR (immersive mode) requires Apple's `com.apple.developer.arkit` entitlement and is distinct from windowed Shared Space mode. The OpenXR path on visionOS mirrors the passthrough workflow in [passthrough.md](passthrough.md).

---

### OpenXR 1.1 (Godot 4.6+)

The engine asks the runtime for OpenXR 1.1 first and falls back to 1.0 when the runtime does not support it. A runtime that implements 1.1 unlocks the 1.1 features (improved compositor layers, updated interaction profiles) with no project-level change and no API change.

---

### Spatial Entities: Anchors, Plane Tracking, Marker Tracking (Godot 4.6+)

The **XR Spatial Entities** extension enables:

- **Spatial anchors** - persist virtual object positions across sessions (`OpenXRSpatialAnchorCapability`, `OpenXRAnchorTracker`, shown with an `XRAnchor3D` node)
- **Plane detection** - detect floor, wall, and ceiling surfaces from the environment scan
- **Marker tracking** - track QR codes or image markers in the scene

> **Experimental:** the class reference marks these APIs experimental (`OpenXRSpatialAnchorCapability` carries the flag), so a signature can change in a later minor version. Check it in the class reference of the project's version. See the Godot OpenXR Vendors plugin for platform-specific spatial entity setup.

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

**Changed in Godot 4.7:** `create_new_anchor()` gains an optional `next` parameter: `create_new_anchor(transform: Transform3D, spatial_context: RID = RID(), next: OpenXRStructureBase = null) -> OpenXRAnchorTracker`. `next` must be a valid next object for the `XrSpatialAnchorCreateInfoEXT` chain, so a vendor-specific create-info struct can be appended. Existing calls are unaffected ([GH-118128](https://github.com/godotengine/godot/pull/118128)); for typical anchor placement, keep the code above.

---

### User Presence Detection (Godot 4.7+)

`OpenXRInterface` exposes the OpenXR user presence extension: the `user_presence_changed(is_user_present: bool)` signal fires when the user puts on or removes the headset, `is_user_presence_supported()` reports whether the extension is supported and enabled, and `is_user_present()` polls the current state (both only return valid values after OpenXR is initialized). Typical use: pause the game and mute audio when the headset comes off. Presence is not supported on every runtime: handle the session focus signals in [session-and-performance.md](session-and-performance.md) as well.

> **Note:** The signal is not emitted during application startup or shutdown: assume user presence is gained on startup and lost on shutdown.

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

---

### Composition Layer Eye Visibility (Godot 4.7+)

`OpenXRCompositionLayer` gains `eye_visibility` (`EYE_VISIBILITY_BOTH` by default, `EYE_VISIBILITY_LEFT`, `EYE_VISIBILITY_RIGHT`): the eye or eyes the composition layer is visible to. It renders a quad, cylinder or equirect layer to one eye only, e.g. for per-eye calibration screens or stereo content authored per eye.

```gdscript
$OpenXRCompositionLayerQuad.eye_visibility = OpenXRCompositionLayer.EYE_VISIBILITY_LEFT
```

```csharp
GetNode<OpenXRCompositionLayerQuad>("OpenXRCompositionLayerQuad").EyeVisibility =
    OpenXRCompositionLayer.EyeVisibilityEnum.Left;
```

> **Note:** Not all composition layer types or runtimes support restricting visibility to a single eye. Test on the target runtime and keep the layer visible to both eyes when it does not.
