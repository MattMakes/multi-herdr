# Fan-out phases expand with add-map --into

A workflow phase that builds in parallel is 1 placeholder ticket with the
fields `Fan-out` (the map that a later phase writes) and `Team` (who can build).
No worker claims it. The orchestrator runs
`horch ledger add-map <MAP.md> --into T-n`, and 1 transaction queues the tickets
of the map, makes each open task that waits for T-n also wait for every new
ticket, and marks T-n `done` with the summary `expanded into T-a to T-b`.

The command queues nothing when a blocker of T-n is not done, when T-n is
already done, when the map is empty, when a primary or a fallback is not in
`Team`, or when a ticket has `Check: none`. A second run of the same command is
therefore safe.

Each new ticket gets the `Phase` of T-n, and at least its `Review` mode and its
`Reviewers`. A person or an agent that writes the map can ask for more review,
not for less. The command prints each raised ticket. The raised mode and the
reviewers are written into the ticket snapshot, because the code sweep reads
the reviewers there.

We did not let the orchestrator queue the map and then edit the dependencies by
hand. Between the 2 commands the watchdog can start a later phase that waits
only for T-n.

## Consequences

- `horch ledger refresh` reads the ticket file again, so it drops a raised
  `Review` and copied `Reviewers`. It keeps the phase.
- A ticket without the line `<!-- horch-ticket: 1 -->` after its heading is
  refused when the phase raises its review or names reviewers. Without that
  line horch does not read `Reviewers`, and the reviewers would be lost.
- `--into` excludes `--again` and `--dry-run`. Check the map first with
  `add-map --dry-run`.
