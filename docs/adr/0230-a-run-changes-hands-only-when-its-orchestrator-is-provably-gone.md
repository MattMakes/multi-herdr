# A run changes hands only when its orchestrator is provably gone

A run belongs to 1 orchestrator. That orchestrator is judged by the process
that holds the lock of the run's workspace, or else by the PID in its ledger
row, each with its process start time. A PID alone proves nothing after a
reboot, because another process can have it, and a PID of another host proves
nothing here. The answer is 1 of 3: live, gone, or unknown. A launch, a claim,
a ledger command, a delivery and the status line all use this 1 answer. Only
"gone" lets another orchestrator take the run by itself. "Unknown" changes
nothing and says so, because 2 orchestrators on 1 run do more harm than 1 more
command from the operator.

A notice counts as delivered only on positive evidence: it is in the mailbox of
a live orchestrator, or somebody acknowledged it. A mailbox that nobody reads
accepts mail forever, so a delivery there looks like success. A notice for a
run whose orchestrator is gone, or that has no workspace, stays in the outbox.
The claim writes 1 digest row in its transaction. That row names the notices
that it replaces and the workspaces that they were in, so each step of its
delivery can run again.

## Consequences

- A pane host that says that the pane is closed turns "unknown" into "gone",
  unless the lock names another host.
- A Mac can change its host name, so the operator can take a run that horch
  cannot judge: `horch ledger run claim <slug> --operator-says-gone`. The
  refusal prints the evidence and says to ask the operator, and an agent does
  not use the flag on its own. The flag never takes a run from a live
  orchestrator.
- A launch that finds more than 1 candidate run takes none. It prints the runs
  and the claim command.
- A launch refuses when a run of its workspace has an orchestrator in another
  pane that lives or that cannot be judged. A restart in its own pane and a
  respawn by the watchdog pass.
- A read such as `horch ledger status` never claims and never writes a
  workspace. It shows 1 line with the claim command.
- A worker pane never claims. An orchestrator pane is a pane that the mailbox
  of its workspace names as `orchestrator`.
- With "unknown", a notice goes to the mailbox 1 time with 1 push, and its row
  waits until the mail is acknowledged.
- The delivery of a digest puts the open questions in the new mailbox, then the
  digest, then settles the old mailboxes, then marks the row. A takeover that
  stops at any step loses nothing and shows nothing 2 times.
- Mail from workers stays in the mailbox of the old workspace. Only the
  ledger's own notices move to the new orchestrator.
