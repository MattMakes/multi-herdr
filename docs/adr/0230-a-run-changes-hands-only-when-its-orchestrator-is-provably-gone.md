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

The watchdog respawns a dead orchestrator by itself, but rarely and under
guards (`taskledger::orchestrator`). The orchestrator's pane launcher holds
the lock of its workspace exactly as long as its agent runs, so 2
orchestrators never run in 1 workspace. A recorded PID that is gone, with no
live lock holder, in an active run with no deliberate stop, is a confirmed
death. The respawn is limited in time (`RESPAWN_EVERY_S`) and in number per
run (`RESPAWNS_PER_RUN`), because an orchestrator that dies at once would
otherwise start again without an end.

## Consequences

- A respawn ends the old orchestrator row handed off to its handoff file, and
  a new row takes its place. The new row is launch-pending until a watchdog
  pass sees the lock holder. A pending row with no lock holder did not start,
  and each pass launches it again inside the same guards.
- A respawn whose start failed still counts, so a launch that always fails
  cannot loop. The last allowed respawn ends the row `launch_failed`.
- A launch-pending orchestrator row waits for a watchdog pass, so its old
  spawn time is not silence. The status board shows it as `launch pending`,
  never `STALE`. A worker row of the same age stays stale.
- `workers::hand_off` ends a live worker `handed_off` with its handoff file.
  The attempt did not finish, so the row ends `incomplete`, and `plan-workers`
  names it for `--replaces`, so a successor picks up the task.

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
