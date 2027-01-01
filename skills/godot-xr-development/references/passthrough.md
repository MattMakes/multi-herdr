# Passthrough (Mixed Reality)

Enabling OpenXR passthrough through the environment blend mode, with a support check. GDScript + C#.

> ← Back to [SKILL.md](../SKILL.md)

Passthrough blends the real world with virtual content (AR/MR). Not every headset supports it: ask the runtime for its supported blend modes and do not decide from the device name. The function returns whether passthrough is on; on `false`, keep the opaque virtual background.

```gdscript
func enable_passthrough() -> bool:
    var xr_interface: XRInterface = XRServer.find_interface("OpenXR")
    if xr_interface == null:
        return false
    if not XRInterface.XR_ENV_BLEND_MODE_ALPHA_BLEND in xr_interface.get_supported_environment_blend_modes():
        return false
    # Request passthrough blend mode
    xr_interface.environment_blend_mode = XRInterface.XR_ENV_BLEND_MODE_ALPHA_BLEND
    # Make the background transparent
    get_viewport().transparent_bg = true
    RenderingServer.set_default_clear_color(Color(0, 0, 0, 0))
    return true
```

```csharp
private bool EnablePassthrough()
{
    var xrInterface = XRServer.FindInterface("OpenXR");
    if (xrInterface == null)
        return false;
    if (!xrInterface.GetSupportedEnvironmentBlendModes().Contains((int)XRInterface.EnvironmentBlendModeEnum.AlphaBlend))
        return false;
    // Request passthrough blend mode
    xrInterface.EnvironmentBlendMode = XRInterface.EnvironmentBlendModeEnum.AlphaBlend;
    // Make the background transparent
    GetViewport().TransparentBg = true;
    RenderingServer.SetDefaultClearColor(new Color(0, 0, 0, 0));
    return true;
}
```

> On Quest, the Android export preset must also allow passthrough (SKILL.md, Meta Quest Export).
