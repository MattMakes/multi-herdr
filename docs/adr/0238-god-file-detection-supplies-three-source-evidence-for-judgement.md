# God-file detection supplies 3-source evidence for a judgement

`detect_god_files` shows evidence from 3 sources: the map under check, the
task-ledger records of past runs, and cached offline git history. It does not
decide. The ticket-writer writes its decision, `break down` or `leave`, and 1
sentence of reason under `## God files` in `MAP.md`. `horch ledger add-map`
prints the evidence and the written judgements side by side. It lists the
unjudged files first, as plain lines. The orchestrator and the operator can
overrule the judgement.

`add-map` never refuses a map and never changes its exit code for a god-file
candidate. A refusal rule with a `God file accepted: <path> - <reason>` escape
was not chosen. Whether a big file is a problem depends on what the tasks
change in it, and a threshold cannot know that. The thresholds decide what the
report shows, not what is allowed. A break-down ticket carries
`**Breaks down:** <path>` so that the run board can show which tasks follow it.

## Consequences

- A map with a god-file candidate and no written judgement still passes
  `add-map`. The report shows the file as unjudged.
- A wrong threshold costs a line in a report. It cannot block a run.
- The ticket-writer must read the evidence before it writes a judgement.
  Evidence and judgement stay visible together for the operator.
- The rule has no model call. The same inputs give the same list
  ([ADR 0237](0237-one-shared-contention-rules-module-serves-add-map-and-run-board.md)).
