- A compaction report and the BLOCKED line of a resumed task that did not
  reach its pane now carry their mail id: `[horch #<id>]` and `[<role> #<id>]`.
  A live channel relay gets them before the orchestrator pane, so they no
  longer land on a half-typed prompt. The BLOCKED line of the resumed task
  opens a question of that worker.
- horch tells the orchestrator that an agent exited before `horch done` also
  when `horch` is not on `PATH`. The mail courier that starts then uses the
  ledger and the binaries of the worker's spawn.
