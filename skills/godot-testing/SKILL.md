---
name: godot-testing
description: "Use when writing tests for Godot projects — TDD workflow with GUT and gdUnit4, covers both GDScript and C#. Also covers deterministic tests (test layers, frame and physics stepping instead of sleeps, headless limits, seeded randomness and fuzzing), golden state tests with reviewed updates, performance budget tests, orphan and leak checks, and multiplayer tests with server and client in one process"
---

# Godot Testing

Goal: write tests for a Godot 4.3+ project test-first, with GUT (Godot Unit Testing) or gdUnit4, that give the same result on every run, and prove with a headless run that they ran and passed.

## Done when

- The new test was seen failing for the right reason (missing class or wrong behavior, not a syntax error), then passing
- The full suite ran headless: exit code 0, and the log shows the test count you expect and no script error. Exit 0 alone is not proof (see Running Tests)
- Your report gives the command you ran and the counts (tests, passing, failing)

**Blocked** (the suite cannot run, for example because no framework release supports the project's Godot version, or a test is still red after 3 fix attempts): stop. Do not weaken, skip or delete the test. Report the exact command and the failing log line to whoever gave you the task: ask once, with your recommendation. With nobody to ask, record the question in your result and continue with the rest.

> **Related skills:** **godot-code-review** for review checklists, **godot-dependency-injection** for test-friendly architecture, **godot-export-pipeline** for CI/CD test automation.

## Framework Selection

First look in `addons/` and `tests/`. If the project already has a framework (`addons/gut/` or `addons/gdUnit4/`), use it; never install a second one. Choose with this table only for a project with no tests.

| Feature               | GUT                              | gdUnit4                           |
|-----------------------|----------------------------------|-----------------------------------|
| Language              | GDScript-first, limited C#       | GDScript + C# (first-class)       |
| Install               | AssetLib or git submodule        | AssetLib or git submodule         |
| Editor integration    | Built-in GUT panel               | Built-in inspector + panel        |
| Mocking               | `double()` / `stub()` API        | `mock()` / `spy()` API            |
| Scene testing         | `add_child_autofree()`           | `auto_free()` + scene runner      |
| CI support            | `gut_cmdln.gd` CLI script        | `bin/GdUnitCmdTool.gd` CLI script |
| C# support            | Minimal (GDScript wrappers only) | Native C# assertions + lifecycle  |
| Maturity              | Established (Godot 3 + 4)        | Godot 4 focused, actively updated |
| Best for              | Pure GDScript projects           | Mixed GDScript/C# or C#-only      |

**Rule of thumb:** Use GUT for GDScript-only projects. Use gdUnit4 for C# projects or when you need first-class C# support and scene runner utilities.

Install the addon release that names the project's Godot version in its README or release notes. Install steps, lifecycle hooks and the full API of each framework: [gut-reference.md](gut-reference.md), [gdunit4-reference.md](gdunit4-reference.md). Read the one for your framework before the first test.

---

## TDD Workflow: RED-GREEN-REFACTOR

Write one failing test (RED), write the minimal code to pass it (GREEN), refactor with the tests still green (REFACTOR), then repeat. A test never seen failing can pass trivially. New behavior found while refactoring gets its own failing test first.

> See [references/tdd-workflow.md](references/tdd-workflow.md) for a worked GDScript + C# example walking through all three steps on a HealthComponent.

---

## Test Directory Structure

```
res://
├── .gutconfig.json                       # GUT configuration (optional; GUT's default path)
├── src/
│   └── components/
│       ├── health_component.gd
│       └── HealthComponent.cs
└── tests/
    ├── unit/
    │   ├── test_health_component.gd      # GUT: test_ prefix required
    │   └── HealthComponentTest.cs        # gdUnit4 C#: [TestSuite] attribute
    └── integration/
        ├── test_player_scene.gd
        └── PlayerSceneTest.cs
```

### Naming conventions

| Framework | GDScript file       | C# file              | Test method prefix/attribute |
|-----------|---------------------|----------------------|------------------------------|
| GUT       | `test_*.gd`         | N/A                  | `func test_*()`              |
| gdUnit4   | `test_*.gd`         | `*Test.cs`           | `func test_*()` / `[TestCase]` |

---

## Running Tests

`gd` in every command of this skill is a shell function that the skill **godot-build-verify** defines (`references/commands.md`, Common setup). It calls that skill's `scripts/godot-run.sh`, which finds the engine and runs it headless with a private `HOME`. Load that skill first. Without it, read `gd` as `godot --headless --path <project>`.

A runner can exit 0 without running a test (a test script that does not parse, or no test found). So every run has 2 steps:

1. Run the suite.
   - GUT: `gd -s addons/gut/gut_cmdln.gd -gdir=res://tests -ginclude_subdirs -gexit` (without `-gexit` it does not quit)
   - gdUnit4, GDScript suites: `gd -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://tests --ignoreHeadlessMode`
   - gdUnit4, C# suites: `dotnet test --settings .runsettings` (the gdUnit4Net adapter; `GdUnitCmdTool.gd` runs no C# test)
2. Check: the exit code is 0, and the log shows the test count you expect and no `SCRIPT ERROR`, `Parse Error` or `Nothing was run`.

Add or change a CI workflow only when the task asks for CI.

> See [references/running-tests.md](references/running-tests.md) for every invocation, the exit codes per runner with the versions they were measured on, the `.runsettings` file, and a GitHub Actions workflow to copy.
>
> With no editor (an agent in a terminal, or a CI host), install GUT, write `.gutconfig.json` and run the suite with a script that does the log check: [references/headless-gut.md](references/headless-gut.md).

---

## Testing Patterns

Four common patterns: **scenes with nodes** (add the node with the autofree helper in `before_each`; the framework frees it), **signal testing** (assert that emitting works and connect-then-emit fires), **mocking/doubling** (GDScript gdUnit4 `mock()`, which gdUnit4Net 5.0.0 lacks, or hand-rolled fakes via `@export` injection), **async** (wait for a signal with a timeout, or for a bounded number of frames; never for a fixed number of seconds).

> See [references/testing-patterns.md](references/testing-patterns.md) for full code on each pattern (GDScript + C# where applicable).

---

## Common Assertions

### GUT assertions

| Assertion | Description |
|---|---|
| `assert_eq(actual, expected)` | Equality |
| `assert_ne(actual, expected)` | Not equal |
| `assert_true(value)` | Is truthy |
| `assert_false(value)` | Is falsy |
| `assert_null(value)` | Is null |
| `assert_not_null(value)` | Is not null |
| `assert_gt(actual, expected)` | Greater than |
| `assert_lt(actual, expected)` | Less than |
| `assert_gte(actual, expected)` | Greater than or equal |
| `assert_lte(actual, expected)` | Less than or equal |
| `assert_has(collection, item)` | Collection contains item |
| `assert_does_not_have(collection, item)` | Collection does not contain item |
| `assert_string_contains(str, sub)` | String contains substring |
| `assert_almost_eq(actual, expected, margin)` | Float equality within margin |
| `assert_signal_emitted(obj, signal_name)` | Signal was emitted |
| `assert_signal_not_emitted(obj, signal_name)` | Signal was not emitted |

### gdUnit4 assertions (GDScript + C#)

| GDScript | C# | Description |
|---|---|---|
| `assert_that(val).is_equal(exp)` | `AssertThat(val).IsEqual(exp)` | Equality |
| `assert_that(val).is_not_equal(exp)` | `AssertThat(val).IsNotEqual(exp)` | Not equal |
| `assert_that(val).is_true()` | `AssertThat(val).IsTrue()` | Is true |
| `assert_that(val).is_false()` | `AssertThat(val).IsFalse()` | Is false |
| `assert_that(val).is_null()` | `AssertThat(val).IsNull()` | Is null |
| `assert_that(val).is_not_null()` | `AssertThat(val).IsNotNull()` | Is not null |
| `assert_that(val).is_greater(exp)` | `AssertThat(val).IsGreater(exp)` | Greater than |
| `assert_that(val).is_less(exp)` | `AssertThat(val).IsLess(exp)` | Less than |
| `assert_that(val).is_between(min, max)` | `AssertThat(val).IsBetween(min, max)` | In range (inclusive) |
| `assert_that(arr).contains([a, b])` | `AssertThat(arr).Contains(a, b)` | Array contains elements |
| `assert_that(str).contains("sub")` | `AssertThat(str).Contains("sub")` | String contains substring |
| `assert_that(val).is_approximately(exp, margin)` | `AssertThat(val).IsEqualApprox(exp, margin)` | Float within margin |
| `assert_signal(mon).is_emitted("name")` | `AssertSignal(obj).IsEmitted("name")` | Signal emitted |

---

## What NOT to Test

Avoid testing things that add noise without catching real bugs:

- **Godot engine internals** - do not assert that `Node.add_child()` works or that `@export` variables show up in the editor
- **Private implementation details** - test behavior through the public API; if a refactor breaks a test that covers only private state, the test is wrong
- **Visual/rendering output** - pixel-level rendering results are brittle; test the data driving the visuals instead
- **Timing-sensitive floats without margins** - use `assert_almost_eq` / `IsEqualApprox` for physics values
- **One-liners that wrap a built-in** - a property getter that just returns a field needs no test
- **Every possible invalid input** - test the documented contract, not every imaginable misuse

---

## Checklist

Rules for each test. The finish conditions are in "Done when".

- [ ] Each test file matches the naming convention for the chosen framework (`test_*.gd` / `*Test.cs`)
- [ ] Tests extend the correct base class (`GutTest` / `GdUnitTestSuite`; a C# suite has `[TestSuite]` and no base class)
- [ ] Nodes added to the scene tree use `add_child_autofree` or `auto_free` - never manual `queue_free()`
- [ ] Signals are watched before the action that triggers them
- [ ] Mocks/doubles are used for external dependencies, not for the unit under test
- [ ] Each test covers exactly one behavior (one logical assertion per test)
- [ ] Only when the task asks for CI: the workflow runs the tests headless on every push and PR, and checks the log as well as the exit code
- [ ] Async tests wait for a signal with a timeout or for a bounded number of frames, never for a fixed number of seconds
- [ ] Tests pass before merging (RED is only acceptable while actively implementing)

## More references

- [references/deterministic-tests.md](references/deterministic-tests.md): read it when a test is flaky or slow, or touches time, physics or randomness (test layers, frame stepping, headless limits, seeding, fuzzing)
- [references/golden-state-tests.md](references/golden-state-tests.md): read it when a save format or generator output must not change by accident (golden JSON files and how to update them)
- [references/budgets-leaks-and-network-tests.md](references/budgets-leaks-and-network-tests.md): read it when a test must guard speed, leaks or netcode (performance budgets, orphan checks, multiplayer tests in one process)
