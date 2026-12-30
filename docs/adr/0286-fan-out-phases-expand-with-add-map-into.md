# Fan-out phases expand with add-map --into

A workflow phase that builds in parallel is 1 placeholder ticket with the
fields `Fan-out` (the map that a later phase writes) and `Team` (who can build).
No worker claims it. The orchestrator runs
`horch ledger add-map <MAP.md> --into T-n`, and 1 transaction queues the tickets
of the map, makes each open task that waits for T-n also wait for them, and
marks T-n `done`. Queuing the map and then editing the dependencies by hand was
rejected: between the 2 commands the watchdog can start a later phase that waits
only for T-n.

The command reads the map, its tickets and the plan files from the tip of the
run branch. The phase that writes the map lands there, the main checkout is
often on another branch, and the operator approved the landed files. Only when
the run branch does not have the map, horch reads the project folder.

## Consequences

- The command queues nothing when 1 precondition fails, such as an open blocker,
  a ticket for a teammate outside `Team`, or `Check: none`. So a second run of
  the same command is safe. `--dry-run` gives the same refusals.
- A T-n that waits at an operator gate, or that a refused gate cancelled, needs
  `--answer "<text>"`, so that no refusal is passed by. The answer can approve
  only a part, such as "only F1 and F3", and the worker of a new ticket never
  sees T-n. So the claim of each new ticket shows the question and the answer as
  a limit on the work.
- Each new ticket gets at least the `Review` mode and the `Reviewers` of T-n. A
  map can ask for more review, not for less. A ticket in a format that horch
  does not read these fields from is refused, because the reviewers would be
  lost. `horch ledger refresh` drops a raised review, because it reads the
  ticket file again.
- horch keeps the text of a ticket from the run branch in the evidence folder,
  because the project folder can lack it. To change such a queued ticket, land
  the change on the run branch and then run `horch ledger refresh`.
- A map of the run branch links only tickets of that branch, because another
  file did not land. A landed file that is a symbolic link to a file outside
  the branch is refused before horch reads it, because its text would go into
  the ledger evidence.
- An absolute `Spec` path is accepted. Outside the project, horch records its
  path and digest and no copy of its text.
- An absolute `Own` path is not compared with the folders of the run branch.
