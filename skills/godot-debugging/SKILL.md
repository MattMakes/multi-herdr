---
name: godot-debugging
description: Use when debugging Godot projects - remote debugger, print techniques, signal tracing, common error patterns and fixes. Added references cover orphan-node and object-count leak checks, a custom Logger (4.5+) that collects errors with ScriptBacktrace stacks, thread-safe logging, assert versus release-safe checks, making a headless run fail on any error (push_error alone exits 0 on 4.7.2), custom debugger monitors, an in-game overlay, 2D and 3D debug drawing, a custom EditorDebuggerPlugin tab and Engine.is_editor_hint guards
---

# Godot Debugging

**Goal:** find the root cause of a bug in a Godot project (GDScript or C#), make the smallest fix, and prove it with a regression test and a headless run that shows no error line. Sections 1 to 7 work on Godot 4.3 and later. The 3 added references listed at the end target Godot 4.7 and were measured on 4.7.2; the custom `Logger` and `ScriptBacktrace` need 4.5 or later. Check the project's own engine version first: `grep config/features project.godot`.

> **Related skills:** **godot-optimization** for performance profiling, **godot-testing** for regression tests after fixes, **godot-csharp-signals** for C# signal debugging patterns, **godot-build-verify** for the `gd` wrapper and the full headless verify loop, **godot-multithreading** for thread-safe logging beyond the checks here, **godot-addon-development** for the plugin structure of a custom debugger tab.

---

## Method: the default order for every bug

Follow the 7 steps in order. Techniques and code for each step: [references/systematic-method.md](references/systematic-method.md). Sections 1 to 6 are the tools the steps use, section 7 is the rule for a step that fails, section 8 is the done list. Files named `x.md` are in `references/`.

| Step | Its check |
|---|---|
| 1. Reproduce | The exact steps that trigger the bug are written down |
| 2. Isolate | The bug still shows in the smallest scene or code you could reduce it to |
| 3. Hypothesis | One written sentence: "X causes Y because Z" |
| 4. Trace | Output (a print, a breakpoint, a monitor) confirms the hypothesis |
| 5. Fix | The smallest change that removes the root cause, not the symptom |
| 6. Verify | The original steps no longer trigger the bug; tests and the headless run are clean |
| 7. Add a test | A named regression test fails without the fix and passes with it |

Pick the tools by symptom:

| Symptom | Read |
|---|---|
| A known error text, a null instance, a missing node | Section 4, then `scene-tree-debugging.md` |
| A handler never runs, or runs twice | Section 3, `signal-tracing.md` |
| Memory or the node count climbs | `leaks-and-orphans.md` |
| Slow frames | Section 5, `performance-debugging.md` |
| Only a terminal or a CI log, no editor | `headless-and-in-game-diagnostics.md` |
| Errors must reach a file or come from several threads | `logging-and-crash-context.md` |

---

## 1. Print Debugging

### GDScript

Godot provides several print functions with different purposes. Choose based on the severity and context of what you are logging.

```gdscript
# print() - general output, space-separated values
print("Player position: ", position)
print("Health: ", health, " / ", max_health)

# print_rich() - BBCode-formatted output in the Output panel
print_rich("[color=yellow]WARNING:[/color] Enemy count exceeded limit: ", enemy_count)
print_rich("[b]State:[/b] [color=green]", current_state, "[/color]")

# push_error() - logs an error with a full stack trace; does NOT stop execution
push_error("save_game: file path is empty")

# push_warning() - logs a warning with stack trace; use for recoverable issues
push_warning("AudioStreamPlayer: bus '%s' not found, using Master" % bus_name)

# print_debug() - like print(), plus the calling file and line; gate it with OS.is_debug_build()
print_debug("Frame delta: ", delta, " | FPS: ", Engine.get_frames_per_second())

# printerr() - prints to stderr; visible in external terminals and CI logs
printerr("Critical: physics state corrupted at frame ", Engine.get_process_frames())
```

**Verbose logging behind a flag:**

```gdscript
# Conditional verbose logging using a project-level constant or autoload flag
if DebugConfig.verbose_ai:
    print_rich("[color=cyan][AI][/color] ", agent.name, " chose action: ", chosen_action)
```

**When to use each function:**

| Function | Visible in Release | Stack Trace | Use For |
|---|---|---|---|
| `print()` | Yes (if not stripped) | No | General value inspection |
| `print_rich()` | Yes | No | Categorised, colour-coded logs |
| `push_error()` | Yes | Yes | Invalid state, programmer errors |
| `push_warning()` | Yes | Yes | Recoverable problems |
| `print_debug()` | Assume yes (not measured): gate it | Call site only | Finding where a print comes from |
| `printerr()` | Yes | No | External terminal / CI output |

### C\#

```csharp
// The same functions live on GD: GD.Print, GD.PrintRich, GD.PushError, GD.PushWarning, GD.PrintErr
GD.Print($"Actor [{Name}] dealt {damage} damage to [{target.Name}]");
GD.PushError("_Ready: required child node missing");
```

---

## 2. Breakpoints and the Remote Debugger

> This section needs the editor open. From a terminal only, use instead: print or `Logger` output (section 1, `logging-and-crash-context.md`), `print_tree_pretty()` (section 6), and `Performance.get_monitor()` or the smoke run (`headless-and-in-game-diagnostics.md`).

### Setting Breakpoints

- Click the gutter (left of line numbers) in the Script editor to toggle a breakpoint. A red dot appears.
- Use `F9` to toggle a breakpoint on the current line.
- Use `breakpoint` as a statement in GDScript to trigger a programmatic breakpoint:

```gdscript
func _physics_process(delta: float) -> void:
    if velocity.length() > MAX_SPEED:
        breakpoint  # execution pauses here during debug runs
    move_and_slide()
```

- In C#, call `System.Diagnostics.Debugger.Break()` (it pauses when a .NET debugger is attached) or attach a .NET debugger (e.g. JetBrains Rider or VS Code with the Godot extension).

### Using the Built-in Debugger Panel

When execution pauses at a breakpoint, the **Debugger** panel (bottom of the editor) provides:

- **Stack Frames** - the full call stack; click a frame to inspect its local variables.
- **Locals / Members / Globals** - inspect and modify variable values live.
- **Step Into (F11)** / **Step Over (F10)** / **Step Out (Shift+F11)** - navigate execution line by line.
- **Continue (F5)** - resume execution until the next breakpoint.

### Remote Scene Tree and Monitors

The **Remote** toggle of the Scene panel shows the live scene tree of the running game (section 6). **Debugger > Monitors** graphs engine metrics while the game runs; what to watch is in `performance-debugging.md`, Monitors.

---

## 3. Signal Debugging

Inspect at runtime via `node.get_signal_connection_list("signal_name")` (returns Array of Dictionary with `callable`, `flags`, `signal`). The most common signal bugs: connecting twice (the handler fires twice); a handler whose signature does not match (an argument-count error is logged at emit); a lambda that captured a node freed earlier (every emit logs a freed lambda capture). A connection to a method of a freed object is removed with that object.

> See [references/signal-tracing.md](references/signal-tracing.md) for the GDScript and C# inspection helpers and the catalog of common signal issues.

---

## 4. Common Error Patterns

| Error Message | Cause | Fix |
|---|---|---|
| `Node not found: "Player" (relative to "...")` | Wrong node path, node renamed, or accessed before it is added to the tree | Use `$NodeName` only in/after `_ready()`. Verify path with `print(get_node_or_null("Player"))`. Use `@onready`. |
| `Attempt to call function on a null instance` | Node was freed, export not assigned, or `get_node()` returned null | Guard with `is_instance_valid(node)`. Check exports in Inspector. Prefer `@onready var _node := $Node`. |
| `Can't change this state while flushing queries` | Modifying physics state (e.g. disabling a CollisionShape) inside a physics callback such as `body_entered` | Defer the change: `collision_shape.set_deferred("disabled", true)`. |
| `Invalid call. Nonexistent function 'X' in base 'Y'` | Calling a method that does not exist on that type, or accessing a node as the wrong type | Check `class_name`, cast with `as`, or verify the script is attached. Use `has_method("X")` to guard. |
| `Cyclic reference` (on `JSON.stringify` or resource save) | A Resource or Dictionary references itself, directly or indirectly | Break the cycle. Use node references instead of resource references where possible, or mark sub-resources as local only. |
| `Cannot access member without instance` | Calling an instance method as if it were static, or accessing `self` in a `@static` function | Move the call to an instance context or refactor to a proper static helper that takes data as arguments. |
| `Stack overflow / Maximum recursion depth reached` | Infinite recursion - often a signal that triggers itself, or a setter that sets itself | Add a guard variable (`_updating := true`) in setters. Trace the call stack in the Debugger. |
| `Already connected` | Calling `connect()` a second time on the same signal/callable pair without `CONNECT_ONE_SHOT` | Check `is_connected()` before connecting, or disconnect first, or use `CONNECT_REFERENCE_COUNTED`. |
| `Index out of bounds (index X out of size Y)` | Accessing an Array or PackedArray beyond its length | Validate index before access: `if index < array.size()`. Use `array.get(index)` where available. |
| `Condition "p_mbuf_current..." is true` / audio underrun | Audio callback missed its deadline; processing too much on the audio thread | Reduce audio bus effects, lower polyphony, or increase audio buffer size in Project Settings. |

---

## 5. Performance Debugging

The Profiler (**Debugger > Profiler**) shows per-function self-time and call counts. Open it during the most demanding gameplay scenario and sort by **Self** time to find culprits. Frame time, draw calls (`Render > Total Draw Calls`), physics time and memory are in the Monitors tab. Both need the editor open; from a terminal, read the same numbers with `Performance.get_monitor()`, as the overlay in `headless-and-in-game-diagnostics.md` section 3 does.

> See [references/performance-debugging.md](references/performance-debugging.md) for the Profiler workflow, the Monitors table, comparing draw-call counts and physics-tick monitoring. Fixes are in **godot-optimization**.

---

## 6. Scene Tree Debugging

`print_tree_pretty()` dumps the current scene tree to stdout: the fastest way to confirm a node lives where you think, and it needs no editor. The **Remote** tab shows the live scene tree while the game runs (editor only). For `@tool` nodes, implement `_get_configuration_warnings()` to surface configuration errors in the editor SceneTree dock.

> See [references/scene-tree-debugging.md](references/scene-tree-debugging.md) for the examples in GDScript and C#, the Remote steps and node-group debug helpers.

---

## 7. Systematic Debugging Method

When a step of the method (top of this file) does not go through:

- **The trace refutes the hypothesis:** go back to Step 3 and write a new hypothesis. Do not fix on a guess.
- **Blocked:** after 3 refuted hypotheses, or 3 different attempts that do not reproduce the bug, stop (3 is a starting point; try more when one run takes seconds). Leave the instrumentation in place and report what you tried, what each attempt showed and what you would try next.
- **Whom to ask:** whoever gave you the task. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue with the work that is not blocked.

---

## 8. Implementation Checklist

**Done when**, for every bug:

- [ ] The reproduction steps are written down
- [ ] The root cause is stated in one sentence
- [ ] The fix is the smallest change that removes that cause
- [ ] A named regression test was seen failing without the fix and passing with it, run headless: `gd --script res://addons/gut/gut_cmdln.gd -gdir=res://tests -gexit` (GUT) or `gd -s res://addons/gdUnit4/bin/GdUnit4CmdTool.gd` (gdUnit4). Look in `res://addons/` for `gut` or `gdUnit4`. With neither, prove the fix with a smoke script (`headless-and-in-game-diagnostics.md` section 1) and report that the project has no test framework
- [ ] The output of the headless run has no error line (`SCRIPT ERROR`, `ERROR:`, `Parse Error`). The exit code alone is not proof: `push_error` exits 0 on 4.7.2

`gd` is the wrapper of **godot-build-verify**: it runs the Godot binary headless on the project. Without the wrapper, run the engine binary with `--headless --path <project>` and the same arguments.

**Report:** the root cause, the fix, and each command you ran with its result (the test name, its failure before the fix, its pass after, the error lines found).

**Techniques, when they apply:**

- `push_error()` / `push_warning()` (not `print()`) for invalid state and recoverable problems: they include stack traces
- `is_instance_valid()` to guard code that runs after an `await`, in case the node was freed during the wait
- A suspected leak: repeat the action and compare node and orphan counts before and after (`leaks-and-orphans.md`)
- Errors that must reach a file, a console or a crash report: a custom `Logger` (4.5+; on an older engine, grep the run output), with the thread-safe pattern for logs from several threads (`logging-and-crash-context.md`)
- With the editor open: a breakpoint (`F9` or the `breakpoint` statement) in place of many prints, **Scene > Remote** for runtime node state, **Debugger > Profiler** Self time before optimizing

## Added references (measured on Godot 4.7.2)

- [references/leaks-and-orphans.md](references/leaks-and-orphans.md) - orphan monitors and functions, a repeat-and-compare leak check, usual leak causes.
- [references/logging-and-crash-context.md](references/logging-and-crash-context.md) - custom `Logger`, backtraces on demand, release-safe checks, debug-only output, thread safety checks.
- [references/headless-and-in-game-diagnostics.md](references/headless-and-in-game-diagnostics.md) - failing a headless run on errors, custom monitors, in-game overlay, debug drawing, editor debugger tab, `@tool` guards.
