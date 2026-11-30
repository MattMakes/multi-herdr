extends Node

const Levers: GDScript = preload("DebugLevers.gd")


func _ready() -> void:
	boot.call_deferred(get_tree())


static func boot(tree: SceneTree) -> void:
	if not Levers.is_allowed():
		_fail(tree, "levers run only from source, never in an export")
		return
	if OS.get_cmdline_user_args().has("--help"):
		print(Levers.usage())
		tree.quit()
		return
	var options: Dictionary = Levers.read_options()
	var errors: PackedStringArray = options["errors"]
	if not errors.is_empty():
		_fail(tree, "; ".join(errors))
		return
	await _start(options["values"], tree)


static func _start(values: Dictionary[String, Variant], tree: SceneTree) -> void:
	var boot_id: int = tree.current_scene.get_instance_id()
	var problem: String = await Levers.apply(values, tree)
	if not problem.is_empty():
		_fail(tree, problem)
		return
	if not values.has("level"):
		tree.change_scene_to_file(str(ProjectSettings.get_setting("application/run/main_scene")))
	if not await _left_boot(boot_id, tree):
		_fail(tree, "the game did not open a scene")
		return
	print("DEBUG_BOOT ready scene=%s" % tree.current_scene.scene_file_path)


static func _left_boot(boot_id: int, tree: SceneTree) -> bool:
	for frame: int in Levers.WAIT_FRAMES:
		if tree.current_scene != null and tree.current_scene.get_instance_id() != boot_id:
			return true
		await tree.process_frame
	return false


static func _fail(tree: SceneTree, problem: String) -> void:
	printerr("DEBUG_BOOT ERROR %s" % problem)
	tree.quit(1)
