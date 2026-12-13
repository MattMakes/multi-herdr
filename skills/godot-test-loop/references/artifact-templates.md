# Artifact templates

The artifacts of SKILL.md "Artifacts to build" that are not scripts to copy. Copy each block into
the named file and fill in the project values. The 2 GDScript blocks run on Godot 4.7.2.

## Reset hook

`run_tests.gd` loads `res://tests/reset_tests.gd` when it exists and calls `reset(tree)` before
each test file. Do not name the file `test_*.gd`, or the runner runs it as a test. Put the names
of your stateful autoloads in `AUTOLOADS`. Give each autoload a `reset_for_tests(dir)` method that
clears its state and points its save and settings files into `dir`.

```gdscript
extends RefCounted

const AUTOLOADS: Array[StringName] = [&"GameState", &"Settings"]


static func reset(tree: SceneTree) -> void:
	var scratch := "user://tests/%d" % OS.get_process_id()
	DirAccess.make_dir_recursive_absolute(scratch)
	for autoload_name in AUTOLOADS:
		var node := tree.root.get_node_or_null(NodePath(String(autoload_name)))
		if node == null:
			push_error("reset_tests.gd: no autoload %s" % autoload_name)
		elif node.has_method(&"reset_for_tests"):
			node.call(&"reset_for_tests", scratch)
```

Check: add 1 test file that changes an autoload value and 1 later file that asserts the start
value. Both pass in 1 suite run.

## Test spot helper

Tests read positions from the level, not from numbers in the test. Add a `TestSpots` node with
1 `Marker2D` (or `Marker3D`) child per spot to each level scene. Save the block as
`res://tests/test_spots.gd` and load it with `const TestSpots := preload("res://tests/test_spots.gd")`.

```gdscript
extends RefCounted


static func spot_2d(level: Node, spot_name: StringName) -> Vector2:
	var marker := level.get_node_or_null(NodePath("TestSpots/%s" % spot_name)) as Marker2D
	if marker == null:
		push_error("test_spots.gd: no Marker2D TestSpots/%s" % spot_name)
		return Vector2.ZERO
	return marker.global_position


static func spot_3d(level: Node, spot_name: StringName) -> Vector3:
	var marker := level.get_node_or_null(NodePath("TestSpots/%s" % spot_name)) as Marker3D
	if marker == null:
		push_error("test_spots.gd: no Marker3D TestSpots/%s" % spot_name)
		return Vector3.ZERO
	return marker.global_position
```

The `push_error` fails the test through the runner's `Logger`, so a renamed spot is a FAIL, not a
silent move to the origin. Check: rename 1 marker in a scratch copy and see the test fail.

## Baseline report

```markdown
# Test baseline: <unit name>

- Date: <YYYY-MM-DD>
- Base commit: <sha>
- Engine: <godot --version>
- Command: <the exact runner command>

| Run | Passed | Failed | Skipped | Leak line |
| --- | ---: | ---: | ---: | --- |
| Baseline | | | | |
| Final | | | | |

## Known failures at baseline

| Test (FAIL line) | Cause | Owner |
| --- | --- | --- |

## New tests

<count> new tests: <file names>. They explain the change in the passed count.
```

## Audit notes

Use it with [test-audit-data-echo.md](test-audit-data-echo.md).

```markdown
# Test audit: <suite or folder>

## Baseline
<passed / failed / skipped, base commit>

## Verdicts
| Test | Verdict (keep, rewrite, delete) | Reason |
| --- | --- | --- |

## Second-pass rows
| Test | First verdict | New verdict | Reason |
| --- | --- | --- | --- |

## Rewrite proofs
| Test | Mutant or planted fault | Fails before | Passes after |
| --- | --- | --- | --- |

## After
<passed / failed / skipped, commit>
```

## Allowed-flake list

Keep it in the repository, for example `res://tests/allowed_flakes.md`. Allow no failure that is
not on the list. See [flakes-and-isolation.md](flakes-and-isolation.md) step 9 for the rule that
takes a test off the list.

```markdown
| Test | Cause | Owner | Date added | Repeat-run result |
| --- | --- | --- | --- | --- |
```
