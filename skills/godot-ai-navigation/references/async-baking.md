# Async Navigation Baking (Godot 4.4+)

Reference for `skills/godot-ai-navigation/SKILL.md` - baking navigation meshes on a background thread with the region's own bake call. For a level built in code or without a region bake, use "Bake a generated level" in [server-crowds-and-queries.md](server-crowds-and-queries.md).

> ← Back to [SKILL.md](../SKILL.md)

---

```gdscript
# 2D — bake on a background thread
func rebake_async() -> void:
	var nav_region: NavigationRegion2D = $NavigationRegion2D
	nav_region.bake_finished.connect(_on_bake_finished, CONNECT_ONE_SHOT)
	nav_region.bake_navigation_polygon(true)  # true = use thread

func _on_bake_finished() -> void:
	print("Navigation mesh ready")
```

```gdscript
# 3D — bake on a background thread
func rebake_async_3d() -> void:
	var nav_region: NavigationRegion3D = $NavigationRegion3D
	nav_region.bake_finished.connect(_on_bake_finished_3d, CONNECT_ONE_SHOT)
	nav_region.bake_navigation_mesh(true)  # true = use thread

func _on_bake_finished_3d() -> void:
	print("3D navigation mesh ready")
```

```csharp
// 3D — bake on a background thread
public void RebakeAsync3D()
{
    var navRegion = GetNode<NavigationRegion3D>("NavigationRegion3D");
    navRegion.Connect(NavigationRegion3D.SignalName.BakeFinished,
        Callable.From(OnBakeFinished), (uint)ConnectFlags.OneShot);
    navRegion.BakeNavigationMesh(true); // true = use thread
}

private void OnBakeFinished()
{
    GD.Print("3D navigation mesh ready");
}
```

`bake_finished` says the mesh is baked. The navigation map takes the new mesh after that: wait for `map_changed` or one physics frame before a path query (SKILL.md, "Before you start").
