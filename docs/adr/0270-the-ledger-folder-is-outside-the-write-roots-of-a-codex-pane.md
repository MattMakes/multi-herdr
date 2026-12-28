# The ledger folder is outside the write roots of a Codex pane

The task ledger holds what horch does outside a sandbox: the check commands,
the harness of each worker, the tickets and the session records. So a command
in the sandbox of a Codex pane reads the ledger folder and never writes it. A
write goes through a plain `horch` command, which an execpolicy rule runs
outside the sandbox
([ADR 0142](0142-codex-panes-escape-the-sandbox-only-by-an-exact-execpolicy-prefix.md)).
A script gets no other way in: a socket for scripts would need its own check of
each request, and on Linux the sandbox of Codex refuses every Unix socket.

## Consequences

- `read_only_ledger` in `crates/horch-core/src/harness/codex.rs` gives the
  ledger folder as a read-only entry of the `fleet_write` profile. When a write
  root of the pane lies in that folder, the entries name the ledger file, its
  SQLite side files and `evidence/` instead. The entries hold for the path as
  it is named and for the path that its links lead to.
- With `HORCH_STATE_DIR` set, the session records are in the state root.
  `read_only_session_records` closes them for the pane, its check and its
  sweep, also when the file does not exist at the launch. It also closes each old `<project>.json` session file that is there.
- `horch ledger pr-note` and `horch context` have an allow rule, because a
  worker briefing names them and they need the ledger.
- `horch ledger complexity` has no allow rule: it starts tools on the code of
  the worker, so it stays in the sandbox and reads the ledger there.
  `Store::read_closed` reads a ledger with no `-wal` file with `immutable=1`,
  because SQLite cannot make its side files in a closed folder. It drops an
  answer when the ledger changed during the read, and reads again.
- A command that cannot write the ledger prints the plain command to run
  (`closed_ledger_hint` in `crates/horch/src/main.rs`). `refused_write` in
  `crates/horch-core/src/taskledger/store.rs` reads the SQLite error code of
  the failed write. A test of the file permissions is not enough: with a live
  `-wal` file the open works and only the write fails.
- A ledger that horch cannot read is an error, and not an empty list, in
  `horch sessions`, `horch context` and `horch worktree list`. `horch done`
  prints the error and still queues the report of the worker.
- A record that only an old `<project>.json` file has is shown, but horch does
  not update it or resume it: a start uses only what the ledger holds.
  `horch spawn --resume` says so and names `horch ledger import`, which copies
  the records into the ledger.
- A session id and a model that start with `-` are refused (`SessionId` and
  `ModelId` in `crates/horch-core/src/ids.rs`, `model_for` in
  `crates/horch-core/src/harness/launch.rs`), because both are arguments of a
  harness.
- `create_log`, `write_log` and `append_to_log` in
  `crates/horch-core/src/taskledger/evidence.rs` are the only writers of a log
  file of the ledger. They replace a link at the place of the log, and refuse a
  linked folder below `evidence/`. The `evidence/` folder itself can be a link
  of the operator.
- The ledger folder is closed to a sandboxed Claude pane too. Its way out is the
  parent of the pane
  ([ADR 0275](0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md)).
