# One hook runner with thin harness adapters

A teammate, a base, a workflow and a phase can declare hooks in the key
`hooks`. 1 runner in horch executes them for every harness: `run_event` in
`crates/horch-core/src/hooks/mod.rs`. A harness with native hooks gets 1
command, `horch hook run --spec <file> --event <event>`, and an adapter in
`hooks/adapter/` translates only its JSON input and its answer. horch does not
translate a hook into the config of each harness, because the harnesses differ
in events, in matchers and in the meaning of an exit code, and because the
ledger events have no harness at all.

The launch writes the levels base and teammate to
`<data root>/hooks/<record id>/spec.json`. A claim writes the levels workflow
and phase to `task.json` in the same folder. The runner keeps the 4 levels
apart and merges them at each event, so that a phase can skip a hook of the
base and so that telemetry can name the level of each hook.

A hook ends in 1 of 3 ways. Exit 0 passes, and the output is information. Exit
2 is a finding, and `on_fail` decides if it blocks or warns. Any other exit, a
signal, a missing program or the time limit is a broken hook. A broken hook
never blocks: the action goes on, the message names the cause, and telemetry
records `error`.

## Consequences

- The hooks run in order. The first hook that blocks ends the event, and the
  later hooks do not start.
- The hooks of 1 native event have 10 s together. At a limit, horch kills the
  process group of the hook, also the children that outlive it.
- `run` is a list of words, and no shell reads it. The tool command and the
  paths are only in the JSON on stdin. They are never in the arguments, in the
  environment or in telemetry.
- In `match`, `*` matches any text, also a `/`, and `?` matches 1 character.
  The rule is the same for `command` and for `path`.
- The base `fleet-worker` has `keep-landed-work`, `rust-format` and
  `check-ran-tests`. It does not have `turn-gate`: that hook also refuses a stop
  that does no harm, and it cannot tell a proven claim from an unproven one. A
  teammate gets it with the line `turn_end: [{use: turn-gate}]` in its `hooks`.
- The launch installs a native event only for the hooks of the base and the
  teammate, because the task is not known yet. So a workflow or a phase that
  names `turn-gate` has an effect only in a pane whose teammate has a `turn_end`
  hook. `horch workflow check` refuses such a hook when a teammate of the phase
  has none (rule V20). At a claim in such a pane, horch prints a `NOTE` with the
  hook, and telemetry records `unsupported`.
- After 1 refused stop, only `turn-gate` starts at the next `turn_end`, and it
  cannot block. So a turn always ends.
- A pane with a sandbox or with `horch_access: report` runs only built-in
  hooks. A `run` hook of a Codex pane starts in `codex sandbox`. An Antigravity
  pane with `permission_mode: auto` runs a `run` hook only at a ledger event.
  The native hook process of each of these harnesses is outside the sandbox.
- A resume writes `spec.json` again and deletes `task.json`. The runner ignores
  a `task.json` with another worker id. So a pane never runs a hook of an
  earlier task.
- The runner reads `<config root>/hooks.yaml` at each event, so
  `horch hook off` acts on a live pane. A file that does not parse turns
  nothing off. `horch hook off` and `on` refuse such a file and do not change
  it. Both refuse a worker pane.
- `horch hook run` always exits 0 and starts no watchdog. It is the only command
  that a report pane runs itself and does not send to the socket of its parent.
- `<state root>/telemetry/hook-runs-YYYY-MM.jsonl` gets 1 line for each hook,
  also for one that is off or not supported. horch keeps 400 days.
- The hooks stop mistakes. They are not a security border: a worker with no
  sandbox can change its own spec file.
- Nothing removes the folder of a closed pane under `<data root>/hooks/`.
