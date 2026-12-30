- `horch ledger add-map <MAP.md> --into T-n` puts the tickets of a map into the
  run in place of a fan-out ticket. Each task that waited for T-n then waits for
  all new tickets.
- A ticket with `Reviewers` gets those teammates as the first code reviewers. A
  change to an Unreal project or plugin file gets `ue-code-reviewer`.
- A review ticket with `Loop` queues a fix and a new review when its report asks
  for changes. At its limit, or when a round does not have fewer findings, horch
  asks the operator before the run continues.
