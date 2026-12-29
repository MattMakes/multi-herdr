# Contention rules live in 1 module, and god-file evidence never refuses a map

`horch_core::taskledger::contention` owns every rule that decides why tasks
wait on each other: the causes with their remedies, the serial chains, the
unblocked overlaps, the god-file evidence and the proposed worktree groups.
`horch ledger add-map` checks a map before the run, and the run board explains
the run after it. Both call this module, so they give the same cause, the same
remedy and the same chain for the same files. A second copy of the rules in
the run board was not chosen: the 2 copies would drift, and the operator would
see a map that says "no conflict" and a run board that says "false wait" for
the same files.

`detect_god_files` shows evidence from 3 sources: the map under check, the
task-ledger records of past runs, and cached offline git history. It does not
decide. The ticket-writer writes its decision, `break down` or `leave`, and 1
sentence of reason under `## God files` in `MAP.md`. `horch ledger add-map`
prints the evidence and the written judgements side by side, the unjudged
files first. The orchestrator and the operator can overrule the judgement.

`add-map` never refuses a map and never changes its exit code for a god-file
candidate. A refusal rule with an "accepted" escape line was not chosen.
Whether a big file is a problem depends on what the tasks change in it, and a
threshold cannot know that. The thresholds decide what the report shows, not
what is allowed.

## Consequences

- The module makes no model call and starts no network request. Its rules are
  pure functions over evidence structs, so the same inputs give the same
  list. The scanner of local git history is the only code that does I/O. It
  reads the history once for each call, and the rules reuse its result.
- A new cause or a changed threshold changes the map report and the run board
  in 1 commit. `taskledger::map` and `telemetry::query::run_board` depend on
  `taskledger::contention`, and it depends on neither.
- A map with a god-file candidate and no written judgement still passes
  `add-map`. The report shows the file as unjudged.
- A wrong threshold costs a line in a report. It cannot block a run.
- The ticket-writer must read the evidence before it writes a judgement.
  Evidence and judgement stay visible together for the operator.
- A break-down ticket carries `**Breaks down:** <path>`, so that the run board
  can show which tasks follow it.
