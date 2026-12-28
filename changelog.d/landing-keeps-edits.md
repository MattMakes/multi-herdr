- A red landing keeps the edits and the commits that a worker made while the
  check ran. The branch then stays on its rebase, and the step note says so.
- A landing stops when the worktree changed while its check ran. A commit that
  the check did not see no longer lands, and an uncommitted edit no longer lets
  a landing pass.
- `horch ledger finish` completes when an earlier finish ended after it deleted
  the branch of a landed task and before it recorded the cleanup.
- `horch ledger done --output` and the cleanup of a worktree no longer overwrite
  an archived file of the task that has the same name and another text. The new
  copy gets a number, for example `report-2.md`.
- A finish step no longer judges the main checkout when the worktree folder of
  the task is gone. The step fails and names the folder.
- A worktree whose repository is gone no longer stops the other work of a
  watchdog pass. `horch ledger` records the reason on that worktree.
- A lost finish that horch cannot report to its worker is recorded 1 time, and
  not again in each watchdog pass.
- `horch ledger finish --wait` and `--json` wait for a detached finish that
  runs. They then run the steps that are left and print the result.
- horch stops a `gh` command that runs for more than 3 minutes. The finish, merge
  or triage step then fails and names the command. A pull request that such a
  command did create is used, and is not created again.
