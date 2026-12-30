# horch done records the work before it closes its own pane

`horch done` is the worker's own shutdown. It runs only when the work is
complete, not while the worker waits on a question. Closing the pane kills
the `done` process tree itself, so every step that must happen comes before
the close, in a fixed order: queue the report to the orchestrator, mark the
claims unlanded, mark the record done, push the report, record the session
id, unregister the mailbox entry, settle the grid, write the fleet run row,
and close the pane. The agent session stays on disk and can be resumed.

The report is made durable first, or `done` fails as if nothing changed: the
record is not done, the claims are open, the role is registered and the pane
is open, and the error tells the worker to retry. A worker whose report was
lost must not leave. Anything that can take long, such as the push of the
report or the wake lines of `horch ledger done`, runs after the record is
done. A push killed by the agent's command timeout then still leaves the
work done.

## Consequences

- The claims are marked unlanded only after the report is queued. A claim
  marked unlanded is no longer open, and a retry of a failed report must
  still find it open to report the same line.
- A retry after a `done` that recorded its summary and then could not close
  the pane only closes the pane. Only the stored session record proves this. The
  worker row of the task ledger does not, because `horch ledger done` writes it
  before it queues the report.
- Another process can close this pane first, once the record holds the
  summary. A pane that is gone counts as closed and `done` succeeds. When
  herdr does not answer, the pane may still be open: the remaining steps
  run, and `done` fails at the end so the caller knows.
- The fleet run row is written after the final session discovery, so a
  Codex run row finds its transcript.
- A departing worker leaves a hole in the grid, and herdr gives its width to
  its split sibling, which lumps the grid. The tidy runs in a detached child
  ([ADR 0251](0251-a-detached-child-starts-a-new-session-and-a-thread-reaps-it-when-no-caller-waits.md)),
  because by the time the hole exists the pane close has killed `done`.
- A pane is closed by its public herdr id. herdr gives a pane its internal
  id in `HERDR_PANE_ID`, while the spawner and the ledgers record the public
  id, so the worker and `done` ask herdr for the public id before they use
  it.
