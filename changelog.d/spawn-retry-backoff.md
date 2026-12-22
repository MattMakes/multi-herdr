- Automatic spawning no longer repeats a launch that keeps failing. It stops
  after 1 failure when the workspace of the run is gone, and after 3 failures
  of a task with the same reason. Between the tries it waits 30 s, then twice
  as long each time. The orchestrator gets 1 message with the reason and the
  choices.
- `horch ledger auto-spawn resume` also works on a run that is not paused: it
  gives each task whose launch failed new tries. A requeue or a fallback does
  the same for 1 task.
