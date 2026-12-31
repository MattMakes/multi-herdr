---
name: godot-project-setup
description: "Use when creating a new Godot 4.x project - scaffolds recommended directory structure, project settings (display, stretch), the Input Map with rebindable actions, autoloads, .gitignore, .gitattributes, C# setup (.csproj, partial classes, namespaces, signals) and a check that the project loads. Its references cover naming rules, feature folders, .gdignore for raw art sources, typed-code warning settings, build metadata (version, feature tags) and saving engine settings to user://override.cfg"
---

# Godot Project Setup

Goal: scaffold a new Godot project (folders, git files, settings, input actions, 2 autoloads, optional C# setup) that passes the [Project Setup Checklist](#project-setup-checklist), above all its load check. Written for Godot 4.x, last checked on 4.7.2. Check your engine with `godot --version`.

> **Related skills:** **godot-scene-organization** for structuring scene trees, **godot-event-bus** for the EventBus autoload pattern, **godot-save-load** for the SaveManager autoload pattern.

## Procedure

1. **Choose language and layout.** GDScript unless the task names C#. The split layout unless the task names another. When the folder already holds a `project.godot`, follow its layout and language and add only what is missing. Check: the project README names the layout in 1 line.
2. **Create the folders** of the layout. Check: the tree matches the layout.
3. **Write `.gitignore` and `.gitattributes`** from the sections below, in the project root.
4. **Write `project.godot`** ([Project Settings](#project-settings)): the display keys, 1 input action per player input, and always `untyped_declaration=1`. Check: it holds the `[display]`, `[input]` and `[debug]` keys of the example.
5. **Write the autoload scripts and register them** ([Autoloads](#autoloads)). Check: every path under `[autoload]` exists.
6. **Create a minimal main scene** (shown after the `project.godot` example) and set `run/main_scene`. Check: the path that `[application]` names exists.
7. **C# only:** do [C# Project Setup](#c-project-setup), then `dotnet build`. Check: 0 errors.
8. **Walk the checklist** and run its load check. Check: every item that applies is ticked.
9. **Commit** the scaffold as the initial commit on `main`, before game content. If the task forbids commits, skip this and say so.

**When blocked.** Whoever gave you the task is who you ask: ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

- No `godot` binary on `PATH` or named by the task: do the other steps and report the load check as "not run", never as passed.
- The load check prints an `ERROR:` line: fix the cause and run it again. After 3 failed runs on the same line, stop and report the line and what you tried.

## Recommended Directory Structure (Split Layout)

The default. It separates assets, scenes and scripts by type, so artists and programmers work in different folders.

```
res://
├── assets/
│   ├── audio/
│   │   ├── music/
│   │   └── sfx/
│   ├── fonts/
│   ├── shaders/
│   ├── sprites/
│   │   ├── characters/
│   │   ├── environment/
│   │   └── ui/
│   └── textures/
├── scenes/
│   ├── autoloads/
│   ├── characters/
│   ├── environment/
│   ├── levels/
│   ├── screens/
│   └── ui/
├── scripts/
│   ├── autoloads/
│   ├── characters/
│   ├── components/
│   ├── resources/
│   └── ui/
├── resources/
│   ├── items/
│   ├── levels/
│   └── themes/
└── addons/
```

## Alternative: Co-Located Structure

Use it only when the task names it or the project already has it. Its tree, and a third form with a `common/` folder, are in [references/naming-and-layout.md](references/naming-and-layout.md).

## .gitignore

```gitignore
# Godot editor data — never commit
.godot/

# Export artifacts
*.apk
*.aab
*.ipa
*.exe
*.x86_64
*.x86_32
*.arm32
*.arm64
*.pck
*.zip
export/

# C# / Mono build output
.mono/
.import/
bin/
obj/
*.csproj.user
*.sln.user
*.user

# IDE and OS files
.vs/
.vscode/settings.json
.idea/
*.swp
.DS_Store
Thumbs.db

```

## .gitattributes

Normalize line endings for text files and mark binary assets so Git does not attempt text diffs on them.

```gitattributes
# Default: normalize line endings to LF on commit
* text=auto eol=lf

# Godot-specific text files
*.gd text eol=lf
*.gdshader text eol=lf
*.gdshaderinc text eol=lf
*.tscn text eol=lf
*.tres text eol=lf
*.godot text eol=lf
*.cfg text eol=lf
*.import text eol=lf

# C# source
*.cs text eol=lf
*.csproj text eol=lf
*.sln text eol=lf

# Binary assets — no diff, no merge, no EOL conversion
*.png binary
*.jpg binary
*.jpeg binary
*.webp binary
*.svg binary
*.psd binary
*.aseprite binary
*.wav binary
*.ogg binary
*.mp3 binary
*.ttf binary
*.otf binary
*.woff binary
*.woff2 binary
*.glb binary
*.gltf binary
*.blend binary
*.fbx binary
*.mp4 binary
*.ogv binary
```

## Project Settings

A `project.godot` text file in the project root is the project: write it directly. A complete example for the split layout:

```ini
config_version=5

[application]

config/name="MyGame"
run/main_scene="res://scenes/main.tscn"

[autoload]

GameManager="*res://scripts/autoloads/game_manager.gd"
EventBus="*res://scripts/autoloads/event_bus.gd"

[debug]

gdscript/warnings/untyped_declaration=1

[display]

window/size/viewport_width=1920
window/size/viewport_height=1080
window/size/resizable=true
window/stretch/mode="canvas_items"
window/stretch/aspect="keep"

[input]

jump={
"deadzone": 0.2,
"events": [Object(InputEventKey,"keycode":32,"physical_keycode":0)
]
}
```

- Keep the leading `*` of an autoload path, as the editor writes it.
- `32` is `KEY_SPACE`. The event format and more key values are in `godot-input-handling` (`references/input-map-text.md`).
- The main scene can be this small:

```
[gd_scene format=3]

[node name="Main" type="Node"]
```

### Display

| Setting | Recommended value | Notes |
|---|---|---|
| `display/window/size/viewport_width` | 1920 | Base resolution — art reference size |
| `display/window/size/viewport_height` | 1080 | |
| `display/window/stretch/mode` | `canvas_items` | Scales 2D content; use `viewport` for pixel-perfect |
| `display/window/stretch/aspect` | `keep` | Adds letterbox/pillarbox; `expand` fills the screen. Set both stretch keys: 4.7 creates a project with `canvas_items` / `expand`, older versions with `disabled` / `keep` |
| `display/window/size/resizable` | `true` | Allow window resize on desktop |

For pixel-art projects use `stretch/mode = viewport` and `texture_filter = nearest` on the root CanvasItem or globally via `rendering/textures/canvas_textures/default_texture_filter`.

### Input Map

Define 1 action per player input under `[input]` as in the example (editor: `Project > Project Settings > Input Map`) rather than hard-coding key constants. This lets players rebind controls at runtime.

**GDScript — reading input actions:**

Prefer: action-based (rebindable).

```gdscript
func _process(delta: float) -> void:
    var direction := Input.get_axis("move_left", "move_right")
    if Input.is_action_just_pressed("jump"):
        print("jump")
```

Avoid: hard-coded key checks.

```gdscript
func _input(event: InputEvent) -> void:
    if event is InputEventKey and event.keycode == KEY_SPACE:
        print("jump")
```

**C# — reading input actions:**

Prefer: action-based (rebindable).

```csharp
public override void _Process(double delta)
{
    float direction = Input.GetAxis("move_left", "move_right");
    if (Input.IsActionJustPressed("jump"))
        Jump();
}
```

Avoid: hard-coded key checks.

```csharp
public override void _Input(InputEvent @event)
{
    if (@event is InputEventKey key && key.Keycode == Key.Space)
        Jump();
}
```

Saving and restoring rebound keys at runtime is not part of a scaffold. Do it only when the task asks, with `godot-input-handling` (`references/action-rebinding.md`).

## Autoloads

Register autoloads under `[autoload]` as in the example (editor: `Project > Project Settings > Autoload`). Autoloads are singleton nodes available globally via their registered name.

### Common Autoloads

| Name | Path (split layout) | Purpose |
|---|---|---|
| `GameManager` | `res://scripts/autoloads/game_manager.gd` | Game state, scene transitions, pause |
| `EventBus` | `res://scripts/autoloads/event_bus.gd` | Decoupled signal relay |
| `AudioManager` | `res://scripts/autoloads/audio_manager.gd` | Music, SFX, volume control |
| `SaveManager` | `res://scripts/autoloads/save_manager.gd` | Save/load game data |

In the co-located layout the folder is `res://autoloads/`, as the first comment line of the code blocks below shows. Register the path of the layout you chose.

`GameManager` and `EventBus` are the base of every project, and their code is below. Add `AudioManager` when the game plays music or sound, with the code from `godot-audio-system`. Add `SaveManager` when the game saves progress, with the code from `godot-save-load`.

Keep autoloads small. Move logic into standalone classes and call them from the autoload. `GameManager` pauses the tree: an autoload that must still run while the tree is paused sets `process_mode = Node.PROCESS_MODE_ALWAYS` in `_ready()`.

### Minimal GameManager — GDScript

```gdscript
# autoloads/game_manager.gd
extends Node

signal scene_changed(scene_path: String)
signal game_paused(is_paused: bool)

var current_level: String = ""
var is_paused: bool = false


func change_scene(path: String) -> void:
    current_level = path
    scene_changed.emit(path)
    get_tree().change_scene_to_file(path)


func set_paused(paused: bool) -> void:
    is_paused = paused
    get_tree().paused = paused
    game_paused.emit(paused)


func quit_game() -> void:
    get_tree().quit()
```

### Minimal GameManager — C#

```csharp
// autoloads/GameManager.cs
using Godot;

public partial class GameManager : Node
{
    [Signal]
    public delegate void SceneChangedEventHandler(string scenePath);

    [Signal]
    public delegate void GamePausedEventHandler(bool isPaused);

    public string CurrentLevel { get; private set; } = "";
    public bool IsPaused { get; private set; }

    public void ChangeScene(string path)
    {
        CurrentLevel = path;
        EmitSignal(SignalName.SceneChanged, path);
        GetTree().ChangeSceneToFile(path);
    }

    public void SetPaused(bool paused)
    {
        IsPaused = paused;
        GetTree().Paused = paused;
        EmitSignal(SignalName.GamePaused, paused);
    }

    public void QuitGame() => GetTree().Quit();
}
```

### Minimal EventBus — GDScript

```gdscript
# autoloads/event_bus.gd
extends Node

# Declare all cross-system signals here.
# Systems emit to EventBus; listeners connect to EventBus.

signal player_died
signal item_collected(item_id: String, quantity: int)
signal score_changed(new_score: int)
signal level_completed(level_id: String)
```

Nodes connect with:

```gdscript
EventBus.player_died.connect(_on_player_died)
EventBus.player_died.emit()
```

## C# Project Setup

Only for a C# project.

### .csproj

When you enable C# support Godot generates a `.csproj`. Keep the generated file and add only `Nullable` and `RootNamespace`. Godot 4.7.2 generates the file below. The `Godot.NET.Sdk` version is the version of the editor that generated the file. Let the editor write it, and do not copy `4.7.2` by hand into a project that another editor version opens. Android builds use `net9.0` because the export template needs it. Keep the target framework that your editor wrote. If no editor can generate the file, write this one with the number of `godot --version` (`4.7.2`), and say so in your result:

```xml
<Project Sdk="Godot.NET.Sdk/4.7.2">
  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <TargetFramework Condition=" '$(GodotTargetPlatform)' == 'android' ">net9.0</TargetFramework>
    <EnableDynamicLoading>true</EnableDynamicLoading>
    <Nullable>enable</Nullable>
    <RootNamespace>MyGame</RootNamespace>
  </PropertyGroup>
</Project>
```

Replace `MyGame` with your project name. The namespace must match across all C# scripts to avoid registration errors.

### partial class Requirement

Every C# class that extends a Godot type **must** be declared `partial`. Godot's source generator adds the registration code in a companion partial file.

Prefer:

```csharp
public partial class Player : CharacterBody2D { }
```

Avoid: will not register with Godot.

```csharp
public class Player : CharacterBody2D { }
```

### Namespace Convention

Use a single root namespace for the project. Sub-namespaces are optional but keep them shallow:

```csharp
namespace MyGame.Characters;   // OK
namespace MyGame.UI;           // OK
namespace MyGame.Systems.Inventory.Data.Containers;  // Too deep — flatten
```

### Signal Declaration in C#

Signals must use the `[Signal]` attribute with a delegate ending in `EventHandler`, and are emitted with `EmitSignal(SignalName.<Name>, ...)`, as `GameManager` above shows. Connect with `someNode.HealthChanged += OnHealthChanged;` and disconnect with `-=`.

## Project Setup Checklist

Done when every item that applies is ticked.

- [ ] Directory structure created (`assets/`, `scenes/`, `scripts/` or the layout chosen in step 1), and the README names the layout
- [ ] `.gitignore` includes `.godot/`, `.mono/`, `bin/`, `obj/`; `.gitattributes` has LF normalization and binary asset rules
- [ ] `project.godot`: viewport resolution set (1920x1080 or project target), stretch mode configured (`canvas_items` or `viewport`), `untyped_declaration=1` under `[debug]`
- [ ] Input Map actions defined for all player inputs (no hard-coded key constants)
- [ ] Autoloads registered: `GameManager` and `EventBus`, plus `AudioManager` and `SaveManager` when the game needs them. Each registered path exists, and one that must run while paused sets `PROCESS_MODE_ALWAYS`
- [ ] For C# projects: `.csproj` is the editor-generated file with `RootNamespace` and `Nullable` added, and all node scripts use `partial class`
- [ ] The project loads: `godot --headless --path . --import` exits 0 and prints no `ERROR:` line, then, with `application/run/main_scene` set (step 6), `godot --headless --path . --quit` starts the main scene with every autoload and prints no `ERROR:` line. For C#, run `dotnet build` first and expect 0 errors
- [ ] Initial commit on `main` branch before adding game content
- [ ] CI pipeline, only when the task asks: runs a headless parse check that `load()`s every GDScript file and fails on errors, such as `scripts/parse_check.gd` of `godot-headless-runs` (`godot --headless --check-only` exits 0 on a parse error, so its exit code is not a check)

## More references

- [references/naming-and-layout.md](references/naming-and-layout.md): read it when you create a file, folder or node. Naming rules, `%` unique names, feature folders, `.gdignore` for raw sources
- [references/settings-and-metadata.md](references/settings-and-metadata.md): read it for the other typed-code warning keys, or only when the task asks for build metadata or `override.cfg` in `user://`
