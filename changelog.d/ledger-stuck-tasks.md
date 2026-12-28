- A task that reported an error with `--blocks-me` and went back to the queue
  starts again at once. Only its landing waits for the fix, and a cancelled fix
  no longer keeps it in the queue or sends a note that it waits.
- A review loop that reaches its last round asks its question also when a
  waiting task is on an operator hold. horch queues the fix with the question,
  and the released task waits for the next review.
- When `git worktree add` fails or hits its time limit after it made the folder,
  horch removes the folder and the branch at once. The next spawn of the task
  works.
- `horch ledger add-map <MAP.md> --into T-n` also expands a cancelled fan-out
  task. When its gate was refused, the command needs `--answer`.
- `horch ledger add-map <MAP.md> --into T-n` refuses a task on an operator hold
  and names `horch ledger requeue`, which now releases a held fan-out task.
- `horch ledger worktree new` fails when it waited for a drop of the same
  worktree. Before, it printed a folder that was gone.
- A worktree command keeps its lock for as long as its process lives, also when
  the Mac sleeps in between.
- A compaction that starts after its worker is gone ends at once and sends no
  `BLOCKED` to the orchestrator.
- A ticket with `Kind: report` can say `**Worktree:** none`. It gets no
  worktree, and its check runs in the main checkout. Before, horch read `none`
  as the name of a worktree group. `horch ledger add-map` refuses `none` on
  other tickets.
