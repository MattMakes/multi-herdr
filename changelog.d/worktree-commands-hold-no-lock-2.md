- `horch ledger claim` no longer blocks other `horch` commands while git runs.
- `horch spawn` waits up to 5 minutes for a locked task ledger, and
  `horch ledger finish` up to 10 minutes. A spawn records its pane before the
  worker starts in it, and closes the pane when it cannot record it.
- A detached `horch ledger finish` that dies without a result is no longer
  silent. The watchdog sets its running step to failed and tells the worker
  1 time to run finish again.
