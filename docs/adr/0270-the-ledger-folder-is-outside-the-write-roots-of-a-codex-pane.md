# The ledger folder is outside the write roots of a Codex pane

The task ledger holds what horch does outside a sandbox: the check commands,
the harness of each worker, the tickets and the session records. So a command
in the sandbox of a Codex pane reads the ledger folder and never writes it. A
write goes through a plain `horch` command, which an execpolicy rule runs
outside the sandbox
([ADR 0142](0142-a-codex-pane-leaves-its-sandbox-by-an-exact-execpolicy-prefix-and-changes-mode-through-its-tui.md)).
A socket for scripts was rejected: it would need its own check of each request,
and on Linux the sandbox of Codex refuses every Unix socket.

A sandboxed Claude pane has the same closed folder. Its way out is the parent of
the pane
([ADR 0275](0275-a-sandboxed-claude-pane-writes-the-ledger-through-its-parent.md)).

## Consequences

- The ledger folder, the session records, and their link targets are closed for
  the pane, its check and its sweep, also when a file does not exist yet at the
  launch.
- `horch ledger complexity` starts tools on the code of the worker, so it has no
  allow rule and reads the ledger inside the sandbox. SQLite cannot make its
  side files in a closed folder, so horch opens the ledger as immutable and
  reads again when it changed during the read.
- A command that cannot write the ledger prints the plain command to run. It
  judges the error of the failed write and not the file permissions: with a live
  `-wal` file the open works and only the write fails.
- A ledger that horch cannot read is an error, and not an empty list.
- A record that only an old JSON session file has is shown, but horch does not
  update or resume it: a start uses only what the ledger holds.
  `horch ledger import` copies such records.
- A session id and a model that start with `-` are refused, because both are
  arguments of a harness.
- The writers of ledger logs replace a link at the place of the log and refuse a
  linked folder below `evidence/`. The `evidence/` folder itself can be a link
  of the operator.
