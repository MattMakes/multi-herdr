# Theme System

> ← Back to [SKILL.md](../SKILL.md)

---
## 4. Theme System

### Creating a Theme Resource

Create a `Theme` resource once (`resources/themes/main_theme.tres`) and assign it to the root `Control` of each screen. All descendant nodes inherit it automatically. To build one in code (`Theme.new()`, `set_color()`, `set_stylebox()`), see section 1 of [theme-variations-and-runtime-styling.md](theme-variations-and-runtime-styling.md).

### StyleBoxFlat

`StyleBoxFlat` draws a solid-colour, rounded rectangle with optional borders and shadows, with no textures needed.

```gdscript
# Create and configure a StyleBoxFlat in code
var stylebox := StyleBoxFlat.new()
stylebox.bg_color = Color(0.1, 0.1, 0.15, 0.95)
stylebox.corner_radius_top_left     = 8
stylebox.corner_radius_top_right    = 8
stylebox.corner_radius_bottom_left  = 8
stylebox.corner_radius_bottom_right = 8
stylebox.border_width_left   = 2
stylebox.border_width_top    = 2
stylebox.border_width_right  = 2
stylebox.border_width_bottom = 2
stylebox.border_color = Color(0.4, 0.6, 1.0, 1.0)

# Apply to a PanelContainer's "panel" draw type
$DialogPanel.add_theme_stylebox_override("panel", stylebox)
```

### Font Overrides

```gdscript
# Load a font and apply it to a single Label
var font := preload("res://assets/fonts/Roboto-Regular.ttf") as FontFile
$TitleLabel.add_theme_font_override("font", font)
$TitleLabel.add_theme_font_size_override("font_size", 32)
```

### Label Outline and Shadow

One `Label` can carry an outline and a shadow at the same time through theme overrides, so a duplicated node behind the text is not needed.

```gdscript
# Set in the inspector under Theme Overrides, or with add_theme_* overrides at runtime.
func apply_outline_and_shadow(label: Label) -> void:
    label.add_theme_constant_override("outline_size", 6)
    label.add_theme_color_override("font_outline_color", Color(0.0, 0.0, 0.0, 0.9))
    label.add_theme_constant_override("shadow_offset_x", 2)
    label.add_theme_constant_override("shadow_offset_y", 2)
    label.add_theme_color_override("font_shadow_color", Color(0.0, 0.0, 0.0, 0.5))
```

In a `RichTextLabel`, BBCode gives the outline to a span: `[outline_size=4][outline_color=#000000]Level Up![/outline_color][/outline_size]`.

This example is 1 outline and 1 shadow. To stack more layers on a `Label` (Godot 4.5+), use a `LabelSettings` resource on `label_settings`: `add_stacked_outline()`, `set_stacked_outline_size(index, size)`, `set_stacked_outline_color(index, color)`, and the same for `stacked_shadow`. Below 4.5, keep to 1 outline.

### Theme Inheritance

Godot resolves theme properties by walking up the scene tree:

1. Node's own `theme_override_*` properties (highest priority).
2. The nearest ancestor `Control` that has a `theme` resource assigned.
3. The project default theme (`Project > Project Settings > GUI > Theme > Custom`).
4. Godot's built-in fallback theme (lowest priority).

Assign one `Theme` resource at the root `CanvasLayer` or root `Control` of each screen. Avoid assigning themes deep in the tree unless you intentionally want to override a sub-section.

### theme_override_ Methods for Per-Node Styling

| Method | What it overrides | Example key |
|---|---|---|
| `add_theme_stylebox_override(name, stylebox)` | Background / border style | `"panel"`, `"normal"`, `"hover"`, `"pressed"` |
| `add_theme_font_override(name, font)` | Font resource | `"font"` |
| `add_theme_font_size_override(name, size)` | Font size (px) | `"font_size"` |
| `add_theme_color_override(name, color)` | Text / icon colour | `"font_color"`, `"icon_normal_color"` |
| `add_theme_constant_override(name, value)` | Integer constant | `"separation"`, `"margin_left"` |
| `add_theme_icon_override(name, texture)` | Icon texture | `"checked"`, `"unchecked"` |

Remove an override to fall back to the inherited theme:

```gdscript
$Button.remove_theme_stylebox_override("normal")
```

---

