# `@tool` Script Recipes

Reference for `skills/godot-gdscript-advanced/SKILL.md` — production-grade `@tool` script patterns.

> ← Back to [SKILL.md](../SKILL.md)

---

## 1. Editor preview for a procedural node

A `@tool` script that previews a procedural mesh in the editor without running the game.

```gdscript
@tool
class_name CircleVisualizer extends MeshInstance3D

@export var radius: float = 1.0:
    set(value):
        radius = value
        if Engine.is_editor_hint():
            _rebuild_mesh()

@export var segments: int = 32:
    set(value):
        segments = max(3, value)
        if Engine.is_editor_hint():
            _rebuild_mesh()

func _ready() -> void:
    if Engine.is_editor_hint():
        _rebuild_mesh()

func _rebuild_mesh() -> void:
    var arrays: Array = []
    arrays.resize(Mesh.ARRAY_MAX)
    var verts: PackedVector3Array = PackedVector3Array()
    for i in segments + 1:
        var angle := i * TAU / segments
        verts.append(Vector3(cos(angle) * radius, 0, sin(angle) * radius))
    arrays[Mesh.ARRAY_VERTEX] = verts
    var array_mesh := ArrayMesh.new()
    array_mesh.add_surface_from_arrays(Mesh.PRIMITIVE_LINE_STRIP, arrays)
    mesh = array_mesh
```

## 2. Baking a value at editor save time

```gdscript
@tool
extends Node

@export var bake_button: bool = false:
    set(value):
        if value and Engine.is_editor_hint():
            _bake_now()

func _notification(what: int) -> void:
    if what == NOTIFICATION_EDITOR_PRE_SAVE:
        _bake_now()

func _bake_now() -> void:
    # ... compute and write a baked Resource
    pass
```

## 3. Editor-only debug visualization

```gdscript
@tool
extends Node3D

func _process(_delta: float) -> void:
    if not Engine.is_editor_hint():
        return
    # Draw debug primitives that only show in the editor
    # DebugDraw is a third-party addon (for example DebugDraw3D), not an engine class in Godot 4.7.
    DebugDraw.draw_sphere(global_position, 1.0, Color.RED)
```

## 4. Common `@tool` bugs

- **Editor freeze on script reload** — usually an infinite loop in a setter that triggers itself. Always guard setters with a `value != current` check.
- **Crash on add to scene** — touching `get_tree()` or `get_viewport()` before the node is in the tree. Use `if is_inside_tree():` guards.
- **Settings lost when the scene is reopened** — tool state kept in a plain `var` (or an `@onready var`) is not saved with the scene. Keep every value the tool must remember in an `@export` property, which the scene file saves, and rebuild derived state in `_ready()` with an `Engine.is_editor_hint()` check.
