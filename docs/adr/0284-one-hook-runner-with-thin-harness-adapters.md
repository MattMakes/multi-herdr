# One hook runner with thin harness adapters

A teammate, a base, a workflow and a phase can declare `hooks`. 1 runner in
horch (`crates/horch-core/src/hooks/`) executes them for every harness. A
harness with native hooks gets the 1 command `horch hook run`, and an adapter
translates only its input and its answer. horch does not translate a hook into
the config of each harness: the harnesses differ in events, in matchers and in
the meaning of an exit code, and the ledger events have no harness at all.

The runner keeps the 4 levels apart and merges them at each event, so that a
phase can skip a hook of the base and telemetry can name the level of a hook.

Exit 0 passes. Exit 2 is a finding, and `on_fail` decides if it blocks or warns.
Any other end is a broken hook, and a broken hook never blocks: the action goes
on, and the message and telemetry name the cause.

The hooks stop mistakes. They are not a security border: a worker with no
sandbox can change its own spec file.

## Consequences

- The first hook that blocks ends the event. The hooks of 1 native event share
  1 time limit, and at a limit horch kills the process group of the hook.
- `run` is a list of words that no shell reads. The tool command and the paths
  are only in the JSON on stdin, never in the arguments, the environment or
  telemetry.
- `*` in `match` matches any text, also a `/`, for a command and for a path.
- The base `fleet-worker` does not have `turn-gate`. That hook also refuses a
  stop that does no harm, and it cannot tell a proven claim from an unproven
  one. A teammate asks for it in its own `hooks`.
- After 1 refused stop, `turn-gate` cannot block the next `turn_end`. So a turn
  always ends.
- The launch installs native events for the base and the teammate only, because
  the task is not known yet. A `turn-gate` of a workflow or a phase has no
  effect in a pane whose teammate has no `turn_end` hook. `horch workflow check`
  refuses it (rule V20), and a claim prints a `NOTE`.
- The native hook process is outside the sandbox. So a pane with a sandbox or
  with `horch_access: report` runs only built-in hooks, a `run` hook of a Codex
  pane starts in `codex sandbox`, and an Antigravity pane with
  `permission_mode: auto` runs a `run` hook only at a ledger event.
- The runner ignores a `task.json` with another worker id, so a pane never runs
  a hook of an earlier task.
- The runner reads `hooks.yaml` at each event, so `horch hook off` acts on a
  live pane. A file that does not parse turns nothing off. A worker pane cannot
  turn a hook off or on.
- `horch hook run` always exits 0 and starts no watchdog. It is the only command
  that a report pane runs itself and does not send to its parent.
- Nothing removes the folder of a closed pane under `<data root>/hooks/`.
