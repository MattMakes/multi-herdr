# Mobile Plugins (Android v2 / iOS) & JavaClassWrapper

Deep dive on extending a Godot mobile game with native platform code. Back to [Mobile Development](../SKILL.md).

## Android v2 plugins (Godot 4.2+)

The v1 plugin system was deprecated in Godot 4.2. A **v2 plugin** is an Android library (AAR) that depends on `org.godotengine:godot:<version>` (from MavenCentral), with an init class extending `GodotPlugin`. **Requires the custom Gradle build and Godot 4.2+.**

Expose methods to GDScript/C# with the `@UsedByGodot` annotation (the name must match **exactly** - Godot does no case coercion). Access the plugin as a singleton:

```gdscript
if Engine.has_singleton("MyPlugin"):
    var s = Engine.get_singleton("MyPlugin")
    print(s.myPluginFunction("World"))
```

Packaging uses the standard `EditorExportPlugin` format - a `@tool extends EditorPlugin` script plus `plugin.cfg` - implementing `_get_android_libraries`, `_get_android_dependencies`, and manifest-contents hooks:

```gdscript
@tool
extends EditorPlugin

var _export_plugin: EditorExportPlugin

func _enter_tree() -> void:
    _export_plugin = MyAndroidExportPlugin.new()
    add_export_plugin(_export_plugin)

func _exit_tree() -> void:
    remove_export_plugin(_export_plugin)
    _export_plugin = null
```

```gdscript
@tool
class MyAndroidExportPlugin extends EditorExportPlugin:
    func _supports_platform(platform) -> bool:
        return platform is EditorExportPlatformAndroid

    func _get_android_libraries(platform, debug: bool) -> PackedStringArray:
        return PackedStringArray(["MyPlugin/MyPlugin.aar"])

    func _get_android_dependencies(platform, debug: bool) -> PackedStringArray:
        return PackedStringArray([]) # MavenCentral coordinates, if any.

    func _get_name() -> String:
        return "MyPlugin"
```

**GDExtension Android plugin:** a `plugin.gdextension` file with `android_aar_plugin = true` ships native code as an Android plugin.

Starter templates: `m4gr3d/Godot-Android-Plugin-Template`, `m4gr3d/GDExtension-Android-Plugin-Template`.

## JavaClassWrapper & AndroidRuntime (Godot 4.4+)

**Godot 4.4+ only**, Android only. These let you call Android APIs with **no plugin** at all. Use them only for an Android API that the engine does not expose, and guard each use with `Engine.has_singleton("AndroidRuntime")`.

`JavaClassWrapper.wrap("<java.class>")` returns a wrapper you call directly:

```gdscript
var LocalDateTime = JavaClassWrapper.wrap("java.time.LocalDateTime")
var datetime = LocalDateTime.now()
```

`AndroidRuntime` singleton (`Engine.get_singleton("AndroidRuntime")`) exposes:

- `getActivity()` - the current `Activity`.
- `getApplicationContext()` - the app `Context`.
- `createRunnableFromGodotCallable(callable)` - wrap a Godot `Callable` as a Java `Runnable`.

Documented recipes:

- **Toast** - wrap `android.widget.Toast`, post via a runnable on the UI thread.
- **Vibrate** - `android.os.VibrationEffect.createOneShot(...)`: the worked example below.
- **Inner classes** - use `$` in the class path: `JavaClassWrapper.wrap("android.os.Build$VERSION")`.
- **Constructors** - call a method with the same name as the class.
- **Intents** - build `android.content.Intent` and `startActivity` via the activity.

Gradle exports auto-include any `.jar`/`.aar` dropped in the project `addons` dir, making those classes usable through `JavaClassWrapper`.

### Worked example: a call chain through the bridge

This shows the pattern (singleton, context, system service, wrapped class). For vibration in a game, use `Input.vibrate_handheld` (battery-and-background.md, "Haptics"): it is one cross-platform call.

```gdscript
# Godot 4.4+ - requires the VIBRATE permission in the export preset.
func vibrate_ms(duration_ms: int) -> void:
    if Engine.has_singleton("AndroidRuntime"):
        var runtime := Engine.get_singleton("AndroidRuntime")
        var context = runtime.getApplicationContext()
        var vibrator = context.getSystemService("vibrator")
        if vibrator.hasVibrator():
            var Effect = JavaClassWrapper.wrap("android.os.VibrationEffect")
            var effect = Effect.createOneShot(duration_ms, Effect.DEFAULT_AMPLITUDE)
            vibrator.vibrate(effect)
```

C# sketch, not verified: the docs are GDScript-only here, and the Variant-marshaling chain (`.AsGodotObject()` on each Java return) is untested against a device. Run it on a real 4.4+ Android build before you ship it.

```csharp
// Godot 4.4+ - requires the VIBRATE permission in the export preset.
public void VibrateMs(int durationMs)
{
    if (!Engine.HasSingleton("AndroidRuntime")) return;
    var runtime = Engine.GetSingleton("AndroidRuntime");
    var context = runtime.Call("getApplicationContext").AsGodotObject();
    var vibrator = context.Call("getSystemService", "vibrator").AsGodotObject();
    if (vibrator.Call("hasVibrator").AsBool())
    {
        var effect = JavaClassWrapper.Wrap("android.os.VibrationEffect");
        var oneShot = effect.Call("createOneShot", durationMs, effect.Get("DEFAULT_AMPLITUDE"));
        vibrator.Call("vibrate", oneShot);
    }
}
```

### Implementing Java Interfaces from Script (Godot 4.7+)

`JavaClassWrapper.create_proxy(object: Object, interfaces: PackedStringArray) -> JavaObject` implements the given Java interfaces using a Godot object - the object's method signatures must match the Java interfaces' method signatures, and Java calls route to the matching method. `create_sam_callback(sam_interface: String, callable: Callable) -> JavaObject` covers single-abstract-method (SAM) interfaces with a `Callable` matching the SAM method's parameters and return type. Both return `null` on every platform except Android.

```gdscript
class PrintProxy:
    func println(content: String) -> void:
        print(content)

func _demo() -> void:
    var print_proxy := PrintProxy.new()
    var printer := JavaClassWrapper.create_proxy(print_proxy, ["android.util.Printer"])
    printer.println("Hello Godot World!")

    var cb := func(content: String) -> void: print(content)
    var callback := JavaClassWrapper.create_sam_callback("android.util.Printer", cb)
    callback.println("Hello Godot World!")
```

C# sketch, not verified on a device (the docs are GDScript-only here). `CreateProxy` matches methods by their registered name, so a C# implementation class would need method names matching the Java interface exactly - prefer `CreateSamCallback` from C#:

```csharp
var cb = Callable.From((string content) => GD.Print(content));
var callback = JavaClassWrapper.CreateSamCallback("android.util.Printer", cb);
callback.Call("println", "Hello Godot World!");
```

## iOS plugins

(The iOS plugin docs are flagged as outdated.) An iOS plugin is a `.a`/`.xcframework` binary plus a `.gdip` INI descriptor placed in `res://ios/plugins/`; access it via `Engine.get_singleton("MyPlugin")`.

The `.gdip` file sections:

- `[config]` - `name`, `binary`, `initialization`, `deinitialization`.
- `[dependencies]` - `linked`, `embedded`, `system`, `capabilities`, `files`, `linker_flags`.
- `[plist]` - entries injected into the app's `Info.plist`.

Templates: `godotengine/godot-ios-plugins`, `naithar/godot_ios_plugin`.
