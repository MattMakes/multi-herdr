- The orchestrator is now alone in its tab, on both pane hosts. Every worker
  opens in a tab named `workers 1`, `workers 2` and so on, with up to 6 workers
  in 2 rows and 3 columns. A new worker does not change the tab or the pane that
  you look at. On `herdr`, `horch tile` moves the workers of a running fleet out
  of the orchestrator's tab.
- `horch balance` without `--pane` now evens the columns of every worker tab.
