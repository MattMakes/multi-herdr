# One shared contention-rules module serves add-map and the run board

`horch_core::taskledger::contention` owns every rule that decides why tasks
wait on each other. It holds the `ResourceCause` enum with its remedy table,
`classify_resource` (where `append_collision` applies only to a low-churn file
that 3 or more tasks own), `find_serial_chains`, `find_unblocked_overlaps`,
`detect_god_files` and `propose_worktree_groups`. It also holds the cached
single-pass `git log --numstat` scanner that feeds them. `horch ledger add-map`
checks a map before the run, and the run board explains the run after it. Both
call this module, so they give the same cause, the same remedy and the same
chain for the same files.

The module makes no model call and starts no network request. Its rules are
pure functions over evidence structs. The scanner is the only code that does
I/O, and it reads local git history only. A second copy of the rules in
`telemetry::query::run_board` was not chosen: the 2 copies would drift, and the
operator would see a map that says "no conflict" and a run board that says
"false wait" for the same files.

## Consequences

- A new cause or a changed threshold changes the map report and the run board
  in 1 commit.
- `horch-core` gets no new crate dependency. `taskledger::map` and
  `telemetry::query::run_board` depend on `taskledger::contention`, and it
  depends on neither.
- The scanner reads the history once for each call, and the rules reuse its
  cached result.
