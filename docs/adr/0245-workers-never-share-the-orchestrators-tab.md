# Workers never share the orchestrator's tab

The tab of the orchestrator holds only the orchestrator, on both pane hosts.
The operator reads the orchestrator most of the time, and each worker beside
it took width from it. Every worker is in a worker tab: a tab named
`workers 1`, `workers 2` and so on, with at most 6 workers in 2 rows and 3
columns. This is the only layout. There is no setting for the earlier one,
which put 4 workers in 2 columns beside the orchestrator.

`arrange::open_worker_pane` (`crates/horch-core/src/workspace/arrange.rs`)
opens the pane of a worker on both hosts. `place::place`
(`crates/horch-core/src/workspace/place.rs`) picks the split or the new tab.
`crates/horch-core/src/workspace/tile.rs` is the 1 place that states the grid
and the names of the tabs.

## Consequences

- `horch spawn` without `--from-pane` never splits the orchestrator's pane,
  also not for a moment. The first worker of a fleet opens `workers 1` with
  `herdr tab create --no-focus` or `herdr-app do tab.new` with
  `focus: false`. Both keep the operator on their tab and pane.
- The slot order is the same on both hosts: column 1 top, column 1 bottom,
  column 2 top, and so on. A tab with 1 worker is split down. In a tab with 2
  to 5 workers, the new worker goes to the right of the second-last one. So
  no split makes a third row.
- The name of a tab decides whether horch puts a worker there. A tab that the
  operator made is not a worker tab. `horch tile` leaves its panes alone,
  except the pane of a registered worker, which it moves to a worker tab.
- A new worker tab takes the lowest free number.
- A fleet that started before this decision has workers beside the
  orchestrator. On `herdr`, the next tile moves them out. On `hc` they stay
  where they are, and new workers go to worker tabs.
- Both hosts close a tab when its last pane ends, so horch closes no tab.
  Measured in Herdr app 0.1.21: the tab was gone at once after `hc kill` and
  `hc rm` of its last terminal.
- When the window of the Herdr app is closed, horch cannot make a tab. It
  starts the worker with `hc run` and the label `herdr.space` only. The app
  then gives the terminal a tab of its own when it opens. That tab has no
  `workers <N>` name, so no other worker joins it.
- `horch orchestration` keeps its fixed 5-pane tab. It is a separate recipe
  without a ledger or later spawns.
