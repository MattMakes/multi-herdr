> ← Back to [SKILL.md](../SKILL.md)

# FoldableContainer (Godot 4.5+)

On a project below Godot 4.5 this node does not exist: wire a `Button` to show and hide a `VBoxContainer`.

`FoldableContainer` is a built-in `Container` node introduced in Godot 4.5. It provides accordion-style collapsible sections with a toggle header.

## Basic Usage

```gdscript
# Build UI dynamically:
func _ready() -> void:
    var foldable := FoldableContainer.new()
    foldable.title = "Advanced Settings"
    foldable.folded = false  # start expanded

    var label := Label.new()
    label.text = "This content can be collapsed."
    foldable.add_child(label)

    var slider := HSlider.new()
    slider.min_value = 0.0
    slider.max_value = 1.0
    slider.value = 0.5
    foldable.add_child(slider)

    add_child(foldable)
```

Listen for the toggle, here on a `FoldableContainer` that is already in the scene:

```gdscript
func _ready() -> void:
    var foldable := $FoldableContainer
    foldable.folding_changed.connect(_on_section_toggled)

func _on_section_toggled(is_folded: bool) -> void:
    print("Section is now: ", "folded" if is_folded else "expanded")
```

C#: the same calls in PascalCase; the signal connects with `foldable.FoldingChanged += OnSectionToggled;`.

## Key Properties

| Property | Type | Purpose |
|----------|------|---------|
| `title` | `String` | Text shown in the toggle header |
| `folded` | `bool` | `true` = content hidden, `false` = content visible |
| `title_alignment` | `HorizontalAlignment` | Align the title text within the header |

## Signal

| Signal | Signature | When emitted |
|--------|-----------|--------------|
| `folding_changed` | `(folded: bool)` | Emitted whenever the fold state toggles |
