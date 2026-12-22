- Automatic spawning waits longer after each failed launch of a task: 30 s after
  the first failure, then twice as long each time, up to 1 hour. Before, the
  watchdog tried again on each pass, and a run whose workspace was closed added
  a failed worker every 30 s for ever. A worker that starts ends the wait.
