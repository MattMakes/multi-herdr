- The watchdog looks at a worker again directly before it reaps it, so a worker
  that recovered keeps its task.
- The watchdog keeps a worker at a usage limit for 6 h after its last progress,
  and tells the orchestrator once.
- A worker that only answers the idle nudge no longer looks busy without an end.
- The orchestrator hears when a worker waits for more than 2 h, when the pane
  host does not answer, when a question file or `policy.json` is damaged.
- A pane host call in a watchdog pass ends after 10 s, and a `horch spawn` of the
  watchdog ends after 10 min.
- Automatic spawning stops after 3 agents that end before they claim the task,
  and `horch ledger auto-spawn resume` also works for a task that cannot start
  yet.
