extends RefCounted

const ENV_NAME: String = "DEBUG_LEVERS"
const SAVE_PREFIX: String = "debug"
const DEFAULT_SAVE_SLOT: String = "debug"
const MAX_SPEED: float = 16.0
const WAIT_FRAMES: int = 600

const FLAGS: Dictionary[String, String] = {
	"save-slot": "text",
	"skip-intro": "switch",
	"seed": "int",
	"unlock-all": "switch",
	"grant": "grant",
	"level": "int",
	"wave": "int",
	"god-mode": "switch",
	"speed": "float",
}

const ORDER: Array[String] = [
	"save-slot", "skip-intro", "seed", "unlock-all", "grant", "level", "wave", "god-mode",
]

const ROUTES: Dictionary[String, PackedStringArray] = {
	"save-slot": ["/root/SaveManager", "use_slot"],
	"skip-intro": ["/root/GameFlow", "skip_intro"],
	"seed": ["/root/GameRng", "set_seed"],
	"unlock-all": ["/root/Progress", "unlock_all"],
	"grant": ["/root/Wallet", "award"],
	"level": ["/root/LevelManager", "load_level"],
	"wave": ["group:wave_director", "start_wave"],
	"god-mode": ["group:player", "set_invulnerable"],
}


static func is_allowed() -> bool:
	return OS.has_feature("editor") and not OS.has_feature("template")


static func read_options() -> Dictionary:
	var words: PackedStringArray = OS.get_environment(ENV_NAME).split(" ", false)
	words.append_array(OS.get_cmdline_user_args())
	return parse(words)


static func parse(words: PackedStringArray) -> Dictionary:
	var values: Dictionary[String, Variant] = {"save-slot": DEFAULT_SAVE_SLOT}
	var errors: PackedStringArray = []
	for word: String in words:
		var parts: PackedStringArray = word.trim_prefix("--").split("=", true, 1)
		var problem: String = _read_flag(parts, values)
		if not word.begins_with("--"):
			problem = "a lever starts with --"
		if not problem.is_empty():
			errors.append("%s: %s" % [word, problem])
	if not str(values["save-slot"]).begins_with(SAVE_PREFIX):
		errors.append("--save-slot: the name must start with '%s'" % SAVE_PREFIX)
	return {"values": values, "errors": errors}


static func apply(values: Dictionary[String, Variant], tree: SceneTree) -> String:
	for flag: String in ORDER:
		if not values.has(flag):
			continue
		var problem: String = await _run(flag, values[flag], tree)
		if not problem.is_empty():
			return problem
		print("DEBUG_LEVER %s=%s" % [flag, values[flag]])
	if values.has("speed"):
		Engine.time_scale = values["speed"]
		print("DEBUG_LEVER speed=%s" % values["speed"])
	return ""


static func usage() -> String:
	var lines: PackedStringArray = ["Levers (after -- or in %s):" % ENV_NAME]
	for flag: String in FLAGS:
		lines.append("  --%s (%s)" % [flag, FLAGS[flag]])
	return "\n".join(lines)


static func _read_flag(parts: PackedStringArray, values: Dictionary[String, Variant]) -> String:
	var flag: String = parts[0]
	if not FLAGS.has(flag):
		return "unknown lever"
	var kind: String = FLAGS[flag]
	if kind == "switch":
		values[flag] = true
		return "" if parts.size() == 1 else "takes no value"
	if parts.size() < 2 or parts[1].is_empty():
		return "needs a value, write --%s=<value>" % flag
	return _read_value(flag, kind, parts[1], values)


static func _read_value(
	flag: String, kind: String, text: String, values: Dictionary[String, Variant]
) -> String:
	match kind:
		"int":
			values[flag] = text.to_int()
			return "" if text.is_valid_int() and text.to_int() >= 0 else "needs a whole number"
		"float":
			values[flag] = text.to_float()
			return "" if _is_speed(text) else "needs a number from 0.1 to %s" % MAX_SPEED
		"grant":
			values[flag] = text.split(":")
			return "" if _is_grant(text) else "needs <currency>:<amount>"
	values[flag] = text
	return ""


static func _is_speed(text: String) -> bool:
	return text.is_valid_float() and text.to_float() >= 0.1 and text.to_float() <= MAX_SPEED


static func _is_grant(text: String) -> bool:
	var parts: PackedStringArray = text.split(":")
	return parts.size() == 2 and not parts[0].is_empty() and parts[1].is_valid_int()


static func _run(flag: String, value: Variant, tree: SceneTree) -> String:
	var route: PackedStringArray = ROUTES.get(flag, PackedStringArray())
	if route.size() != 2:
		return "%s: no route in ROUTES" % flag
	var target: Node = await _find(route[0], tree)
	if target == null or not target.has_method(route[1]):
		return "%s: %s has no method %s" % [flag, route[0], route[1]]
	var result: Variant = await target.callv(route[1], _arguments(flag, value))
	if result is bool and not result:
		return "%s: the game refused %s" % [flag, value]
	return ""


static func _find(address: String, tree: SceneTree) -> Node:
	if not address.begins_with("group:"):
		return tree.root.get_node_or_null(address)
	var group: StringName = address.trim_prefix("group:")
	for frame: int in WAIT_FRAMES:
		var node: Node = tree.get_first_node_in_group(group)
		if node != null:
			return node
		await tree.process_frame
	return null


static func _arguments(flag: String, value: Variant) -> Array:
	if flag == "grant":
		return [StringName(value[0]), int(value[1])]
	if FLAGS[flag] == "switch" and flag != "god-mode":
		return []
	return [value]
