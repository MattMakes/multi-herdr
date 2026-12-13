# Pixel Art Setup

Reference for `skills/godot-responsive-ui/SKILL.md` — project settings for pixel art, integer scaling via script, nearest-neighbour filter overrides.

> ← Back to [SKILL.md](../SKILL.md)

---

### Project Settings

In `Project > Project Settings`:

- `Display > Window > Stretch > Mode` → `viewport`
- `Display > Window > Stretch > Scale Mode` → `integer`
- `Display > Window > Stretch > Scale` → `1`
- `Rendering > Textures > Canvas Textures > Default Texture Filter` → `Nearest`

Setting the texture filter to `Nearest` globally avoids blurry pixels without per-sprite configuration.

`Scale Mode = integer` floors the automatic scale to a whole number, so the drawn image is always an exact multiple of the base size, with black bars around it. Keep `Scale` at `1`. It becomes the window's `content_scale_factor`, and in `viewport` mode Godot divides the render size by that factor: `Scale = 2` renders a 320×180 base at 160×90.

### Integer Scaling via Script

The script below sets the same values at runtime, for a game that switches to pixel-art mode or builds its window in code. When the project settings above are set, the script is not needed. Godot recomputes the integer scale on every window resize by itself.

**GDScript:**

```gdscript
# res://autoload/display_manager.gd
extends Node

const BASE_SIZE := Vector2i(320, 180)  # pixel art design resolution

func _ready() -> void:
    var window := get_window()
    window.content_scale_size = BASE_SIZE
    window.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
    window.content_scale_aspect = Window.CONTENT_SCALE_ASPECT_KEEP
    window.content_scale_stretch = Window.CONTENT_SCALE_STRETCH_INTEGER
    window.content_scale_factor = 1.0
    window.min_size = BASE_SIZE
```

**C#:**

```csharp
// autoload/DisplayManager.cs
using Godot;

public partial class DisplayManager : Node
{
    private static readonly Vector2I BaseSize = new(320, 180);

    public override void _Ready()
    {
        var window = GetWindow();
        window.ContentScaleSize    = BaseSize;
        window.ContentScaleMode    = Window.ContentScaleModeEnum.Viewport;
        window.ContentScaleAspect  = Window.ContentScaleAspectEnum.Keep;
        window.ContentScaleStretch = Window.ContentScaleStretchEnum.Integer;
        window.ContentScaleFactor  = 1.0f;
        window.MinSize             = BaseSize;
    }
}
```

`min_size` stops the window from shrinking below the base size, where integer scaling would clip the image.

### Nearest-Neighbour Filter per Node (Override)

If the global filter is `Linear` and you only want `Nearest` on specific sprites:

**GDScript:**

```gdscript
# On a Sprite2D or TextureRect node
$Sprite2D.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
```

**C#:**

```csharp
GetNode<Sprite2D>("Sprite2D").TextureFilter = CanvasItem.TextureFilterEnum.Nearest;
```

---

