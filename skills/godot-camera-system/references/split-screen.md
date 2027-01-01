# Split Screen (Local Multiplayer)

Reference for `skills/godot-camera-system/SKILL.md`: SubViewport-based split screen, shown with Camera2D (the structure is the same for Camera3D).

> ← Back to [SKILL.md](../SKILL.md)

---
## Split Screen (Local Multiplayer)

Each player gets their own `SubViewport` with a dedicated `Camera2D`/`Camera3D`. A `SubViewportContainer` renders the viewport into the 2D canvas.

### Scene Tree

```
SplitScreenSetup  (Node, holds the script below)
└── HBoxContainer  (fills the screen)
    ├── P1Container  (SubViewportContainer, player 1 side, stretch_shrink = 1)
    │   └── P1Viewport  (SubViewport)
    └── P2Container  (SubViewportContainer, player 2 side)
        └── P2Viewport  (SubViewport)
```

The script instantiates one player into each `SubViewport`. The player scene is a `CharacterBody2D` with its `Camera2D` as a child, so do not also place players in the tree by hand.

### GDScript

```gdscript
## SplitScreenSetup.gd — attach to the root node of your split-screen scene
extends Node

@export var player_scene: PackedScene

func _ready() -> void:
    _setup_viewport($HBoxContainer/P1Container/P1Viewport, Vector2i(0, 0))
    _setup_viewport($HBoxContainer/P2Container/P2Viewport, Vector2i(1, 0))
    get_tree().root.size_changed.connect(_on_window_resized)

func _on_window_resized() -> void:
    var half_size := Vector2i(
        DisplayServer.window_get_size().x / 2,
        DisplayServer.window_get_size().y
    )
    $HBoxContainer/P1Container/P1Viewport.size = half_size
    $HBoxContainer/P2Container/P2Viewport.size = half_size

func _setup_viewport(viewport: SubViewport, player_index: Vector2i) -> void:
    # Match viewport size to half the window
    var half_size := Vector2i(
        DisplayServer.window_get_size().x / 2,
        DisplayServer.window_get_size().y
    )
    viewport.size = half_size

    var player: Node = player_scene.instantiate()
    viewport.add_child(player)

    # Each player uses a separate input device (gamepad index via player_index.x)
    # Wire up device index through an exported property on your player script
    if player.has_method("set_device"):
        player.set_device(player_index.x)
```

```csharp
// SplitScreenSetup.cs — attach to the root node of your split-screen scene
using Godot;

public partial class SplitScreenSetup : Node
{
    [Export] public PackedScene PlayerScene;

    public override void _Ready()
    {
        SetupViewport(GetNode<SubViewport>("HBoxContainer/P1Container/P1Viewport"), new Vector2I(0, 0));
        SetupViewport(GetNode<SubViewport>("HBoxContainer/P2Container/P2Viewport"), new Vector2I(1, 0));
        GetTree().Root.SizeChanged += OnWindowResized;
    }

    private void OnWindowResized()
    {
        var windowSize = DisplayServer.WindowGetSize();
        var halfSize = new Vector2I(windowSize.X / 2, windowSize.Y);
        GetNode<SubViewport>("HBoxContainer/P1Container/P1Viewport").Size = halfSize;
        GetNode<SubViewport>("HBoxContainer/P2Container/P2Viewport").Size = halfSize;
    }

    private void SetupViewport(SubViewport viewport, Vector2I playerIndex)
    {
        // Match viewport size to half the window
        var windowSize = DisplayServer.WindowGetSize();
        viewport.Size = new Vector2I(windowSize.X / 2, windowSize.Y);

        var player = PlayerScene.Instantiate<Node>();
        viewport.AddChild(player);

        // Each player uses a separate input device (gamepad index via playerIndex.X)
        // Wire up device index through an exported property on your player script
        if (player.HasMethod("SetDevice"))
            player.Call("SetDevice", playerIndex.X);
    }
}
```

**Key settings for each `SubViewport`:**

| Property | Value | Reason |
|---|---|---|
| `own_world_3d` | `false` (3D only) | Both views share one 3D world, so each shows both players |
| `audio_listener_enable_2d/3d` | `true` on primary | Only one viewport drives audio |
| `transparent_bg` | `false` | Avoid alpha blending overhead |
| `handle_input_locally` | `false` | Let the root scene handle input routing |

Check in a run that each view shows the other player. If it does not, the viewports do not share one world: see step 2 of "Minimap with a SubViewport" in `references/occlusion-bob-and-minimap.md` for how a `SubViewport` shares the main world, and check that `own_world_3d` is off (3D).
