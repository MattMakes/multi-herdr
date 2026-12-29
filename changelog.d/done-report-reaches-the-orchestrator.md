- `horch ledger done` in a worker pane sends its DONE report to the
  orchestrator again. Since 0.7.15 it closed the pane and sent nothing. The
  report now names the task: `[<role>] DONE: T-<n>: <summary>`.
