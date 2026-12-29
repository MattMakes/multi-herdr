# Session records are keyed by record id in the task ledger and judged per workspace

Each project dir has 1 set of session records, so "what has been worked on
here, by which session" survives a pane close and a workspace restart. That
lets the orchestrator resume an old session instead of starting cold. A
record is keyed by its `record_id`, minted at spawn and always known. The
`session_id` is a separate field, because Codex and OpenCode reveal their
session id only after launch. The records live in the `session_records`
table of the task ledger, 1 row per record, and a read-modify-write is 1
immediate SQLite transaction.

Several fleets can run in 1 project, and role names repeat across them: 2
fleets can both have a `sonnet-1`. So which live record belongs to whom is
decided by workspace, not by role or record kind alone.

## Consequences

- The live record of a role is the starting or running one with the newest
  update, and with a workspace given, only records of that workspace, or of
  none, count. Assigning a task, `horch compact` and the note check all use
  this 1 rule.
- 2 projects can share 1 workspace, and the mailbox finds a pane by workspace
  and role in every project. So a command that acts on a pane takes it from the
  record of its own project and refuses a pane of another one. The orchestrator
  pane belongs to the live record that names it, else to the newest
  orchestrator record of the workspace in any project.
- An orchestrator never runs `horch done`. The next `horch fleet` retires
  it: live orchestrator records are marked done as `superseded`, unless
  their workspace is still open. A planned record never launched, so it is
  left alone.
- A session id is minted before launch only when the harness accepts one
  from the caller. Otherwise the record has none and the worker discovers
  it. A session id that any record already claims is not taken again, which
  stops 2 concurrent Codex workers from harvesting the same rollout file.
- The old JSON ledger of earlier versions, 1 file per project under the
  state root, is still read and its sessions stay resumable, but nothing
  writes it. `horch ledger import` copies it, and a record that only it
  holds moves into the table at the next write.
- A state dir moved with `HORCH_STATE_DIR` alone (a test, a smoke run)
  keeps its sessions in a database inside that state dir, so it never
  writes its sessions into the real task ledger.
