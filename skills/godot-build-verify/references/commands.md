# Godot commands (4.7)

Every line below was run on Godot 4.7.2.stable.official (macOS, 2026-10-04).
Run them from the project root, the directory that holds `project.godot`.
Quote paths: project paths often contain spaces.

## Find the engine

```bash
RUN="<skill dir>/scripts/godot-run.sh"   # finds the engine; see "Common setup"
set -o pipefail
have="$(bash "$RUN" --version | tail -1 | cut -d. -f1-2)" || { echo "NO_ENGINE"; exit 2; }
want="$(grep '^config/features=' project.godot | grep -oE '"[0-9]+\.[0-9]+"' | head -1 | tr -d '"')"
echo "have=$have want=${want:-none}"
if [ -n "$want" ] && [ "$(printf '%s\n%s\n' "$want" "$have" | sort -t. -k1,1n -k2,2n | tail -1)" != "$have" ]; then
  echo "REFUSE: project wants Godot $want, engine is $have"; exit 3
fi
```

- The engine lookup is `find_engine` in `scripts/godot-run.sh`, and nowhere
  else. Do not copy it into a script of your own.
- Exit 2: no engine. `godot-run.sh` prints each place it tried. Send
  `QUESTION:` with that line. Do not search the disk.
- Exit 3: the project is newer than the engine. Report `BLOCKED:`.
- `--version` prints `4.7.2.stable.official.ed1daf0bf`; the script compares
  major.minor only.
- A C# project needs the .NET build to run C# (proof: headless-run,
  `docs/live-checks/godot-csharp.md`). `godot-run.sh` uses only that engine in
  a C# project, and exits 2 without it. Measured: the standard
  build prints `No loader found for resource: res://Player.cs` for a scene
  with a C# script, and exits 0.

## Common setup

Every Godot call goes through `scripts/godot-run.sh` of this skill. Set
`RUN` to its absolute path (the `scripts/` directory next to `SKILL.md`), and
start it with `bash`: a skill bundle can drop the file's execute bit.

```bash
RUN="<skill dir>/scripts/godot-run.sh"
GH="$PWD/.godot/horch-home"
LOGS="$GH/logs"
mkdir -p "$LOGS"
gd() { bash "$RUN" --path "$PWD" "$@"; }
```

What `godot-run.sh <godot arguments...>` does, in order:

1. Exits 2 when `./project.godot` does not exist. Run it from the project root.
2. Finds the engine as in "Find the engine" above (function `find_engine`).
   Exits 2 when none runs.
3. Exports `HOME="$GH"`, and `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and
   `XDG_CACHE_HOME` under `$GH/xdg/`, and creates the directories.
4. Only when `CODEX_SANDBOX` is set on macOS: writes `override.cfg` (below) when
   the project has none, and sets
   `network/tls/editor_tls_certificates = "/etc/ssl/cert.pem"` in
   `$GH/Library/Application Support/Godot/editor_settings-<M.m>.tres`. Every
   other line of that file stays. An `override.cfg` that exists without
   `tls/certificate_bundle_override` is not edited: the script exits 2.
5. Adds `--headless` when the arguments do not have it.
6. Runs the engine. Its output goes to the terminal and to
   `$GH/logs/godot-run-<UTC stamp>-<pid>.log`.
7. Scans that log for the sandbox lines E1 to E9 of
   `docs/live-checks/godot-codex.md`: `Condition "ret != noErr" is true`, or a
   user-directory `ERROR:` line that names a path outside the project. On 1 or
   more, it prints `godot-run: SANDBOX: <n> line(s); log: <path>` and exits 3. <!-- xref-check: allow godot-run -->
8. Otherwise, exits with the engine's exit code.

| exit | meaning |
|---|---|
| engine's code | the command ran; read the output, Godot exits 0 after most failures |
| 2 | no `project.godot`, no engine, or an `override.cfg` without the TLS key |
| 3 | a sandbox line: report `BLOCKED:` with the log path |

The `override.cfg` that a Codex pane gets:

```ini
; horch godot-run.sh: Codex sandbox TLS override. See docs/live-checks/godot-codex.md.
[network]

tls/certificate_bundle_override="/etc/ssl/cert.pem"
```

Do not commit it. Measured on 2026-10-07 (Godot 4.7.2, macOS): with
`CODEX_SANDBOX=seatbelt`, `--version`, `--import` and the parse check through
the script exited 0 with 0 `ERROR:` lines, and Godot kept the editor setting
when it rewrote the settings file on import.

Measured on macOS: Godot ignores `XDG_DATA_HOME`, `XDG_CONFIG_HOME` and
`XDG_CACHE_HOME`, and writes under `$HOME/Library/Application Support/Godot/`
(`editor_settings-4.7.tres`, `app_userdata/<project name>/`) and
`$HOME/Library/Caches/Godot/`. With `HOME="$GH"`, nothing is written to the
real user directory. Export templates live under the real `HOME`; an export
run (not covered here) needs them.

### Linux

The script sets the 3 XDG variables on every system. Measured on Linux (Godot 4.7.2.stable.official, aarch64, Debian bookworm
container, 2026-10-06; `docs/live-checks/linux.md`): Godot reads
`XDG_DATA_HOME`, `XDG_CONFIG_HOME` and `XDG_CACHE_HOME`, and `HOME` stays
empty. Set all 3 under one directory:

```bash
GH="$PWD/.godot/horch-home"
LOGS="$GH/logs"
mkdir -p "$LOGS" "$GH/xdg/data" "$GH/xdg/config" "$GH/xdg/cache"
# what godot-run.sh does for you:
HOME="$GH" XDG_DATA_HOME="$GH/xdg/data" XDG_CONFIG_HOME="$GH/xdg/config" \
  XDG_CACHE_HOME="$GH/xdg/cache" "$GODOT" --headless --path "$PWD" "$@"
```

Under the 3 directories, the run wrote only these files, and nothing under
`HOME` or elsewhere:

| directory | file |
|---|---|
| `XDG_CONFIG_HOME` | `godot/editor_settings-4.7.tres` |
| `XDG_DATA_HOME` | `godot/app_userdata/<project name>/` (`probe.txt`, `logs/godot.log`) |
| `XDG_CACHE_HOME` | `godot/editor_doc_cache-4.7.res` |

`OS.get_user_data_dir()` returned `$XDG_DATA_HOME/godot/app_userdata/<project
name>`. The Linux run covered `--headless --version`, `--headless --import` and
1 `--headless --script`. The Import, Parse check, Tests and Smoke run commands
below were not run on Linux. The engine search above checks `godot` on `PATH`
and `GODOT_PATH`; the Linux run used the official
`Godot_v4.7.2-stable_linux.arm64.zip` from the `4.7.2-stable` release.

## Import

```bash
gd --import > "$LOGS/import.log" 2>&1; echo "import exit=$?"
```

- Exit 0 on success. A fresh 3-file project imports in about 2 s; a large
  project takes minutes: run it in the background and poll the log.
- Creates `.godot/` and a `<script>.gd.uid` sidecar next to each script that
  has none.
- It does not add a `uid=` to a `.tscn` header (see `godot-scene-files`).

New project (measured on 4.7.2, 2026-10-07): when `run/main_scene` names a
scene that the build script has not made yet, the first import prints these 2
lines and exits 0:

```text
ERROR: Cannot open file 'res://scenes/main.tscn'.
ERROR: Failed loading resource: res://scenes/main.tscn.
```

The order for a new project is: import, build the scenes, import again, then
the parse check, scene check, tests and smoke run. Expect those 2 lines in the
first import only. The second import printed 0 `ERROR:` lines.

## Parse check

```bash
# write references/parse-check.md's script to "$GH/parse_check.gd" first
gd -s "$GH/parse_check.gd" > "$LOGS/parse.log" 2>&1; echo "parse exit=$?"
gd -s "$GH/parse_check.gd" -- --skip=addons > "$LOGS/parse.log" 2>&1   # skip folders by name
```

Exit 1 with `PARSE_CHECK FAIL <path>` lines; exit 0 with
`PARSE_CHECK checked=<n> failed=0`.

Do not use `--check-only`. Measured: `gd --check-only --script res://bad.gd`
prints `SCRIPT ERROR: Parse Error: ...` and exits 0.

## C# build

```bash
dotnet build > "$LOGS/dotnet.log" 2>&1; echo "dotnet exit=$?"
```

- Exit 0 with `Build succeeded.` and `0 Error(s)`. Exit 1 on a compile error,
  with lines `Player.cs(7,18): error CS0103: ...`.
- The `.csproj` names `Sdk="Godot.NET.Sdk/4.7.2"`; the first build downloads it
  from NuGet (network needed). The output is `.godot/mono/temp/bin/Debug/`.
- Measured with .NET SDK 10.0.101 and `<TargetFramework>net8.0</TargetFramework>`.

## Tests

GUT 9.7.1 (the release for Godot 4.7.x):

```bash
gd -s res://addons/gut/gut_cmdln.gd -gdir=res://test -ginclude_subdirs -gexit -gdisable_colors > "$LOGS/gut.log" 2>&1; echo "gut exit=$?"
```

| result | exit | output |
|---|---|---|
| all pass | 0 | `---- All tests passed! ----` |
| a test fails | 1 | `[Failed]:` lines, `---- 1 failing tests ----` |
| no test found | 0 | `[GUT ERROR]:  Nothing was run.` |
| a test script does not parse | 0 | `SCRIPT ERROR: Parse Error`; the script is skipped and the others still report `All tests passed!` |

Without `-gexit`, GUT does not quit. Read the `Totals` block for counts.

gdUnit4 6.2.1 (supports Godot 4.5 to 4.7.1 by its README; run on 4.7.2):

```bash
gd -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a res://test --ignoreHeadlessMode -rd res://.godot/horch-home/gdunit-reports > "$LOGS/gdunit.log" 2>&1; echo "gdunit exit=$?"
```

| result | exit | output |
|---|---|---|
| all pass | 0 | `Overall Summary: N test cases \| 0 errors \| 0 failures` |
| a test fails | 100 | `Exit code: 100` |
| tests pass but leave orphan nodes | 101 | `Exit code: 101`, `orphans` count above 0 |
| `--ignoreHeadlessMode` missing | 103 | `Abnormal exit with 103` |
| a test script does not parse | 105 | `Abnormal exit with 105` |
| no test found | 0 | `No test cases found, abort test run!` |

Older notes give 0/1/2 for gdUnit4; 6.2.1 does not use those codes. Treat 101
as a failure to fix (free the node, or `auto_free()` it), not as a pass.
`-a` takes a directory or a test script; repeat it for more paths. Without
`-rd`, gdUnit4 writes `reports/` into the project root: never commit that.
Give `-rd` a `res://` path. Measured: an absolute path such as `/Users/me/x`
is joined to the project root and creates `Users/me/x` inside the project.

## Land check

```bash
bash "<skill dir>/scripts/godot-check.sh"   # from the project root; --gut forces GUT
```

It runs SKILL.md steps 4 to 7 in 1 call: the import, `dotnet build` (C#
only), the parse check and GUT (when `.gutconfig.json` or `addons/gut`
exists), and greps their output for `SCRIPT ERROR`, `Parse Error`,
`Failed to load script` and `Nothing was run`. Run it before `DONE:` and
after each fix, then run steps 8 and 9.

It differs from the manual steps in 2 ways:

- It never runs gdUnit4. In a gdUnit4 project, run step 7 by hand.
- Its parse check passes `--skip=addons`, so a broken script under
  `addons/` is not reported. When you edited an addon, run step 5 by hand
  without `--skip`.

| exit | meaning |
|---|---|
| 0 | every step passed |
| 2 | setup error (no `project.godot`, unknown argument, no engine) |
| 3 | a script error, or no test ran |
| other | the exit code of the first failed step |

## Smoke run

```bash
gd --quit-after 120 > "$LOGS/smoke.log" 2>&1; echo "smoke exit=$?"
gd --quit-after 120 --scene res://levels/level_1.tscn > "$LOGS/smoke.log" 2>&1
```

`--quit-after <n>` quits after n main-loop iterations; 120 took about 2 s
headless. Measured: a `_process` that calls a method on `null` prints
`SCRIPT ERROR: Cannot call method 'queue_free' on a null value.` and the run
still exits 0.

## Grep

```bash
grep -n -E 'SCRIPT ERROR|Parse Error|^ERROR:|^WARNING:|PARSE_CHECK FAIL' "$LOGS"/*.log
```

Strings seen on 4.7.2:

| string | meaning |
|---|---|
| `SCRIPT ERROR: Parse Error: <message>` then `at: GDScript::reload (res://x.gd:<line>)` | a script does not parse |
| `ERROR: Failed to load script "res://x.gd" with error "Parse error".` | the same, from the loader |
| `SCRIPT ERROR: <message>` then `at: <function> (res://x.gd:<line>)` | a runtime error |
| `ERROR: Parse Error: Parse error. [Resource file res://x.tscn:<line>]` | a `.tscn` or `.tres` does not parse |
| `ERROR: res://x.tscn:<line> - Parse Error: [ext_resource] referenced non-existent resource at: <path>` | a scene names a missing file; the scene still loads |
| `WARNING: Parent path './X' for node 'Y' has vanished when instantiating` | a node's `parent=` is wrong; the scene still loads |
| `[GUT ERROR]:  Nothing was run.` | GUT found no test |
| `ERROR: No loader found for resource: res://Player.cs (expected type: Script)` | the standard (non-.NET) build met a C# script; the run still exits 0 |

Godot prints colour codes when stdout is a terminal; redirecting to a file, as
above, removes most of them. gdUnit4 colours its log; strip with
`sed 's/\x1b\[[0-9;]*m//g'` before you grep.
