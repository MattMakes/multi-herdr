# A spawn that fails leaves no live record, and a worker that fails or exits early always leaves word

`ExecutionService::spawn` applies a plan in a fixed order: insert the record
as `Planned`, write the brief, split a pane, run the worker in it, and only
then mark the record `Starting` with its pane. The record is never live
before its pane runs the worker, so a step that fails, or a crash between 2
steps, leaves no record that looks like a live worker. `HORCH_FAULT` points
end the process or fail a step at each place in the order, and the tests use
them to prove it.

`run_worker` then loads the brief, registers the mailbox, sets `Running`,
launches the agent, waits and records its exit. The worker never calls
`done`: the agent runs `horch done`, which closes the pane. Every failure on
this path reaches the spawner or the orchestrator, because otherwise nothing
would: the pane closes with the worker, its stderr goes with it, and the
orchestrator waits for ever.

## Consequences

- The role is allocated and the `Planned` record written under the ledger
  lock, so 2 concurrent spawns cannot take 1 role. A failed split or run
  records a launch failure and frees the role, and a failed run also closes
  the pane.
- A ledger write that fails once the worker runs is logged and does not stop
  the launch: the agent must start even when its bookkeeping cannot be
  written. Its exit still ends the record.
- A failure after the brief loads and before the agent launches ends the
  record at once as failed, with the error text in the record's history,
  and the worker closes its own pane. Without this the record stays
  `Starting` with a dead worker until a deadline.
- Every startup failure also leaves its error text in a file for
  `horch spawn`, because the pane and its stderr are gone and the spawner's
  error is the only one the operator sees. The file lives under the data
  root, which every workspace of the user shares, and roles repeat across
  workspaces. So the file is named by the record id, or by the public pane
  id when no brief loaded, never by the role.
- The spawner ignores and deletes an error file that is older than its own
  spawn: it belongs to an earlier worker. The times are compared at whole
  seconds, the coarsest mtime a file system keeps.
- An agent that exits before `horch done` has reported nothing. The worker
  process, still alive in the pane, records the exit and tells the
  orchestrator. This holds only after an agent ran: a startup failure is
  `horch spawn`'s to report.
