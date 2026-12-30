# A finish runs the check 1 time for each state of the code

The steps `check`, `recheck` and `land` run the same command. Each run protects
another case: `check` the commit of the worker, `recheck` the commit of a sweep
or of a fix, and `land` the tree after a move of the run branch. For a task that
works alone none of these happens, and the 3 runs judge 1 state of the code. In
1 measured run of 600 minutes, 118 minutes were such `recheck` and `land` runs.

So a step takes the result of the last check that passed (`finish/reuse.rs`)
when all of these are equal: the folder, the commit, the program with its
arguments (the command and the rules of its sandbox), the variables that horch
sets for it, `PATH`, and the stamp (inode, size, mode, change time) of each file
in the folder, also of a file that git ignores. Each other case runs the check. The step says `passed on the same code at
<time>`, so nobody reads it as a check that was skipped.

`land` checks in the worktree folder of the task, as the 2 other steps do, after
its rebase. It reads the build results that the first check wrote, so a 2nd run
there gives no new information. The key holds the commit and not only the tree,
because a check can read the history of git.

## Consequences

- The rules of [ADR 0088](0088-finish-keeps-a-passed-step-while-its-tree-stands-and-lands-by-fast-forward-under-a-lock.md)
  stay: the land still requires a clean worktree and an unchanged head after its
  check, and it still checks again when the run branch moved.
- A wait for a review ends the finish. So horch keeps the result in the evidence
  folder of the worker (`passed-check.json`), and the `recheck` of a later finish
  takes it by the same rule. ADR 0088 already keeps the step `check` across
  finishes on an equal tree only, so this rule is stricter. `land` then takes the
  result that `recheck` took. A `land` that starts a later finish, after a failed
  land, runs the check. A replacement worker has no result.
- horch deletes the result before each run of the check, so a check that failed or
  ran past its limit leaves none. A check during
  which a tracked file changed leaves none, also when the file got its old text
  back.
- `recheck` and `land` read the check command from the ledger when they start,
  so a `horch ledger set-check` during a finish counts for the steps that follow.
  The close of a group reads the commands of its members 1 time, at its start.
- A complexity sweep of Rust code runs `cargo clippy`, which writes in `target/`.
  The `recheck` after it then runs, and only `land` takes the result.
- A task in the shared checkout never takes a result, because other workers
  change that folder.
- Accepted risk: horch cannot tell a file that the check itself wrote from an
  ignored file that someone else changed while the check ran. An ignored file
  never lands.
- Accepted risk: horch does not see a change outside the folder, such as a
  service, a tool that was updated in its place or the target of a link. A wait
  for a review makes the time for such a change longer. A check whose result
  changes with no change of the code gets 1 run where it had 3.
- On Windows each step runs the check, because horch reads no change time there.
