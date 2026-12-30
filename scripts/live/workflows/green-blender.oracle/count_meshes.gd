extends SceneTree


func _initialize() -> void:
	var scene: PackedScene = load("res://crate.glb")
	if scene != null:
		var crate := scene.instantiate()
		print("MESHES %d" % crate.find_children("*", "MeshInstance3D", true, false).size())
		crate.free()
	quit()
