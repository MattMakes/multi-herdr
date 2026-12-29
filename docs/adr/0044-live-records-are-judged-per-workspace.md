# Live records are judged per workspace

Several fleets can run in 1 project, so the session ledger in
`crates/horch-core/src/execution/records.rs` decides which live records
belong to whom by workspace, not by role or record kind alone.

## Consequences

- `ExecutionStore::live_for_role` returns the live (starting or running)
  record of a role with the newest `updated_at`. With `Some(ws)`, only
  records whose `workspace_id` is `ws` or absent count (review finding 13):
  2 fleets of 1 project can both have a `sonnet-1`. It is the 1 selection
  rule of `ExecutionStore::assign`, `horch compact` and the note check.
- 2 projects can share 1 workspace. The mailbox finds a pane by workspace and
  role in every project, and `live_for_role` reads 1 project. So
  `horch compact` and `horch mode` take the pane from `pane_of_record`
  (`crates/horch/src/cmd/mode.rs`), which refuses a pane of another project.
- `place_orchestrator` gives the pane to the live orchestrator record that the
  pane names. Without one, it gives the pane to the newest orchestrator record
  of the workspace in any project. It marks the other live ones `superseded`.
- An orchestrator never runs `horch done`. The next `horch fleet` retires
  it instead: `ExecutionStore::supersede_orchestrators` marks live
  orchestrator records done, as `superseded`, unless `keep` says their
  workspace is still open, and returns how many it closed. A planned record
  never launched, so it is left alone.
