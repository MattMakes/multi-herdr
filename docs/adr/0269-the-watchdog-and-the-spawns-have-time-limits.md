# The watchdog and the spawns have time limits, and a limit that is reached is reported

A watchdog pass waits for other programs, and it judges workers that can be
healthy and silent. Each such wait has a limit, and the orchestrator hears when
the limit is reached. The watchdog reaps a live worker only when it has looked
at the worker again directly before the reap.

| Limit | Value | Why this value | When it is reached |
|---|---|---|---|
| 1 call to the pane host in a pass (`PANE_ANSWERS_WITHIN`) | 10 s | A call takes well under 1 s. 10 s leaves room for a loaded machine, and a pass comes each 30 s. | The state of the pane is unknown. The check adds no stall round, a pane is never recorded as gone, and the orchestrator gets 1 wake for each silence of a worker. |
| 1 `horch spawn` of the watchdog (`SPAWN_ENDS_WITHIN`) | 10 min | `horch spawn` itself waits up to 5 min for the ledger, 20 s for the layout lock and 15 s for the agent. | horch ends the process group. The try counts as a failed launch ([ADR 0247](0247-automatic-spawning-stops-a-launch-that-keeps-failing.md)), so the 3rd one wakes the orchestrator. |
| A worker whose screen shows a usage limit (`USAGE_LIMIT_HOLD_S`) | 6 h from its last progress | The longest short window of a pool is 5 h. A worker at a weekly limit gives its task back after 6 h. | The orchestrator gets 1 wake when the hold starts. After the hold the normal stall rounds start, and round 1 wakes the orchestrator again. |
| A `waiting:` line of a worker (`LONG_WAIT_S`) | 2 h | Of 99 measured background waits, 10 reached 2 h ([spec](../specs/fleetd-harvest/03-cap-worker-waits.md)). | The orchestrator gets 1 wake with the reason. The wait still protects the worker for 24 h, because a build can be that long. |

An idle worker that only answers the idle nudge makes no progress. When a check
finds the pane idle, and the watchdog nudged the worker since the check before,
a longer transcript or a new Herdr state is the answer to the nudge. That check
keeps the stall round: it does not set it to 0, and it does not add 1. A
progress line of the agent still sets it to 0.

## Considered options

- Reap at the end of a limit without a wake: rejected. A healthy worker then
  loses its conversation, and nobody hears why.
- End a `waiting:` line after 2 h: rejected. A worker with a long build would be
  reaped, and the ledger cannot see if the command still runs.
- Add a stall round for an answer to the nudge: rejected. The worker would be
  reaped 1 check after it told the orchestrator where it is.
- Replace a watchdog that is alive but hangs: not done here.
  [ADR 0083](0083-a-running-watchdog-is-replaced-only-when-its-binary-changed.md)
  replaces a live watchdog only for a new binary. With the limits a pass ends
  by itself.

## Consequences

- A worker that works only in answer to nudges, and is idle at each check,
  reaches the stall rounds. It avoids them with `horch ledger progress`.
- While the pane host does not answer, a worker whose process is alive is not
  reaped. A worker whose process is gone is still reaped at once.
- A damaged question file stops no check. The questions are then not known, so
  the watchdog reaps no live worker until it can read them again. The
  orchestrator gets 1 wake each day with the error and the folder.
- When a pass cannot start automatic spawning, for example because
  `policy.json` is damaged, the orchestrator gets 1 wake each day with the
  error.
