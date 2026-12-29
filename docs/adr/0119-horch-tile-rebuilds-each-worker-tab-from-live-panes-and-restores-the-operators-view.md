# `horch tile` rebuilds each worker tab from live panes and restores the operator's view

On `herdr`, `crates/horch-core/src/workspace/tile.rs` plans 1 deterministic
grid for every worker of a fleet workspace, and
`crates/horch-core/src/workspace/arrange.rs` runs the plan. The orchestrator
never moves, and no move targets its pane
([ADR 0245](0245-workers-never-share-the-orchestrators-tab.md)). A
`herdr pane move` keeps the pane id and the running process, so tiling
rearranges live agents without restarting them. herdr refuses to move a pane
into the tab it already occupies (`changed: false`, `reason: "same_tab"`).
So the plan builds each worker tab as a new tab: the first worker of the tab
moves with `--new-tab`, and the others follow it. The plan needs no same-tab
case and does not care how scrambled the old tabs were. herdr closes an old
tab when its last pane leaves. The tiler makes a tab by moving a pane, not
with `tab create`, which adds a fresh shell pane that then has to be
disposed of. `horch spawn` needs that fresh pane for the new worker, so it
uses `tab create`.

The moves use `--no-focus`, and the tab that the operator looks at can be
closed and rebuilt under a new id. Restoring the tab by id is then not
enough, so the view follows the pane: the viewed tab stays viewed if it still
exists, else the tab that now holds the previously focused pane, else the
orchestrator's tab. Matching the old tab id alone failed for every worker
tab in a live run.

Two answers of herdr shape the command. herdr refuses to move a pane into or
out of a zoomed tab, and reports `changed: false` instead of failing, so a
tiler that ignored zoom would walk through its whole plan and achieve
nothing. The tiler looks for a zoomed tab that holds workers before it moves
anything, and refuses with a message to unzoom. And `herdr pane close` takes
down the whole process tree of the calling pane, so a worker that closes
itself cannot re-tile: it is dead before the hole exists. It hands the job to
a detached child in a new session
([ADR 0251](0251-a-detached-child-starts-a-new-session-and-a-thread-reaps-it-when-no-caller-waits.md)),
which fills the hole.

## Consequences

- herdr enforces no minimum pane size: 9 chained right splits measured 46,
  23, 11, 5, 2, 1, 0, 0, 0 cells wide without 1 error. A new tab is never
  built as such a chain, so no live agent gets a zero-column terminal on the
  way.
- A right split subdivides only its own pane's rect. Splitting the
  half-height top pane of column 1 to the right opens the new column in the
  top row only, and a split DOWN of that new pane gives 2 quarter-height
  panes, a shape that cannot be recovered. So the plan opens each later
  column twice, against the top pane and then the bottom pane of the column
  before it.
- The run aborts when herdr declines a move. Every later move targets a pane
  that the earlier ones were to place, so continuing would build an unplanned
  shape. Aborting is safe because no pane is ever closed: each worker is in
  its old tab or in a new worker tab, and the next run finishes the job.
- A new worker is placed last however its rect sorts. Sorted by geometry, it
  could take an earlier slot and rotate the other workers on every spawn.
  The other workers keep their reading order, so a re-run is stable. Column
  edges are clustered within 1 cell first, so a divider that drifted cannot
  swap the 2 panes of a column.
- Whether a tab already has the planned shape is a comparison of structure
  only. Uneven columns are the job of the balance step
  ([ADR 0116](0116-worker-columns-are-equalised-to-absolute-targets-1-resize-at-a-time.md)),
  and a tab that needs only a resize must not be torn down and rebuilt.
- A workspace-wide lock keeps 2 tilers from interleaving moves. A tiler
  waits for the lock instead of skipping: a spawn that skipped tiling would
  leave its new worker wherever the split put it. It reads the workspace
  only after it has the lock. A tiler that reads first can take the
  half-moved view of the other tiler for the view of the operator, and
  restore the wrong tab.
- The orchestrator comes from the mailbox registry, else the leftmost
  full-height pane of the first tab that is not a worker tab, and otherwise
  the tiler refuses. Tiling a workspace whose orchestrator cannot be
  identified would file it as a worker and move it. A worker tab is analysed
  with no orchestrator, because the positional guess would take a lone
  full-height worker column for the orchestrator and drop it from the grid.
- Any caller that rearranges panes checks for zoom first, not only the
  tiler. A zoomed tab without workers does not matter: no move touches it.
- In a `pane move`, `--ratio` is the share that the TARGET pane keeps. In
  the reply, the source layout is absent when the move emptied and so closed
  the source tab, and the created tab is present only for `--new-tab`.
- Restoring the view is best effort throughout: a view that cannot be
  restored must never fail a tiling that has already moved the panes. Focus
  is restored once, after the balance, so the view settles on the finished
  grid. When the viewed tab and pane did not change, tiling makes no focus
  call, because a call that herdr does not need pulls the workspace into
  view for no reason. That is the usual case: the operator looks at the
  orchestrator's tab.
- The pane rule: the focused pane stays focused if it is on the viewed tab,
  else the orchestrator pane when the viewed tab is the orchestrator's, and
  herdr's own choice on any other tab. For a herdr too old to report the
  focused pane, the tab comes from the snapshot taken before the rebuild.
  The snapshot taken after only names the tab that herdr happened to land
  on.
- The tab and `pane move` calls are verified against herdr 0.8.2.
  `horch tile` needs them, and `horch spawn` needs `tab list` and
  `tab create` to open a worker tab. The splitting and messaging calls keep
  to what herdr 0.6.1 has, so a spawn with `--from-pane` and without tiling
  works there.
- `herdr tab list` always gets `--workspace`. Without it herdr returns the
  tabs of every workspace that it has open.
- A wait for pane output treats only herdr's own timeout error as "no
  match". Any other failure is an error. An unknown command once read as a
  timeout and failed every `horch smoke messaging`.
