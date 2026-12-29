# The sweep removes state only when its owner is provably gone

horch writes state per workspace and per launch, and the process that owns
it usually dies by signal, so no `Drop` removes it (#140). The sweep in
`crates/horch-core/src/sweep.rs` is 1 pass that finds the state whose owner
is provably gone and removes it. Anything that it cannot prove stale stays.

Each kind of state has its own proof: Herdr answers without the workspace
or the pane, the record of a skill bundle or a Codex home is terminal, no
relay answers a ping on a socket, the pid of a temp file is dead, no
pending mail names a spool. `sweep.rs` holds the list.

## Consequences

- A Herdr that does not answer leaves all state alone. The sweep removes
  nothing unless at least 1 pane host answered its workspace list, because
  without an answer no owner can be proven gone.
- A ledger or a record that horch cannot read proves nothing. The sweep then
  keeps everything whose proof is in a record and prints the reason. Mail that
  it cannot read counts as pending.
- A record that only an old JSON session file holds counts as ended when its
  pane is closed or its launch was abandoned.
- A skill bundle that no record names stays: its owner is unknown.
- State younger than the settle period (1 hour) stays, because its owner
  may still be starting while the sweep reads.
- The sweep runs at `horch fleet` and `horch spawn`, at most once an hour. It writes its stamp
  file before it sweeps, so 2 spawns that start at once do not both sweep.
  `horch doctor` counts what the sweep would remove, and
  `horch doctor --clean` removes it.
- The registries in the temp folder belong to the default state root only.
  A moved state root (a test, a second install) does not judge or delete
  them.
