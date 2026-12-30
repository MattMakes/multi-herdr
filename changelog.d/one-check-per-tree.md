- `horch ledger finish` no longer repeats the check of a task on code that has
  already passed it, also when a review ended the earlier finish. The steps
  `recheck` and `land` then say `passed on the same code at <time>`. The check runs again after a new commit, a
  move of the run branch, a changed file (also one that git ignores), another
  check command or another sandbox.
- A `horch ledger set-check` while a finish runs now counts for the steps of that
  finish that have not started.
