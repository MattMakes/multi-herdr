extends Area2D

@export var velocity := Vector2(0.0, 180.0)


func _physics_process(delta: float) -> void:
	position += velocity * delta
	if position.y > 520.0:
		queue_free()
