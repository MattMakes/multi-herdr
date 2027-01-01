- `horch ledger step-back` takes the task ledger from schema 17 to 15, so that
  horch v0.8.1 can use it again. It saves the record links of worktree claims
  from orchestrators without a run and restores the links at the next upgrade.
  The command refuses while a process of the new horch runs, and it names each
  task with a default gate or a review loop. See `docs/ledger-schema-change.md`
  for the order of the commands.
- The command that horch prints to restore a ledger backup no longer damages the
  restored ledger. It copied the backup over the old file, and a horch process
  that still had that file open wrote its old log into it. The command now copies
  to a new file, removes the `-wal` and `-shm` files and renames the copy.
- A horch that refuses a newer ledger no longer blocks the other processes.
