# Artifacts to build

Read this when a project starts headless tool work and has none of these files yet.

- A SceneTree tool template: root lookups, run-time `load()`, a quit watchdog, a done line.
  [script-tool-template.md](script-tool-template.md) is a start.
- A project parse check: loads every `.gd`, `.tscn` and `.tres`; prints
  `checked=N failed=M`; exits 1 on a failure. Copy `scripts/parse_check.gd` ([usage](script-parse-check.md)).
- A run wrapper: hard alarm, log file, error-line scan, a required summary line.
  Copy `scripts/godot-run.sh` ([usage](script-godot-run.md)).
- A process lister that marks your own Godot processes by path.
  Copy `scripts/godot-procs.sh` ([usage](script-godot-procs.md)). Each
  usage page ends with a check of the copy.
- A run-mode helper in the game: script mode, test mode, worktree path, and the tool save and
  settings paths from 1 environment variable.
- A test path helper: a per-process scratch folder and save, deleted at exit.
- A save-hash check: hash the player's save before and after a batch.
- A list of invalid-run markers that every sweep shares. Use the same list as `godot-run.sh`:
  `SCRIPT ERROR`, `Parse Error`, `Identifier not found`, `Could not find type`,
  `Failed to load script` and `No loader found`.
- A task runner file (`justfile` or `Makefile`) plus a preflight script.
- A checklist for new worktrees: import, parse check, baseline tests, `.uid` files.
