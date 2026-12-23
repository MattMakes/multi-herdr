# `horch tile` moves every worker into new worker tabs

`crates/horch-core/src/workspace/tile.rs` places every worker of a fleet
workspace into 1 deterministic grid, and
`crates/horch-core/src/workspace/arrange.rs` runs the plan against herdr.
The orchestrator never moves, and no move targets its pane
([0245](0245-workers-never-share-the-orchestrators-tab.md)). Each worker tab
holds 6 workers in 2 rows and 3 columns. Slots fill column 1 top, column 1
bottom, column 2 top, column 2 bottom, and so on. That order is `Slot`'s
ordering, so placement, reuse and reporting read the same list. herdr refuses
to move a pane into the tab it already occupies (`changed: false, reason:
"same_tab"`, `socket-api.md:231`). So `tile::plan` builds each worker tab as
a new tab: the first worker of the tab moves with `--new-tab`, and the others
follow it. The plan needs no same-tab case and does not care how scrambled
the old tabs were. An old tab closes when its last pane leaves.

## Consequences

- herdr enforces no minimum pane size: 9 chained right splits measured 46, 23,
  11, 5, 2, 1, 0, 0, 0 cells wide without 1 error. A new tab is never built as
  such a chain, so no live agent gets a zero-column terminal on the way.
- A right split subdivides only its own pane's rect. Splitting column 1's
  half-height top pane to the right opens the new column in the top row only,
  and splitting that new pane DOWN gives 2 quarter-height panes, a shape that
  cannot be recovered. So `tile::grid_ops` opens column `c >= 2` twice, against
  column `c-1`'s top pane and then its bottom pane, the order
  `crates/horch/src/cmd/recipes.rs` has always used by hand.
- `arrange::apply` aborts the run when herdr declines a move. Every later op
  targets a pane the earlier ones were to place, so continuing would build an
  unplanned shape. Aborting is safe because no pane is ever closed: each
  worker is in its old tab or in a new worker tab, and the next run finishes
  the job.
- `tile::Fleet::newcomer` is placed last however its rect sorts. Sorted by
  geometry, a new worker could take an earlier slot and rotate the other
  workers on every spawn.
- `tile::order_workers` keeps the current reading order, so a re-run is
  stable and neighbours stay neighbours. Column `x` edges are clustered within
  `TOLERANCE` first, so a divider that drifted 1 cell cannot swap a column's
  2 panes.
- `tile::tab_is_canonical` compares structure only and ignores column widths.
  Uneven columns are the balance step's job, and a tab that needs only a
  resize must not be torn down and rebuilt. `Snapshot::is_laid_out` also
  checks that the worker tabs are named `workers 1` to `workers <N>` in tab
  order.
- `arrange::tile_lock` is a workspace-wide lock, so 2 tilers never interleave
  moves. Tiling moves panes out of their tabs and back, and a second tiler
  reading half way through would see a shape neither planned. A tiler waits
  for the lock instead of skipping: a spawn that skipped tiling would leave
  its new worker wherever the split put it. It reads the workspace only after
  it has the lock. A tiler that reads first can take the half-moved view of
  the other tiler for the view of the operator, and restore the wrong tab.
  `horch balance` needs no lock because its target is absolute.
- `arrange::find_orchestrator` takes the orchestrator from the mailbox
  registry, else the leftmost full-height pane of the first tab that is not a
  worker tab (the guess `horch layout` makes), and otherwise refuses. Tiling a workspace
  whose orchestrator cannot be identified would file it as a worker and move
  it.
- Worker tabs are analysed with `layout::Orchestrator::Absent`. The positional
  guess would take a lone full-height worker column for the orchestrator and
  silently drop it from the grid.
- `arrange::report` prints the whole workspace's grid, 1 block per tab in
  tab-strip order, and seeks the orchestrator only on the tab that holds it,
  for the same reason.
