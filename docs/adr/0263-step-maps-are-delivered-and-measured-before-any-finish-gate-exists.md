# Step maps are delivered and measured before any finish gate exists

A worker gets the step map of a skill when it runs `horch skills read <id>`.
It records a step with `horch ledger step <skill> <step-id>`, with the status
`done`, `skipped` or `blocked`. The task ledger keeps the report in the table
`skill_steps`, and `horch ledger show` and the Skill Graph view of the
telemetry page read it.

`horch ledger finish` does not read `skill_steps`. A step that nobody
reported blocks nothing. The step maps are new, and some of them are wrong or
too strict. Measured report rates show which steps workers skip, so the maps
can be fixed before any gate depends on them. A gate on required step ids is
a later decision, and it needs those rates first.

## Consequences

- **A worker lands with unreported steps.** The report rate is a
  measurement, not a check.
- **`horch ledger step` counts as progress.** The watchdog sees it like
  `horch ledger progress`.
- **An unknown step id is refused** when the skill has a logic graph, so the
  rates count real steps only.
- **Adding a gate later needs a new record** that names the steps it
  requires and the rate that justified it.
