- `horch ledger run claim` and `horch ledger run close` no longer block other
  `horch` commands while Herdr answers or while git removes the gate folder.
  When the gate folder stays, a second `horch ledger run close` removes it.
- A worker that starts while another command writes the ledger now waits up to
  5 minutes, not 30 seconds, so its start is recorded.
- When a `horch spawn` died before it recorded its pane, the next spawn in the
  project names the panes that can be left over from it. It closes none of them.
- A `horch ledger finish` that runs in the foreground is recorded while it runs.
  When it dies, the watchdog tells the worker to run it again. A second
  `horch ledger finish` says that the first one still runs and starts nothing.
