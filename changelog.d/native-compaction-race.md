- A worker that sends `COMPACT-READY` no longer stands still when its harness
  compacted it first. horch skips its own compaction and tells the worker to
  read its handoff file and continue. The same holds when the harness compacts
  the worker while the horch job waits for it to be idle.
