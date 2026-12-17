# A run changes hands only when its orchestrator is provably gone

A run belongs to 1 orchestrator. That orchestrator is judged by the process
that holds the lock of the run's workspace, or else by the PID in its ledger
row, each with its process start time. A PID alone proves nothing after a
reboot, because another process can have it. The answer is 1 of 3: live, gone,
or unknown. Only "gone" lets another orchestrator take the run, whether it
launches, runs `horch ledger run claim <slug>`, or runs a ledger command that
changes the run. "Unknown" changes nothing and says so, because 2 orchestrators
on 1 run do more harm than 1 more command from the operator.

A notice for a run whose orchestrator is gone stays in the outbox. A mailbox
that nobody reads accepts mail forever, so a delivery there looks like success.
The claim, the choice of what was missed, and the 1 digest that replaces it are
written in 1 transaction, so a notice is in the outbox, in the digest, or
delivered, and never in none of them.

## Consequences

- A launch that finds more than 1 candidate run takes none. It prints the runs
  and the claim command.
- A read such as `horch ledger status` never claims. It shows 1 line with the
  claim command.
- A worker pane never claims. An orchestrator pane is a pane that the mailbox
  of its workspace names as `orchestrator`.
- With "unknown", notices are delivered as before. Only a proof of absence
  stops a delivery.
- Mail from workers stays in the mailbox of the old workspace. Only the
  ledger's own notices move to the new orchestrator.
