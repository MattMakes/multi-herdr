# Running Tests

Reference for `skills/godot-testing/SKILL.md`: GUT CLI, gdUnit4 CLI, GitHub Actions CI workflow.

> ← Back to [SKILL.md](../SKILL.md)

---
## Running Tests

A runner can exit 0 without running a test. Always confirm the test count
and the absence of script errors in the log, not only the exit code.

The commands and exit codes below are measured facts, each with its version.
For another Godot version, install the addon release whose README or release
notes name that version, then check the flags and exit codes against that
release's own help text and a run with one test that fails on purpose.

`gd` is defined in [SKILL.md](../SKILL.md), "Running Tests".

### GUT CLI

Measured with GUT 9.7.1 on Godot 4.7.2.

```bash
# Run all tests in res://tests and its subdirectories, then quit
gd -s addons/gut/gut_cmdln.gd -gdir=res://tests -ginclude_subdirs -gexit

# Run a specific directory
gd -s addons/gut/gut_cmdln.gd -gdir=res://tests/unit -gexit

# Run a specific file
gd -s addons/gut/gut_cmdln.gd -gtest=res://tests/unit/test_health_component.gd -gexit

# Verbose output with a JUnit XML report
gd -s addons/gut/gut_cmdln.gd -gdir=res://tests -gexit -glog=3 -gjunit_xml_file=res://test_results/gut.xml
```

- Without `-gexit`, GUT does not quit.
- Exit 0 when all tests pass, exit 1 when a test fails.
- Exit 0 when a test script does not parse: GUT prints
  `SCRIPT ERROR: Parse Error`, skips the script and still reports
  `All tests passed!` for the others. Exit 0 also when no test is found
  (`[GUT ERROR]:  Nothing was run.`). So the exit code alone does not
  prove the tests ran: grep the log for `SCRIPT ERROR` and
  `Nothing was run` too.

### gdUnit4 CLI

Measured with gdUnit4 6.2.1 on Godot 4.7.2. The runner is `addons/gdUnit4/bin/GdUnitCmdTool.gd`; `-a` takes a
directory or a test-suite file.

```bash
# Run all tests
gd -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://tests --ignoreHeadlessMode

# Run a specific directory
gd -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://tests/unit --ignoreHeadlessMode

# Run a specific test file
gd -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://tests/unit/test_health_component.gd --ignoreHeadlessMode

# Run every test after a failure (the default stops at the first failure), with reports
gd -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://tests --ignoreHeadlessMode -c -rd res://reports
```

| Result | Exit |
|---|---|
| all tests pass | 0 |
| no test found | 0 |
| a test fails | 100 |
| tests pass but leave orphan nodes | 101 |
| `--ignoreHeadlessMode` missing under `--headless` | 103 |
| a test script does not parse | 105 |

- Older notes give 0/1/2 or 0/1 for gdUnit4; 6.2.1 does not use those
  codes. Treat any non-zero exit as a failed run, and 101 as a leak to fix.
- `-rd` needs a `res://` path. An absolute path creates folders inside the
  project. Without `-rd`, reports go to `res://reports/`: add it to
  `.gitignore`.
- An exit of 0 with no tests found is not a pass: check the log for the
  test count.
- gdUnit4 `-c` and GUT `-gjunit_xml_file` come from the addon help text and
  were not run here: check them on the project before you rely on them.

### gdUnit4Net for C# suites

C# test suites run through the gdUnit4Net `dotnet test` adapter, not through
`GdUnitCmdTool.gd`. Measured on 2026-10-07 with `gdUnit4.api` 5.0.0 and
`gdUnit4.test.adapter` 3.0.0 on Godot .NET 4.7.2: a passing test exits 0, a
failing test exits 1.

1. Pin the 2 package versions and set `GODOT_BIN` in a `.runsettings` file. A
   test that needs the engine carries `[RequireGodotRuntime]`.
2. Run `dotnet test --settings .runsettings`. Check: the summary shows the
   test count you expect.
3. If the test host stops because the only .NET runtime is newer than the
   test target (for example .NET 10 with `net8.0`), set
   `DOTNET_ROLL_FORWARD=Major` for `dotnet test` (measured on .NET 10.0.101).
4. If the run ends with `Rebuild Godot Project ends with exit code: 137`, the
   adapter stopped its rebuild of the project at `CompileProcessTimeout`. On a
   slow or busy host add
   `<GdUnit4><CompileProcessTimeout>300000</CompileProcessTimeout></GdUnit4>`
   (milliseconds) to `.runsettings`.

gdUnit4Net 5.0.0 states no Godot 4.7 support (README: 4.3.0 to 4.4.1) and
names GodotSharp 4.4.0; the runs above passed all the same. Read the README
of the release you pin against the project's Godot version. If it names no
support and the run fails after these steps, the run is blocked: report it as
SKILL.md, "Done when", says.

### GitHub Actions CI

Add this only when the task asks for CI. Keep the job of the framework the
project uses.

```yaml
# .github/workflows/tests.yml
name: Tests

on:
  push:
    branches: [main, develop]
  pull_request:
    branches: [main]

jobs:
  test-gut:
    name: GUT Tests
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Install Godot
        uses: chickensoft-games/setup-godot@v2
        with:
          version: 4.7.2  # GUT 9.7.1 is the release for Godot 4.7.x; gdUnit4 6.2.1 is for 4.5 or later
          use-dotnet: false

      - name: Import project
        run: godot --headless --import 2>&1 | tail -5

      - name: Run GUT tests
        # GUT exits 0 when a test script does not parse; fail on the log too.
        # No pipe and no PIPESTATUS (bash only, empty in zsh); `if` because
        # `! grep` does not stop a `-e` shell.
        run: |
          code=0
          godot --headless -s addons/gut/gut_cmdln.gd -gdir=res://tests -ginclude_subdirs -gexit -glog=2 -gdisable_colors > gut.log 2>&1 || code=$?
          cat gut.log
          if grep -E 'SCRIPT ERROR|Parse Error|Nothing was run' gut.log; then exit 1; fi
          test "$code" -eq 0

  test-gdunit4:
    name: gdUnit4 Tests (GDScript suites, then C# suites)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Install Godot with .NET
        uses: chickensoft-games/setup-godot@v2
        with:
          version: 4.7.2  # GUT 9.7.1 is the release for Godot 4.7.x; gdUnit4 6.2.1 is for 4.5 or later
          use-dotnet: true  # GDScript-only project: false, and drop the NuGet and C# steps

      - name: Restore NuGet packages
        run: dotnet restore

      - name: Import project
        run: godot --headless --import 2>&1 | tail -5

      - name: Run gdUnit4 tests
        # Exit 0 pass, 100 fail, 101 orphans, 103 headless refusal, 105 broken script.
        # gdUnit4 also exits 0 when no test is found, so fail on that log line too
        # (text as printed by gdUnit4 6.2.1; check it against your release).
        run: |
          code=0
          godot --headless -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://tests --ignoreHeadlessMode -c -rd res://reports > gdunit.log 2>&1 || code=$?
          cat gdunit.log
          if grep -E 'No test cases found' gdunit.log; then exit 1; fi
          test "$code" -eq 0

      - name: Run C# suites (gdUnit4Net)
        # GdUnitCmdTool.gd runs no C# test. This step was not measured in CI:
        # .runsettings must set GODOT_BIN to the Godot binary of the runner.
        run: dotnet test --settings .runsettings

      - name: Upload test report
        if: always()
        uses: actions/upload-artifact@v4
        with:
          name: test-report
          path: reports/
```

---

