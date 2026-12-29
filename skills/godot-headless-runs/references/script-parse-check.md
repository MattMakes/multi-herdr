# Script: parse_check.gd

Usage: `godot --headless --path <project> -s <absolute path>/parse_check.gd -- --skip=captures,exports`

The project parse check loads every `.gd`, `.tscn` and `.tres` file under `res://`. It prints 1 `PARSE_CHECK FAIL <path>` line for each file that fails to load and for each script that cannot instantiate. The last line is `PARSE_CHECK checked=<n> failed=<n>`, and the exit code is 1 on a failure. It skips folders that start with `.`, folders that hold a `.gdignore` file, and the folder names in `--skip`. Run the import first. Use it instead of `--check-only`, which has no autoloads and can exit 0 on a parse error.

`scripts/godot-preflight.sh <project folder> <log folder>` runs the import and then this check, each through `godot-run.sh`. It writes `import.log` and `parse.log`, and stops after a failed import.

Read the engine error lines above the `PARSE_CHECK FAIL` lines for the cause. The script skips its own file, because an uncached load of the running script breaks its bytecode.

To use it in a project, copy `scripts/parse_check.gd` of this skill. Check the copy in a temporary folder with a `project.godot` that holds `config_version=5`: it prints `PARSE_CHECK checked=0 failed=0`.
