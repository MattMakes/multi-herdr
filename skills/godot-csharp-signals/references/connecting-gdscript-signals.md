# Connecting GDScript Signals from C#

Reference for `skills/godot-csharp-signals/SKILL.md` — bridging C# code to signals declared in GDScript nodes via `Connect` with string names.

> ← Back to [SKILL.md](../SKILL.md)

---
## Connecting GDScript Signals from C#

When a GDScript node emits a signal and a C# node needs to subscribe, use the string-based `Connect()` API. The signal is always a plain string. The callable has 2 variants:

- **`MethodName` variant (use it when you disconnect):** `new Callable(this, MethodName.OnScoreChanged)`. Two such callables for the same object and method are equal, so `Disconnect` and `IsConnected` find the connection.
- **`Callable.From()` variant:** wraps a C# delegate and checks the parameter types at compile time. To disconnect it, keep the `Callable` in a field and pass the same value to `Disconnect`.

### `MethodName` variant

```csharp
using Godot;

public partial class ScoreDisplay : Label
{
    // Assume ScoreManager is a GDScript autoload with signal "score_changed(new_score: int)".
    private Node _scoreManager;

    public override void _Ready()
    {
        _scoreManager = GetNode("/root/ScoreManager");

        // Connect using the GDScript signal name (snake_case, as declared in GDScript).
        _scoreManager.Connect("score_changed", new Callable(this, MethodName.OnScoreChanged));
    }

    public override void _ExitTree()
    {
        var callable = new Callable(this, MethodName.OnScoreChanged);
        if (IsInstanceValid(_scoreManager) && _scoreManager.IsConnected("score_changed", callable))
            _scoreManager.Disconnect("score_changed", callable);
    }

    private void OnScoreChanged(int newScore)
    {
        Text = $"Score: {newScore}";
    }
}
```

`MethodName.OnScoreChanged` is generated for every method of a `partial` class that derives from a Godot type.

### `Callable.From()` variant

```csharp
private Callable _onScoreChanged;

public override void _Ready()
{
    _scoreManager = GetNode("/root/ScoreManager");
    _onScoreChanged = Callable.From<int>(OnScoreChanged);
    _scoreManager.Connect("score_changed", _onScoreChanged);
}

public override void _ExitTree()
{
    if (IsInstanceValid(_scoreManager))
        _scoreManager.Disconnect("score_changed", _onScoreChanged);
}
```

**Important:** `Callable.From<T>()` must match the signal parameter signature exactly. Use the GDScript snake_case signal name as a plain string — there is no `SignalName` constant for GDScript-declared signals on the C# side.

For signals with multiple parameters, use the overloads:

```csharp
// GDScript signal: signal health_changed(current: int, maximum: int)
_player.Connect("health_changed", Callable.From<int, int>(OnHealthChanged));

// GDScript signal: signal item_collected(item_name: String)
_player.Connect("item_collected", Callable.From<string>(OnItemCollected));
```

---

