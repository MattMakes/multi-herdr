# The watchdog and the spawns have time limits, and a limit that is reached is reported

A watchdog pass waits for other programs, and it judges workers that can be
healthy and silent. Each such wait has a limit, and the orchestrator gets 1 wake
when the limit is reached. The watchdog reaps a live worker only when it has
looked at the worker again directly before the reap.

| Limit | Value | Why this value | When it is reached |
|---|---|---|---|
| 1 call to the pane host in a pass | 10 s | A call takes well under 1 s, and a pass comes each 30 s. | The state of the pane is unknown: no stall round, and no pane is recorded as gone. |
| 1 `horch spawn` of the watchdog | 10 min | `horch spawn` itself waits up to 5 min for the ledger, and some time for the layout and the agent. | horch ends the process group. The try counts as a failed launch ([ADR 0233](0233-horch-spawns-workers-for-startable-tasks-under-capacity-limits.md)). |
| A worker whose screen shows a usage limit | 6 h from its last progress | The longest short window of a pool is 5 h. | The normal stall rounds start. |
| A `waiting:` line of a worker | 2 h | Of 99 measured background waits, 10 reached 2 h. | Only the wake. The wait still protects the worker for 24 h, because a build can be that long. |

An idle worker that only answers the idle nudge makes no progress, so its answer
keeps the stall round as it is. Only a progress line sets it to 0.

Rejected:

- A reap at the end of a limit without a wake: a healthy worker then loses its
  conversation, and nobody hears why.
- The end of a `waiting:` line after 2 h: a worker with a long build would be
  reaped, and the ledger cannot see if the command still runs.
- A stall round for an answer to the nudge: the worker would be reaped 1 check
  after it told the orchestrator where it is.
- A replacement of a watchdog that is alive but hangs
  ([ADR 0083](0083-a-watchdog-is-replaced-only-when-its-binary-changed-and-reads-the-on-screen-timer.md)):
  with the limits a pass ends by itself.

## Consequences

- A worker that works only in answer to nudges reaches the stall rounds. It
  avoids them with `horch ledger progress`.
- While the pane host does not answer, only a worker whose process is gone is
  reaped.
- A damaged question file stops no check. The watchdog reaps no live worker
  until it can read the file again, and the orchestrator gets 1 wake each day.
  The same wake comes when a damaged `policy.json` stops automatic spawning.
