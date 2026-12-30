extends SceneTree

const EXTENSIONS: PackedStringArray = ["gd", "tscn", "tres"]

var _skip: PackedStringArray = []
var _checked := 0
var _failed: PackedStringArray = []


func _initialize() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--skip="):
			_skip = arg.trim_prefix("--skip=").split(",", false)
	_walk("res://")
	for path in _failed:
		print("PARSE_CHECK FAIL ", path)
	print("PARSE_CHECK checked=%d failed=%d" % [_checked, _failed.size()])
	quit(1 if not _failed.is_empty() else 0)


func _walk(dir_path: String) -> void:
	if FileAccess.file_exists(dir_path.path_join(".gdignore")):
		return
	for dir_name in DirAccess.get_directories_at(dir_path):
		if dir_name.begins_with(".") or dir_name in _skip:
			continue
		_walk(dir_path.path_join(dir_name))
	for file_name in DirAccess.get_files_at(dir_path):
		var path := dir_path.path_join(file_name)
		if file_name.get_extension() in EXTENSIONS and path != (get_script() as Script).resource_path:
			_check(path)


func _check(path: String) -> void:
	_checked += 1
	var res := ResourceLoader.load(path, "", ResourceLoader.CACHE_MODE_IGNORE)
	if res == null:
		_failed.append(path)
	elif res is Script and not (res as Script).can_instantiate():
		_failed.append(path)
