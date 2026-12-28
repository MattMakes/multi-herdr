- `horch ledger step-back` also looks for the installed `horch` in the default
  install folder. It refuses when it finds none, when it finds the new one, and
  when `PATH` and the install folder have different ones. The message names the
  paths.
- 2 `horch ledger finish` commands of 1 worker that wait for a third no longer
  run their steps at the same time. They run 1 after the other.
- The pr step of `horch ledger finish` never records the pull request of a fork
  that has the same branch name.
- The watchdog tells a worker about a lost finish also when it cannot write its
  own note about it, and goes on with the other workers.
- `horch ledger add-map --into <ticket> --dry-run` prints its report when the
  ticket does not exist.
- A second click on `Send` of the review page sends the review 1 time.
- `horch ledger add`, `task`, `add-map` and `refresh` refuse a ticket whose
  `Reviewers` names a teammate that runs in a sandbox and cannot write a file.
  Such a reviewer had no way to deliver its findings.
- `horch ledger finish` of a new worker no longer fails with `worktree gone`
  when an earlier worker landed the task and the run branch holds its commit.
