# Disjoint tasks share a worktree with isolated index commits and 1 group close

After a break-down task lands, 2 to 4 tasks that serve 1 end and have disjoint
`Own` sets share 1 worktree, `.worktrees/G-<group>/` (`WorktreeMode::Group`).
They share its single Cargo `target/`. The group has 1 checkout, so no
worker rebases or merges a sibling, and each worker sees the committed work of
the others at once. The rule that no 2 checkouts share a Cargo target dir stays
true: the group is 1 checkout.

4 mechanisms keep the workers apart:

- `horch ledger commit` checks at commit time that every changed path is in
  the `Own` list of the committing task.
- Each worker commits through its own temporary `GIT_INDEX_FILE`, under a
  commit `DirLock`, so a sibling's staged files never enter its commit.
- `finish` runs the per-task checks against a clean `HEAD` snapshot, so the
  dirty files of a sibling cannot fail or pass them.
- The `recheck`, `land`, `pr` and `cleanup` steps run once, at the group
  close, when the last member finishes. If that run is cancelled,
  `horch ledger group land` runs it again.

The default of 1 worktree for each task was not kept for tasks that are
disjoint: it spends a build cache and a rebase on each task and gives no
safety that the `Own` check does not already give. A ticket overrides a
computed group with `**Worktree:** isolated` or a group name.

## Consequences

- More workers run on fewer worktrees and builds. The risk moves from merge
  conflicts to the `Own` list, so a wrong `Own` list fails at commit, not at
  land.
- A task outside a group, a task with `Parallel: no` and a break-down task
  keep their own worktree.
- A failed member blocks the group close. The other members stay committed in
  the shared worktree.
- The run board shows the lanes `By worktree`.
- A sandboxed pane with a git broker cannot write `.worktrees`. When such a pane
  makes the shared worktree, it is in `<state root>-worktrees/<key>/G-<group>/`.
  A task whose pane cannot write in the folder of the group leaves the group and
  gets an isolated worktree, with the reason in an event of the task. The rules
  are in `docs/security/sandboxed-pane-horch-access.md`.
