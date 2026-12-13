> ← Back to [SKILL.md](../SKILL.md)

# Runtime Resource Loading

## Runtime Scene Loading

```gdscript
# Preload at compile time (known path)
const ENEMY_SCENE: PackedScene = preload("res://models/enemy.glb")

# Load at runtime (path from data)
func spawn_model(path: String) -> Node3D:
    var scene: PackedScene = load(path)
    var instance: Node3D = scene.instantiate()
    add_child(instance)
    return instance
```

```csharp
private static readonly PackedScene EnemyScene = GD.Load<PackedScene>("res://models/enemy.glb");

public Node3D SpawnModel(string path)
{
    var scene = GD.Load<PackedScene>(path);
    var instance = scene.Instantiate<Node3D>();
    AddChild(instance);
    return instance;
}
```

## Threaded Resource Loading

Load large resources without freezing the game:

```gdscript
extends Control

@onready var loading_bar: ProgressBar = $ProgressBar

var _loading_path: String = ""


func load_level_async(path: String) -> void:
    _loading_path = path
    ResourceLoader.load_threaded_request(path)


func _process(_delta: float) -> void:
    if _loading_path.is_empty():
        return
    var progress: Array = []
    var status := ResourceLoader.load_threaded_get_status(_loading_path, progress)
    match status:
        ResourceLoader.THREAD_LOAD_IN_PROGRESS:
            loading_bar.value = progress[0] * 100.0
        ResourceLoader.THREAD_LOAD_LOADED:
            var scene: PackedScene = ResourceLoader.load_threaded_get(_loading_path)
            _loading_path = ""
            get_tree().change_scene_to_packed(scene)
        ResourceLoader.THREAD_LOAD_FAILED, ResourceLoader.THREAD_LOAD_INVALID_RESOURCE:
            push_error("Failed to load: %s" % _loading_path)
            _loading_path = ""
```

`_loading_path` holds the request until it ends. Clear it on `LOADED` and on a failure, or `_process` asks for the same path again on every frame.

```csharp
using Godot;

public partial class LoadingScreen : Control
{
    private ProgressBar _loadingBar;
    private string _loadingPath = "";

    public override void _Ready()
    {
        _loadingBar = GetNode<ProgressBar>("ProgressBar");
    }

    public void LoadLevelAsync(string path)
    {
        _loadingPath = path;
        ResourceLoader.LoadThreadedRequest(path);
    }

    public override void _Process(double delta)
    {
        if (string.IsNullOrEmpty(_loadingPath)) return;
        var progress = new Godot.Collections.Array();
        var status = ResourceLoader.LoadThreadedGetStatus(_loadingPath, progress);
        switch (status)
        {
            case ResourceLoader.ThreadLoadStatus.InProgress:
                _loadingBar.Value = (float)progress[0] * 100.0f;
                break;
            case ResourceLoader.ThreadLoadStatus.Loaded:
                var scene = ResourceLoader.LoadThreadedGet(_loadingPath) as PackedScene;
                _loadingPath = "";
                GetTree().ChangeSceneToPacked(scene);
                break;
            case ResourceLoader.ThreadLoadStatus.Failed:
            case ResourceLoader.ThreadLoadStatus.InvalidResource:
                GD.PushError($"Failed to load: {_loadingPath}");
                _loadingPath = "";
                break;
        }
    }
}
```
