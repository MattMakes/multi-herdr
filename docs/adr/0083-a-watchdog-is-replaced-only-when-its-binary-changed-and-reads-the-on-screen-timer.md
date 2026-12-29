# A watchdog is replaced only when its binary changed, and it reads the agent's on-screen timer to see a long turn

Each run has 1 watchdog, and horch commands do not start a second one or
replace it needlessly. The watchdog's lock records the identity of the horch
binary that runs it. `LockHolder::binary_replaced` in `taskledger::watchdog`
treats the holder as replaceable only when the file it started from changed
since (a self-update rename or a rebuild replaced it), or when it is older
than the binary record. The horch that runs the command then starts itself as
the new watchdog, and never the path in the record
([ADR 0267](0267-programs-that-horch-installs-live-in-the-data-root.md)). A holder
that runs another binary at another path, unchanged, is left alone: 2 horch
binaries on 1 ledger do not replace each other's watchdog on every command.

The watchdog judges a quiet worker by its screen. It captures the worker pane
and compares the agent's on-screen "working for N" timer between checks. A
timer that advanced by about the elapsed time means that the agent is still in
1 long turn, not silent. Without this a long turn with no checkin looks like a
stall, and the watchdog reaps a worker that works. `taskledger::timer` only
parses that text and does no I/O. Each known status-line shape is 1 entry in
`FORMATS`. When a CLI release changes its wording, it gets 1 new entry and 1
fixture under `tests/fixtures/screens/`.

## Consequences

- The age of a watchdog lock is judged by the wall clock, not the ledger
  clock: `HORCH_NOW` moves ledger stamps but not a lock.
- A watchdog that was just started and has not taken its lock yet counts as
  running. `watchdog::record_start` records on the run the process that a
  starter just started (its PID and start time) before it takes its lock, so
  the next command does not start a second one. On a loaded machine a second
  one could take over when the first was killed, and the restart that
  followed never came.
- The timer is in seconds, or `None` when the screen shows no running timer,
  never `Some(0)` for "no timer". Only a line that also says "esc to
  interrupt" is a running timer. A finished turn ("Worked for 12m 30s") is
  not. With several timers on screen the one nearest the bottom wins.
- The parser lowercases a line with `to_ascii_lowercase`, which keeps byte
  offsets, so the index found in the lowered line also indexes the original
  line. Unicode lowercasing would change lengths and break the slicing.
- A wait has a fixed deadline. The oldest open question of the role fixes the
  deadline of a question wait (`workers::sync_questions`). Polling must never
  extend it, or a worker that waits on an unanswered question would never be
  judged.
- `workers::hold_for_finish` reads the `worker_waits` row directly, not
  through `waiting`: `waiting` ends a reviewers wait whose reviews are done,
  which they all are at that point, and would drop the deadline to keep.
