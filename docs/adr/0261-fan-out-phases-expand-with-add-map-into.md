# Fan-out phases expand with add-map --into

A workflow phase that builds in parallel is 1 placeholder ticket with the
fields `Fan-out` (the map that a later phase writes) and `Team` (who can build).
No worker claims it. The orchestrator runs
`horch ledger add-map <MAP.md> --into T-n`, and 1 transaction queues the tickets
of the map, makes each open task that waits for T-n also wait for every new
ticket, and marks T-n `done` with the summary `expanded into T-a to T-b`.

The command queues nothing when a blocker of T-n is not done, when T-n is
already done, when the map is empty, when a primary or a fallback is not in
`Team`, when a ticket has `Check: none`, or when T-n waits at an operator gate
and the command has no `--answer "<text>"`. A second run of the same command is
therefore safe.

A cancelled T-n expands too, because the operator can change the decision. When
a refused gate cancelled it, the command needs `--answer`, so that no refusal is
passed by. A T-n on an operator hold is refused until `horch ledger requeue`
releases it.

`--answer` holds the words of the operator. horch records the question and the
answer as an event on each new ticket, and the claim shows both as a limit on
the work. An answer can approve only a part, such as "only F1 and F3", and the
worker of a new ticket never sees T-n.

Each new ticket gets the `Phase` of T-n, and at least its `Review` mode and its
`Reviewers`. A person or an agent that writes the map can ask for more review,
not for less. The command prints each raised ticket. The raised mode and the
reviewers are written into the ticket snapshot, because the code sweep reads
the reviewers there.

`--into` reads the map, its tickets and the plan files from the tip of the run
branch, because the phase that writes the map lands there, and the main checkout
is often on another branch. The run branch wins over other content at the same
path in the project folder: the operator approved the landed files. When the run
branch does not have the map, horch reads the project folder. The command prints
the source and the commit. horch puts the files in a temporary clone with a
shared object store and removes it, so the main checkout gets no checkout, no
file and no worktree.

A ticket from the run branch can be absent from the project folder, so horch
keeps its text in the evidence folder of the ledger. `horch ledger show` prints
that path. The kept copy also marks the ticket: `horch ledger refresh` then
reads it from the new tip of the run branch, and never from the project folder.

We did not let the orchestrator queue the map and then edit the dependencies by
hand. Between the 2 commands the watchdog can start a later phase that waits
only for T-n.

## Consequences

- `horch ledger refresh` reads the ticket file again, so it drops a raised
  `Review` and copied `Reviewers`. It keeps the phase.
- A ticket without the line `<!-- horch-ticket: 1 -->` after its heading is
  refused when the phase raises its review or names reviewers. Without that
  line horch does not read `Reviewers`, and the reviewers would be lost.
- `--into` excludes `--again`. Check the map first with
  `add-map --dry-run <MAP.md> --into T-n`. It reads the same source and gives the
  same refusals, because it does the expansion in a transaction that it never
  commits.
- To change a queued ticket that came from the run branch, land the change on
  the run branch and then run `horch ledger refresh`.
- A map of the run branch can link only tickets of that branch. A ticket link that
  leaves the branch, such as an absolute path into the project folder, is
  refused: that file did not land.
- An absolute `Spec` path is accepted. Inside the project horch reads the file of
  the run branch when the branch has it. Any other file is recorded with its path
  and its digest, and horch keeps no copy of its text.
- A landed file that is a symbolic link to a file outside the run branch is
  refused before horch reads it, also by `horch ledger refresh`. Its text would
  otherwise go into the ledger evidence.
- An `Own` path that is absolute is not compared with the folders of the run
  branch. Write paths relative to the project.
