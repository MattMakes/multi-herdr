extends Node

var _events: Array[Dictionary] = []
var _next: int = 0
var _frame: int = 0
var _time: float = 0.0
var _fps: float = 60.0
var _shot_path: String = ""
var _shot_frame: int = 0


func _ready() -> void:
	process_mode = Node.PROCESS_MODE_ALWAYS
	process_priority = -1000
	_fps = OS.get_environment("CAPTURE_FPS").to_float()
	_shot_path = OS.get_environment("CAPTURE_SHOT")
	_shot_frame = OS.get_environment("CAPTURE_SHOT_FRAME").to_int()
	var inputs: String = OS.get_environment("CAPTURE_INPUTS")
	if not inputs.is_empty():
		_load_events(inputs)


func _process(_delta: float) -> void:
	_frame += 1
	_time = _frame / _fps
	while _next < _events.size() and float(_events[_next]["at"]) <= _time:
		_play(_events[_next])
		_next += 1
	if not _shot_path.is_empty() and _frame == _shot_frame:
		_save_shot()


func _load_events(path: String) -> void:
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
	if not parsed is Array:
		_fail("%s is not a JSON list" % path)
		return
	for entry: Variant in parsed:
		if not entry is Dictionary or not entry.get("at") is float:
			_fail("an input needs a number in \"at\": %s" % str(entry))
			continue
		_add_press_and_release(entry)
	_events.sort_custom(_is_earlier)


func _add_press_and_release(entry: Dictionary) -> void:
	var press: Dictionary = entry.duplicate()
	press["pressed"] = true
	_events.append(press)
	var release: Dictionary = entry.duplicate()
	release["pressed"] = false
	release["at"] = float(entry["at"]) + float(entry.get("hold", 0.1))
	_events.append(release)


func _is_earlier(a: Dictionary, b: Dictionary) -> bool:
	return float(a["at"]) < float(b["at"])


func _play(entry: Dictionary) -> void:
	var event: InputEvent = _make_event(entry)
	if event == null:
		_fail("unknown input %s" % str(entry))
		return
	if event is InputEventMouse:
		get_viewport().push_input(event, true)
	else:
		Input.parse_input_event(event)
	print("CAPTURE frame=%d t=%.3f %s" % [_frame, _time, entry])


func _make_event(entry: Dictionary) -> InputEvent:
	var pressed: bool = entry["pressed"]
	if entry.has("action"):
		return _make_action(str(entry["action"]), pressed)
	if entry.has("key"):
		return _make_key(str(entry["key"]), pressed)
	if entry.has("click"):
		return _make_click(entry["click"], pressed)
	return null


func _make_action(action: String, pressed: bool) -> InputEvent:
	if not InputMap.has_action(action):
		return null
	var event: InputEventAction = InputEventAction.new()
	event.action = action
	event.pressed = pressed
	event.strength = 1.0 if pressed else 0.0
	return event


func _make_key(key: String, pressed: bool) -> InputEvent:
	var code: Key = OS.find_keycode_from_string(key)
	if code == KEY_NONE:
		return null
	var event: InputEventKey = InputEventKey.new()
	event.keycode = code
	event.physical_keycode = code
	event.pressed = pressed
	return event


func _make_click(point: Variant, pressed: bool) -> InputEvent:
	if not point is Array or point.size() != 2:
		return null
	var event: InputEventMouseButton = InputEventMouseButton.new()
	event.button_index = MOUSE_BUTTON_LEFT
	event.button_mask = MOUSE_BUTTON_MASK_LEFT if pressed else 0
	event.position = Vector2(float(point[0]), float(point[1]))
	event.global_position = event.position
	event.pressed = pressed
	return event


func _save_shot() -> void:
	await RenderingServer.frame_post_draw
	var image: Image = get_viewport().get_texture().get_image()
	if image == null or image.save_png(_shot_path) != OK:
		_fail("no image for %s" % _shot_path)
	get_tree().quit()


func _fail(message: String) -> void:
	printerr("CAPTURE ERROR: " + message)
