# Agent CLI updates run under a host lock and are never killed

`horch update`, and the step `horch fleet` and `horch orchestration` run
before their first pane starts, update the agent CLIs
(`crates/horch-core/src/harness/update.rs`). Each CLI has its own update
command, and each command finds its own install method (native, Homebrew,
npm), so horch only runs it. The panes themselves keep their auto-update
switched off. Several fleets can start on 1 host, and each one runs this
step. So there is 1 lock per CLI under `<default state root>/update/`,
which lets 1 updater of a CLI run at a time on the host. A second horch
that finds the lock held skips that CLI. An updater that passes its time
limit is not killed: a package manager stopped between the removal of the
old build and the link of the new one leaves no CLI. It is left to finish,
and the fleet start stops waiting for it.

## Consequences

- The update folder does not follow `HORCH_STATE_DIR`: a scratch fleet
  updates the same installed CLIs.
- The fleet step skips a CLI whose last update succeeded within the last
  day.
- The longest time horch waits for 1 updater stays under the age at which a
  lock counts as stale, enforced by a const assert. So a later horch never
  breaks the lock of a horch that still waits.
- A CLI can change under a running fleet: a detached updater, or the
  updater of a later fleet start, replaces it. It is never left half
  installed.
- An updater runs in its own process group with its output in log files,
  not pipes: an updater left running at the timeout must not die of a
  closed pipe when horch exits.
- The updater's running mark is written as soon as it starts. When the
  mark cannot be written, horch stops the updater at once, before it can
  change anything: an unmarked updater that outlives horch would let a
  later horch run a second one beside it.
- A Codex pane can write the state root. So the files of the update folder
  are written without following a link, and a mark is read only when it is
  a regular file, without blocking and bounded in size.
- Every updater waits out the release cooldown first
  ([ADR 0030](0030-agent-cli-updates-wait-out-a-7-day-release-cooldown.md)).
- `cpx` is a proxy that launches `claude` and has no `update` command, so a
  `cpx` launch updates `claude` from `PATH`.
- herdr is not in the default list: `herdr update` can stop the herdr
  server, and that closes every pane. It runs only on the operator's
  request, attached to the operator's terminal and with no time limit,
  because herdr can ask the operator whether to stop its server.
