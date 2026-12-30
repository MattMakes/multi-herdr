- `horch` commands no longer wait many seconds for the task ledger when many
  workers run. A change to 1 session record no longer reads every record of
  the project while it holds the write lock.
- The watchdog of a run empties the write log of the task ledger
  (`ledger.sqlite3-wal`) when the log is larger than 16 MiB.
