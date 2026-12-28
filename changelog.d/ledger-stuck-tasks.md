- A task that reported an error with `--blocks-me` and went back to the queue
  starts again at once. Only its landing waits for the fix, and a cancelled fix
  no longer keeps it in the queue or sends a note that it waits.
- A review loop that reaches its last round asks its question also when a
  waiting task is on an operator hold. horch queues the fix with the question,
  and the released task waits for the next review.
- When `git worktree add` fails or hits its time limit after it made the folder,
  horch removes the folder and the branch at once. The next spawn of the task
  works.
