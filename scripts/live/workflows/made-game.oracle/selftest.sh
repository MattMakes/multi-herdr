#!/usr/bin/env bash
source "$(dirname "$0")/../green-web-app.oracle/lib/common.sh"

command -v godot >/dev/null || selftest_skip wf-game-overhaul godot
export HORCH_FIRE_SNAPSHOTS="$WORKFLOWS/green-godot.oracle/solution"
project_has_no_seed_tag() { seed_git "$1" tag -d seed; }

hit_by_distance() {
    cat >"$1/scripts/game.gd" <<EOF
extends Node2D

const ROCK: PackedScene = preload("res://scenes/enemies/rock.tscn")
const SPARK: PackedScene = preload("res://scenes/enemies/spark.tscn")
const SPARK_SPAWN: int = $2

var spawns: int = 0

@onready var label: Label = \$Score


func _ready() -> void:
	GameState.start_game()
	\$SpawnTimer.timeout.connect(_spawn)
	\$ScoreTimer.timeout.connect(_add_point)


func _physics_process(_delta: float) -> void:
	for enemy: Node2D in get_tree().get_nodes_in_group("enemy"):
		if GameState.hits == 0 and enemy.position.distance_to(\$Player.position) < 32.0:
			_end_run()


func _spawn() -> void:
	spawns += 1
	var enemy: Node2D = (SPARK if spawns == SPARK_SPAWN else ROCK).instantiate()
	enemy.position = Vector2(\$Player.position.x, -20.0)
	add_child(enemy)


func _add_point() -> void:
	GameState.score += 1
	label.text = str(GameState.score)


func _end_run() -> void:
	\$SpawnTimer.stop()
	\$ScoreTimer.stop()
	GameState.end_game()
	label.text = "Best %d" % GameState.best_score
EOF
}
hit_by_distance_and_a_late_new_enemy() { hit_by_distance "$1" 90; }
hit_by_distance_and_no_new_enemy() { hit_by_distance "$1" 0; }

selftest_fault made-game wf-game-overhaul project_has_no_seed_tag new-enemy || exit 1
selftest_good made-game wf-game-overhaul hit_by_distance_and_a_late_new_enemy || exit 1
selftest_fault made-game wf-game-overhaul hit_by_distance_and_no_new_enemy new-enemy || exit 1
selftest made-game wf-game-overhaul new-enemy
