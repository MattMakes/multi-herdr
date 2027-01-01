---
name: godot-mobile-development
description: "Use when targeting Android/iOS — export and signing, permissions, plugins, in-app purchases, ads, app lifecycle, device features, and mobile performance. Also covers battery and heat (foreground frame budgets, resume with the wall clock, adaptive 3D resolution, main-thread stalls and ANR, sensors off by default, haptics) and porting a desktop game to mobile (input inventory, touch targets, finger occlusion, control schemes, Android back stack, on-screen keyboard)"
---

# Mobile Development

Goal: a Godot game that exports, signs, installs and behaves correctly on Android and iOS: it saves when backgrounded, survives a denied permission, keeps its UI clear of notches, and is proven on a physical device. This skill holds the mobile deltas beyond a generic export.

Version facts were checked against Godot 4.7 and name the version they start at. Before you use a version-gated API, run `godot --version` in the project and look the class or method up in the class reference of that version (the editor's built-in help, or the online docs set to that version). Store rules (upload format, signing) belong to Google and Apple and change: confirm them against the current Play and App Store requirements.

> **Related skills:** **godot-export-pipeline** for the generic export flow and CI/CD, **godot-responsive-ui** for safe-area layout, **godot-input-handling** for touch, **godot-optimization** for mobile performance, **godot-csharp-godot** for C# mobile caveats, **godot-scene-organization** for the loading screen that `references/battery-and-background.md` uses for long loads. The project's save code is in **godot-save-load**.

**Every mobile build:** sections 1, 2, 3 (when the game requests a permission), 5 and 6. **Only if the game uses it:** section 4 (Java bridge), section 7 (C#) and the files in "Read next".

## Done when

Each line is a fact you observed with the signed release build on a physical device, per target platform. A line you could not observe is reported as untested (next section), never as passed.

- [ ] The release build installs and reaches its first screen. Android: signed with the release keystore, and an AAB exists for the Play upload
- [ ] Background the app mid-game, kill it, relaunch: the state from before the background is there
- [ ] Android Back closes the top panel or asks to quit
- [ ] Each permission the game requests was tried once granted and once denied, and the game kept running both times
- [ ] On a phone with a notch or cutout, no control or text is under it, in every allowed orientation
- [ ] The project uses the Mobile or Compatibility renderer with ETC2/ASTC import on
- [ ] If used: the Gradle build is installed for plugins or purchases; a C# export ran on each target platform; former Play OBB expansion files are migrated (section 1)

Battery, purchases, Picture-in-Picture and a port have their own device checks in the files of "Read next".

## When you have no device or credentials

Without a phone, keystore password, Apple Team ID or store account:

1. Do everything that needs none of them: preset fields, code, project settings, and a headless export when the toolchain is present (**godot-export-pipeline**, section 3 and "When blocked").
2. Never invent or commit a keystore, a password or a signing identity. A release keystore is long-lived: create one only when the task asks for it.
3. Whoever gave you the task is who you ask. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.
4. A failing step (export, signing, install): read the error, fix the cause, retry. After 2 tries that end in the same error, stop that platform, report the step, the command and the exact error line, and continue with the other platform.
5. In your final report, list every "Done when" line and every reference device check that you did not observe on a device, so that a person with a phone can run them.

---

## 1. Export & signing

Do the generic export in **godot-export-pipeline** first (export templates, presets, command-line export, iOS provisioning fields). This section adds the mobile steps, in order, each with its check.

**Android**

1. Toolchain: OpenJDK 17 and the Android SDK; set `Java SDK Path` + `Android SDK Path` in **Editor Settings** (per-user, not per-project). Check: the Android preset shows no toolchain error.
2. Release keystore, kept outside the repository:

   ```bash
   keytool -v -genkey -keystore mygame.keystore -alias mygame -keyalg RSA -validity 10000
   ```

   Check: the keystore file exists and `git status` does not show it.
3. Preset fields **Release / Release User / Release Password** (as of Godot 4.7 the keystore and key passwords must match); uncheck **Export With Debug**. In CI, pass them as `GODOT_ANDROID_KEYSTORE_RELEASE_{PATH,USER,PASSWORD}`. Check: `git grep` finds neither the password nor the keystore in the repository.
4. Export. **New Play uploads must be an AAB** (Android App Bundle). Plugins and in-app purchases (IAP) need the **custom Gradle build** (*Project → Install the Gradle Build template*, Godot 4.2+; since 4.7 the **Use Gradle Build** option is no longer marked experimental). Check: the export ends without an error and the file exists.
5. Install on a phone and launch: `adb install` for an APK export; an AAB goes through a Play testing track ([iap-and-ads.md](references/iap-and-ads.md)). Check: the game reaches its first screen.

**iOS** (macOS + Xcode)

1. Preset: an **App Store Team ID** + a reverse-DNS bundle **Identifier**. Check: the preset shows no error.
2. Export: Godot generates an `.xcodeproj`. Check: it opens in Xcode.
3. Sign, build and run from Xcode on a device (provisioning fields: **godot-export-pipeline**, section 2). Check: the game reaches its first screen.

> **Godot 4.7** removed Play OBB expansion-file support from the Android export. A project that used APK expansion files moves to Play Asset Delivery or to patching with a PCK (Godot's pack file).

---

## 2. App lifecycle

A mobile OS can kill a backgrounded app without warning, so persist state the moment the app is paused. The save must finish inside the handler: the game runs no frames in the background, and **iOS gives ~5 s** after pause before it kills the app. Keep the pause save small and synchronous.

`Node` notifications: `NOTIFICATION_APPLICATION_PAUSED`, `NOTIFICATION_APPLICATION_RESUMED`, `NOTIFICATION_APPLICATION_FOCUS_IN`/`_OUT`, `NOTIFICATION_WM_GO_BACK_REQUEST` (Android Back). **There is no `WM_CLOSE_REQUEST` on mobile.** `SaveManager` and `_confirm_quit` below are the project's own code: saves are in **godot-save-load**, the back-button stack in [desktop-to-mobile-port.md](references/desktop-to-mobile-port.md).

### GDScript

```gdscript
func _notification(what: int) -> void:
    match what:
        NOTIFICATION_APPLICATION_PAUSED:
            SaveManager.save_game() # App backgrounded - persist now.
        NOTIFICATION_WM_GO_BACK_REQUEST:
            _confirm_quit()         # Android Back button.
```

### C# Equivalent

The docs show only `NotificationWMCloseRequest` verbatim; the names below are inferred from that convention. Check: they compile against the project's engine.

```csharp
public override void _Notification(int what)
{
    switch ((long)what)
    {
        case NotificationApplicationPaused:
            SaveManager.SaveGame(); // App backgrounded - persist now.
            break;
        case NotificationWMGoBackRequest:
            ConfirmQuit();          // Android Back button.
            break;
    }
}
```

Picture-in-Picture (Android, Godot 4.7+), only if the game uses it: [battery-and-background.md](references/battery-and-background.md).

---

## 3. Permissions

A permission can be refused, so the game must work without it.

- Declare each permission in the export preset as `permissions/<name>` **and** request it at runtime with `OS.request_permission(name)`: a request alone is not enough. The result arrives via `MainLoop`'s `on_request_permissions_result(permission, granted)`.
- Request it when the player first uses the feature (the example uses `_ready` only to stay short).
- On "denied", keep the game running without the feature. Never block the game on a grant.
- The example is Android. This skill does not hold the iOS steps: before you rely on an iOS permission, find how the project's engine version declares it (the iOS export preset and the docs for that version).

### GDScript

```gdscript
func _ready():
    if "android.permission.POST_NOTIFICATIONS" not in OS.get_granted_permissions():
        OS.request_permission("android.permission.POST_NOTIFICATIONS")
    get_tree().on_request_permissions_result.connect(_on_perm_result)

func _on_perm_result(permission: String, granted: bool):
    print("%s granted: %s" % [permission, granted])
```

### C# Equivalent

```csharp
public override void _Ready()
{
    if (!OS.GetGrantedPermissions().Contains("android.permission.POST_NOTIFICATIONS"))
        OS.RequestPermission("android.permission.POST_NOTIFICATIONS");
    GetTree().OnRequestPermissionsResult += OnPermResult;
}

private void OnPermResult(string permission, bool granted)
    => GD.Print($"{permission} granted: {granted}");
```

---

## 4. Calling Android APIs (JavaClassWrapper) - Godot 4.4+

Only if the game uses it. Use the engine's cross-platform call when one exists: vibration is `Input.vibrate_handheld` ([battery-and-background.md](references/battery-and-background.md), "Haptics"). Reach for the Java bridge only for an Android API that the engine does not expose.

The bridge (Godot 4.4+, Android only): `JavaClassWrapper.wrap("<java.class>")` calls Java/Kotlin classes with no plugin, and the `AndroidRuntime` singleton gives the activity and the context. Since 4.7, `create_proxy` and `create_sam_callback` implement a Java interface from script. The API, a worked example in both languages and the Toast/Intent recipes are in [plugins.md](references/plugins.md).

---

## 5. Device features & safe area

Screens have notches and cutouts, so lay the UI out inside the safe area. `DisplayServer.get_display_safe_area() -> Rect2i` (Android/iOS) returns the usable region inside notches/cutouts; `get_display_cutouts()` (Android) lists the cutout rects. Motion sensors live on `Input` (`get_accelerometer/gravity/gyroscope/magnetometer`, returning `Vector3`, Android/iOS only); they are off by default, see [battery-and-background.md](references/battery-and-background.md).

### GDScript

```gdscript
func _ready():
    var safe := DisplayServer.get_display_safe_area() # Rect2i
    $UI.position = safe.position
    $UI.size = safe.size
```

### C# Equivalent

```csharp
public override void _Ready()
{
    Rect2I safe = DisplayServer.GetDisplaySafeArea();
    var ui = GetNode<Control>("UI");
    ui.Position = safe.Position;
    ui.Size = safe.Size;
}
```

Native file dialogs (`DisplayServer.file_dialog_show()`): since Godot 4.7 the native picker works on every Android version. This skill does not state the iOS status. On any platform, call the dialog only when `DisplayServer.has_feature(DisplayServer.FEATURE_NATIVE_DIALOG_FILE)` returns `true`, and fall back to a Godot `FileDialog` when it returns `false`.

> **Godot 4.7+:** For on-screen touch joysticks, use the built-in `VirtualJoystick` Control node instead of a hand-rolled `TouchScreenButton` rig - see **godot-input-handling** (§ 6, "VirtualJoystick (Godot 4.7+)") for the full API.

Re-layout on rotation (`DisplayServer.orientation_changed`, Godot 4.7+), only if the game allows both orientations: [desktop-to-mobile-port.md](references/desktop-to-mobile-port.md).

---

## 6. Mobile performance & renderer

Use the **Mobile** (or **Compatibility**) renderer; the iOS simulator is Compatibility-only. Enable `rendering/textures/vram_compression/import_etc2_astc = true` (ETC2/ASTC) for Android texture compression. Keep single-arch APKs small; AABs split per-device automatically. Defer deep draw-call/batching tuning to **godot-optimization**.

---

## 7. C# on mobile

Only for a C# project. Test the C# export pipeline early: it is the riskiest part of a C# mobile project. As of Godot 4.7: C# Android/iOS export is **Godot 4.2+ but experimental**; **Android C# export requires .NET 9+** (with Godot 4.5); iOS export only from macOS, and the simulator templates are x64-only, so on an Apple Silicon Mac test a C# iOS build on a physical iPhone or iPad. **C# cannot export to Web.** Check the .NET version and platform status in the C# docs for the project's engine version.

---

## Read next

| Open | When |
|---|---|
| [plugins.md](references/plugins.md) | Android v2 plugins (the format since Godot 4.2), iOS plugins, the Java bridge |
| [iap-and-ads.md](references/iap-and-ads.md) | In-app purchases or ads, and their device checks |
| [crash-debugging.md](references/crash-debugging.md) | An Android native crash needs readable function names |
| [battery-and-background.md](references/battery-and-background.md) | Battery, heat, stutter or ANR ("Application Not Responding"); resume, sensors, haptics, Picture-in-Picture |
| [desktop-to-mobile-port.md](references/desktop-to-mobile-port.md) | A desktop game gets a phone build: touch controls, targets, back stack, keyboard, rotation |
