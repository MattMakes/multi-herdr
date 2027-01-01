extends SceneTree

const GAME: String = "res://scenes/game.tscn"
const FRAMES: int = 3600


func _initialize() -> void:
	_run.call_deferred(OS.get_cmdline_user_args()[0])


func _run(what: String) -> void:
	var state: Node = root.get_node_or_null("GameState")
	if state == null:
		print("PROBE no autoload GameState")
	elif what == "hit":
		await _hit(state)
	elif what == "enemies":
		await _enemies()
	elif what == "save":
		print("PROBE best_score=%s" % state.get("best_score"))
	else:
		print("PROBE %s" % OS.get_user_data_dir())
	quit()


func _open_game() -> bool:
	if change_scene_to_file(GAME) != OK:
		print("PROBE %s does not load" % GAME)
		return false
	await process_frame
	await process_frame
	return true


func _hit(state: Node) -> void:
	if not await _open_game():
		return
	for frame: int in FRAMES:
		_put_enemy_on_player()
		await physics_frame
		if _is_hit(state):
			print("PROBE hit score=%d hits=%d" % [state.get("score"), state.get("hits")])
			return
	print("PROBE no hit: enemies=%d players=%d score=%s hits=%s" % [
		get_nodes_in_group("enemy").size(), get_nodes_in_group("player").size(),
		state.get("score"), state.get("hits")])


func _is_hit(state: Node) -> bool:
	return state.get("score") is int and state.get("hits") is int and state.get("hits") > 0


func _put_enemy_on_player() -> void:
	var player: Node = get_first_node_in_group("player")
	var enemy: Node = get_first_node_in_group("enemy")
	if player != null and enemy != null:
		enemy.set("global_position", player.get("global_position"))


func _enemies() -> void:
	if not await _open_game():
		return
	var seen: Dictionary[String, bool] = {}
	for frame: int in FRAMES:
		_make_player_untouchable()
		for enemy: Node in get_nodes_in_group("enemy"):
			seen[enemy.scene_file_path] = true
			enemy.queue_free()
		await physics_frame
	print("PROBE enemies %s" % " ".join(seen.keys()))


func _make_player_untouchable() -> void:
	for player: Node in get_nodes_in_group("player"):
		for part: Node in [player] + player.find_children("*", "", true, false):
			if part is CollisionObject2D or part is CollisionObject3D:
				part.set("collision_layer", 0)
				part.set("collision_mask", 0)
