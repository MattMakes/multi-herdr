# Worker tabs keep an even grid in the Herdr app

On `hc`, horch keeps each worker tab at 2 rows and 3 columns of equal width
after each spawn and each close. No command of the Herdr app can do this. A
split gives each half 50% of its target, so 3 columns are 50%, 25% and 25%.
`pane.resize` refuses a tab that is not shown, and horch must not show another
tab to the operator. So horch reads the split tree from the core document
`herdr-app` with `doc.get`, uses the app commands for structure, and writes the
document with `doc.set` only when the columns or the rows are not even.

`crates/horch-core/src/workspace/app_tree.rs` is the pure planner. `AppFleet`
in `arrange.rs` holds the lock, the waits and the retries. `tile.rs` stays the
1 place that states the grid.

## Consequences

- A new worker goes to the right of the last column until the tab has 3
  columns. Then it goes below the first column with 1 worker. This replaces the
  slot order of [0245](0245-workers-never-share-the-orchestrators-tab.md) on
  `hc` only. The worker that fills a hole goes to the column with the hole.
- 2 events need a write: the spawn that makes column 3, and a close that
  removes a column. horch does not write when the columns are already even.
- **Risk: `doc.set` is not a layout API.** The app guide tells people to use
  commands to change structure, and the format of the tree can change with an
  app update. horch checks each field and type of a tab before a write. When it
  finds one that it does not know, it writes nothing, places the worker with
  the commands only, and prints 1 line. The columns are then uneven.
- **Risk: the app can lose an edit.** The app takes a new document 0.24 s to
  0.54 s after the write. A change of the operator in that time, such as a
  divider drag, can be lost. The app has no signal for this, so horch waits 1 s
  after a write before the next command. No measured case lost a terminal.
- horch sends the version that it read. On a conflict it reads and plans again.
  After 10 conflicts it stops, and the grid stays uneven.
- 1 lock per machine, `app-layout.lock` in the default state root, covers the
  placement and the repair, because a core has 1 document. No ledger
  transaction is open during the wait.
- horch changes only a tab named `workers <N>` whose panes are all workers. A
  worker is a terminal with the label `horch.worker=1`, which horch sets when it
  opens the pane, or a registered role. It leaves every other tab as it is.
- `serde_json` uses the feature `float_roundtrip`. Without it, a weight such as
  `122.41629403378658` changes in its last digit when horch reads and writes
  the document, and the repair would then change tabs that it must not touch.
- The document calls use the core socket directly. `hc connect` ignores
  `HC_TERMINAL_SOCKET`: hc 0.1.23 went to the default session and started a
  core there. A direct connection never starts a core
  ([0109](0109-hc-calls-strip-terminal-identity-and-never-start-a-core.md)). On
  Windows there is no such call, and horch uses the commands only.
- When the window is closed, or the core has no `doc.get`, a spawn still
  succeeds and prints 1 line. The next spawn or `horch tile` repairs the grid.
- `horch tile` and `horch balance` do the same repair on `hc`. They do not move
  a worker to another tab. `horch layout` prints the share of each pane, and
  its cells only for the shown tab: `hc get` gives old or default sizes for a
  tab that is not shown.
