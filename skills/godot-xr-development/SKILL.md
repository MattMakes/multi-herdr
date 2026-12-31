---
name: godot-xr-development
description: "Use when building VR/AR/XR applications — OpenXR setup, XROrigin3D, hand tracking, controllers, grabbing objects, in-world UI on a SubViewport, passthrough, and Meta Quest deployment in Godot 4.3+, plus Godot 4.5 to 4.7 XR features (D3D12, SpaceWarp, Render Models, visionOS, OpenXR 1.1, spatial anchors, user presence, the 4.7 foveation defaults). Also covers comfort-first locomotion (snap turn around the head, teleport, play-area checks, vignette, seated mode) and the OpenXR session lifecycle (focus, visibility, recenter, session loss) with frame-time levers (refresh rate, foveation, render scale, effects budget)"
---

# XR Development in Godot 4.3+

**Goal:** an XR app whose OpenXR session starts, tracks head, controllers and hands, and stays comfortable at the headset's frame rate.

- **Not negotiable:** the comfort rules in [references/comfort-and-locomotion.md](references/comfort-and-locomotion.md) (read it before any movement code) and a held frame rate ([references/session-and-performance.md](references/session-and-performance.md)).
- **You decide:** which interactions the app has, how they feel, and the look of hands, vignette and UI. Numbers in the examples (speeds, thresholds, sizes) are starting points to tune on a device. The requester decides the target headsets and the engine version.
- **Engine version:** examples need Godot 4.3+. Find the version the project uses first (`config/features` in `project.godot`). Every optional XR feature is a capability: check at run time that the runtime supports it (an `is_*_supported()` call where one exists), use it if present, fall back if not. Do not raise the project's engine version to get a feature unless the task asks for it. A version fact here carries its version: check it against the class reference of the project's version before you rely on it.
- **Language:** GDScript is shown first, then C#. Write the language the project already uses; where only GDScript is shown, port it.
- **Questions:** whoever gave you the task is who you ask. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

> **Related skills, load one when the task also needs it:** **godot-3d-essentials** (3D rendering and environment), **godot-physics-system** (3D physics beyond grabbing), **godot-input-handling** (non-XR input), **godot-export-pipeline** (export presets and platform builds), **godot-mobile-development** (adaptive 3D scale on standalone headsets), **godot-optimization** (draw calls and shared materials).

---

## 1. XR Setup

### Enabling OpenXR

1. **Project Settings → Plugins:** enable `OpenXR` or `OpenXR Plugin` if the project's engine version lists one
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
│   └── (XRBodyTracker via XRServer - optional full body tracking)
├── WorldEnvironment
└── GameWorld (Node3D)
    └── ... level geometry
```

### Starting XR Session

An interface that is found is not always started: call `initialize()` once before you give up.

```gdscript
extends Node3D

func _ready() -> void:
    var xr_interface: XRInterface = XRServer.find_interface("OpenXR")
    if xr_interface and (xr_interface.is_initialized() or xr_interface.initialize()):
        get_viewport().use_xr = true
    else:
        push_error("OpenXR not available")  # Fall back to a flat-screen mode or a message.
```

```csharp
public partial class XRMain : Node3D
{
    public override void _Ready()
    {
        var xrInterface = XRServer.FindInterface("OpenXR");
        if (xrInterface != null && (xrInterface.IsInitialized() || xrInterface.Initialize()))
            GetViewport().UseXR = true;
        else
            GD.PushError("OpenXR not available"); // Fall back to a flat-screen mode or a message.
    }
}
```

> The session signals (focus, visibility, recenter, loss) are added on top of this recipe in [references/session-and-performance.md](references/session-and-performance.md).

---

## 2. Controllers and Input

`XRController3D` nodes (one per hand, child of `XROrigin3D`) expose buttons via the OpenXR action map. Common actions of the default action map: trigger (`trigger_click`, analog `trigger`), grip (`grip_click`, analog `grip`), thumbstick (`primary`, a Vector2 read with `get_vector2("primary")`). Movement is applied to `XROrigin3D` (not the camera). Default to teleport and snap turn; smooth thumbstick movement is an option the player turns on. Read [references/comfort-and-locomotion.md](references/comfort-and-locomotion.md) before any movement code.

> See [references/controllers-and-input.md](references/controllers-and-input.md) for full XRController3D wiring, OpenXR button reference, and the smooth thumbstick recipe.

---

## 3. Hand Tracking

Hand joints come from an `XRHandTracker` that `XRServer.get_tracker()` returns. Sample the thumb and index tips to detect a pinch, and act on its start and end, not on every frame. Do not assume support from the device name: with no tracker or tracking data, use the controller path.

> See [references/hand-tracking.md](references/hand-tracking.md) for the pinch code with start and end signals and the fallback rule.

---

## 4. Grabbing Objects

Standard pattern: an `Area3D` on the controller detects nearby `RigidBody3D` objects; on grip-press, freeze the body (kinematic freeze mode) and reparent it to the controller; on grip-release, restore the parent, unfreeze it and apply the controller's velocity to launch. A joint does not work here, because a joint needs a physics body on both ends.

> See [references/grabbing-objects.md](references/grabbing-objects.md) for the full physics-based grabbing implementation (GDScript + C#).

---

## 5. XR UI Interaction

Goal: the UI receives the same mouse events it would get on a flat screen. Render a `Control` tree to a `SubViewport` and map its texture onto a `Quad` mesh placed in 3D space. Pointer: a `RayCast3D` from the controller hits the quad, the panel converts the hit position to 2D viewport coords and pushes mouse motion and button events into the SubViewport.

> See [references/xr-ui.md](references/xr-ui.md) for the panel script, the pointer with press and release edges, and when to use Godot XR Tools instead.

---

## 6. Passthrough (Mixed Reality)

Ask the runtime whether it supports the alpha-blend environment mode. If it does, set `environment_blend_mode = XRInterface.XR_ENV_BLEND_MODE_ALPHA_BLEND` on the OpenXR interface and make the viewport background transparent; the user sees the real world with virtual content composited on top. If it does not, keep the opaque virtual background.

> See [references/passthrough.md](references/passthrough.md) for the code, which returns whether passthrough was enabled.

---

## 7. Meta Quest Export

Goal: an Android build that installs on a Quest and starts the OpenXR session. Done when: the export ends without an error, the APK exists, and (with a headset) the app starts in the headset view.

1. Install the Android Build Template: **Project → Install Android Build Template**. Check: the Android preset shows no build-template error.
2. Enable the OpenXR Vendors plugin: **Project → Project Settings → Plugins → `Godot OpenXR Vendors`** (or install from AssetLib). Check: the plugin is listed as enabled.
3. **Export → Add → Android**, then in the preset:
   - **XR Features → XR Mode** → `OpenXR`
   - **XR Features → Hand Tracking** → `Optional` or `Required`
   - **XR Features → Passthrough** → `Optional` (if needed)
   - **Architectures → arm64** → enabled (Quest is ARM)
   - Minimum API level 29 or higher (the value when this was written; confirm it in the docs of the project's Vendors plugin version)

   Check: the export dialog shows no error for the preset.
4. Export. Check: no error in the output, and the APK file exists.
5. Install and start it on the headset. With no headset, report this step as not run (section 10).

If a check still fails after 2 attempts to fix what the error names, stop: report the step, the exact error text and what you tried.

### Performance Settings for Quest

Starting points for a standalone headset, where the GPU is a phone's:

| Setting | Starting value |
|---------|----------------|
| Renderer | Mobile |
| MSAA | 2x or 4x (VR needs antialiasing) |
| Texture Compression | ETC2/ASTC |
| Refresh rate | One the runtime offers: ask it, do not hard-code per device |

> **Critical:** VR must maintain consistent frame rate: dropped frames cause nausea. The frame-time levers in order of cost (refresh rate, foveation with its Godot 4.7 defaults, render scale, effects budget) are in [references/session-and-performance.md](references/session-and-performance.md).

---

## 8. Optional Capabilities by Engine Version

Each row is a capability, not a requirement: use it only when the task targets it, the project's engine has it, and the detect column says yes.

| Capability | Since | Detect | If absent |
|---|---|---|---|
| D3D12 OpenXR backend on Windows (Quest Link, SteamVR) | 4.5 | The rendering driver setting offers `D3D12` | Stay on Vulkan |
| Foveated rendering | 4.5 on Mobile Vulkan, more renderers in 4.7 | `OpenXRInterface.is_foveation_supported()` | Use the other frame-time levers |
| Application SpaceWarp (Meta Quest, Pico) | 4.5, Vendors plugin | The plugin offers the setting | Render every frame |
| OpenXR Render Models (platform controller meshes) | 4.5 | `OpenXRRenderModelExtension.is_active()` | Bundled controller meshes |
| visionOS export | 4.5 | The Apple Embedded export preset exists | Not available |
| OpenXR 1.1 | 4.6 | Nothing to do: the engine asks the runtime for 1.1, then 1.0 | OpenXR 1.0 |
| Spatial anchors, plane and marker tracking (experimental classes: signatures can change) | 4.6 | `OpenXRSpatialAnchorCapability.is_spatial_anchor_supported()` | Place the object without an anchor |
| User presence (headset on or off) | 4.7 | `OpenXRInterface.is_user_presence_supported()` | The session focus signals |
| Composition layer visible to one eye | 4.7 | Not every layer type or runtime supports it: test on the target | Both eyes |

> See [references/godot-4-5-features.md](references/godot-4-5-features.md) for the enabling steps, code (GDScript + C#), signatures and caveats of every row.

---

## 9. Common Pitfalls

| Symptom | Cause | Fix |
|---------|-------|-----|
| Black screen in headset | `use_xr = true` not set on viewport, or the interface was found but never initialized | Use the start recipe of section 1 |
| Controller input not firing | Wrong signal name for the platform | Check OpenXR action map bindings in Project Settings |
| Objects scale wrong in VR | Scene not built at real-world scale | Use 1 unit = 1 meter throughout the scene |
| Motion sickness from locomotion | Smooth rotation or smooth movement as the default | Default to snap turn and teleport, add a vignette during movement: [references/comfort-and-locomotion.md](references/comfort-and-locomotion.md) |
| UI unreadable in VR | Panel too far away or too small | Place UI at 1–3m distance, use SubViewport at 1024+ resolution |
| Hand tracking jittery | Raw joint data used directly | Apply smoothing (lerp toward new position each frame) |
| Export fails on Quest | Missing Android build template or wrong architecture | Follow the steps and checks of section 7 |

---

## 10. Done and Verification

Most work with this skill happens with no headset. Report in 3 groups. Never report an item of group 2 or 3 as working unless it ran there: write "not run on a device" and mark it unverified.

1. **Checked without a device (always):** the project opens and its scripts parse without errors, the scene tree matches section 1, and each checklist item below that applies is true in the project files.
2. **Needs a headset:** the session starts, tracking and input work, the export runs, and the frame time holds. Name the headset, the refresh rate and the measured frame time.
3. **Needs a person in the headset:** comfort (a play test).

When blocked, follow the rule at the end of the steps in section 7: 2 attempts, then report to whoever gave you the task.

**Always:**

- [ ] OpenXR is enabled in Project Settings and VSync is disabled (the XR runtime handles frame timing)
- [ ] Scene uses `XROrigin3D` → `XRCamera3D` + `XRController3D` hierarchy
- [ ] XR session starts with the recipe of section 1, with a fallback when OpenXR is not available
- [ ] World is built at 1 unit = 1 meter scale
- [ ] Controller input uses the action names of the project's OpenXR action map (`trigger_click`, `grip_click`, etc. by default)
- [ ] Focus loss, visibility loss, recenter and session loss are handled, per [references/session-and-performance.md](references/session-and-performance.md)

**Only if the task includes it:**

- [ ] Movement: teleport and snap turn are the defaults, with a vignette option
- [ ] Hand tracking: the controller path works when no hand tracker is present
- [ ] UI: panels use a SubViewport on a 3D mesh and receive press and release events
- [ ] Passthrough: the blend mode is set only when the runtime supports it
- [ ] Quest: Mobile renderer, arm64, and the checks of section 7 pass
- [ ] A capability of section 8: it is detected at run time and its fallback exists
