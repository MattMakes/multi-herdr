extends Node

const SAVE_PATH := "user://save.json"

var score: int = 0
var hits: int = 0
var best_score: int = 0


func _ready() -> void:
	if FileAccess.file_exists(SAVE_PATH):
		var save: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(SAVE_PATH))
		best_score = int(save.best_score)


func start_game() -> void:
	score = 0
	hits = 0


func end_game() -> void:
	hits += 1
	best_score = maxi(best_score, score)
	var file := FileAccess.open(SAVE_PATH, FileAccess.WRITE)
	file.store_string(JSON.stringify({"version": 1, "best_score": best_score}))
