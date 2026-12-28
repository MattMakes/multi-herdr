# Live checks read each tool's result where the tool records it

A live check under `scripts/live/` compares horch with what a harness CLI or
an engine records itself, and it reads the channel where that tool really
reports. Each tool reports in its own way: an exit code that stays 0, a log
that is not stdout, a number that leaves a part out. The checks correct for
the known differences and do not fail on them.

## Consequences

- Blender returns 0 for a `--python` script that raises unless
  `--python-exit-code` is set. The Blender check always passes it, and 1
  step checks that a script that raises on purpose returns that code.
- `unreal.log()` writes at Log verbosity, which reaches the `-abslog` file
  and not `-stdout`. The Unreal check reads its markers and the `LogPython`
  errors in that file.
- Claude Code writes a transcript usage line only after its message
  completes, so the timestamp of the line is seconds older than its arrival
  on disk. Telemetry latency starts when the first usage line is on disk.
  The lag on the Claude side is outside horch and is printed as information.
- Codex's own `tokens used` line leaves out the cached input, while horch's
  context number is the whole last request. The check adds the cached input
  from the rollout back before it compares.
- Rate-limit windows are matched by their length in minutes, never by slot
  name, and a snapshot with at least 1 window passes. Codex 0.160 fills
  only a weekly `primary`, and a rollout may hold no rate limits at all.
- In `claude -p` mode a Bash command with a `$` expansion needs interactive
  approval. The env-merge check asks the model to run `printenv VAR`, not
  `echo "$VAR"`.
- A role's record is the one with the newest `updated_at`, not the last in
  JSON order, because an old record of the same role stays in the ledger.
- Text around a canary is extracted with `perl`, not `grep -o`, which fails
  on the very long JSON lines of transcripts and rollouts.
- The Godot gameplay check scripts (`check.gd` under
  `scripts/godot/tests/fixtures/gameplay/`) await 1 `process_frame` at the
  start of `_initialize`: the root enters the tree only after
  `_initialize` starts, and the `_ready` code of a skill needs nodes inside
  the tree. They count signal callbacks in an Array, because a GDScript
  lambda captures a local int by value and the counter would stay 0.
