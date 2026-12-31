# Testing Patterns

Reference for `skills/godot-testing/SKILL.md`: testing scenes with nodes, signal testing, mocking/doubling, awaiting async operations.

> ← Back to [SKILL.md](../SKILL.md)

---
## Testing Patterns

### Scenes with Nodes

Always use `add_child_autofree` (GUT) or `auto_free` (gdUnit4) so nodes are freed after each test. Never call `queue_free()` manually inside tests: it causes race conditions.

#### GUT

```gdscript
func before_each() -> void:
    # add_child_autofree: adds to scene tree AND frees after test
    var scene := preload("res://scenes/player.tscn")
    _player = add_child_autofree(scene.instantiate())

    # autofree: frees after test but does NOT add to scene tree
    _resource = autofree(MyResource.new())
```

#### gdUnit4 (GDScript)

```gdscript
func before_test() -> void:
    var scene := preload("res://scenes/player.tscn")
    _player = auto_free(scene.instantiate())
    add_child(_player)
```

#### gdUnit4 (C#)

```csharp
[BeforeTest]
public void BeforeTest()
{
    var scene = GD.Load<PackedScene>("res://scenes/player.tscn");
    _player = AddNode(scene.Instantiate<Player>());   // adds to the test scene tree, frees after the test
}
```

### Signal Testing

#### GUT

```gdscript
func test_health_emits_signal() -> void:
    watch_signals(_health)
    _health.take_damage(10)

    # Assert signal was emitted
    assert_signal_emitted(_health, "health_changed")

    # Assert signal was emitted with specific arguments
    assert_signal_emitted_with_parameters(_health, "health_changed", [100, 90])

    # Assert signal was NOT emitted
    assert_signal_not_emitted(_health, "died")
```

#### gdUnit4 (GDScript)

```gdscript
func test_health_emits_signal() -> void:
    var monitor := monitor_signals(_health)
    _health.take_damage(10)

    assert_signal(monitor).is_emitted("health_changed")
    assert_signal(monitor).is_emitted("health_changed").with_parameters([100, 90])
    assert_signal(monitor).is_not_emitted("died")
```

#### gdUnit4 (C#)

```csharp
[TestCase]
public async Task HealthEmitsSignal()
{
    var signal = AssertSignal(_health).StartMonitoring();
    _health.TakeDamage(10);

    await signal.IsEmitted("HealthChanged", 100, 90).WithTimeout(500);
    await signal.IsNotEmitted("Died").WithTimeout(500);
}
```

### Mocking / Doubling

Use doubles/mocks to isolate the unit under test from dependencies.

#### GUT — `double()` and `stub()`

```gdscript
func test_player_uses_health_component() -> void:
    # Create a test double (all methods stubbed to return null/0)
    var mock_health := double(HealthComponent)
    stub(mock_health, "take_damage")  # no-op stub
    stub(mock_health, "current_health").to_return(75)

    _player.health_component = mock_health
    _player.take_hit(25)

    # Verify the method was called
    assert_called(mock_health, "take_damage")
    assert_called_with_parameters(mock_health, "take_damage", [25])
```

#### gdUnit4 (GDScript) — `mock()`

```gdscript
func test_player_uses_health_component() -> void:
    var mock_health := mock(HealthComponent)
    do_return(75).on(mock_health).current_health

    _player.health_component = mock_health
    _player.take_hit(25)

    verify(mock_health).take_damage(25)
```

#### gdUnit4 (C#) — real object or hand-written stub

`gdUnit4.api` 5.0.0 has no `Mock<T>()` or `Verify`. Inject a real component and assert its state, or write a stub class by hand, as `StubAudio` does in the dependency-injection skill.

```csharp
[TestCase]
public void PlayerUsesHealthComponent()
{
    var health = AutoFree(new HealthComponent { CurrentHealth = 75 });

    _player.HealthComponent = health;
    _player.TakeHit(25);

    AssertThat(health.CurrentHealth).IsEqual(50);
}
```

### Waiting for Async Operations

Wait for the event (a signal, or a condition) with a bound, or for a fixed
number of frames. Never wait a fixed number of seconds and then assert: that
passes on a fast machine and fails on a loaded one. The reason and the
`TestFrames` helper are in [deterministic-tests.md](deterministic-tests.md),
"Step frames, never sleep". `move_finished` and `tween_finished` stand for
whatever your own code emits or sets.

#### GUT

```gdscript
func test_tween_completes() -> void:
    _player.start_move_tween()

    # Wait for the signal; 2.0 is the time limit, not the wait
    await wait_for_signal(_player.move_finished, 2.0)
    assert_eq(_player.position, Vector2(100, 0))

    # Wait a number of frames
    await wait_process_frames(10)
    assert_true(_player.tween_finished)
```

#### gdUnit4 (GDScript)

```gdscript
func test_tween_completes() -> void:
    _player.start_move_tween()
    # Checks once per physics tick, 240 ticks at most
    var done: bool = await TestFrames.until(get_tree(), func() -> bool: return _player.tween_finished, 240)
    assert_that(done).is_true()
    assert_that(_player.position).is_equal(Vector2(100, 0))
```

#### gdUnit4 (C#)

```csharp
[TestCase(Timeout = 1000)]
public async Task TweenCompletes()
{
    _player.StartMoveTween();
    await _runner.SimulateFrames(30);
    AssertThat(_player.Position).IsEqual(new Vector2(100, 0));
}
```

---

