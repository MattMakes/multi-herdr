extends Node2D

const ENEMIES: Array[PackedScene] = [preload("res://scenes/enemies/rock.tscn")]

@onready var label: Label = $Score


func _ready() -> void:
	GameState.start_game()
	$SpawnTimer.timeout.connect(_spawn)
	$ScoreTimer.timeout.connect(_add_point)
	$Player.area_entered.connect(_on_player_touched)


func _physics_process(delta: float) -> void:
	var direction := Input.get_axis("ui_left", "ui_right")
	$Player.position.x = clampf($Player.position.x + direction * 300.0 * delta, 20.0, 620.0)


func _spawn() -> void:
	var enemy: Node2D = ENEMIES.pick_random().instantiate()
	enemy.position = Vector2(randf_range(20.0, 620.0), -20.0)
	add_child(enemy)


func _add_point() -> void:
	GameState.score += 1
	label.text = str(GameState.score)


func _on_player_touched(_enemy: Area2D) -> void:
	$SpawnTimer.stop()
	$ScoreTimer.stop()
	GameState.end_game()
	label.text = "Best %d" % GameState.best_score
