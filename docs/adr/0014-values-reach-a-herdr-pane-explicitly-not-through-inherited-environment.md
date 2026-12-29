# Values reach a herdr pane explicitly, never through the environment

A herdr pane is a fresh shell started by the herdr server. It carries the
environment and the user profile of the server (the operator's), not the
environment of the process that spawned it. So every value that a pane
needs from the spawner travels explicitly: on the pane command line, in
the worker's brief (`crates/horch-core/src/messaging/brief.rs`), or as an
argument. Without that, the worker silently falls back to defaults. For
example, `HORCH_CLAUDE_BIN=claude horch fleet` would have no effect on the
workers it spawns, and a worker would read the compiled-in roster and
ignore local edits.

The same rule holds 1 level down, for the shell tool of an agent CLI. A
harness can strip the environment of the commands that its agent runs: an
operator's codex config with `shell_environment_policy.inherit = "core"`
removed `HORCH_*` and `HERDR_*`, and `horch tell`, `note` and `done` failed
with `HORCH_RECORD_ID is unset`. A codex launch therefore passes the fleet
variables as `shell_environment_policy.set` pairs, which `inherit` does not
filter.

## Consequences

- The pane command line carries the state folder and the skill store
  (`HORCH_STATE_DIR`, `HORCH_DATA_DIR`), because the worker needs them to
  find its brief. The state folder is the effective one, whichever of the
  flag, the environment or the default chose it.
- The brief carries the rest: the binary overrides (`HORCH_*_BIN`), the
  folder the roster was read from, and an explicit ledger path. The ledger
  that the record lives in must be the one that the pane writes.
- A worker applies the project, the ledger and the binary overrides of
  its brief before any step that can fail. A startup failure is then
  recorded in the spawner's ledger, and the pane closes through the
  spawner's herdr.
- A project directory travels as the working directory, not as a
  variable, so the agent and a relative roster path both see it.
- A pane command calls `env` by absolute path, because the PATH of a pane
  is not the PATH of this process, and it uses only the `env` options that
  BSD, GNU and busybox all take.
- The compaction base of a teammate (`compact_at`) is roster front matter
  only, with no environment variable, for the same reason.
- The codex pairs are built from the variables that `horch tell`, `note`
  and `done` read in the agent's shell
  (`crates/horch-core/src/harness/codex.rs`). A name that is not a plain
  variable name is skipped.
