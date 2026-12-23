- The watchdog no longer repeats a failed cleanup of a worktree on each pass. It
  tries again after 1 hour, and it records a failure only when the reason
  changes. Before, 1 worktree could write tens of thousands of events in a day.
