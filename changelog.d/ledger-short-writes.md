- A slow Herdr no longer blocks every `horch` command on the machine. The
  watchdog asks Herdr for its workspaces before it takes the write lock of the
  task ledger.
- `horch spawn` no longer holds the write lock of the task ledger while it
  removes the worktree of a failed launch, and `horch ledger import` no longer
  holds it while git and the disk are read.
- A spawn, a `horch ledger worktree new` or a shared worktree that dies during
  its git command no longer leaves a folder that blocks the next attempt. The
  next claim, spawn or worktree command of the run repairs it.
